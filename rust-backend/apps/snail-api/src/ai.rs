//! Provider abstraction, deliberately outside deterministic risk/execution.
//! Providers must be invoked by explicit research/advisory jobs, not per tick.
use crate::config::AppConfig;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Serialize, Deserialize)]
pub struct Advisory {
    pub action: String,
    pub reasoning: String,
    pub model: String,
    pub provider: String,
}

#[derive(Debug)]
pub enum AiFailure {
    Disabled,
    Failed,
}

pub async fn fast_advisory(
    cfg: &AppConfig,
    frozen_snapshot: &Value,
) -> Result<Advisory, AiFailure> {
    let (base, key) = match cfg.fast_provider.as_str() {
        "groq" => ("https://api.groq.com/openai/v1", cfg.groq_key.as_str()),
        "cerebras" => ("https://api.cerebras.ai/v1", cfg.cerebras_key.as_str()),
        _ => return Err(AiFailure::Disabled),
    };
    if key.is_empty() || cfg.fast_model.is_empty() {
        return Err(AiFailure::Disabled);
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| AiFailure::Failed)?;
    let res=client.post(format!("{base}/chat/completions")).bearer_auth(key)
        .json(&json!({"model":cfg.fast_model,"temperature":0,"max_tokens":180,
            "response_format":{"type":"json_object"},"messages":[
                {"role":"system","content":"You are an ADVISORY market reviewer. Never issue executable orders. Respond JSON: {\"action\":\"HOLD\",\"reasoning\":\"...\"}. Do not invent missing data."},
                {"role":"user","content":frozen_snapshot.to_string()}]}))
        .send().await.map_err(|_|AiFailure::Failed)?;
    if !res.status().is_success() {
        return Err(AiFailure::Failed);
    }
    let payload: Value = res.json().await.map_err(|_| AiFailure::Failed)?;
    let content = payload
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .ok_or(AiFailure::Failed)?;
    let parsed: Value = serde_json::from_str(content).map_err(|_| AiFailure::Failed)?;
    let action = parsed
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("HOLD")
        .to_ascii_uppercase();
    if !matches!(action.as_str(), "BUY" | "SELL" | "HOLD") {
        return Err(AiFailure::Failed);
    }
    let reasoning = parsed
        .get("reasoning")
        .and_then(Value::as_str)
        .unwrap_or("No reasoning");
    Ok(Advisory {
        action,
        reasoning: reasoning.chars().take(240).collect(),
        model: cfg.fast_model.clone(),
        provider: cfg.fast_provider.clone(),
    })
}

/// OpenAI may propose JSON research findings. The caller must validate, test,
/// version, approve and activate a playbook; this function never writes ACTIVE rules.
pub async fn deep_research(
    cfg: &AppConfig,
    aggregated_research: &Value,
) -> Result<Value, AiFailure> {
    if cfg.deep_provider != "openai" || cfg.openai_key.is_empty() || cfg.deep_model.is_empty() {
        return Err(AiFailure::Disabled);
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|_| AiFailure::Failed)?;
    let prompt=format!("Using only the supplied, aggregated historical outcomes, identify testable trading hypotheses. Return a JSON object with hypotheses; no executable instructions. Data: {}",aggregated_research);
    let res = client
        .post("https://api.openai.com/v1/responses")
        .bearer_auth(&cfg.openai_key)
        .json(&json!({"model":cfg.deep_model,"input":prompt,"max_output_tokens":900}))
        .send()
        .await
        .map_err(|_| AiFailure::Failed)?;
    if !res.status().is_success() {
        return Err(AiFailure::Failed);
    }
    let payload: Value = res.json().await.map_err(|_| AiFailure::Failed)?;
    // Deep research is textual / advisory only. Do not auto-promote its output.
    Ok(payload)
}

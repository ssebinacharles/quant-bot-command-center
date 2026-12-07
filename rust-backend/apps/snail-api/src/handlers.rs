use crate::{auth::require_auth, error::ApiError, AppState};
use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use snail_core::backtest::ReplayReport;
use snail_core::feed::{admit_live_candle, admit_recovery_bar, FeedAdmission, FeedError};
use snail_core::{
    assess, check_risk, AccountSnapshot, Candle, OrderProposal, StrategyRules, SymbolSpec,
};
use sqlx::Row;
use subtle::ConstantTimeEq;

fn now() -> i64 {
    Utc::now().timestamp()
}
fn iso(t: i64) -> String {
    DateTime::<Utc>::from_timestamp(t, 0)
        .map(|x| x.to_rfc3339())
        .unwrap_or_default()
}

pub async fn live() -> Json<Value> {
    Json(json!({"status":"ok","service":"snail-api","broker_execution_authorized":false}))
}
pub async fn ready(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let mut tx = state.pool.begin().await?;
    if let Some(code) =
        crate::autonomy::watchdog_blocker(&mut tx, Utc::now().timestamp_millis()).await?
    {
        return Err(ApiError::unavailable(code));
    }
    Ok(Json(
        json!({"status":"ok","database":"ready","broker_connection":"NOT_CHECKED","live_trading_enabled":false}),
    ))
}

fn provider_status(provider: &str, cfg: &crate::config::AppConfig) -> Value {
    if provider == "mock" {
        return json!({"provider":"mock","status":"mock","connectivity":"offline","model":"hold-only"});
    }
    let (key, model) = match provider {
        "openai" => (&cfg.openai_key, &cfg.deep_model),
        "groq" => (&cfg.groq_key, &cfg.fast_model),
        "cerebras" => (&cfg.cerebras_key, &cfg.fast_model),
        _ => {
            return json!({"provider":provider,"status":"disabled","connectivity":"not_checked","model":null})
        }
    };
    json!({"provider":provider,"status":if key.is_empty() || model.is_empty() {"missing_key_or_model"} else {"configured_unverified"},
        "connectivity":"not_checked","model":if model.is_empty(){None}else{Some(model.as_str())}})
}

#[derive(Deserialize)]
pub struct OverviewQuery {
    pub symbol: Option<String>,
}
async fn snapshot(state: &AppState, requested: Option<String>) -> Result<Value, ApiError> {
    let rows=sqlx::query("SELECT symbol,timeframe,timestamp,close,spread_points FROM market_candles c WHERE timeframe='M1' AND timestamp=(SELECT MAX(timestamp) FROM market_candles c2 WHERE c2.symbol=c.symbol AND c2.timeframe='M1') ORDER BY symbol LIMIT 100")
        .fetch_all(&state.pool).await?;
    let mut symbols = Vec::<Value>::new();
    for row in rows {
        let symbol: String = row.get("symbol");
        let timestamp: i64 = row.get("timestamp");
        let quote = sqlx::query(
            "SELECT bid,ask,event_time_ms,received_at_ms FROM bridge_quote_latest WHERE symbol=?",
        )
        .bind(&symbol)
        .fetch_optional(&state.pool)
        .await?;
        let quote_age = quote.as_ref().map(|r| {
            chrono::Utc::now()
                .timestamp_millis()
                .saturating_sub(r.get::<i64, _>("received_at_ms"))
        });
        let quote_fresh = quote_age.is_some_and(|age| age >= 0 && age <= state.cfg.max_tick_age_ms);
        let quote_bid = quote.as_ref().map(|r| r.get::<f64, _>("bid"));
        let quote_ask = quote.as_ref().map(|r| r.get::<f64, _>("ask"));
        let latest=sqlx::query("SELECT regime,action,quant_score,reason,playbook_version,features_json,candle_timestamp FROM decision_audits WHERE symbol=? AND timeframe='M1' AND candle_timestamp=? ORDER BY created_at DESC LIMIT 1")
            .bind(&symbol).bind(timestamp).fetch_optional(&state.pool).await?;
        let regime = latest
            .as_ref()
            .map(|r| r.get::<String, _>("regime"))
            .unwrap_or_else(|| "UNKNOWN".into());
        let parsed: Value = latest
            .as_ref()
            .and_then(|r| {
                r.try_get::<Option<String>, _>("features_json")
                    .ok()
                    .flatten()
            })
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
        let age = (now() - timestamp - 60).max(0);
        symbols.push(json!({
            "symbol":symbol,"price":if quote_fresh{quote_bid.unwrap_or(row.get::<f64,_>("close"))}else{row.get::<f64,_>("close")},
            "price_source":if quote_fresh{"FORWARD_BID_QUOTE"}else{"LAST_CLOSED_M1_BAR"},
            "bid":quote_bid,"ask":quote_ask,"quote_age_ms":quote_age,"quote_fresh":quote_fresh,
            "regime":regime,
            "quant_action":latest.as_ref().map(|r|r.get::<String,_>("action")),
            "quant_score":latest.as_ref().map(|r|r.get::<f64,_>("quant_score")),
            "quant_reason":latest.as_ref().map(|r|r.get::<String,_>("reason")),
            "playbook_version":latest.as_ref().map(|r|r.get::<String,_>("playbook_version")),
            "decision_current":latest.is_some(),
            "rsi":parsed.get("rsi_14"),"atr":parsed.get("atr_14"),
            "timestamp":iso(timestamp),"age_seconds":age,
            "fresh":age<=state.cfg.max_candle_age_seconds,"source":"RUST_DATABASE",
            "spread_points":row.get::<Option<f64>,_>("spread_points")
        }));
    }
    let selected = requested.or_else(|| {
        symbols
            .first()
            .and_then(|x| x.get("symbol"))
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    let mut candles = Vec::<Value>::new();
    if let Some(sym) = selected.as_ref() {
        let recent=sqlx::query("SELECT timestamp,open,high,low,close FROM market_candles WHERE symbol=? AND timeframe='M1' ORDER BY timestamp DESC LIMIT 90")
            .bind(sym).fetch_all(&state.pool).await?;
        for row in recent.into_iter().rev() {
            candles.push(json!({"timestamp":iso(row.get::<i64,_>("timestamp")),
                "o":row.get::<f64,_>("open"),"h":row.get::<f64,_>("high"),
                "l":row.get::<f64,_>("low"),"c":row.get::<f64,_>("close")}));
        }
    }
    let price_series: Vec<Value> = candles
        .iter()
        .map(|c| json!({"timestamp":c["timestamp"],"close":c["c"]}))
        .collect();
    let paper_rows=sqlx::query("SELECT pnl,closed_at FROM paper_trades WHERE status='CLOSED' AND pnl IS NOT NULL ORDER BY closed_at ASC,id ASC")
        .fetch_all(&state.pool).await?;
    let count = paper_rows.len();
    let mut net = 0.0;
    let mut wins = 0usize;
    let mut gross_profit = 0.0;
    let mut gross_loss = 0.0;
    let mut curve = Vec::<Value>::new();
    for r in paper_rows {
        let profit: f64 = r.get("pnl");
        net += profit;
        if profit > 0.0 {
            wins += 1;
            gross_profit += profit;
        } else if profit < 0.0 {
            gross_loss -= profit;
        }
        curve.push(json!({"timestamp":iso(r.get::<i64,_>("closed_at")),"pnl":net}));
    }
    let open = sqlx::query("SELECT COUNT(*) AS n FROM paper_trades WHERE status='OPEN'")
        .fetch_one(&state.pool)
        .await?
        .get::<i64, _>("n");
    let intents_rows=sqlx::query("SELECT id,symbol,side,lots,status,pnl,opened_at FROM paper_trades ORDER BY opened_at DESC,id DESC LIMIT 12")
        .fetch_all(&state.pool).await?;
    let intents:Vec<Value>=intents_rows.iter().map(|r|json!({
        "id":r.get::<i64,_>("id"),"side":r.get::<String,_>("side"),"symbol":r.get::<String,_>("symbol"),
        "lots":r.get::<f64,_>("lots"),"status":r.get::<String,_>("status"),"pnl":r.get::<Option<f64>,_>("pnl"),
        "time":iso(r.get::<i64,_>("opened_at")),"source":"PAPER_ONLY"
    })).collect();
    let recent_decision_rows=sqlx::query("SELECT idempotency_key,symbol,candle_timestamp,action,quant_score,regime,reason,playbook_version FROM decision_audits ORDER BY created_at DESC,candle_timestamp DESC LIMIT 20")
        .fetch_all(&state.pool).await?;
    let recent_decisions: Vec<Value> = recent_decision_rows
        .into_iter()
        .map(|r| {
            json!({
                "id":r.get::<String,_>("idempotency_key"),
                "symbol":r.get::<String,_>("symbol"),
                "timestamp":iso(r.get::<i64,_>("candle_timestamp")),
                "action":r.get::<String,_>("action"),
                "quant_score":r.get::<f64,_>("quant_score"),
                "regime":r.get::<String,_>("regime"),
                "reason":r.get::<String,_>("reason"),
                "playbook_version":r.get::<String,_>("playbook_version"),
                "execution_state":"QUANT_ADVISORY_ONLY"
            })
        })
        .collect();
    let paper_account=sqlx::query("SELECT balance,initial_equity,enabled,halted,halt_reason,risk_percent,execution_mode,peak_equity,max_drawdown_percent FROM paper_sim_account WHERE id=1")
        .fetch_optional(&state.pool).await?;
    let paper_pending: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM paper_intents WHERE status='PENDING'")
            .fetch_one(&state.pool)
            .await?;
    let paper_event_rows = sqlx::query(
        "SELECT id,event_type,details_json,created_at FROM paper_events ORDER BY id DESC LIMIT 20",
    )
    .fetch_all(&state.pool)
    .await?;
    let paper_events:Vec<Value>=paper_event_rows.iter().map(|r|json!({
        "id":r.get::<i64,_>("id"),"event":r.get::<String,_>("event_type"),
        "details":serde_json::from_str::<Value>(&r.get::<String,_>("details_json")).unwrap_or(Value::Null),
        "time":iso(r.get::<i64,_>("created_at")),"source":"PAPER_ONLY"
    })).collect();
    let broker = crate::telemetry::latest_broker_status(state).await?;
    let fast = provider_status(&state.cfg.fast_provider, &state.cfg);
    let deep = provider_status(&state.cfg.deep_provider, &state.cfg);
    // Feed readiness is independent of strategy output. A bar can be fresh
    // while indicators are not ready because of history gaps.
    let mut market_readiness = Vec::<Value>::new();
    for sym in &symbols {
        let name = sym["symbol"].as_str().unwrap_or("");
        let recent=sqlx::query_scalar::<_,i64>(
            "SELECT timestamp FROM market_candles WHERE symbol=? AND timeframe='M1' ORDER BY timestamp DESC LIMIT 60"
        ).bind(name).fetch_all(&state.pool).await?;
        let mut contiguous = 0usize;
        let mut previous = None;
        for timestamp in recent {
            if previous.is_some_and(|prev: i64| prev - timestamp != 60) {
                break;
            }
            contiguous += 1;
            previous = Some(timestamp);
        }
        market_readiness.push(json!({"symbol":name,"contiguous_closed_m1":contiguous,
            "feature_ready":contiguous>=60,"last_candle_audited":sym["decision_current"],
            "fresh":sym["fresh"]}));
    }
    let valuation =
        crate::paper::latest_valuation(&state.pool, now() * 1000, state.cfg.max_tick_age_ms)
            .await?;
    let fresh_count = symbols
        .iter()
        .filter(|s| s.get("fresh").and_then(Value::as_bool).unwrap_or(false))
        .count();
    let market_data_status = if fresh_count == 0 {
        "STALE_OR_EMPTY"
    } else if fresh_count < symbols.len() {
        "PARTIALLY_STALE"
    } else {
        "FRESH"
    };
    Ok(json!({
        "schema":"snail.command-center.v1", "as_of":iso(now()),"data_origin":"RUST_DATABASE / PAPER_ONLY",
        "market_data_status":market_data_status,
        "symbols":symbols,"market_readiness":market_readiness,
        "selected_symbol":selected,"price_series":price_series,"candles":candles,
        "valuation":valuation,
        "performance": {"net_profit":if count>0 {Some(net)} else {None},"closed_trades":count,
           "open_trades":open,"win_rate":if count>0 {Some(100.0*wins as f64/count as f64)} else {None},
           "profit_factor":if gross_loss>0.0 {Some(gross_profit/gross_loss)} else {None},
           "gross_profit":gross_profit,"gross_loss":gross_loss,
           "expectancy":if count>0 {Some(net/count as f64)}else{None},"curve":curve},
        "agents":{"deep":deep,"fast":fast,"intents":intents,
           "roles":{"deep":"draft research only","fast":"advisory only"}},
        "risk":{"bot_active":false,"execution_mode":if paper_account.is_some() {"PAPER_ONLY"} else {"ADVISORY_ONLY"},"live_trading_enabled":false,
            "portfolio_exposure":null,
            "free_margin":if broker["status"]=="FRESH_TERMINAL_REPORTED" {broker.get("free_margin")}else{None},
            "broker_connection":broker["status"],"broker_telemetry":broker,
            "paper_mode":paper_account.as_ref().map(|r|r.get::<String,_>("execution_mode")),
            "paper_max_drawdown_percent":paper_account.as_ref().map(|r|r.get::<f64,_>("max_drawdown_percent")),
            "paper_enabled":paper_account.as_ref().is_some_and(|r|r.get::<i64,_>("enabled")!=0),
            "paper_halted":paper_account.as_ref().is_some_and(|r|r.get::<i64,_>("halted")!=0),
            "paper_halt_reason":paper_account.as_ref().and_then(|r|r.get::<Option<String>,_>("halt_reason")),
            "paper_balance":paper_account.as_ref().map(|r|r.get::<f64,_>("balance")),
            "paper_starting_equity":paper_account.as_ref().map(|r|r.get::<f64,_>("initial_equity")),
            "paper_risk_percent":paper_account.as_ref().map(|r|r.get::<f64,_>("risk_percent")),
            "paper_pending":paper_pending,
            "max_tick_age_seconds":(state.cfg.max_tick_age_ms as f64)/1000.0,"max_spread_points":80},
        "research":{"backtests":stored_research(state).await?,"deep_reviews":[],"simulations_are_live":false},
        "recent_intents":intents,"recent_decisions":recent_decisions,"paper_events":paper_events,
    }))
}

pub async fn overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<OverviewQuery>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    Ok(Json(snapshot(&state, query.symbol).await?))
}
pub async fn analytics(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    let snap = snapshot(&state, None).await?;
    Ok(Json(snap["performance"].clone()))
}
pub async fn market_states(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    let snap = snapshot(&state, None).await?;
    Ok(Json(json!({"results":snap["symbols"]})))
}
pub async fn agents(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    let snap = snapshot(&state, None).await?;
    Ok(Json(snap["agents"].clone()))
}
fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

async fn stored_research(state: &AppState) -> Result<Vec<Value>, ApiError> {
    let rows=sqlx::query("SELECT id,run_id,strategy_id,dataset_sha256,config_sha256,report_json,source,created_at FROM backtest_runs ORDER BY id DESC LIMIT 50")
        .fetch_all(&state.pool).await?;
    let out: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            let raw: String = r.get("report_json");
            let report: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
            json!({"id":r.get::<i64,_>("id"),"run_id":r.get::<String,_>("run_id"),
            "symbol":"MULTI","strategy":r.get::<String,_>("strategy_id"),
            "dataset_sha256":r.get::<String,_>("dataset_sha256"),
            "config_sha256":r.get::<String,_>("config_sha256"),
            "source":r.get::<String,_>("source"),"created_at":iso(r.get::<i64,_>("created_at")),
            "closed_trades":report.get("closed_trades"),
            "realized_pnl":report.get("realized_pnl"),
            "win_rate_percent":report.get("win_rate_percent"),
            "max_drawdown_percent":report.get("max_closed_equity_drawdown_percent"),
            "mode":"BAR_SIMULATOR_ONLY"})
        })
        .collect();
    Ok(out)
}

pub async fn list_backtest_runs(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    let results = stored_research(&state).await?;
    Ok(Json(
        json!({"results":results,"source":"OPERATOR_IMPORTED_UNVERIFIED"}),
    ))
}

#[derive(Deserialize)]
pub struct BacktestImportRequest {
    strategy_id: String,
    dataset_sha256: String,
    config_sha256: String,
    report: ReplayReport,
}
pub async fn import_backtest_run(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<BacktestImportRequest>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_auth(&headers, &state).await?;
    if body.strategy_id.is_empty()
        || body.strategy_id.len() > 100
        || !body
            .strategy_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        || !valid_sha256(&body.dataset_sha256)
        || !valid_sha256(&body.config_sha256)
        || body.report.mode != "BAR_SIMULATOR_ONLY"
        || body.report.closed_trades != body.report.trades.len()
        || !body.report.initial_equity.is_finite()
        || body.report.initial_equity <= 0.0
        || !body.report.final_realized_equity.is_finite()
        || !body.report.realized_pnl.is_finite()
        || !body.report.max_closed_equity_drawdown_percent.is_finite()
        || !(0.0..=100.0).contains(&body.report.max_closed_equity_drawdown_percent)
        || body
            .report
            .trades
            .iter()
            .any(|t| !t.pnl.is_finite() || !t.r_multiple.is_finite())
    {
        return Err(ApiError::invalid(
            "Invalid backtest manifest; run the official CLI and import the resulting JSON",
        ));
    }
    // Content-addressed manifest; repeated submissions cannot create duplicate runs.
    let serialized = serde_json::to_string(&body.report)?;
    let key_material = format!(
        "{}:{}:{}:{}",
        body.strategy_id, body.dataset_sha256, body.config_sha256, serialized
    );
    let run_id = hex::encode(Sha256::digest(key_material.as_bytes()));
    let result=sqlx::query("INSERT OR IGNORE INTO backtest_runs (run_id,strategy_id,dataset_sha256,config_sha256,report_json,source,created_at) VALUES (?,?,?,?,?,'OPERATOR_IMPORTED_UNVERIFIED',?)")
        .bind(&run_id).bind(&body.strategy_id).bind(&body.dataset_sha256)
        .bind(&body.config_sha256).bind(serialized).bind(now()).execute(&state.pool).await?;
    Ok((
        StatusCode::OK,
        Json(json!({"run_id":run_id,
        "stored":result.rows_affected()>0,"status":"OPERATOR_IMPORTED_UNVERIFIED",
        "broker_execution_authorized":false})),
    ))
}

pub async fn trades(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    let snap = snapshot(&state, None).await?;
    Ok(Json(
        json!({"results":snap["recent_intents"],"source":"PAPER_ONLY"}),
    ))
}

pub async fn list_decisions(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    let rows=sqlx::query("SELECT idempotency_key,symbol,candle_timestamp,action,quant_score,regime,reason,playbook_version,features_json FROM decision_audits ORDER BY created_at DESC LIMIT 100")
        .fetch_all(&state.pool).await?;
    let values:Vec<Value>=rows.into_iter().map(|r|json!({
        "id":r.get::<String,_>("idempotency_key"),"symbol":r.get::<String,_>("symbol"),
        "timestamp":iso(r.get::<i64,_>("candle_timestamp")),"action":r.get::<String,_>("action"),
        "quant_score":r.get::<f64,_>("quant_score"),"regime":r.get::<String,_>("regime"),
        "reasoning":r.get::<String,_>("reason"),"playbook_version":r.get::<String,_>("playbook_version"),
        "features":r.get::<Option<String>,_>("features_json").and_then(|s|serde_json::from_str::<Value>(&s).ok())
    })).collect();
    Ok(Json(
        json!({"results":values,"broker_execution_authorized":false}),
    ))
}

pub async fn list_playbooks(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    let rows=sqlx::query("SELECT version,status,rules_json,content_hash,created_at,approved_at FROM strategy_playbooks ORDER BY id DESC LIMIT 100").fetch_all(&state.pool).await?;
    let vals:Vec<Value>=rows.into_iter().map(|r|{
        let rules:String=r.get("rules_json"); json!({"version":r.get::<String,_>("version"),
        "status":r.get::<String,_>("status"),"rules":serde_json::from_str::<Value>(&rules).unwrap_or(Value::Null),
        "content_hash":r.get::<String,_>("content_hash"),"created_at":iso(r.get::<i64,_>("created_at")),
        "approved_at":r.get::<Option<i64>,_>("approved_at").map(iso)})
    }).collect();
    Ok(Json(json!({"results":vals})))
}

#[derive(Deserialize)]
pub struct DraftPlaybookRequest {
    version: String,
    rules: StrategyRules,
}
pub async fn create_draft_playbook(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<DraftPlaybookRequest>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_auth(&headers, &state).await?;
    if body.version.len() < 3
        || body.version.len() > 60
        || !body
            .version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        || !body.rules.valid()
        || body.version != body.rules.version
    {
        return Err(ApiError::invalid("Invalid version or strategy rules"));
    }
    let raw = serde_json::to_string(&body.rules)?;
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    let res=sqlx::query("INSERT INTO strategy_playbooks(version,status,rules_json,content_hash,created_at) VALUES (?,'DRAFT',?,?,?)")
        .bind(&body.version).bind(raw).bind(&hash).bind(now()).execute(&state.pool).await;
    match res {
        Ok(_) => Ok((
            StatusCode::CREATED,
            Json(json!({"version":body.version,"status":"DRAFT","sha256":hash,"activated":false})),
        )),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Err(ApiError(
            StatusCode::CONFLICT,
            "Playbook version already exists".into(),
        )),
        Err(e) => Err(e.into()),
    }
}

#[derive(Deserialize)]
pub struct RiskPreviewRequest {
    order: OrderProposal,
    symbol_spec: SymbolSpec,
    account: AccountSnapshot,
    risk_percent: f64,
    max_open_risk_percent: f64,
    min_net_rr: f64,
}
pub async fn risk_preview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<RiskPreviewRequest>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    let result = check_risk(
        &body.order,
        &body.symbol_spec,
        &body.account,
        body.risk_percent,
        body.max_open_risk_percent,
        body.min_net_rr,
    );
    Ok(Json(
        json!({"risk_result":result,"mode":"PREVIEW_ONLY","broker_execution_authorized":false}),
    ))
}

fn bridge_auth(headers: &HeaderMap, state: &AppState) -> Result<(), ApiError> {
    if state.cfg.bridge_token.len() < 32 {
        return Err(ApiError::unavailable(
            "Bridge disabled until a high-entropy SNAIL_BRIDGE_TOKEN is configured",
        ));
    }
    let received = headers
        .get("x-snail-bridge-token")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    if received.len() != state.cfg.bridge_token.len()
        || !bool::from(received.as_bytes().ct_eq(state.cfg.bridge_token.as_bytes()))
    {
        return Err(ApiError::forbidden());
    }
    Ok(())
}

/// Live telemetry is strictly ordered and fresh; use offline NDJSON replay for
/// historical backfill. The process-wide mutex serializes this check+insert in
/// a SINGLE API instance. A future multi-replica setup needs DB-level leasing.
pub async fn ingest_candle(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(c): Json<Candle>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    bridge_auth(&headers, &state)?;
    let _serial = state.ingest_lock.lock().await;
    let t = now();
    // One SQLite transaction owns the current-bar check, candle write, and
    // corresponding audit. A crash cannot leave a persisted candle without
    // its decision. Single API writer remains mandatory for this SQLite mode.
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let newest: Option<i64> = sqlx::query_scalar(
        "SELECT MAX(timestamp) FROM market_candles WHERE symbol=? AND timeframe='M1'",
    )
    .bind(&c.symbol)
    .fetch_one(&mut *tx)
    .await?;
    let admission = admit_live_candle(&c, t, state.cfg.max_candle_age_seconds, newest).map_err(
        |err| match err {
            FeedError::OutOfOrder => ApiError(StatusCode::CONFLICT, err.to_string()),
            FeedError::Stale => ApiError(StatusCode::UNPROCESSABLE_ENTITY, err.to_string()),
            _ => ApiError::invalid(&err.to_string()),
        },
    )?;
    if admission == FeedAdmission::Duplicate {
        let stored = sqlx::query("SELECT open,high,low,close,tick_volume,spread_points FROM market_candles WHERE symbol=? AND timeframe=? AND timestamp=?")
            .bind(&c.symbol).bind(&c.timeframe).bind(c.timestamp).fetch_one(&mut *tx).await?;
        let same = stored.get::<f64, _>("open") == c.open
            && stored.get::<f64, _>("high") == c.high
            && stored.get::<f64, _>("low") == c.low
            && stored.get::<f64, _>("close") == c.close
            && stored.get::<i64, _>("tick_volume") == c.tick_volume as i64
            && stored.get::<Option<f64>, _>("spread_points") == c.spread_points;
        if !same {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Frozen candle conflicts with prior reading".into(),
            ));
        }
        return Ok((
            StatusCode::OK,
            Json(json!({"status":"DUPLICATE","decision_recorded":false,
            "broker_execution_authorized":false})),
        ));
    }
    let inserted = sqlx::query("INSERT INTO market_candles (symbol,timeframe,timestamp,open,high,low,close,tick_volume,spread_points,received_at) VALUES (?,?,?,?,?,?,?,?,?,?)")
        .bind(&c.symbol).bind(&c.timeframe).bind(c.timestamp).bind(c.open).bind(c.high)
        .bind(c.low).bind(c.close).bind(c.tick_volume as i64).bind(c.spread_points).bind(t)
        .execute(&mut *tx).await?;
    if inserted.rows_affected() != 1 {
        return Err(ApiError::unavailable("Market candle was not persisted"));
    }
    let rows=sqlx::query("SELECT symbol,timeframe,timestamp,open,high,low,close,tick_volume,spread_points FROM market_candles WHERE symbol=? AND timeframe='M1' AND timestamp<=? ORDER BY timestamp DESC LIMIT 240")
        .bind(&c.symbol).bind(c.timestamp).fetch_all(&mut *tx).await?;
    let bars: Vec<Candle> = rows
        .into_iter()
        .rev()
        .map(|r| Candle {
            symbol: r.get("symbol"),
            timeframe: r.get("timeframe"),
            timestamp: r.get("timestamp"),
            open: r.get("open"),
            high: r.get("high"),
            low: r.get("low"),
            close: r.get("close"),
            tick_volume: r.get::<i64, _>("tick_volume") as u64,
            spread_points: r.get("spread_points"),
        })
        .collect();
    let mut contiguous_start = bars.len().saturating_sub(1);
    while contiguous_start > 0
        && bars[contiguous_start].timestamp - bars[contiguous_start - 1].timestamp == 60
    {
        contiguous_start -= 1;
    }
    let bars_since_gap = bars.len() - contiguous_start;
    // No DRAFT rule can be silently activated by ingestion.
    let assessment = match crate::research_jobs::rules(&mut tx, &c.symbol).await {
        Ok(rules) => assess(&bars[contiguous_start..], &rules),
        Err(e) => {
            let mut a = assess(&[], &StrategyRules::default());
            a.symbol = c.symbol.clone();
            a.candle_timestamp = c.timestamp;
            a.reason = e.1;
            a
        }
    };
    let key = format!(
        "{}:{}:{}:{}:{}",
        c.symbol,
        c.timeframe,
        c.timestamp,
        assessment.strategy_version,
        assessment.playbook_version
    );
    let feature_json = assessment
        .features
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    let audit=sqlx::query("INSERT INTO decision_audits (idempotency_key,symbol,timeframe,candle_timestamp,strategy_version,playbook_version,action,quant_score,regime,reason,features_json,broker_execution_authorized,created_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,0,?)")
        .bind(&key).bind(&c.symbol).bind(&c.timeframe).bind(c.timestamp)
        .bind(&assessment.strategy_version).bind(&assessment.playbook_version)
        .bind(format!("{:?}",assessment.action).to_ascii_uppercase()).bind(assessment.quant_score)
        .bind(&assessment.regime).bind(&assessment.reason).bind(feature_json).bind(t)
        .execute(&mut *tx).await?;
    if audit.rows_affected() != 1 {
        return Err(ApiError::unavailable(
            "New market candle has no durable strategy audit",
        ));
    }
    // PAPER state (if explicitly configured) is committed with the audited bar.
    // This candle route cannot send an order. Failure rolls back the entire bar.
    crate::paper::on_closed_bar(&mut tx, &c, &assessment, &key, t).await?;
    tx.commit().await?;
    Ok((
        StatusCode::OK,
        Json(json!({"status":"RECORDED",
        "decision_recorded":audit.rows_affected()>0,"contiguous_m1_bars":bars_since_gap,
        "assessment":assessment,"idempotency_key":key,"broker_execution_authorized":false})),
    ))
}

/// Prime closed-bar indicators with historical candles. This endpoint NEVER
/// invokes `assess`, writes decisions, or authorizes any broker action.
/// Limited to 240 candles/request from the most recent seven days.
pub async fn ingest_history(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(bars): Json<Vec<Candle>>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    bridge_auth(&headers, &state)?;
    if bars.is_empty() || bars.len() > 240 {
        return Err(ApiError::invalid(
            "History batch must contain 1..240 M1 candles",
        ));
    }
    let t = now();
    let mut previous: Option<(String, i64)> = None;
    for candle in &bars {
        candle
            .validate()
            .map_err(|_| ApiError::invalid("Malformed historical M1 candle"))?;
        if candle.timestamp.saturating_add(60) > t.saturating_add(3)
            || t.saturating_sub(candle.timestamp) > 7 * 86400
        {
            return Err(ApiError::invalid(
                "Historical candle timestamp outside seven-day warmup window",
            ));
        }
        let marker = (candle.symbol.clone(), candle.timestamp);
        if previous.as_ref().is_some_and(|prior| prior >= &marker) {
            return Err(ApiError::invalid(
                "History batch must be ordered by (symbol,timestamp) with no duplicates",
            ));
        }
        previous = Some(marker);
    }
    let _serial = state.ingest_lock.lock().await;
    // Recovery may fill only bars *after* the last frozen decision.
    // Earlier identical bars are safe retries; changing/introducing older
    // inputs would silently alter the evidence behind immutable decisions.
    let symbol = &bars[0].symbol;
    if bars.iter().any(|c| &c.symbol != symbol) {
        return Err(ApiError::invalid(
            "Warmup accepts exactly one symbol per request",
        ));
    }
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let last_decision: Option<i64> = sqlx::query_scalar(
        "SELECT MAX(candle_timestamp) FROM decision_audits WHERE symbol=? AND timeframe='M1'",
    )
    .bind(symbol)
    .fetch_one(&mut *tx)
    .await?;
    let mut inserted = 0usize;
    for candle in &bars {
        let existing=sqlx::query("SELECT open,high,low,close,tick_volume,spread_points FROM market_candles WHERE symbol=? AND timeframe=? AND timestamp=?")
            .bind(&candle.symbol).bind(&candle.timeframe).bind(candle.timestamp)
            .fetch_optional(&mut *tx).await?;
        if let Some(stored) = existing {
            let identical = stored.get::<f64, _>("open") == candle.open
                && stored.get::<f64, _>("high") == candle.high
                && stored.get::<f64, _>("low") == candle.low
                && stored.get::<f64, _>("close") == candle.close
                && stored.get::<i64, _>("tick_volume") == candle.tick_volume as i64
                && stored.get::<Option<f64>, _>("spread_points") == candle.spread_points;
            if !identical {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "Historical candle conflicts with frozen history".into(),
                ));
            }
            continue;
        }
        admit_recovery_bar(candle.timestamp, last_decision, false).map_err(|err| {
            ApiError(
                StatusCode::CONFLICT,
                format!("{}; use offline replay/rebuild", err),
            )
        })?;
        sqlx::query("INSERT INTO market_candles(symbol,timeframe,timestamp,open,high,low,close,tick_volume,spread_points,received_at) VALUES (?,?,?,?,?,?,?,?,?,?)")
            .bind(&candle.symbol).bind(&candle.timeframe).bind(candle.timestamp)
            .bind(candle.open).bind(candle.high).bind(candle.low).bind(candle.close)
            .bind(candle.tick_volume as i64).bind(candle.spread_points).bind(t)
            .execute(&mut *tx).await?;
        inserted += 1;
    }
    tx.commit().await?;
    Ok((
        StatusCode::OK,
        Json(json!({"status":"WARMUP_RECORDED",
        "requested":bars.len(),"inserted":inserted,"decision_recorded":false,
        "broker_execution_authorized":false})),
    ))
}

#[cfg(test)]
mod transactional_ingestion_tests {
    use super::*;
    use axum::http::HeaderValue;
    use sqlx::sqlite::SqlitePoolOptions;
    use std::sync::Arc;
    use tokio::sync::Mutex;

    async fn setup() -> (AppState, HeaderMap) {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let mut cfg = (*crate::config::AppConfig::from_env()).clone();
        cfg.bridge_token = "test-bridge-token-that-is-at-least-32-bytes-long".into();
        cfg.max_candle_age_seconds = 180;
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-snail-bridge-token",
            HeaderValue::from_str(&cfg.bridge_token).unwrap(),
        );
        (
            AppState {
                pool,
                cfg: Arc::new(cfg),
                ingest_lock: Arc::new(Mutex::new(())),
            },
            headers,
        )
    }
    fn candle() -> Candle {
        let timestamp = (now() - 120).div_euclid(60) * 60;
        Candle {
            symbol: "XAUUSDm".into(),
            timeframe: "M1".into(),
            timestamp,
            open: 4000.0,
            high: 4002.0,
            low: 3999.0,
            close: 4001.0,
            tick_volume: 55,
            spread_points: Some(22.0),
        }
    }
    #[tokio::test]
    async fn candle_and_audit_are_one_transaction() {
        let (state, headers) = setup().await;
        let c = candle();
        let result = ingest_candle(State(state.clone()), headers.clone(), Json(c.clone())).await;
        assert!(result.is_ok());
        let candles: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM market_candles")
            .fetch_one(&state.pool)
            .await
            .unwrap();
        let decisions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM decision_audits")
            .fetch_one(&state.pool)
            .await
            .unwrap();
        assert_eq!((candles, decisions), (1, 1));
        let repeat = ingest_candle(State(state.clone()), headers.clone(), Json(c.clone()))
            .await
            .unwrap();
        assert_eq!(repeat.1 .0["status"].as_str(), Some("DUPLICATE"));
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM decision_audits")
            .fetch_one(&state.pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
        let mut changed = c;
        changed.close = 4001.2;
        assert!(ingest_candle(State(state), headers, Json(changed))
            .await
            .is_err());
    }
    #[tokio::test]
    async fn audit_failure_rolls_back_new_candle() {
        let (state, headers) = setup().await;
        sqlx::query("CREATE TRIGGER reject_audit BEFORE INSERT ON decision_audits BEGIN SELECT RAISE(ABORT,'failure injection'); END")
            .execute(&state.pool).await.unwrap();
        let result = ingest_candle(State(state.clone()), headers, Json(candle())).await;
        assert!(result.is_err());
        let candles: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM market_candles")
            .fetch_one(&state.pool)
            .await
            .unwrap();
        assert_eq!(
            candles, 0,
            "A failed audit must not leave an untracked candle"
        );
    }
}

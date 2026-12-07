use crate::{auth::require_auth, error::ApiError, AppState};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use snail_core::{
    research::{evaluate, ResearchPlan, ResearchReport},
    Candle, StrategyRules,
};
use sqlx::Row;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchInput {
    pub bars: Vec<Candle>,
    pub plan: ResearchPlan,
}
pub async fn submit(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(i): Json<ResearchInput>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_auth(&h, &s).await?;
    if i.bars.len() > 100000
        || i.plan.candidates.len() > 8
        || i.bars.len() * i.plan.candidates.len() > 400000
    {
        return Err(ApiError::invalid("Research workload excessive"));
    }
    let raw = serde_json::to_string(&i)?;
    let id = enqueue(&s.pool, raw).await?;
    Ok((StatusCode::ACCEPTED, Json(json!({"id":id}))))
}
pub async fn enqueue(pool: &sqlx::SqlitePool, raw: String) -> Result<String, ApiError> {
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    let id = hex::encode(Sha256::digest(format!(
        "{}:{hash}",
        snail_core::ENGINE_HASH
    )));
    let t = chrono::Utc::now().timestamp_millis();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM research_jobs WHERE status IN ('QUEUED','RUNNING')",
    )
    .fetch_one(&mut *tx)
    .await?;
    if n >= 20 {
        return Err(ApiError(
            StatusCode::TOO_MANY_REQUESTS,
            "Research queue full".into(),
        ));
    }
    sqlx::query("INSERT OR IGNORE INTO research_jobs(id,created_at_ms,updated_at_ms,engine_hash,input_sha256,input_json,status) VALUES(?,?,?,?,?,?,'QUEUED')").bind(&id).bind(t).bind(t).bind(snail_core::ENGINE_HASH).bind(hash).bind(raw).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(id)
}
pub async fn list(State(s): State<AppState>, h: HeaderMap) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let r=sqlx::query("SELECT id,status,error,created_at_ms,engine_hash FROM research_jobs ORDER BY created_at_ms DESC LIMIT 50").fetch_all(&s.pool).await?;
    Ok(Json(
        json!({"results":r.iter().map(|r|json!({"id":r.get::<String,_>("id"),"status":r.get::<String,_>("status"),"error":r.get::<Option<String>,_>("error"),"created_at_ms":r.get::<i64,_>("created_at_ms"),"engine_hash":r.get::<String,_>("engine_hash")})).collect::<Vec<_>>()}),
    ))
}
pub async fn detail(
    State(s): State<AppState>,
    h: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let r = sqlx::query("SELECT * FROM research_jobs WHERE id=?")
        .bind(&id)
        .fetch_optional(&s.pool)
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Unknown job".into()))?;
    Ok(Json(
        json!({"id":id,"status":r.get::<String,_>("status"),"error":r.get::<Option<String>,_>("error"),"engine_hash":r.get::<String,_>("engine_hash"),"input_sha256":r.get::<String,_>("input_sha256"),"report":r.get::<Option<String>,_>("report_json").and_then(|s|serde_json::from_str::<Value>(&s).ok())}),
    ))
}
pub async fn run_one(pool: &sqlx::SqlitePool) -> Result<bool, ApiError> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let Some(r) = sqlx::query(
        "SELECT * FROM research_jobs WHERE status='QUEUED' ORDER BY created_at_ms,id LIMIT 1",
    )
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(false);
    };
    let id: String = r.get("id");
    if r.get::<String, _>("engine_hash") != snail_core::ENGINE_HASH {
        sqlx::query(
            "UPDATE research_jobs SET status='FAILED',error='Engine changed; resubmit' WHERE id=?",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(true);
    }
    let raw: String = r.get("input_json");
    sqlx::query("UPDATE research_jobs SET status='RUNNING' WHERE id=?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    let result = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let i: ResearchInput = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        serde_json::to_string(&evaluate(&i.bars, &i.plan)?).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    let (status, report, error) = match result {
        Ok(r) => ("COMPLETE", Some(r), None),
        Err(e) => ("FAILED", None, Some(e)),
    };
    sqlx::query(
        "UPDATE research_jobs SET status=?,report_json=?,error=?,updated_at_ms=? WHERE id=?",
    )
    .bind(status)
    .bind(report)
    .bind(error)
    .bind(chrono::Utc::now().timestamp_millis())
    .bind(id)
    .execute(pool)
    .await?;
    Ok(true)
}
pub async fn worker(pool: sqlx::SqlitePool) {
    loop {
        if let Err(e) = run_one(&pool).await {
            tracing::error!(error=?e,"research worker failed");
            let _ = sqlx::query("UPDATE research_jobs SET status='QUEUED' WHERE status='RUNNING'")
                .execute(&pool)
                .await;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Activate {
    pub job_id: String,
    pub acknowledge_paper_only: bool,
    pub reason: String,
}
pub async fn activate(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<Activate>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    if !b.acknowledge_paper_only || !(10..=1000).contains(&b.reason.len()) {
        return Err(ApiError::invalid(
            "Paper acknowledgement and review reason required",
        ));
    }
    let _g = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    let busy:i64=sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM paper_trades WHERE status='OPEN')+(SELECT COUNT(*) FROM paper_intents WHERE status='PENDING')+(SELECT COUNT(*) FROM paper_sim_account WHERE enabled=1)").fetch_one(&mut *tx).await?;
    if busy > 0
        || crate::broker::unresolved(&mut tx).await? > 0
        || sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM demo_mandate WHERE enabled=1")
            .fetch_one(&mut *tx)
            .await?
            > 0
    {
        return Err(ApiError::invalid(
            "Pause and resolve positions/intents first",
        ));
    }
    let r = sqlx::query("SELECT * FROM research_jobs WHERE id=?")
        .bind(&b.job_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::invalid("Job missing"))?;
    if r.get::<String, _>("status") != "COMPLETE"
        || r.get::<String, _>("engine_hash") != snail_core::ENGINE_HASH
    {
        return Err(ApiError::invalid(
            "Current complete engine evidence required",
        ));
    }
    let report: ResearchReport = serde_json::from_str(&r.get::<String, _>("report_json"))?;
    if !report.paper_candidate_qualified {
        return Err(ApiError::invalid("Research rejected candidate"));
    }
    let c = report.selected_config;
    let a = sqlx::query("SELECT * FROM paper_sim_account WHERE id=1")
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::invalid("Configure paper account first"))?;
    if c.initial_equity != a.get::<f64, _>("initial_equity")
        || c.risk_percent > a.get::<f64, _>("risk_percent")
        || c.max_open_risk_percent > a.get::<f64, _>("max_open_risk_percent")
    {
        return Err(ApiError::invalid("Candidate exceeds capital/risk mandate"));
    }
    let op = crate::supervisor::policy(&mut tx)
        .await?
        .ok_or_else(|| ApiError::invalid("Operating policy required"))?;
    for spec in &c.specs {
        if !op.symbols.contains_key(&spec.symbol) {
            return Err(ApiError::invalid("Symbol outside mandate"));
        }
        let row = sqlx::query("SELECT * FROM paper_symbol_specs WHERE symbol=?")
            .bind(&spec.symbol)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| ApiError::invalid("Missing configured spec"))?;
        for (k, v) in [
            ("point_size", spec.point_size),
            ("tick_size", spec.tick_size),
            ("tick_value_per_lot", spec.tick_value_per_lot),
            ("min_lot", spec.min_lot),
            ("max_lot", spec.max_lot),
            ("lot_step", spec.lot_step),
            ("margin_per_lot", spec.margin_per_lot),
        ] {
            if (row.get::<f64, _>(k) - v).abs() > v.abs() * 1e-9 {
                return Err(ApiError::invalid("Research/configured specs differ"));
            }
        }
    }
    let prev: Option<String> =
        sqlx::query_scalar("SELECT job_id FROM active_research_policy WHERE id=1")
            .fetch_optional(&mut *tx)
            .await?;
    let t = chrono::Utc::now().timestamp_millis();
    sqlx::query("INSERT INTO active_research_policy VALUES(1,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET job_id=excluded.job_id,rules_json=excluded.rules_json,engine_hash=excluded.engine_hash,activated_at_ms=excluded.activated_at_ms,reason=excluded.reason").bind(&b.job_id).bind(serde_json::to_string(&c.rules)?).bind(snail_core::ENGINE_HASH).bind(t).bind(&b.reason).execute(&mut *tx).await?;
    sqlx::query("UPDATE paper_sim_account SET execution_policy_json=?,risk_percent=?,max_open_risk_percent=?,min_net_rr=? WHERE id=1").bind(serde_json::to_string(&c.policy().map_err(|e|ApiError::invalid(&e))?)?).bind(c.risk_percent).bind(c.max_open_risk_percent).bind(c.min_net_rr).execute(&mut *tx).await?;
    sqlx::query(
        "INSERT INTO policy_activations(job_id,created_at_ms,reason,prior_job_id) VALUES(?,?,?,?)",
    )
    .bind(b.job_id)
    .bind(t)
    .bind(b.reason)
    .bind(prev)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"status":"ACTIVE_PAPER_PAUSED"})))
}
pub async fn rules(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    symbol: &str,
) -> Result<StrategyRules, ApiError> {
    let row=sqlx::query("SELECT a.rules_json,a.engine_hash,r.report_json FROM active_research_policy a JOIN research_jobs r ON r.id=a.job_id WHERE a.id=1").fetch_optional(&mut **tx).await?;
    let Some(r) = row else {
        return Ok(StrategyRules::default());
    };
    if r.get::<String, _>("engine_hash") != snail_core::ENGINE_HASH {
        return Err(ApiError::invalid("Engine changed; evaluation required"));
    }
    let p: ResearchReport = serde_json::from_str(&r.get::<String, _>("report_json"))?;
    if !p.selected_config.specs.iter().any(|s| s.symbol == symbol) {
        return Err(ApiError::invalid("Symbol outside evaluated universe"));
    }
    Ok(serde_json::from_str(&r.get::<String, _>("rules_json"))?)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn malformed_and_old_jobs_cannot_activate() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        for (id, hash) in [("old", "old"), ("bad", snail_core::ENGINE_HASH)] {
            sqlx::query(
                "INSERT INTO research_jobs VALUES(?,1,1,?,'fixture','{}','QUEUED',NULL,NULL)",
            )
            .bind(id)
            .bind(hash)
            .execute(&pool)
            .await
            .unwrap();
        }
        assert!(run_one(&pool).await.unwrap());
        assert!(run_one(&pool).await.unwrap());
        assert!(!run_one(&pool).await.unwrap());
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM research_jobs WHERE status='FAILED' AND report_json IS NULL"
            )
            .fetch_one(&pool)
            .await
            .unwrap(),
            2
        );
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    pub plan: ResearchPlan,
    pub every_seconds: i64,
}
pub async fn schedule(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<Schedule>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    if !(3600..=604800).contains(&b.every_seconds)
        || b.plan.candidates.is_empty()
        || b.plan.candidates.len() > 8
        || !matches!(
            b.plan.dataset_kind,
            snail_core::research::DatasetKind::OperatorReportedBroker
        )
    {
        return Err(ApiError::invalid(
            "Schedule requires broker-reported plan, 1..8 candidates and 1 hour..7 day interval",
        ));
    }
    for c in &b.plan.candidates {
        c.policy().map_err(|e| ApiError::invalid(&e))?;
    }
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("INSERT INTO research_schedule VALUES(1,1,?,?,?,NULL,NULL) ON CONFLICT(id) DO UPDATE SET enabled=1,plan_json=excluded.plan_json,every_seconds=excluded.every_seconds,next_run_ms=excluded.next_run_ms,last_error=NULL").bind(serde_json::to_string(&b.plan)?).bind(b.every_seconds).bind(chrono::Utc::now().timestamp_millis()).execute(&mut *tx).await?;
    crate::supervisor::log(
        &mut tx,
        "RESEARCH_SCHEDULED",
        json!({"every_seconds":b.every_seconds,"auto_activate":false}),
        chrono::Utc::now().timestamp_millis(),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"status":"SCHEDULED","auto_activate":false})))
}
pub async fn disable_schedule(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    sqlx::query("UPDATE research_schedule SET enabled=0 WHERE id=1")
        .execute(&s.pool)
        .await?;
    Ok(Json(json!({"status":"DISABLED"})))
}
pub async fn schedule_tick(pool: &sqlx::SqlitePool) -> Result<(), ApiError> {
    let t = chrono::Utc::now().timestamp_millis();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let Some(r) =
        sqlx::query("SELECT * FROM research_schedule WHERE id=1 AND enabled=1 AND next_run_ms<=?")
            .bind(t)
            .fetch_optional(&mut *tx)
            .await?
    else {
        return Ok(());
    };
    let plan: ResearchPlan = serde_json::from_str(&r.get::<String, _>("plan_json"))?;
    sqlx::query("UPDATE research_schedule SET next_run_ms=? WHERE id=1")
        .bind(t + r.get::<i64, _>("every_seconds") * 1000)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    // Only locally recorded candles; never imports an operator's claimed metrics.
    let limit = 100000usize.min(400000 / plan.candidates.len().max(1));
    let rows=sqlx::query("SELECT * FROM (SELECT * FROM market_candles WHERE timeframe='M1' ORDER BY timestamp DESC,symbol DESC LIMIT ?) ORDER BY timestamp,symbol").bind(limit as i64).fetch_all(pool).await?;
    let bars = rows
        .into_iter()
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
        .collect::<Vec<_>>();
    if bars.is_empty() {
        sqlx::query("UPDATE research_schedule SET last_error='No recorded candles' WHERE id=1")
            .execute(pool)
            .await?;
        return Ok(());
    }
    let result = enqueue(pool, serde_json::to_string(&ResearchInput { bars, plan })?).await;
    match result {
        Ok(id) => {
            sqlx::query("UPDATE research_schedule SET last_job_id=?,last_error=NULL WHERE id=1")
                .bind(id)
                .execute(pool)
                .await?;
        }
        Err(e) => {
            sqlx::query("UPDATE research_schedule SET last_error=? WHERE id=1")
                .bind(e.1)
                .execute(pool)
                .await?;
        }
    }
    Ok(())
}

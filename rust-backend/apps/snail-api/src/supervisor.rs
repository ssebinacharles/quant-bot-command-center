use crate::{auth::require_auth, error::ApiError, AppState};
use axum::{extract::State, http::HeaderMap, Json};
use serde::Deserialize;
use serde_json::{json, Value};
use snail_core::governance::OperatingPolicy;
use sqlx::{Row, Sqlite, Transaction};
pub async fn policy(tx: &mut Transaction<'_, Sqlite>) -> Result<Option<OperatingPolicy>, ApiError> {
    let raw: Option<String> =
        sqlx::query_scalar("SELECT policy_json FROM runtime_policy WHERE id=1")
            .fetch_optional(&mut **tx)
            .await?;
    Ok(raw
        .and_then(|s| serde_json::from_str::<OperatingPolicy>(&s).ok())
        .filter(|p| p.valid()))
}
pub async fn log(
    tx: &mut Transaction<'_, Sqlite>,
    kind: &str,
    detail: Value,
    t: i64,
) -> Result<(), ApiError> {
    sqlx::query("INSERT INTO operation_events(created_at_ms,event_type,detail_json) VALUES(?,?,?)")
        .bind(t)
        .bind(kind)
        .bind(detail.to_string())
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub async fn configure(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(p): Json<OperatingPolicy>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    if !p.valid() {
        return Err(ApiError::invalid("Invalid session or risk policy"));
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
            "Pause entries and resolve positions/intents before changing policy",
        ));
    }
    let t = chrono::Utc::now().timestamp_millis();
    sqlx::query("INSERT INTO runtime_policy(id,policy_json,updated_at_ms) VALUES(1,?,?) ON CONFLICT(id) DO UPDATE SET policy_json=excluded.policy_json,updated_at_ms=excluded.updated_at_ms").bind(serde_json::to_string(&p)?).bind(t).execute(&mut *tx).await?;
    log(&mut tx, "OPERATING_POLICY_CHANGED", json!(p), t).await?;
    tx.commit().await?;
    Ok(Json(json!({"status":"CONFIGURED"})))
}
pub async fn enforce_losses(
    tx: &mut Transaction<'_, Sqlite>,
    equity: f64,
    valid: bool,
    t: i64,
) -> Result<bool, ApiError> {
    if !valid {
        return Ok(false);
    }
    let Some(p) = policy(tx).await? else {
        return Ok(false);
    };
    let initial: f64 =
        sqlx::query_scalar("SELECT initial_equity FROM paper_sim_account WHERE id=1")
            .fetch_one(&mut **tx)
            .await?;
    let (d, w) = OperatingPolicy::period_starts(t);
    let mut anchors = Vec::new();
    for (kind, start) in [("DAY", d), ("WEEK", w)] {
        let prev:Option<f64>=sqlx::query_scalar("SELECT equity FROM paper_valuations WHERE marks_valid=1 AND received_at_ms<? ORDER BY id DESC LIMIT 1").bind(start).fetch_optional(&mut **tx).await?.flatten();
        sqlx::query(
            "INSERT OR IGNORE INTO risk_periods(kind,period_start_ms,anchor_equity) VALUES(?,?,?)",
        )
        .bind(kind)
        .bind(start)
        .bind(prev.unwrap_or(initial))
        .execute(&mut **tx)
        .await?;
        anchors.push(
            sqlx::query_scalar::<_, f64>(
                "SELECT anchor_equity FROM risk_periods WHERE kind=? AND period_start_ms=?",
            )
            .bind(kind)
            .bind(start)
            .fetch_one(&mut **tx)
            .await?,
        );
    }
    if p.breach(equity, anchors[0], anchors[1]) {
        crate::paper::halt(tx, "Marked equity daily/weekly loss limit", t / 1000).await?;
        log(
            tx,
            "LOSS_LIMIT",
            json!({"equity":equity,"anchors":anchors}),
            t,
        )
        .await?;
        return Ok(true);
    }
    Ok(false)
}
pub async fn entry_capacity(
    tx: &mut Transaction<'_, Sqlite>,
    symbol: &str,
    atr: f64,
    spread: f64,
    t: i64,
    equity: f64,
) -> Result<Result<f64, String>, ApiError> {
    let Some(p) = policy(tx).await? else {
        return Ok(Err("Operating policy missing".into()));
    };
    let Some(sp) = p.symbols.get(symbol) else {
        return Ok(Err("Symbol outside mandate".into()));
    };
    if !sp.market_open(t) || spread > atr * p.max_spread_atr {
        return Ok(Err("Session/closure/spread gate".into()));
    }
    let rows = sqlx::query("SELECT symbol,risk_money FROM paper_trades WHERE status='OPEN'")
        .fetch_all(&mut **tx)
        .await?;
    let mut used = 0.0;
    for r in rows {
        let n: String = r.get("symbol");
        let Some(other) = p.symbols.get(&n) else {
            return Ok(Err("Unknown exposure group".into()));
        };
        let Some(risk) = r.get::<Option<f64>, _>("risk_money") else {
            return Ok(Err("Unknown exposure risk".into()));
        };
        if other.risk_group == sp.risk_group {
            used += risk;
        }
    }
    Ok(Ok(
        (equity * p.max_group_risk_percent / 100.0 - used).max(0.0)
    ))
}
pub async fn scheduled_gap(
    tx: &mut Transaction<'_, Sqlite>,
    symbol: &str,
    from: i64,
    to: i64,
) -> Result<bool, ApiError> {
    Ok(policy(tx)
        .await?
        .and_then(|p| p.symbols.get(symbol).cloned())
        .is_some_and(|s| s.scheduled_gap(from, to)))
}
#[derive(Deserialize)]
pub struct Recovery {
    pub acknowledgement: String,
}
pub async fn recover(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(r): Json<Recovery>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    if !(10..=1000).contains(&r.acknowledgement.trim().len()) {
        return Err(ApiError::invalid(
            "Investigation and corrective action required",
        ));
    }
    let _g = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    let a = sqlx::query("SELECT * FROM paper_sim_account WHERE id=1")
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::invalid("No paper account"))?;
    let busy: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM paper_trades WHERE status='OPEN'")
        .fetch_one(&mut *tx)
        .await?;
    if busy > 0 || a.get::<String, _>("execution_mode") != "FORWARD_TICK" {
        return Err(ApiError::invalid(
            "Recovery requires a flat forward-paper ledger",
        ));
    }
    let t = chrono::Utc::now().timestamp_millis();
    let p = policy(&mut tx)
        .await?
        .ok_or_else(|| ApiError::invalid("Policy required"))?;
    for (n, sp) in p.symbols {
        if sp.market_open(t) {
            let at: Option<i64> =
                sqlx::query_scalar("SELECT received_at_ms FROM bridge_quote_latest WHERE symbol=?")
                    .bind(n)
                    .fetch_optional(&mut *tx)
                    .await?;
            if !at.is_some_and(|v| (0..=s.cfg.max_tick_age_ms).contains(&(t - v))) {
                return Err(ApiError::invalid("Fresh quotes required"));
            }
        }
    }
    let b = sqlx::query("SELECT * FROM broker_account_snapshots ORDER BY id DESC LIMIT 1")
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::invalid("Broker telemetry missing"))?;
    if !(0..=s.cfg.max_telemetry_age_ms).contains(&(t - b.get::<i64, _>("received_at_ms")))
        || b.get::<i64, _>("connected") == 0
    {
        return Err(ApiError::invalid("Broker telemetry stale"));
    }
    for (paper, broker) in [
        ("broker_login", "account_login"),
        ("broker_server", "server"),
        ("broker_currency", "currency"),
    ] {
        if a.get::<Option<String>, _>(paper)
            .is_some_and(|v| v != b.get::<String, _>(broker))
        {
            return Err(ApiError::invalid("Broker identity changed"));
        }
    }
    let equity: f64 = a.get("balance");
    let peak = a
        .get::<Option<f64>, _>("peak_equity")
        .unwrap_or(a.get("initial_equity"));
    if equity <= 0.0
        || (peak - equity) / peak * 100.0 >= a.get::<f64, _>("max_drawdown_percent")
        || enforce_losses(&mut tx, equity, true, t).await?
    {
        return Err(ApiError::invalid("Preserved loss limits still breached"));
    }
    sqlx::query("UPDATE paper_sim_account SET enabled=0,halted=0,halt_reason=NULL WHERE id=1")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO recovery_reviews(created_at_ms,reason) VALUES(?,?)")
        .bind(t)
        .bind(&r.acknowledgement)
        .execute(&mut *tx)
        .await?;
    log(
        &mut tx,
        "PAPER_RECOVERED_PAUSED",
        json!({"reason":r.acknowledgement}),
        t,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"status":"RECOVERED_PAUSED"})))
}
pub async fn status(State(s): State<AppState>, h: HeaderMap) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    let p = policy(&mut tx).await?;
    let rows = sqlx::query("SELECT * FROM operation_events ORDER BY id DESC LIMIT 100")
        .fetch_all(&mut *tx)
        .await?;
    Ok(Json(
        json!({"policy":p,"events":rows.iter().map(|r|json!({"id":r.get::<i64,_>("id"),"time_ms":r.get::<i64,_>("created_at_ms"),"type":r.get::<String,_>("event_type"),"details":serde_json::from_str::<Value>(&r.get::<String,_>("detail_json")).unwrap_or(Value::Null)})).collect::<Vec<_>>()}),
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn durable_loss_anchor() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        sqlx::query("INSERT INTO paper_sim_account(id,initial_equity,balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at) VALUES(1,1000,1000,1,0,0.25,1,1.5,1,1)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO runtime_policy VALUES(1,?,1)")
            .bind(include_str!(
                "../../../examples/operating_policy.example.json"
            ))
            .execute(&pool)
            .await
            .unwrap();
        let mut tx = pool.begin().await.unwrap();
        assert!(enforce_losses(&mut tx, 989.0, true, 1700000000000)
            .await
            .unwrap());
        assert!(
            entry_capacity(&mut tx, "UNKNOWN", 1.0, 0.0, 1700000000000, 1000.0)
                .await
                .unwrap()
                .is_err()
        );
        tx.commit().await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, f64>("SELECT anchor_equity FROM risk_periods LIMIT 1")
                .fetch_one(&pool)
                .await
                .unwrap(),
            1000.0
        );
    }
}

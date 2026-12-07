//! Durable entry interlock, independent of whether an account has been configured.
use crate::{auth::require_auth, error::ApiError, AppState};
use axum::{extract::State, http::HeaderMap, Json};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{Row, Sqlite, Transaction};

pub const WATCHDOG_MAX_AGE_MS: i64 = 10_000;

pub async fn watchdog_blocker(
    tx: &mut Transaction<'_, Sqlite>,
    t: i64,
) -> Result<Option<&'static str>, ApiError> {
    let Some(r) = sqlx::query("SELECT engine_hash,last_watchdog_ms FROM service_state WHERE id=1")
        .fetch_optional(&mut **tx)
        .await?
    else {
        return Ok(Some("SUPERVISOR_NOT_READY"));
    };
    if r.get::<String, _>("engine_hash") != snail_core::ENGINE_HASH {
        return Ok(Some("SUPERVISOR_BUILD_MISMATCH"));
    }
    let Some(at) = r.get::<Option<i64>, _>("last_watchdog_ms") else {
        return Ok(Some("SUPERVISOR_NOT_READY"));
    };
    let age = t.saturating_sub(at);
    Ok(if age < 0 {
        Some("CLOCK_MOVED_BACKWARD")
    } else if age > WATCHDOG_MAX_AGE_MS {
        Some("SUPERVISOR_STALE")
    } else {
        None
    })
}

pub async fn entry_blocker(
    tx: &mut Transaction<'_, Sqlite>,
    t: i64,
) -> Result<Option<&'static str>, ApiError> {
    match sqlx::query_scalar::<_, i64>("SELECT halted FROM autonomy_control WHERE id=1")
        .fetch_optional(&mut **tx)
        .await?
    {
        Some(0) => watchdog_blocker(tx, t).await,
        Some(1) => Ok(Some("GLOBAL_STOP_LATCHED")),
        _ => Ok(Some("AUTONOMY_CONTROL_MISSING")),
    }
}

pub async fn require_entry(tx: &mut Transaction<'_, Sqlite>, t: i64) -> Result<(), ApiError> {
    if let Some(code) = entry_blocker(tx, t).await? {
        return Err(ApiError::invalid(code));
    }
    Ok(())
}

pub async fn latch(tx: &mut Transaction<'_, Sqlite>, reason: &str, t: i64) -> Result<(), ApiError> {
    sqlx::query("INSERT INTO autonomy_control(id,halted,revision,reason,updated_at_ms) VALUES(1,1,1,?,?) ON CONFLICT(id) DO UPDATE SET halted=1,revision=revision+1,reason=excluded.reason,updated_at_ms=excluded.updated_at_ms").bind(reason).bind(t).execute(&mut **tx).await?;
    crate::supervisor::log(tx, "GLOBAL_STOP_LATCHED", json!({"reason":reason}), t).await
}

pub async fn snapshot(tx: &mut Transaction<'_, Sqlite>, t: i64) -> Result<Value, ApiError> {
    let blocked = entry_blocker(tx, t).await?;
    let supervisor = watchdog_blocker(tx, t).await?;
    let r = sqlx::query("SELECT * FROM autonomy_control WHERE id=1")
        .fetch_optional(&mut **tx)
        .await?;
    Ok(
        json!({"state":if blocked.is_some(){"NEW_ENTRIES_BLOCKED"}else{"INTERLOCK_CLEAR"},
        "entry_blocker":blocked,"supervisor_blocker":supervisor,"watchdog_max_age_ms":WATCHDOG_MAX_AGE_MS,
        "global_stop":r.map(|r|json!({"halted":r.get::<i64,_>("halted")==1,"revision":r.get::<i64,_>("revision"),"reason":r.get::<Option<String>,_>("reason"),"updated_at_ms":r.get::<i64,_>("updated_at_ms")})),
        "scope":"Interlock only. Account, data, strategy, risk and execution gates still apply.","live_available":false}),
    )
}

pub async fn status(State(s): State<AppState>, h: HeaderMap) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let mut tx = s.pool.begin().await?;
    Ok(Json(
        snapshot(&mut tx, chrono::Utc::now().timestamp_millis()).await?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recovery {
    pub reason: String,
    pub expected_revision: i64,
}

async fn clear_latch(
    tx: &mut Transaction<'_, Sqlite>,
    b: &Recovery,
    t: i64,
    max_age: i64,
) -> Result<(), ApiError> {
    if let Some(code) = watchdog_blocker(tx, t).await? {
        return Err(ApiError::invalid(code));
    }
    let busy:i64=sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM paper_sim_account WHERE enabled=1)+(SELECT COUNT(*) FROM paper_trades WHERE status='OPEN')+(SELECT COUNT(*) FROM paper_intents WHERE status='PENDING')+(SELECT COUNT(*) FROM demo_mandate WHERE enabled=1)").fetch_one(&mut **tx).await?;
    if busy > 0 || crate::broker::unresolved(tx).await? > 0 {
        return Err(ApiError::invalid(
            "Pause accounts and reconcile all exposure before reviewing global stop",
        ));
    }
    let demo: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM demo_mandate")
        .fetch_one(&mut **tx)
        .await?;
    if demo > 0 && !crate::broker::recovery_account_flat(tx, t, max_age).await? {
        return Err(ApiError::invalid(
            "Demo recovery requires fresh matching flat account within limits",
        ));
    }
    let changed=sqlx::query("UPDATE autonomy_control SET halted=0,revision=revision+1,reason=NULL,updated_at_ms=? WHERE id=1 AND halted=1 AND revision=?").bind(t).bind(b.expected_revision).execute(&mut **tx).await?;
    if changed.rows_affected() != 1 {
        return Err(ApiError::invalid(
            "Stop revision changed or stop is not latched; refresh and review",
        ));
    }
    crate::supervisor::log(tx,"GLOBAL_STOP_REVIEWED",json!({"reason":b.reason,"reviewed_revision":b.expected_revision,"entries_reenabled":false}),t).await
}

pub async fn recover(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<Recovery>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    if !(10..=1000).contains(&b.reason.trim().len()) {
        return Err(ApiError::invalid(
            "Recovery review reason must contain 10–1000 characters",
        ));
    }
    let _g = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    clear_latch(
        &mut tx,
        &b,
        chrono::Utc::now().timestamp_millis(),
        s.cfg.max_telemetry_age_ms,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"status":"GLOBAL_STOP_CLEARED_MODES_STAY_PAUSED","loss_anchors_preserved":true}),
    ))
}

#[cfg(test)]
pub async fn seed_watchdog(pool: &sqlx::SqlitePool, t: i64) {
    sqlx::query("INSERT INTO service_state(id,started_at_ms,heartbeat_ms,engine_hash,last_watchdog_ms) VALUES(1,?,?,?,?) ON CONFLICT(id) DO UPDATE SET heartbeat_ms=excluded.heartbeat_ms,engine_hash=excluded.engine_hash,last_watchdog_ms=excluded.last_watchdog_ms").bind(t).bind(t).bind(snail_core::ENGINE_HASH).bind(t).execute(pool).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn db() -> sqlx::SqlitePool {
        let p = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&p).await.unwrap();
        p
    }
    #[tokio::test]
    async fn missing_stale_future_and_wrong_build_fail_closed() {
        let p = db().await;
        let mut tx = p.begin().await.unwrap();
        assert_eq!(
            entry_blocker(&mut tx, 20_000).await.unwrap(),
            Some("SUPERVISOR_NOT_READY")
        );
        tx.commit().await.unwrap();
        seed_watchdog(&p, 20_000).await;
        let mut tx = p.begin().await.unwrap();
        assert_eq!(
            entry_blocker(&mut tx, 30_001).await.unwrap(),
            Some("SUPERVISOR_STALE")
        );
        assert_eq!(
            entry_blocker(&mut tx, 19_999).await.unwrap(),
            Some("CLOCK_MOVED_BACKWARD")
        );
        assert_eq!(entry_blocker(&mut tx, 30_000).await.unwrap(), None);
        sqlx::query("UPDATE service_state SET engine_hash='wrong'")
            .execute(&mut *tx)
            .await
            .unwrap();
        assert_eq!(
            entry_blocker(&mut tx, 20_001).await.unwrap(),
            Some("SUPERVISOR_BUILD_MISMATCH")
        );
    }
    #[tokio::test]
    async fn stop_before_account_survives_restart_and_requires_current_revision() {
        let p = db().await;
        let mut tx = p.begin().await.unwrap();
        latch(&mut tx, "Stop before setup", 20_000).await.unwrap();
        tx.commit().await.unwrap();
        crate::operations::startup(&p).await.unwrap();
        seed_watchdog(&p, 21_000).await;
        let mut tx = p.begin().await.unwrap();
        assert_eq!(
            entry_blocker(&mut tx, 21_000).await.unwrap(),
            Some("GLOBAL_STOP_LATCHED")
        );
        let mut b = Recovery {
            reason: "Reviewed the cause".into(),
            expected_revision: 0,
        };
        assert!(clear_latch(&mut tx, &b, 21_000, 10_000).await.is_err());
        b.expected_revision = 1;
        clear_latch(&mut tx, &b, 21_000, 10_000).await.unwrap();
        assert_eq!(entry_blocker(&mut tx, 21_000).await.unwrap(), None);
        assert!(clear_latch(&mut tx, &b, 21_000, 10_000).await.is_err());
    }
    #[tokio::test]
    async fn recovery_preserves_losses_and_keeps_account_halted() {
        let p = db().await;
        seed_watchdog(&p, 20_000).await;
        sqlx::query("INSERT INTO paper_sim_account(id,initial_equity,balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at) VALUES(1,1000,940,0,1,0.25,1,1.5,1,1)").execute(&p).await.unwrap();
        sqlx::query("INSERT INTO risk_periods VALUES('DAY',1,1000)")
            .execute(&p)
            .await
            .unwrap();
        let mut tx = p.begin().await.unwrap();
        latch(&mut tx, "Loss review", 20_000).await.unwrap();
        clear_latch(
            &mut tx,
            &Recovery {
                reason: "Reviewed the cause".into(),
                expected_revision: 1,
            },
            20_000,
            10_000,
        )
        .await
        .unwrap();
        let r = sqlx::query("SELECT enabled,halted,balance FROM paper_sim_account")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(r.get::<i64, _>("enabled"), 0);
        assert_eq!(r.get::<i64, _>("halted"), 1);
        assert_eq!(r.get::<f64, _>("balance"), 940.0);
        assert_eq!(
            sqlx::query_scalar::<_, f64>("SELECT anchor_equity FROM risk_periods")
                .fetch_one(&mut *tx)
                .await
                .unwrap(),
            1000.0
        );
    }
}

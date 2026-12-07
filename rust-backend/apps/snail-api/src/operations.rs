use crate::{auth::require_auth, error::ApiError, AppState};
use axum::{extract::State, http::HeaderMap, Json};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{Row, SqlitePool};
use std::{
    fs::{File, OpenOptions},
    path::Path,
};
fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
/// One process per canonical DB path, including symlink aliases. Held for process lifetime.
pub fn database_lock(path: &Path) -> Result<File, Box<dyn std::error::Error>> {
    if path == Path::new(":memory:") {
        return Err("Persistent SQLite path required".into());
    }
    let canonical = if path.exists() {
        path.canonicalize()?
    } else {
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .canonicalize()?
            .join(path.file_name().ok_or("Database filename missing")?)
    };
    let mut name = canonical.into_os_string();
    name.push(".writer.lock");
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(name)?;
    f.try_lock()
        .map_err(|_| "Database already owned by another API process")?;
    Ok(f)
}
pub async fn startup(pool: &SqlitePool) -> Result<(), ApiError> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("UPDATE paper_sim_account SET enabled=0")
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE paper_intents SET status='REJECTED',reason='Service restarted; not replayed' WHERE status='PENDING'").execute(&mut *tx).await?;
    sqlx::query("UPDATE demo_mandate SET enabled=0")
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE broker_commands SET status='EXPIRED',detail='Restart before dispatch' WHERE status='READY'").execute(&mut *tx).await?;
    sqlx::query("UPDATE broker_commands SET status='UNKNOWN',detail='Restart after reservation; reconcile, never resend' WHERE status='DISPATCHED'").execute(&mut *tx).await?;
    if sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM broker_commands WHERE status='UNKNOWN'")
        .fetch_one(&mut *tx)
        .await?
        > 0
    {
        crate::broker::halt(&mut tx, "Restart with unknown broker outcomes", now()).await?;
    }
    sqlx::query("UPDATE research_jobs SET status='QUEUED' WHERE status='RUNNING'")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO service_state(id,started_at_ms,heartbeat_ms,engine_hash) VALUES(1,?,?,?) ON CONFLICT(id) DO UPDATE SET started_at_ms=excluded.started_at_ms,heartbeat_ms=excluded.heartbeat_ms,engine_hash=excluded.engine_hash,last_watchdog_ms=NULL").bind(now()).bind(now()).bind(snail_core::ENGINE_HASH).execute(&mut *tx).await?;
    crate::supervisor::log(
        &mut tx,
        "SERVICE_STARTED_PAUSED",
        json!({"engine_hash":snail_core::ENGINE_HASH}),
        now(),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
pub async fn watchdog_once(s: &AppState) -> Result<(), ApiError> {
    let _g = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    let t = now();
    let last: Option<i64> =
        sqlx::query_scalar("SELECT last_watchdog_ms FROM service_state WHERE id=1")
            .fetch_optional(&mut *tx)
            .await?
            .flatten();
    if last.is_some_and(|at| t < at || t.saturating_sub(at) > crate::autonomy::WATCHDOG_MAX_AGE_MS)
    {
        crate::autonomy::latch(
            &mut tx,
            "Safety scan interrupted or clock moved backward",
            t,
        )
        .await?;
        crate::paper::halt(&mut tx, "Safety scan interrupted", t / 1000).await?;
        crate::broker::halt(&mut tx, "Safety scan interrupted", t).await?;
    }
    sqlx::query("UPDATE service_state SET heartbeat_ms=? WHERE id=1")
        .bind(t)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE broker_commands SET status='EXPIRED',detail='Dispatch window elapsed' WHERE status='READY' AND expires_at_ms<=?").bind(t).execute(&mut *tx).await?;
    sqlx::query("UPDATE broker_commands SET status='UNKNOWN',detail='No timely outcome; reconcile' WHERE status='DISPATCHED' AND dispatched_at_ms<?").bind(t-20000).execute(&mut *tx).await?;
    if sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM broker_commands WHERE status='UNKNOWN'")
        .fetch_one(&mut *tx)
        .await?
        > 0
    {
        crate::broker::halt(&mut tx, "Uncertain broker outcome", t).await?;
    }
    crate::broker::enforce_account(&mut tx, t, s.cfg.max_telemetry_age_ms).await?;
    let policy = crate::supervisor::policy(&mut tx).await?;
    let mut feed_problem = policy.is_none();
    let enabled:i64=sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM paper_sim_account WHERE enabled=1)+(SELECT COUNT(*) FROM demo_mandate WHERE enabled=1)+(SELECT COUNT(*) FROM paper_trades WHERE status='OPEN')").fetch_one(&mut *tx).await?;
    if enabled > 0 {
        if let Some(p) = policy {
            for (symbol, rule) in p.symbols {
                if rule.market_open(t) {
                    let q=sqlx::query("SELECT event_time_ms,received_at_ms FROM bridge_quote_latest WHERE symbol=?").bind(symbol).fetch_optional(&mut *tx).await?;
                    if q.is_none_or(|r| {
                        !(-2000..=s.cfg.max_tick_age_ms)
                            .contains(&t.saturating_sub(r.get::<i64, _>("event_time_ms")))
                            || !(0..=s.cfg.max_tick_age_ms)
                                .contains(&t.saturating_sub(r.get::<i64, _>("received_at_ms")))
                    }) {
                        feed_problem = true;
                    }
                }
            }
        }
        let a=sqlx::query("SELECT connected,received_at_ms,terminal_time_ms FROM broker_account_snapshots ORDER BY id DESC LIMIT 1").fetch_optional(&mut *tx).await?;
        if a.is_none_or(|r| {
            r.get::<i64, _>("connected") != 1
                || !(0..=s.cfg.max_telemetry_age_ms)
                    .contains(&t.saturating_sub(r.get::<i64, _>("received_at_ms")))
                || !(-2000..=s.cfg.max_telemetry_age_ms)
                    .contains(&t.saturating_sub(r.get::<i64, _>("terminal_time_ms")))
        }) {
            feed_problem = true;
        }
        if feed_problem {
            crate::paper::halt(
                &mut tx,
                "Watchdog: stale feed/telemetry or missing operating policy",
                t / 1000,
            )
            .await?;
            crate::broker::halt(
                &mut tx,
                "Watchdog: stale feed/telemetry or missing policy",
                t,
            )
            .await?;
        }
    }
    sqlx::query("UPDATE service_state SET last_watchdog_ms=? WHERE id=1")
        .bind(t)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
pub async fn watchdog(s: AppState) {
    loop {
        if let Err(e) = watchdog_once(&s).await {
            tracing::error!(
                ?e,
                "Safety watchdog failed; terminating API, restart stays paused"
            );
            std::process::exit(1);
        }
        if let Err(e) = crate::research_jobs::schedule_tick(&s.pool).await {
            tracing::error!(?e, "Research schedule failed; no promotion");
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
}
#[derive(Deserialize)]
pub struct Stop {
    pub reason: String,
}
pub async fn stop(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<Stop>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    if b.reason.trim().len() < 3 || b.reason.len() > 1000 {
        return Err(ApiError::invalid("Incident reason required"));
    }
    let _g = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    crate::autonomy::latch(&mut tx, &b.reason, now()).await?;
    crate::paper::halt(&mut tx, &b.reason, now() / 1000).await?;
    crate::broker::halt(&mut tx, &b.reason, now()).await?;
    sqlx::query(
        "UPDATE paper_intents SET status='REJECTED',reason='Operator stop' WHERE status='PENDING'",
    )
    .execute(&mut *tx)
    .await?;
    crate::supervisor::log(&mut tx, "OPERATOR_STOP", json!({"reason":b.reason}), now()).await?;
    tx.commit().await?;
    Ok(Json(
        json!({"status":"NEW_ENTRIES_STOPPED","positions":"Existing positions and dispatched calls require broker review; no flatten command was sent"}),
    ))
}
pub async fn status(State(s): State<AppState>, h: HeaderMap) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let r = sqlx::query("SELECT * FROM service_state WHERE id=1")
        .fetch_optional(&s.pool)
        .await?;
    let jobs = sqlx::query("SELECT status,COUNT(*) n FROM research_jobs GROUP BY status")
        .fetch_all(&s.pool)
        .await?;
    let schedule = sqlx::query("SELECT * FROM research_schedule WHERE id=1")
        .fetch_optional(&s.pool)
        .await?;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    let policy = crate::supervisor::policy(&mut tx).await?;
    let paper = sqlx::query(
        "SELECT enabled,halted,halt_reason,execution_mode FROM paper_sim_account WHERE id=1",
    )
    .fetch_optional(&mut *tx)
    .await?;
    let qualified = sqlx::query_scalar::<_, String>(
        "SELECT engine_hash FROM active_research_policy WHERE id=1",
    )
    .fetch_optional(&mut *tx)
    .await?
    .is_some_and(|x| x == snail_core::ENGINE_HASH);
    let unknown =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM broker_commands WHERE status='UNKNOWN'")
            .fetch_one(&mut *tx)
            .await?;
    Ok(Json(
        json!({"version":env!("CARGO_PKG_VERSION"),"engine_hash":snail_core::ENGINE_HASH,"live_available":false,"autonomy":crate::autonomy::snapshot(&mut tx,now()).await?,
 "service":r.map(|r|json!({"started_at_ms":r.get::<i64,_>("started_at_ms"),"heartbeat_age_ms":now()-r.get::<i64,_>("heartbeat_ms")})),
 "release_gates":{"operating_policy":policy.is_some(),"paper_configured":paper.is_some(),"paper_halted":paper.as_ref().is_some_and(|r|r.get::<i64,_>("halted")==1),"current_research_activated":qualified,"unresolved_unknown_orders":unknown,"real_broker_validation":"NOT_VERIFIED","live_ready":false},
 "jobs":jobs.iter().map(|r|json!({"status":r.get::<String,_>("status"),"count":r.get::<i64,_>("n")})).collect::<Vec<_>>(),
 "schedule":schedule.map(|r|json!({"enabled":r.get::<i64,_>("enabled")==1,"every_seconds":r.get::<i64,_>("every_seconds"),"next_run_ms":r.get::<i64,_>("next_run_ms"),"last_job_id":r.get::<Option<String>,_>("last_job_id"),"last_error":r.get::<Option<String>,_>("last_error")}))}),
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writer_lock_excludes_second_owner() {
        let p = std::env::temp_dir().join(format!("snail-lock-{}.db", std::process::id()));
        let a = database_lock(&p).unwrap();
        assert!(database_lock(&p).is_err());
        drop(a);
        assert!(database_lock(&p).is_ok());
        let _ = std::fs::remove_file(format!("{}.writer.lock", p.display()));
    }
    #[tokio::test]
    async fn startup_pauses_and_preserves_risk() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        sqlx::query("INSERT INTO paper_sim_account(id,initial_equity,balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at) VALUES(1,1000,950,1,1,0.25,1,1.5,1,1)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO risk_periods VALUES('DAY',1,1000)")
            .execute(&pool)
            .await
            .unwrap();
        startup(&pool).await.unwrap();
        startup(&pool).await.unwrap();
        let r = sqlx::query("SELECT * FROM paper_sim_account")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(r.get::<i64, _>("enabled"), 0);
        assert_eq!(r.get::<i64, _>("halted"), 1);
        assert_eq!(r.get::<f64, _>("balance"), 950.0);
        assert_eq!(
            sqlx::query_scalar::<_, f64>("SELECT anchor_equity FROM risk_periods")
                .fetch_one(&pool)
                .await
                .unwrap(),
            1000.0
        );
    }
    #[tokio::test]
    async fn resumed_watchdog_does_not_erase_an_interruption() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        startup(&pool).await.unwrap();
        crate::autonomy::seed_watchdog(&pool, now() - 30_000).await;
        let s = AppState {
            pool,
            cfg: crate::config::AppConfig::from_env(),
            ingest_lock: std::sync::Arc::new(tokio::sync::Mutex::new(())),
        };
        watchdog_once(&s).await.unwrap();
        watchdog_once(&s).await.unwrap();
        let mut tx = s.pool.begin().await.unwrap();
        assert_eq!(
            crate::autonomy::watchdog_blocker(&mut tx, now())
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            crate::autonomy::entry_blocker(&mut tx, now())
                .await
                .unwrap(),
            Some("GLOBAL_STOP_LATCHED")
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT revision FROM autonomy_control")
                .fetch_one(&mut *tx)
                .await
                .unwrap(),
            1
        );
    }
    #[tokio::test]
    async fn watchdog_stops_without_new_ticks() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        startup(&pool).await.unwrap();
        sqlx::query("INSERT INTO paper_sim_account(id,initial_equity,balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at) VALUES(1,1000,1000,1,0,0.25,1,1.5,1,1)").execute(&pool).await.unwrap();
        let s = AppState {
            pool,
            cfg: crate::config::AppConfig::from_env(),
            ingest_lock: std::sync::Arc::new(tokio::sync::Mutex::new(())),
        };
        watchdog_once(&s).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT halted FROM paper_sim_account")
                .fetch_one(&s.pool)
                .await
                .unwrap(),
            1
        );
    }
}

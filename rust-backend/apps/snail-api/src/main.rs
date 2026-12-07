//! Snail AI: deterministic paper trading, research and separately guarded demo execution.
#[allow(dead_code)]
mod ai;
mod auth;
mod autonomy;
mod broker;
mod config;
mod error;
mod handlers;
mod intelligence;
mod operations;
mod paper;
mod research_jobs;
mod supervisor;
mod telemetry;

use axum::{
    routing::{get, post},
    Router,
};
use config::AppConfig;
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
    SqlitePool,
};
use std::{str::FromStr, sync::Arc};
use tokio::sync::Mutex;
use tower_http::trace::TraceLayer;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub cfg: Arc<AppConfig>,
    pub ingest_lock: Arc<Mutex<()>>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "snail_api=info,tower_http=info".into()),
        )
        .init();
    let cfg = AppConfig::from_env();
    let dbopts = SqliteConnectOptions::from_str(&cfg.db_url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);
    let _database_lock = operations::database_lock(dbopts.get_filename())?;
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(dbopts)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    let state = AppState {
        pool,
        cfg: cfg.clone(),
        ingest_lock: Arc::new(Mutex::new(())),
    };
    operations::startup(&state.pool).await?;
    tokio::spawn(research_jobs::worker(state.pool.clone()));
    tokio::spawn(operations::watchdog(state.clone()));
    let routes = Router::new()
        .route("/health/live", get(handlers::live))
        .route("/health/ready", get(handlers::ready))
        .route("/api/auth/login/", post(auth::login))
        .route("/api/auth/logout/", post(auth::logout))
        .route("/api/alpha/command/overview/", get(handlers::overview))
        .route(
            "/api/alpha/playbooks/",
            get(handlers::list_playbooks).post(handlers::create_draft_playbook),
        )
        .route("/api/alpha/decisions/", get(handlers::list_decisions))
        .route("/api/alpha/market-states/", get(handlers::market_states))
        .route("/api/alpha/dashboard/analytics/", get(handlers::analytics))
        .route("/api/alpha/ai/status/", get(handlers::agents))
        .route("/api/alpha/agents/status/", get(handlers::agents))
        .route("/api/alpha/trades/", get(handlers::trades))
        .route(
            "/api/alpha/backtest-runs/",
            get(handlers::list_backtest_runs).post(handlers::import_backtest_run),
        )
        .route("/api/alpha/risk/preview/", post(handlers::risk_preview))
        .route("/api/alpha/paper/status/", get(paper::status))
        .route("/api/alpha/paper/setup/", post(paper::setup))
        .route("/api/alpha/paper/symbols/", post(paper::add_symbol))
        .route("/api/alpha/paper/enable/", post(paper::set_enabled))
        .route("/api/bridge/market/candle", post(handlers::ingest_candle))
        .route("/api/bridge/market/history", post(handlers::ingest_history))
        .route("/api/bridge/market/tick", post(telemetry::ingest_tick))
        .route(
            "/api/bridge/broker/snapshot",
            post(telemetry::ingest_account),
        )
        .route(
            "/api/alpha/broker/telemetry/",
            get(telemetry::broker_status),
        )
        .route("/api/alpha/broker/specs/", get(telemetry::broker_specs))
        .route(
            "/api/alpha/broker/positions/",
            get(telemetry::broker_positions),
        )
        .route("/api/alpha/operations/", get(supervisor::status))
        .route("/api/alpha/operations/policy/", post(supervisor::configure))
        .route("/api/alpha/paper/recover/", post(supervisor::recover))
        .route(
            "/api/alpha/research/jobs/",
            get(research_jobs::list).post(research_jobs::submit),
        )
        .route("/api/alpha/research/jobs/{id}", get(research_jobs::detail))
        .route(
            "/api/alpha/research/activate/",
            post(research_jobs::activate),
        )
        .route("/api/alpha/demo/", get(broker::status))
        .route("/api/alpha/demo/setup/", post(broker::configure))
        .route("/api/alpha/demo/control/", post(broker::control))
        .route("/api/alpha/demo/recover/", post(broker::recover))
        .route("/api/bridge/demo/claim", post(broker::claim))
        .route("/api/bridge/demo/pending", post(broker::pending))
        .route("/api/bridge/demo/evidence", post(broker::evidence))
        .route("/api/alpha/intelligence/", get(intelligence::status))
        .route(
            "/api/alpha/intelligence/aligned/",
            get(intelligence::aligned_list).post(intelligence::aligned_snapshot),
        )
        .route(
            "/api/alpha/intelligence/aligned/{id}/replay",
            get(intelligence::aligned_replay),
        )
        .route(
            "/api/alpha/intelligence/config/",
            post(intelligence::configure),
        )
        .route(
            "/api/alpha/intelligence/snapshots/",
            get(intelligence::list).post(intelligence::snapshot),
        )
        .route(
            "/api/alpha/intelligence/snapshots/{id}/replay",
            get(intelligence::replay),
        )
        .route("/api/bridge/intelligence/plan", get(intelligence::plan))
        .route("/api/bridge/intelligence/batch", post(intelligence::ingest))
        .route("/api/alpha/system/", get(operations::status))
        .route("/api/alpha/autonomy/", get(autonomy::status))
        .route("/api/alpha/autonomy/recover/", post(autonomy::recover))
        .route("/api/alpha/operations/stop/", post(operations::stop))
        .route(
            "/api/alpha/research/schedule/",
            post(research_jobs::schedule),
        )
        .route(
            "/api/alpha/research/schedule/disable/",
            post(research_jobs::disable_schedule),
        )
        .layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024))
        .with_state(state)
        .layer(TraceLayer::new_for_http());
    // Localhost by default. Reverse proxy + TLS + rate limiting for public deployment.
    let listener = tokio::net::TcpListener::bind(&cfg.listen_addr).await?;
    tracing::info!(addr=%cfg.listen_addr,"Snail AI API listening; entries start paused; REAL execution unavailable");
    axum::serve(listener, routes).await?;
    Ok(())
}

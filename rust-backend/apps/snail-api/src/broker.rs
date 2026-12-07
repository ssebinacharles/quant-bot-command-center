//! A single-account, single-inflight DEMO executor. No real-account route exists.
use crate::{
    auth::require_auth,
    error::ApiError,
    telemetry::{bridge_auth, QuoteTick},
    AppState,
};
use axum::{extract::State, http::HeaderMap, Json};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use snail_core::{
    execution,
    orders::{reconcile, Deal},
    research::ResearchReport,
    AccountSnapshot, OrderProposal, Side,
};
use sqlx::{sqlite::SqliteRow, Row, Sqlite, Transaction};
fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
const ACTIVE: &str = "('READY','DISPATCHED','UNKNOWN','PARTIAL','OPEN')";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mandate {
    pub account_login: String,
    pub server: String,
    pub currency: String,
    pub executor_id: String,
    pub risk_percent: f64,
    pub daily_loss_percent: f64,
    pub weekly_loss_percent: f64,
    pub max_drawdown_percent: f64,
    pub acknowledge_demo_only: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub id: i64,
    pub magic: i64,
    pub symbol: String,
    pub side: String,
    pub volume: f64,
    pub entry: f64,
    pub stop: f64,
    pub target: f64,
    pub max_loss: f64,
    pub expires_at_ms: i64,
    pub account_login: String,
    pub server: String,
    pub currency: String,
    pub executor_id: String,
    pub commission_per_lot: f64,
    pub slippage_ticks: f64,
    pub tick_size: f64,
    pub min_net_rr: f64,
    pub engine_hash: String,
}
async fn active(
    tx: &mut Transaction<'_, Sqlite>,
) -> Result<(String, i64, ResearchReport), ApiError> {
    let r=sqlx::query("SELECT a.job_id,a.activated_at_ms,a.engine_hash,r.report_json,r.status FROM active_research_policy a JOIN research_jobs r ON r.id=a.job_id WHERE a.id=1").fetch_optional(&mut **tx).await?.ok_or_else(||ApiError::invalid("Qualified active research required"))?;
    if r.get::<String, _>("engine_hash") != snail_core::ENGINE_HASH
        || r.get::<String, _>("status") != "COMPLETE"
    {
        return Err(ApiError::invalid("Research engine evidence expired"));
    }
    let report: ResearchReport = serde_json::from_str(&r.get::<String, _>("report_json"))?;
    if !report.paper_candidate_qualified {
        return Err(ApiError::invalid("Research evidence failed"));
    }
    Ok((r.get("job_id"), r.get("activated_at_ms"), report))
}
async fn account(
    tx: &mut Transaction<'_, Sqlite>,
    t: i64,
    max_age: i64,
) -> Result<SqliteRow, ApiError> {
    let r = sqlx::query("SELECT * FROM broker_account_snapshots ORDER BY id DESC LIMIT 1")
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| ApiError::invalid("Demo telemetry missing"))?;
    if r.get::<String, _>("trade_mode") != "DEMO"
        || r.get::<i64, _>("connected") != 1
        || r.get::<i64, _>("trade_allowed") != 1
        || r.get::<i64, _>("pending_orders") != 0
        || !(0..=max_age).contains(&(t - r.get::<i64, _>("received_at_ms")))
        || r.get::<i64, _>("terminal_time_ms") > t + 2000
        || t - r.get::<i64, _>("terminal_time_ms") > max_age
        || r.get::<f64, _>("equity") <= 0.0
    {
        return Err(ApiError::invalid(
            "Fresh connected DEMO account with no pending orders required",
        ));
    }
    Ok(r)
}
fn same_account(m: &SqliteRow, a: &SqliteRow) -> bool {
    ["account_login", "server", "currency"]
        .iter()
        .all(|k| m.get::<String, _>(*k) == a.get::<String, _>(*k))
}
async fn flat(tx: &mut Transaction<'_, Sqlite>, id: i64) -> Result<bool, ApiError> {
    Ok(sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM broker_position_snapshots WHERE snapshot_id=?",
    )
    .bind(id)
    .fetch_one(&mut **tx)
    .await?
        == 0)
}
pub async fn unresolved(tx: &mut Transaction<'_, Sqlite>) -> Result<i64, ApiError> {
    Ok(sqlx::query_scalar::<_, i64>(&format!(
        "SELECT COUNT(*) FROM broker_commands WHERE status IN {ACTIVE}"
    ))
    .fetch_one(&mut **tx)
    .await?)
}
pub async fn halt(tx: &mut Transaction<'_, Sqlite>, why: &str, t: i64) -> Result<(), ApiError> {
    let n=sqlx::query("UPDATE demo_mandate SET enabled=0,halt_reason=? WHERE id=1 AND (halt_reason IS NULL OR enabled=1)").bind(why).execute(&mut **tx).await?.rows_affected();
    sqlx::query("UPDATE broker_commands SET status='EXPIRED',detail=? WHERE status='READY'")
        .bind(why)
        .execute(&mut **tx)
        .await?;
    if n > 0 {
        crate::supervisor::log(tx, "DEMO_HALTED", json!({"reason":why}), t).await?;
    }
    Ok(())
}
pub async fn enforce_account(
    tx: &mut Transaction<'_, Sqlite>,
    t: i64,
    max_age: i64,
) -> Result<bool, ApiError> {
    let Some(m) = sqlx::query("SELECT * FROM demo_mandate WHERE id=1")
        .fetch_optional(&mut **tx)
        .await?
    else {
        return Ok(false);
    };
    let a = match account(tx, t, max_age).await {
        Ok(a) => a,
        Err(_) => {
            halt(tx, "Invalid or stale demo account", t).await?;
            return Ok(false);
        }
    };
    if !same_account(&m, &a) {
        halt(tx, "Demo account identity changed", t).await?;
        return Ok(false);
    }
    let equity = a.get::<f64, _>("equity");
    let peak = m.get::<f64, _>("peak_equity").max(equity);
    sqlx::query("UPDATE demo_mandate SET peak_equity=? WHERE id=1")
        .bind(peak)
        .execute(&mut **tx)
        .await?;
    let (d, w) = snail_core::governance::OperatingPolicy::period_starts(t);
    let mut bad = (peak - equity) / peak * 100.0 >= m.get::<f64, _>("max_drawdown_percent");
    for (kind, start, limit) in [
        ("DAY", d, "daily_loss_percent"),
        ("WEEK", w, "weekly_loss_percent"),
    ] {
        let prev:Option<f64>=sqlx::query_scalar("SELECT equity FROM broker_account_snapshots WHERE account_login=? AND server=? AND currency=? AND received_at_ms<? ORDER BY id DESC LIMIT 1").bind(m.get::<String,_>("account_login")).bind(m.get::<String,_>("server")).bind(m.get::<String,_>("currency")).bind(start).fetch_optional(&mut **tx).await?;
        sqlx::query("INSERT OR IGNORE INTO demo_periods VALUES(?,?,?)")
            .bind(kind)
            .bind(start)
            .bind(prev.unwrap_or(m.get::<f64, _>("initial_equity")))
            .execute(&mut **tx)
            .await?;
        let anchor: f64 = sqlx::query_scalar(
            "SELECT anchor_equity FROM demo_periods WHERE kind=? AND period_start_ms=?",
        )
        .bind(kind)
        .bind(start)
        .fetch_one(&mut **tx)
        .await?;
        bad |= anchor <= 0.0 || (anchor - equity) / anchor * 100.0 >= m.get::<f64, _>(limit);
    }
    if bad {
        halt(tx, "Demo equity loss limit reached", t).await?;
        return Ok(false);
    }
    Ok(true)
}
pub async fn recovery_account_flat(
    tx: &mut Transaction<'_, Sqlite>,
    t: i64,
    max_age: i64,
) -> Result<bool, ApiError> {
    let a = account(tx, t, max_age).await?;
    Ok(flat(tx, a.get("id")).await? && enforce_account(tx, t, max_age).await?)
}
pub async fn configure(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<Mandate>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    if !b.acknowledge_demo_only
        || b.executor_id.is_empty()
        || b.executor_id.len() > 64
        || ![
            (b.risk_percent, 0.25),
            (b.daily_loss_percent, 1.0),
            (b.weekly_loss_percent, 3.0),
            (b.max_drawdown_percent, 5.0),
        ]
        .iter()
        .all(|(v, max)| v.is_finite() && *v > 0.0 && v <= max)
    {
        return Err(ApiError::invalid(
            "Explicit demo acknowledgement and valid capped limits required",
        ));
    }
    let _g = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    if sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM demo_mandate")
        .fetch_one(&mut *tx)
        .await?
        > 0
    {
        return Err(ApiError::invalid(
            "Demo mandate immutable; use its pause/recovery controls",
        ));
    }
    let (job, _, report) = active(&mut tx).await?;
    let cfg = report.selected_config;
    if b.risk_percent > cfg.risk_percent
        || cfg
            .policy()
            .map_err(|e| ApiError::invalid(&e))?
            .max_holding_ms
            != 0
    {
        return Err(ApiError::invalid(
            "Demo mandate exceeds evaluated risk, or requires unsupported timed exits",
        ));
    }
    let a = account(&mut tx, now(), s.cfg.max_telemetry_age_ms).await?;
    if b.account_login != a.get::<String, _>("account_login")
        || b.server != a.get::<String, _>("server")
        || b.currency != a.get::<String, _>("currency")
        || !flat(&mut tx, a.get("id")).await?
    {
        return Err(ApiError::invalid("Identity mismatch or account not flat"));
    }
    if (cfg.initial_equity - a.get::<f64, _>("equity")).abs() > 0.01 {
        return Err(ApiError::invalid(
            "Demo starting capital must match evaluated capital",
        ));
    }
    sqlx::query("INSERT INTO demo_mandate(id,account_login,server,currency,executor_id,risk_percent,daily_loss_percent,weekly_loss_percent,max_drawdown_percent,initial_equity,peak_equity,created_at_ms,job_id) VALUES(1,?,?,?,?,?,?,?,?,?,?,?,?)").bind(b.account_login).bind(b.server).bind(b.currency).bind(b.executor_id).bind(b.risk_percent).bind(b.daily_loss_percent).bind(b.weekly_loss_percent).bind(b.max_drawdown_percent).bind(a.get::<f64,_>("equity")).bind(a.get::<f64,_>("equity")).bind(now()).bind(job).execute(&mut *tx).await?;
    crate::supervisor::log(&mut tx, "DEMO_CONFIGURED", json!({"enabled":false}), now()).await?;
    tx.commit().await?;
    Ok(Json(json!({"status":"DEMO_PAUSED"})))
}
#[derive(Deserialize)]
pub struct Control {
    pub enabled: bool,
    pub reason: String,
}
pub async fn control(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<Control>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    if !(10..=1000).contains(&b.reason.len()) {
        return Err(ApiError::invalid("Review reason required"));
    }
    let _g = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    let m = sqlx::query("SELECT * FROM demo_mandate WHERE id=1")
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::invalid("Configure demo first"))?;
    if b.enabled {
        crate::autonomy::require_entry(&mut tx, now()).await?;
        let (job, _, _) = active(&mut tx).await?;
        if job != m.get::<String, _>("job_id")
            || m.get::<Option<String>, _>("halt_reason").is_some()
            || unresolved(&mut tx).await? > 0
        {
            return Err(ApiError::invalid(
                "Mandate/evidence mismatch or unresolved halt/order",
            ));
        }
        let a = account(&mut tx, now(), s.cfg.max_telemetry_age_ms).await?;
        if !same_account(&m, &a) || !flat(&mut tx, a.get("id")).await? {
            return Err(ApiError::invalid(
                "Demo account not flat or identity changed",
            ));
        }
        if !enforce_account(&mut tx, now(), s.cfg.max_telemetry_age_ms).await? {
            tx.commit().await?;
            return Err(ApiError::invalid("Demo loss/account guard"));
        }
        if crate::supervisor::policy(&mut tx).await?.is_none() {
            return Err(ApiError::invalid("Operating policy required"));
        }
    } else {
        sqlx::query("UPDATE broker_commands SET status='EXPIRED',detail='Operator paused' WHERE status='READY'").execute(&mut *tx).await?;
    }
    sqlx::query("UPDATE demo_mandate SET enabled=? WHERE id=1")
        .bind(b.enabled as i64)
        .execute(&mut *tx)
        .await?;
    crate::supervisor::log(
        &mut tx,
        "DEMO_CONTROL",
        json!({"enabled":b.enabled,"reason":b.reason}),
        now(),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"enabled":b.enabled,"existing_positions":"Managed by broker-native stops; not flattened"}),
    ))
}
#[derive(Deserialize)]
pub struct Review {
    pub reason: String,
}
pub async fn recover(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<Review>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    if !(10..=1000).contains(&b.reason.len()) {
        return Err(ApiError::invalid("Recovery review required"));
    }
    let _g = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    if unresolved(&mut tx).await? > 0 {
        return Err(ApiError::invalid("Reconcile every order before recovery"));
    }
    let a = account(&mut tx, now(), s.cfg.max_telemetry_age_ms).await?;
    if !flat(&mut tx, a.get("id")).await?
        || !enforce_account(&mut tx, now(), s.cfg.max_telemetry_age_ms).await?
    {
        tx.commit().await?;
        return Err(ApiError::invalid("Account/loss guards still fail"));
    }
    active(&mut tx).await?;
    sqlx::query("UPDATE demo_mandate SET enabled=0,halt_reason=NULL WHERE id=1")
        .execute(&mut *tx)
        .await?;
    crate::supervisor::log(
        &mut tx,
        "DEMO_RECOVERY_REVIEW",
        json!({"reason":b.reason}),
        now(),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"status":"DEMO_PAUSED","loss_anchors_preserved":true}),
    ))
}
// Called only after admitting a NEW fresh quote, inside that quote's transaction.
pub async fn on_quote(
    tx: &mut Transaction<'_, Sqlite>,
    q: &QuoteTick,
    t: i64,
    max_age: i64,
) -> Result<(), ApiError> {
    let Some(m) =
        sqlx::query("SELECT * FROM demo_mandate WHERE id=1 AND enabled=1 AND halt_reason IS NULL")
            .fetch_optional(&mut **tx)
            .await?
    else {
        return Ok(());
    };
    if let Some(code) = crate::autonomy::entry_blocker(tx, t).await? {
        halt(tx, code, t).await?;
        return Ok(());
    }
    if unresolved(tx).await? > 0 || !enforce_account(tx, t, max_age).await? {
        return Ok(());
    }
    let (job, activated, report) = match active(tx).await {
        Ok(v) => v,
        Err(_) => {
            halt(tx, "Research changed", t).await?;
            return Ok(());
        }
    };
    if job != m.get::<String, _>("job_id") {
        halt(tx, "Mandate research changed", t).await?;
        return Ok(());
    }
    let cfg = report.selected_config;
    let Some(spec) = cfg.specs.iter().find(|s| s.symbol == q.symbol) else {
        return Ok(());
    };
    let Some(op) = crate::supervisor::policy(tx).await? else {
        return Ok(());
    };
    let Some(sym) = op.symbols.get(&q.symbol) else {
        return Ok(());
    };
    if !sym.market_open(t) {
        return Ok(());
    }
    let a = account(tx, t, max_age).await?;
    if !flat(tx, a.get("id")).await? {
        halt(tx, "Unexpected account exposure", t).await?;
        return Ok(());
    }
    let Some(sp) =
        sqlx::query("SELECT * FROM broker_symbol_snapshots WHERE snapshot_id=? AND symbol=?")
            .bind(a.get::<i64, _>("id"))
            .bind(&q.symbol)
            .fetch_optional(&mut **tx)
            .await?
    else {
        return Ok(());
    };
    for (k, v) in [
        ("point_size", spec.point_size),
        ("tick_size", spec.tick_size),
        ("tick_value_per_lot", spec.tick_value_per_lot),
        ("min_lot", spec.min_lot),
        ("max_lot", spec.max_lot),
        ("lot_step", spec.lot_step),
        ("margin_per_lot", spec.margin_per_lot),
    ] {
        if (sp.get::<f64, _>(k) - v).abs() > v.abs() * 1e-9 {
            halt(tx, "Broker specs changed; reevaluate", t).await?;
            return Ok(());
        }
    }
    let Some(d)=sqlx::query("SELECT * FROM decision_audits WHERE symbol=? ORDER BY candle_timestamp DESC,created_at DESC LIMIT 1").bind(&q.symbol).fetch_optional(&mut **tx).await? else{return Ok(())};
    let created = d.get::<i64, _>("created_at") * 1000;
    let close = (d.get::<i64, _>("candle_timestamp") + 60) * 1000;
    if created < activated
        || created >= t
        || t - created > 15000
        || q.event_time_ms < created
        || t - close > 15000
        || close > t
        || d.get::<String, _>("playbook_version") != cfg.rules.version
    {
        return Ok(());
    }
    let side = match d.get::<String, _>("action").as_str() {
        "BUY" => Side::Buy,
        "SELL" => Side::Sell,
        _ => return Ok(()),
    };
    let f: Value = serde_json::from_str(&d.get::<String, _>("features_json"))?;
    let atr = f["atr_14"].as_f64().unwrap_or(0.0);
    if atr <= 0.0
        || (q.ask - q.bid) / atr > op.max_spread_atr
        || (q.ask - q.bid) / spec.point_size > cfg.rules.max_spread_points
    {
        return Ok(());
    }
    let policy = cfg.policy().map_err(|e| ApiError::invalid(&e))?;
    if policy.max_holding_ms != 0 {
        return Ok(());
    }
    let entry = execution::entry_price(side, q.bid, q.ask, spec, &policy);
    let (stop, target) = execution::levels(side, entry, atr, spec, &policy);
    let key: String = d.get("idempotency_key");
    let order = OrderProposal {
        idempotency_key: key.clone(),
        symbol: q.symbol.clone(),
        side,
        entry,
        stop,
        target,
        spread_points: 0.0,
    };
    let r = execution::risk_with_costs(
        &order,
        spec,
        &AccountSnapshot {
            equity: a.get("equity"),
            free_margin: a.get("free_margin"),
            current_open_risk: 0.0,
            fresh: true,
        },
        m.get::<f64, _>("risk_percent").min(cfg.risk_percent),
        cfg.max_open_risk_percent.min(op.max_group_risk_percent),
        cfg.min_net_rr,
        &policy,
    );
    if !r.approved {
        return Ok(());
    }
    let ins=sqlx::query("INSERT OR IGNORE INTO broker_commands(decision_key,job_id,created_at_ms,expires_at_ms,request_json,status) VALUES(?,?,?,?,?,'READY')").bind(key).bind(job).bind(t).bind(t+3000).bind("{}").execute(&mut **tx).await?;
    if ins.rows_affected() == 0 {
        return Ok(());
    }
    let id = ins.last_insert_rowid();
    let c = Command {
        id,
        magic: 8_700_000_000 + id,
        symbol: q.symbol.clone(),
        side: if side == Side::Buy { "BUY" } else { "SELL" }.into(),
        volume: r.lots,
        entry,
        stop,
        target,
        max_loss: r.estimated_max_loss,
        expires_at_ms: t + 3000,
        account_login: m.get("account_login"),
        server: m.get("server"),
        currency: m.get("currency"),
        executor_id: m.get("executor_id"),
        commission_per_lot: policy.roundtrip_commission_per_lot,
        slippage_ticks: policy.adverse_slippage_ticks,
        tick_size: spec.tick_size,
        min_net_rr: cfg.min_net_rr,
        engine_hash: snail_core::ENGINE_HASH.into(),
    };
    sqlx::query("UPDATE broker_commands SET request_json=? WHERE id=?")
        .bind(serde_json::to_string(&c)?)
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
#[derive(Deserialize)]
pub struct Executor {
    pub executor_id: String,
    pub account_login: String,
    pub server: String,
    pub currency: String,
}
fn executor_matches(b: &Executor, m: &SqliteRow) -> bool {
    b.executor_id == m.get::<String, _>("executor_id")
        && b.account_login == m.get::<String, _>("account_login")
        && b.server == m.get::<String, _>("server")
        && b.currency == m.get::<String, _>("currency")
}
pub async fn claim(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<Executor>,
) -> Result<Json<Value>, ApiError> {
    bridge_auth(&h, &s)?;
    let _g = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    let Some(m) =
        sqlx::query("SELECT * FROM demo_mandate WHERE id=1 AND enabled=1 AND halt_reason IS NULL")
            .fetch_optional(&mut *tx)
            .await?
    else {
        return Ok(Json(json!({"command":null})));
    };
    if !executor_matches(&b, &m) {
        return Err(ApiError::forbidden());
    }
    if let Some(code) = crate::autonomy::entry_blocker(&mut tx, now()).await? {
        halt(&mut tx, code, now()).await?;
        tx.commit().await?;
        return Ok(Json(json!({"command":null,"blocked_reason":code})));
    }
    sqlx::query("UPDATE broker_commands SET status='EXPIRED',detail='Command TTL elapsed' WHERE status='READY' AND expires_at_ms<=?").bind(now()).execute(&mut *tx).await?;
    let a = account(&mut tx, now(), s.cfg.max_telemetry_age_ms).await?;
    if !same_account(&m, &a)
        || !flat(&mut tx, a.get("id")).await?
        || !enforce_account(&mut tx, now(), s.cfg.max_telemetry_age_ms).await?
    {
        tx.commit().await?;
        return Err(ApiError::invalid("Account/limit changed before dispatch"));
    }
    let Some(r) =
        sqlx::query("SELECT * FROM broker_commands WHERE status='READY' ORDER BY id LIMIT 1")
            .fetch_optional(&mut *tx)
            .await?
    else {
        tx.commit().await?;
        return Ok(Json(json!({"command":null})));
    };
    let c: Command = serde_json::from_str(&r.get::<String, _>("request_json"))?;
    if c.engine_hash != snail_core::ENGINE_HASH {
        return Err(ApiError::invalid("Engine changed"));
    }
    sqlx::query("UPDATE broker_commands SET status='DISPATCHED',dispatched_at_ms=?,executor_id=? WHERE id=? AND status='READY'").bind(now()).bind(&b.executor_id).bind(c.id).execute(&mut *tx).await?;
    tx.commit().await?; // Durable reservation BEFORE response. Lost response never causes redelivery.
    Ok(Json(json!({"command":c})))
}
pub async fn pending(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(b): Json<Executor>,
) -> Result<Json<Value>, ApiError> {
    bridge_auth(&h, &s)?;
    let m = sqlx::query("SELECT * FROM demo_mandate WHERE id=1")
        .fetch_optional(&s.pool)
        .await?;
    let Some(m) = m else {
        return Ok(Json(json!({"commands":[]})));
    };
    if !executor_matches(&b, &m) {
        return Err(ApiError::forbidden());
    }
    let rows=sqlx::query("SELECT request_json,created_at_ms FROM broker_commands WHERE status IN ('DISPATCHED','UNKNOWN','PARTIAL','OPEN') ORDER BY id").fetch_all(&s.pool).await?;
    Ok(Json(
        json!({"commands":rows.iter().map(|r|json!({"request":serde_json::from_str::<Value>(&r.get::<String,_>("request_json")).ok(),"created_at_ms":r.get::<i64,_>("created_at_ms")})).collect::<Vec<_>>()}),
    ))
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub event_id: String,
    pub command_id: i64,
    pub executor_id: String,
    pub observed_at_ms: i64,
    pub not_sent: bool,
    pub deals: Vec<Deal>,
    pub remaining_volume: f64,
    pub protected: bool,
    pub detail: String,
}
pub async fn evidence(
    State(s): State<AppState>,
    h: HeaderMap,
    Json(e): Json<Evidence>,
) -> Result<Json<Value>, ApiError> {
    bridge_auth(&h, &s)?;
    let _g = s.ingest_lock.lock().await;
    let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await?;
    let raw = serde_json::to_string(&e)?;
    if e.event_id.is_empty()
        || e.event_id.len() > 100
        || e.detail.len() > 2000
        || e.deals.len() > 5000
    {
        return Err(ApiError::invalid("Invalid evidence envelope"));
    }
    if let Some(old) =
        sqlx::query_scalar::<_, String>("SELECT payload_json FROM broker_events WHERE event_id=?")
            .bind(&e.event_id)
            .fetch_optional(&mut *tx)
            .await?
    {
        return if old == raw {
            Ok(Json(json!({"status":"DUPLICATE"})))
        } else {
            Err(ApiError::invalid("Evidence ID conflict"))
        };
    }
    let r = sqlx::query("SELECT * FROM broker_commands WHERE id=?")
        .bind(e.command_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::invalid("Unknown command"))?;
    let c: Command = serde_json::from_str(&r.get::<String, _>("request_json"))?;
    if c.executor_id != e.executor_id
        || !matches!(
            r.get::<String, _>("status").as_str(),
            "DISPATCHED" | "UNKNOWN" | "PARTIAL" | "OPEN"
        )
        || e.observed_at_ms > now() + 2000
        || now() - e.observed_at_ms > 20000
        || r.get::<Option<i64>, _>("last_evidence_ms")
            .is_some_and(|t| e.observed_at_ms <= t)
    {
        return Err(ApiError::invalid(
            "Wrong executor, terminal state or stale evidence",
        ));
    }
    let known = sqlx::query("SELECT ticket,payload_json FROM broker_deals WHERE command_id=?")
        .bind(c.id)
        .fetch_all(&mut *tx)
        .await?;
    for k in &known {
        if !e.deals.iter().any(|d| {
            d.ticket == k.get::<String, _>("ticket")
                && serde_json::to_string(d).ok().as_deref()
                    == Some(k.get::<String, _>("payload_json").as_str())
        }) {
            return Err(ApiError::invalid(
                "Cumulative history missing or altered an accepted deal",
            ));
        }
    }
    if e.deals.iter().any(|d| {
        d.time_ms < r.get::<i64, _>("created_at_ms") - 2000 || d.time_ms > e.observed_at_ms + 2000
    }) {
        return Err(ApiError::invalid("Deal chronology inconsistent"));
    }
    let result = reconcile(
        &c.symbol,
        &c.side,
        c.volume,
        c.magic,
        &e.deals,
        e.remaining_volume,
        e.protected,
    )
    .map_err(|e| ApiError::invalid(&e))?;
    let status = if e.not_sent {
        if !e.deals.is_empty() || !known.is_empty() || e.remaining_volume != 0.0 {
            return Err(ApiError::invalid("Not-sent contradicts fills"));
        }
        "REJECTED"
    } else {
        result.status
    };
    for d in &e.deals {
        if let Some(k) =
            sqlx::query("SELECT command_id,payload_json FROM broker_deals WHERE ticket=?")
                .bind(&d.ticket)
                .fetch_optional(&mut *tx)
                .await?
        {
            if k.get::<i64, _>("command_id") != c.id
                || k.get::<String, _>("payload_json") != serde_json::to_string(d)?
            {
                return Err(ApiError::invalid("Deal ticket conflict"));
            }
        } else {
            sqlx::query("INSERT INTO broker_deals VALUES(?,?,?)")
                .bind(&d.ticket)
                .bind(c.id)
                .bind(serde_json::to_string(d)?)
                .execute(&mut *tx)
                .await?;
        }
    }
    sqlx::query("INSERT INTO broker_events VALUES(?,?,?,?)")
        .bind(e.event_id)
        .bind(c.id)
        .bind(now())
        .bind(raw)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE broker_commands SET status=?,last_evidence_ms=?,entered_volume=?,exited_volume=?,realized_pnl=?,detail=? WHERE id=?").bind(status).bind(e.observed_at_ms).bind(result.entered).bind(result.exited).bind(result.realized_pnl).bind(e.detail).bind(c.id).execute(&mut *tx).await?;
    if status == "UNKNOWN" {
        halt(
            &mut tx,
            "Unknown broker outcome; reconciliation required",
            now(),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"status":status})))
}
pub async fn status(State(s): State<AppState>, h: HeaderMap) -> Result<Json<Value>, ApiError> {
    require_auth(&h, &s).await?;
    let m = sqlx::query("SELECT * FROM demo_mandate WHERE id=1")
        .fetch_optional(&s.pool)
        .await?;
    let rows=sqlx::query("SELECT id,status,created_at_ms,entered_volume,exited_volume,realized_pnl,detail,request_json FROM broker_commands ORDER BY id DESC LIMIT 100").fetch_all(&s.pool).await?;
    Ok(Json(
        json!({"mode":"DEMO_ONLY","live_available":false,"mandate":m.map(|r|json!({"enabled":r.get::<i64,_>("enabled")==1,"halt_reason":r.get::<Option<String>,_>("halt_reason"),"account_login":r.get::<String,_>("account_login"),"server":r.get::<String,_>("server"),"risk_percent":r.get::<f64,_>("risk_percent"),"peak_equity":r.get::<f64,_>("peak_equity")})),"commands":rows.iter().map(|r|json!({"id":r.get::<i64,_>("id"),"status":r.get::<String,_>("status"),"created_at_ms":r.get::<i64,_>("created_at_ms"),"entered_volume":r.get::<f64,_>("entered_volume"),"exited_volume":r.get::<f64,_>("exited_volume"),"realized_pnl":r.get::<f64,_>("realized_pnl"),"detail":r.get::<Option<String>,_>("detail"),"request":serde_json::from_str::<Value>(&r.get::<String,_>("request_json")).ok()})).collect::<Vec<_>>()}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn fixture() -> (AppState, HeaderMap, Command) {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let mut cfg = (*crate::config::AppConfig::from_env()).clone();
        cfg.bridge_token = "test-fixture-only-01234567890123456789".into();
        let mut h = HeaderMap::new();
        h.insert("x-snail-bridge-token", cfg.bridge_token.parse().unwrap());
        let s = AppState {
            pool,
            cfg: std::sync::Arc::new(cfg),
            ingest_lock: std::sync::Arc::new(tokio::sync::Mutex::new(())),
        };
        let t = now();
        crate::autonomy::seed_watchdog(&s.pool, t).await;
        sqlx::query("INSERT INTO research_jobs VALUES('fixture',1,1,?,'fixture','{}','FAILED',NULL,'Test-only unqualified fixture')").bind(snail_core::ENGINE_HASH).execute(&s.pool).await.unwrap();
        sqlx::query("INSERT INTO demo_mandate(id,account_login,server,currency,executor_id,risk_percent,daily_loss_percent,weekly_loss_percent,max_drawdown_percent,initial_equity,peak_equity,enabled,created_at_ms,job_id) VALUES(1,'123','DEMO','USD','fixture',0.1,1,3,5,10000,10000,1,?,'fixture')").bind(t).execute(&s.pool).await.unwrap();
        sqlx::query("INSERT INTO broker_account_snapshots(received_at_ms,terminal_time_ms,account_login,server,currency,balance,equity,margin,free_margin,margin_level,connected,trade_allowed,trade_mode,pending_orders) VALUES(?,?,'123','DEMO','USD',10000,10000,0,10000,0,1,1,'DEMO',0)").bind(t).bind(t).execute(&s.pool).await.unwrap();
        sqlx::query("INSERT INTO decision_audits VALUES('fixture','EURUSD','M1',1,'fixture','fixture','BUY',99,'TREND','fixture',NULL,0,1)").execute(&s.pool).await.unwrap();
        let c = Command {
            id: 1,
            magic: 8700000001,
            symbol: "EURUSD".into(),
            side: "BUY".into(),
            volume: 0.1,
            entry: 1.1,
            stop: 1.0,
            target: 1.3,
            max_loss: 10.0,
            expires_at_ms: t + 3000,
            account_login: "123".into(),
            server: "DEMO".into(),
            currency: "USD".into(),
            executor_id: "fixture".into(),
            commission_per_lot: 0.0,
            slippage_ticks: 0.0,
            tick_size: 0.00001,
            min_net_rr: 1.5,
            engine_hash: snail_core::ENGINE_HASH.into(),
        };
        sqlx::query("INSERT INTO broker_commands(id,decision_key,job_id,created_at_ms,expires_at_ms,request_json,status) VALUES(1,'fixture','fixture',?,?,?,'READY')").bind(t).bind(t+3000).bind(serde_json::to_string(&c).unwrap()).execute(&s.pool).await.unwrap();
        (s, h, c)
    }
    fn executor() -> Executor {
        Executor {
            executor_id: "fixture".into(),
            account_login: "123".into(),
            server: "DEMO".into(),
            currency: "USD".into(),
        }
    }
    #[tokio::test]
    async fn global_stop_blocks_ready_command() {
        let (s, h, _) = fixture().await;
        let mut tx = s.pool.begin().await.unwrap();
        crate::autonomy::latch(&mut tx, "Test global stop", now())
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let r = claim(State(s.clone()), h, Json(executor())).await.unwrap();
        assert!(r.0["command"].is_null());
        assert_eq!(r.0["blocked_reason"], "GLOBAL_STOP_LATCHED");
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT status FROM broker_commands")
                .fetch_one(&s.pool)
                .await
                .unwrap(),
            "EXPIRED"
        );
    }
    #[tokio::test]
    async fn stale_watchdog_prevents_dispatch() {
        let (s, h, _) = fixture().await;
        crate::autonomy::seed_watchdog(&s.pool, now() - 20_000).await;
        let r = claim(State(s), h, Json(executor())).await.unwrap();
        assert!(r.0["command"].is_null());
        assert_eq!(r.0["blocked_reason"], "SUPERVISOR_STALE");
    }
    #[tokio::test]
    async fn dispatch_is_at_most_once_and_ack_unknown() {
        let (s, h, _) = fixture().await;
        let first = claim(State(s.clone()), h.clone(), Json(executor()))
            .await
            .unwrap();
        assert_eq!(first.0["command"]["id"], 1);
        let again = claim(State(s.clone()), h.clone(), Json(executor()))
            .await
            .unwrap();
        assert!(again.0["command"].is_null());
        let e = Evidence {
            event_id: "ack".into(),
            command_id: 1,
            executor_id: "fixture".into(),
            observed_at_ms: now(),
            not_sent: false,
            deals: vec![],
            remaining_volume: 0.0,
            protected: true,
            detail: "No fill proof".into(),
        };
        let r = evidence(State(s.clone()), h, Json(e)).await.unwrap();
        assert_eq!(r.0["status"], "UNKNOWN");
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT enabled FROM demo_mandate")
                .fetch_one(&s.pool)
                .await
                .unwrap(),
            0
        );
    }
    #[tokio::test]
    async fn cumulative_fill_duplicates_and_final_close() {
        let (s, h, _) = fixture().await;
        let _ = claim(State(s.clone()), h.clone(), Json(executor()))
            .await
            .unwrap();
        let d = Deal {
            ticket: "one".into(),
            position_id: "p".into(),
            symbol: "EURUSD".into(),
            side: "BUY".into(),
            entry: "IN".into(),
            volume: 0.1,
            price: 1.1,
            profit: 0.0,
            commission: -1.0,
            swap: 0.0,
            fee: 0.0,
            time_ms: now(),
            magic: 8700000001,
        };
        let mut e = Evidence {
            event_id: "fill".into(),
            command_id: 1,
            executor_id: "fixture".into(),
            observed_at_ms: now(),
            not_sent: false,
            deals: vec![d.clone()],
            remaining_volume: 0.1,
            protected: true,
            detail: "fixture".into(),
        };
        let dup = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(
            evidence(State(s.clone()), h.clone(), Json(dup))
                .await
                .unwrap()
                .0["status"],
            "OPEN"
        );
        let dup = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(
            evidence(State(s.clone()), h.clone(), Json(dup))
                .await
                .unwrap()
                .0["status"],
            "DUPLICATE"
        );
        e.event_id = "close".into();
        e.observed_at_ms += 1;
        e.remaining_volume = 0.0;
        let mut close = d;
        close.ticket = "two".into();
        close.entry = "OUT".into();
        close.side = "SELL".into();
        close.profit = 20.0;
        e.deals.push(close);
        assert_eq!(
            evidence(State(s.clone()), h, Json(e)).await.unwrap().0["status"],
            "CLOSED"
        );
        assert_eq!(
            sqlx::query_scalar::<_, f64>("SELECT realized_pnl FROM broker_commands")
                .fetch_one(&s.pool)
                .await
                .unwrap(),
            18.0
        );
    }
    // This fixture bypasses research computation only to test execution wiring. It is
    // never written to a distributed database or reported as profitability evidence.
    #[tokio::test]
    async fn qualified_fixture_queues_once_and_real_identity_halts() {
        let (s, _, _) = fixture().await;
        sqlx::query("DELETE FROM broker_commands")
            .execute(&s.pool)
            .await
            .unwrap();
        let mut plan: snail_core::research::ResearchPlan =
            serde_json::from_str(include_str!("../../../examples/research_plan.example.json"))
                .unwrap();
        plan.train_minutes = 240;
        plan.test_minutes = 120;
        plan.holdout_minutes = 120;
        plan.candidates[0].initial_equity = 10000.0;
        let bars: Vec<_> = (0..600)
            .map(|i| snail_core::Candle {
                symbol: "EURUSD".into(),
                timeframe: "M1".into(),
                timestamp: 1700000040 + i * 60,
                open: 1.1,
                high: 1.101,
                low: 1.099,
                close: 1.1,
                tick_volume: 100,
                spread_points: Some(10.0),
            })
            .collect();
        let mut report = snail_core::research::evaluate(&bars, &plan).unwrap();
        report.paper_candidate_qualified = true;
        let spec = report.selected_config.specs[0].clone();
        let rules = report.selected_config.rules.clone();
        let t = now() / 60000 * 60000 + 3000;
        crate::autonomy::seed_watchdog(&s.pool, t).await;
        sqlx::query("UPDATE research_jobs SET status='COMPLETE',report_json=? WHERE id='fixture'")
            .bind(serde_json::to_string(&report).unwrap())
            .execute(&s.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO active_research_policy VALUES(1,'fixture',?,?,?,'Mock branch fixture')",
        )
        .bind(serde_json::to_string(&rules).unwrap())
        .bind(snail_core::ENGINE_HASH)
        .bind(t - 3000)
        .execute(&s.pool)
        .await
        .unwrap();
        sqlx::query("UPDATE broker_account_snapshots SET received_at_ms=?,terminal_time_ms=?")
            .bind(t - 1)
            .bind(t - 1)
            .execute(&s.pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO broker_symbol_snapshots VALUES(1,?,?,?,?,?,?,?,?)")
            .bind(&spec.symbol)
            .bind(spec.point_size)
            .bind(spec.tick_size)
            .bind(spec.tick_value_per_lot)
            .bind(spec.min_lot)
            .bind(spec.max_lot)
            .bind(spec.lot_step)
            .bind(spec.margin_per_lot)
            .execute(&s.pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO runtime_policy VALUES(1,?,1)")
            .bind(include_str!(
                "../../../examples/operating_policy.example.json"
            ))
            .execute(&s.pool)
            .await
            .unwrap();
        sqlx::query("UPDATE decision_audits SET candle_timestamp=?,created_at=?,playbook_version=?,features_json='{\"atr_14\":0.001}'").bind((t-3000)/1000-60).bind((t-2000)/1000).bind(rules.version).execute(&s.pool).await.unwrap();
        let q = QuoteTick {
            symbol: "EURUSD".into(),
            event_time_ms: t - 100,
            bid: 1.1,
            ask: 1.1001,
        };
        let mut tx = s.pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
        on_quote(&mut tx, &q, t, 20000).await.unwrap();
        on_quote(&mut tx, &q, t + 1, 20000).await.unwrap();
        tx.commit().await.unwrap();
        let r = sqlx::query("SELECT status,request_json FROM broker_commands")
            .fetch_one(&s.pool)
            .await
            .unwrap();
        assert_eq!(r.get::<String, _>("status"), "READY");
        let c: Command = serde_json::from_str(&r.get::<String, _>("request_json")).unwrap();
        assert!(c.volume > 0.0 && c.max_loss <= 10.0);
        assert_eq!(c.expires_at_ms, t + 3000);
        sqlx::query("UPDATE broker_account_snapshots SET trade_mode='REAL'")
            .execute(&s.pool)
            .await
            .unwrap();
        let mut tx = s.pool.begin().await.unwrap();
        assert!(!enforce_account(&mut tx, t, 20000).await.unwrap());
        tx.commit().await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT status FROM broker_commands")
                .fetch_one(&s.pool)
                .await
                .unwrap(),
            "EXPIRED"
        );
    }
}

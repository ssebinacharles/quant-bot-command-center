//! Explicitly opt-in PAPER simulator. It has no network or MT5 order capability.
//! All state transitions happen in the caller's market-candle SQLite transaction.
//! Candles are broker bid OHLC; buys pay ask at entry, sells pay ask at exit.
//! Intrabar SL/TP collisions resolve to SL. This is NOT tick-accurate research.
use crate::{auth::require_auth, error::ApiError, AppState};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use snail_core::execution::{self, ExecutionPolicy};
use snail_core::{
    check_risk, AccountSnapshot, Assessment, Candle, OrderProposal, Side, SymbolSpec,
};
use sqlx::{Row, Sqlite, Transaction};

fn current_time() -> i64 {
    chrono::Utc::now().timestamp()
}

#[derive(Debug, Clone, Deserialize)]
pub struct PaperSetup {
    #[serde(default)]
    execution_policy: ExecutionPolicy,
    initial_equity: f64,
    risk_percent: f64,
    max_open_risk_percent: f64,
    min_net_rr: f64,
    max_positions: i64,
    #[serde(default = "default_execution_mode")]
    execution_mode: String,
    #[serde(default = "default_max_dd")]
    max_drawdown_percent: f64,
}
fn default_execution_mode() -> String {
    "FORWARD_TICK".into()
}
fn default_max_dd() -> f64 {
    5.0
}

pub async fn setup(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PaperSetup>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    require_auth(&headers, &state).await?;
    if !body.initial_equity.is_finite()
        || body.initial_equity <= 0.0
        || body.initial_equity > 100_000_000.0
        || !body.risk_percent.is_finite()
        || !(0.01..=1.5).contains(&body.risk_percent)
        || !body.max_open_risk_percent.is_finite()
        || !(0.01..=5.0).contains(&body.max_open_risk_percent)
        || body.max_open_risk_percent < body.risk_percent
        || !body.min_net_rr.is_finite()
        || !(1.0..=10.0).contains(&body.min_net_rr)
        || !(1..=25).contains(&body.max_positions)
        || (body.execution_mode != "FORWARD_TICK")
        || !body.execution_policy.valid()
        || !body.max_drawdown_percent.is_finite()
        || !(0.1..=20.0).contains(&body.max_drawdown_percent)
    {
        return Err(ApiError::invalid(
            "Invalid PAPER-only account/risk configuration",
        ));
    }
    let _serial = state.ingest_lock.lock().await;
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let result=sqlx::query("INSERT OR IGNORE INTO paper_sim_account(id,initial_equity,balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at) VALUES (1,?,?,0,0,?,?,?,?,?)")
        .bind(body.initial_equity).bind(body.initial_equity).bind(body.risk_percent)
        .bind(body.max_open_risk_percent).bind(body.min_net_rr).bind(body.max_positions)
        .bind(current_time()).execute(&mut *tx).await?;
    if result.rows_affected() != 1 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Paper account already exists; cannot reset funds by reconfiguring".into(),
        ));
    }
    sqlx::query("UPDATE paper_sim_account SET execution_mode=?,peak_equity=?,max_drawdown_percent=?,execution_policy_json=? WHERE id=1")
        .bind(&body.execution_mode).bind(body.initial_equity).bind(body.max_drawdown_percent).bind(serde_json::to_string(&body.execution_policy)?)
        .execute(&mut *tx).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"status":"PAPER_CONFIGURED_PAUSED",
        "execution_mode":body.execution_mode,"broker_execution_authorized":false})),
    ))
}

#[derive(Deserialize)]
pub struct PaperEnable {
    enabled: bool,
}

pub async fn set_enabled(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PaperEnable>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    let _serial = state.ingest_lock.lock().await;
    let row = sqlx::query("SELECT halted,execution_mode FROM paper_sim_account WHERE id=1")
        .fetch_optional(&state.pool)
        .await?;
    let Some(row) = row else {
        return Err(ApiError::invalid("Create paper account before enabling"));
    };
    if body.enabled && row.get::<String, _>("execution_mode") == "BAR_REPLAY" {
        return Err(ApiError::invalid(
            "Legacy OHLC paper accounts are frozen; configure a new forward account",
        ));
    }
    if row.get::<i64, _>("halted") != 0 && body.enabled {
        return Err(ApiError(StatusCode::CONFLICT,"Paper engine halted; investigate and use the recovery review without resetting loss history".into()));
    }
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    if body.enabled {
        crate::autonomy::require_entry(&mut tx, chrono::Utc::now().timestamp_millis()).await?;
    }
    if body.enabled && crate::supervisor::policy(&mut tx).await?.is_none() {
        return Err(ApiError::invalid(
            "Configure operating policy before entries",
        ));
    }
    sqlx::query("UPDATE paper_sim_account SET enabled=?,updated_at=? WHERE id=1")
        .bind(body.enabled as i64)
        .bind(current_time())
        .execute(&mut *tx)
        .await?;
    if !body.enabled {
        sqlx::query("UPDATE paper_intents SET status='REJECTED', reason='Paper engine paused',processed_at=? WHERE status='PENDING'")
            .bind(current_time()).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(Json(
        json!({"enabled":body.enabled,"mode":"PAPER_ONLY","broker_execution_authorized":false}),
    ))
}

pub async fn add_symbol(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(spec): Json<SymbolSpec>,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    if spec.symbol.is_empty()
        || spec.symbol.len() > 32
        || !spec
            .symbol
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '#'))
        || ![
            spec.point_size,
            spec.tick_size,
            spec.tick_value_per_lot,
            spec.min_lot,
            spec.max_lot,
            spec.lot_step,
            spec.margin_per_lot,
        ]
        .iter()
        .all(|x| x.is_finite() && *x > 0.0)
        || spec.max_lot < spec.min_lot
    {
        return Err(ApiError::invalid("Invalid broker-spec simulation input"));
    }
    let _serial = state.ingest_lock.lock().await;
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let busy:i64=sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM paper_trades WHERE symbol=? AND status='OPEN') + (SELECT COUNT(*) FROM paper_intents WHERE symbol=? AND status='PENDING')")
        .bind(&spec.symbol).bind(&spec.symbol).fetch_one(&mut *tx).await?;
    if busy > 0 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Cannot change spec during open/pending paper positions".into(),
        ));
    }
    sqlx::query("INSERT INTO paper_symbol_specs(symbol,point_size,tick_size,tick_value_per_lot,min_lot,max_lot,lot_step,margin_per_lot,updated_at) VALUES (?,?,?,?,?,?,?,?,?) ON CONFLICT(symbol) DO UPDATE SET point_size=excluded.point_size,tick_size=excluded.tick_size,tick_value_per_lot=excluded.tick_value_per_lot,min_lot=excluded.min_lot,max_lot=excluded.max_lot,lot_step=excluded.lot_step,margin_per_lot=excluded.margin_per_lot,updated_at=excluded.updated_at")
        .bind(&spec.symbol).bind(spec.point_size).bind(spec.tick_size).bind(spec.tick_value_per_lot)
        .bind(spec.min_lot).bind(spec.max_lot).bind(spec.lot_step).bind(spec.margin_per_lot).bind(current_time())
        .execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(
        json!({"symbol":spec.symbol,"source":"OPERATOR_SUPPLIED_UNVERIFIED","mode":"PAPER_ONLY"}),
    ))
}

pub async fn status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    let account=sqlx::query("SELECT initial_equity,balance,enabled,halted,halt_reason,risk_percent,max_open_risk_percent,min_net_rr,max_positions,execution_mode,peak_equity,max_drawdown_percent,broker_login,broker_server,broker_currency,execution_policy_json FROM paper_sim_account WHERE id=1")
        .fetch_optional(&state.pool).await?;
    let pending: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM paper_intents WHERE status='PENDING'")
            .fetch_one(&state.pool)
            .await?;
    let opens: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM paper_trades WHERE status='OPEN'")
        .fetch_one(&state.pool)
        .await?;
    let closed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM paper_trades WHERE status='CLOSED'")
        .fetch_one(&state.pool)
        .await?;
    let specs = sqlx::query("SELECT symbol,source FROM paper_symbol_specs ORDER BY symbol")
        .fetch_all(&state.pool)
        .await?;
    let account=account.map(|r|json!({
        "starting_equity":r.get::<f64,_>("initial_equity"),"balance":r.get::<f64,_>("balance"),
        "enabled":r.get::<i64,_>("enabled")!=0,"halted":r.get::<i64,_>("halted")!=0,
        "halt_reason":r.get::<Option<String>,_>("halt_reason"),
        "risk_percent":r.get::<f64,_>("risk_percent"),
        "max_open_risk_percent":r.get::<f64,_>("max_open_risk_percent"),
        "min_net_rr":r.get::<f64,_>("min_net_rr"),"max_positions":r.get::<i64,_>("max_positions"),
        "execution_mode":r.get::<String,_>("execution_mode"),"max_drawdown_percent":r.get::<f64,_>("max_drawdown_percent")
    }));
    Ok(Json(
        json!({"mode":"PAPER_ONLY","broker_execution_authorized":false,
        "account":account,"open":opens,"pending":pending,"closed":closed,
        "symbol_specs":specs.iter().map(|r|json!({"symbol":r.get::<String,_>("symbol"),
            "source":r.get::<String,_>("source")})).collect::<Vec<_>>() }),
    ))
}

fn side_from_db(s: &str) -> Option<Side> {
    match s {
        "BUY" => Some(Side::Buy),
        "SELL" => Some(Side::Sell),
        _ => None,
    }
}

fn calculate_exit(
    side: Side,
    entry: f64,
    stop: f64,
    target: f64,
    c: &Candle,
    spread_price: f64,
) -> Option<(f64, &'static str)> {
    if !entry.is_finite() || !stop.is_finite() || !target.is_finite() || !spread_price.is_finite() {
        return None;
    }
    match side {
        Side::Buy => {
            if c.open <= stop {
                Some((c.open, "STOP_GAP"))
            } else if c.open >= target {
                Some((target, "TARGET_GAP"))
            } else if c.low <= stop {
                Some((stop, "STOP"))
            } else if c.high >= target {
                Some((target, "TARGET"))
            } else {
                None
            }
        }
        Side::Sell => {
            let ask_open = c.open + spread_price;
            let ask_high = c.high + spread_price;
            let ask_low = c.low + spread_price;
            if ask_open >= stop {
                Some((ask_open, "STOP_GAP"))
            } else if ask_open <= target {
                Some((target, "TARGET_GAP"))
            } else if ask_high >= stop {
                Some((stop, "STOP"))
            } else if ask_low <= target {
                Some((target, "TARGET"))
            } else {
                None
            }
        }
        Side::Hold => None,
    }
}

fn read_spec(row: &sqlx::sqlite::SqliteRow) -> SymbolSpec {
    SymbolSpec {
        symbol: row.get("symbol"),
        point_size: row.get("point_size"),
        tick_size: row.get("tick_size"),
        tick_value_per_lot: row.get("tick_value_per_lot"),
        min_lot: row.get("min_lot"),
        max_lot: row.get("max_lot"),
        lot_step: row.get("lot_step"),
        margin_per_lot: row.get("margin_per_lot"),
    }
}

async fn event(
    tx: &mut Transaction<'_, Sqlite>,
    key: Option<&str>,
    trade_id: Option<i64>,
    kind: &str,
    detail: Value,
    t: i64,
) -> Result<(), ApiError> {
    sqlx::query("INSERT INTO paper_events(intent_key,trade_id,event_type,details_json,created_at) VALUES (?,?,?,?,?)")
        .bind(key).bind(trade_id).bind(kind).bind(detail.to_string()).bind(t).execute(&mut **tx).await?;
    Ok(())
}

pub(crate) async fn halt(
    tx: &mut Transaction<'_, Sqlite>,
    msg: &str,
    t: i64,
) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE paper_sim_account SET enabled=0,halted=1,halt_reason=?,updated_at=? WHERE id=1",
    )
    .bind(msg)
    .bind(t)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE paper_intents SET status='REJECTED',reason=?,processed_at=? WHERE status='PENDING'",
    )
    .bind(msg)
    .bind(t)
    .execute(&mut **tx)
    .await?;
    event(tx, None, None, "PAPER_HALTED", json!({"reason":msg}), t).await
}

/// Process PAPER positions, next-bar intents and optionally create a new pending
/// intent from an audited directional signal. Caller MUST own SQLite transaction.
/// Never called for historical warmup. No broker-order code exists in this module.
pub async fn on_closed_bar(
    tx: &mut Transaction<'_, Sqlite>,
    candle: &Candle,
    assessment: &Assessment,
    decision_key: &str,
    t: i64,
) -> Result<(), ApiError> {
    let account=sqlx::query("SELECT balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,execution_mode FROM paper_sim_account WHERE id=1")
        .fetch_optional(&mut **tx).await?;
    let Some(account) = account else {
        return Ok(());
    };
    let mode: String = account.get("execution_mode");
    if mode == "FORWARD_TICK" {
        return queue_forward_intent(tx, candle, assessment, decision_key, t).await;
    }
    let enabled = account.get::<i64, _>("enabled") != 0;
    let halted = account.get::<i64, _>("halted") != 0;
    let mut balance = account.get::<f64, _>("balance");
    let earlier: Option<i64> =
        sqlx::query_scalar("SELECT last_timestamp FROM paper_feed_cursor WHERE symbol=?")
            .bind(&candle.symbol)
            .fetch_optional(&mut **tx)
            .await?;
    let active_symbol: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM paper_trades WHERE symbol=? AND status='OPEN'")
            .bind(&candle.symbol)
            .fetch_one(&mut **tx)
            .await?;
    if let Some(last) = earlier {
        if candle.timestamp != last + 60 && active_symbol > 0 && !halted {
            halt(tx,"Paper market data gap while an open position exists; exit simulation cannot be trusted",t).await?;
        }
        if candle.timestamp != last + 60 {
            sqlx::query("UPDATE paper_intents SET status='EXPIRED',reason='Missing immediately following bar',processed_at=? WHERE symbol=? AND status='PENDING'")
                .bind(t).bind(&candle.symbol).execute(&mut **tx).await?;
        }
    }
    sqlx::query("INSERT INTO paper_feed_cursor(symbol,last_timestamp) VALUES (?,?) ON CONFLICT(symbol) DO UPDATE SET last_timestamp=excluded.last_timestamp")
        .bind(&candle.symbol).bind(candle.timestamp).execute(&mut **tx).await?;
    let is_halted: i64 =
        sqlx::query_scalar("SELECT halted,execution_mode FROM paper_sim_account WHERE id=1")
            .fetch_one(&mut **tx)
            .await?;
    if is_halted != 0 {
        return Ok(());
    }

    let spec=sqlx::query("SELECT symbol,point_size,tick_size,tick_value_per_lot,min_lot,max_lot,lot_step,margin_per_lot FROM paper_symbol_specs WHERE symbol=?")
        .bind(&candle.symbol).fetch_optional(&mut **tx).await?.map(|r|read_spec(&r));
    if (active_symbol > 0) && (spec.is_none() || candle.spread_points.is_none()) {
        halt(
            tx,
            "Cannot simulate exits without symbol specifications and candle spread",
            t,
        )
        .await?;
        return Ok(());
    }
    let spread = match (&spec, candle.spread_points) {
        (Some(s), Some(p)) if p >= 0.0 && p.is_finite() => Some(p * s.point_size),
        _ => None,
    };
    if let Some(p) = candle.spread_points {
        // Mark the current symbol in the same transaction as the audited bar.
        sqlx::query("INSERT INTO paper_marks(symbol,bid_close,spread_points,event_timestamp) VALUES (?,?,?,?) ON CONFLICT(symbol) DO UPDATE SET bid_close=excluded.bid_close,spread_points=excluded.spread_points,event_timestamp=excluded.event_timestamp")
            .bind(&candle.symbol).bind(candle.close).bind(p).bind(candle.timestamp)
            .execute(&mut **tx).await?;
    }

    // Intents are actionable only on the immediately NEXT bar, using its OPEN.
    let pending=sqlx::query("SELECT idempotency_key,side,signal_atr,signal_candle_time FROM paper_intents WHERE symbol=? AND status='PENDING' ORDER BY created_at ASC")
        .bind(&candle.symbol).fetch_all(&mut **tx).await?;
    for p in pending {
        let key: String = p.get("idempotency_key");
        let signal_ts: i64 = p.get("signal_candle_time");
        if candle.timestamp <= signal_ts {
            continue;
        }
        let mut reason: Option<String> = None;
        let mut filled_trade: Option<i64> = None;
        if candle.timestamp != signal_ts + 60 {
            reason = Some("Signal missed next completed bar".into());
        } else if !enabled {
            reason = Some("Paper engine is paused".into());
        } else if spec.is_none() || spread.is_none() {
            reason = Some("No simulated symbol specification or verified candle spread".into());
        } else {
            let Some(s) = spec.as_ref() else {
                return Err(ApiError::invalid("Missing paper specification"));
            };
            let side = side_from_db(&p.get::<String, _>("side"));
            let atr: f64 = p.get("signal_atr");
            let (Some(side), Some(sp)) = (side, spread) else {
                return Err(ApiError::invalid("Corrupted paper intent"));
            };
            let open_positions: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM paper_trades WHERE status='OPEN'")
                    .fetch_one(&mut **tx)
                    .await?;
            let symbol_positions: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM paper_trades WHERE symbol=? AND status='OPEN'",
            )
            .bind(&candle.symbol)
            .fetch_one(&mut **tx)
            .await?;
            if symbol_positions > 0 || open_positions >= account.get::<i64, _>("max_positions") {
                reason = Some("Paper position limit reached".into());
            } else {
                let used_risk: f64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(risk_money),0.0) FROM paper_trades WHERE status='OPEN'",
                )
                .fetch_one(&mut **tx)
                .await?;
                let used_margin: f64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(reserved_margin),0.0) FROM paper_trades WHERE status='OPEN'",
                )
                .fetch_one(&mut **tx)
                .await?;
                // Conservatively include all floating LOSSES, never credit floating
                // gains for additional risk budget. Reject entries on missing or
                // stale market marks from any other open symbol.
                let open_marks=sqlx::query("SELECT p.side,p.entry,p.lots,s.tick_size,s.tick_value_per_lot,s.point_size,m.bid_close,m.spread_points,m.event_timestamp FROM paper_trades p JOIN paper_symbol_specs s ON s.symbol=p.symbol LEFT JOIN paper_marks m ON m.symbol=p.symbol WHERE p.status='OPEN'")
                    .fetch_all(&mut **tx).await?;
                let mut equity = balance;
                let mut marks_valid = true;
                for mark in open_marks {
                    let bid: Option<f64> = mark.get("bid_close");
                    let spread_points: Option<f64> = mark.get("spread_points");
                    let marked_at: Option<i64> = mark.get("event_timestamp");
                    let (Some(bid), Some(points), Some(marked_at)) =
                        (bid, spread_points, marked_at)
                    else {
                        marks_valid = false;
                        break;
                    };
                    if (candle.timestamp - marked_at).abs() > 180 {
                        marks_valid = false;
                        break;
                    }
                    let entry: f64 = mark.get("entry");
                    let lots: f64 = mark.get("lots");
                    let tick_size: f64 = mark.get("tick_size");
                    let tick_value: f64 = mark.get("tick_value_per_lot");
                    let point_size: f64 = mark.get("point_size");
                    let mark_exit = if mark.get::<String, _>("side") == "BUY" {
                        bid
                    } else {
                        bid + points * point_size
                    };
                    let direction = if mark.get::<String, _>("side") == "BUY" {
                        1.0
                    } else {
                        -1.0
                    };
                    let floating = (mark_exit - entry) * direction / tick_size * tick_value * lots;
                    if !floating.is_finite() {
                        marks_valid = false;
                        break;
                    }
                    equity += floating.min(0.0);
                }
                if !marks_valid || equity <= 0.0 {
                    reason =
                        Some("Stale, missing or exhausted portfolio paper equity/marks".into());
                } else {
                    let entry = if side == Side::Buy {
                        candle.open + sp
                    } else {
                        candle.open
                    };
                    let distance = (1.5 * atr).max(s.tick_size * 2.0);
                    let target_dist = distance * 2.4;
                    let (stop, target) = if side == Side::Buy {
                        (entry - distance, entry + target_dist)
                    } else {
                        (entry + distance, entry - target_dist)
                    };
                    let proposal = OrderProposal {
                        idempotency_key: key.clone(),
                        symbol: candle.symbol.clone(),
                        side,
                        entry,
                        stop,
                        target,
                        spread_points: candle.spread_points.unwrap_or(0.0),
                    };
                    let paper_account = AccountSnapshot {
                        equity,
                        free_margin: (equity - used_margin).max(0.0),
                        current_open_risk: used_risk,
                        fresh: true,
                    };
                    let risk = check_risk(
                        &proposal,
                        s,
                        &paper_account,
                        account.get("risk_percent"),
                        account.get("max_open_risk_percent"),
                        account.get("min_net_rr"),
                    );
                    if risk.approved {
                        let side_text = if side == Side::Buy { "BUY" } else { "SELL" };
                        let margin = risk.lots * s.margin_per_lot;
                        let id=sqlx::query("INSERT INTO paper_trades(idempotency_key,symbol,side,lots,entry,stop,target,status,opened_at,reason,risk_money,reserved_margin,entry_bar_timestamp,source_decision_key) VALUES (?,?,?,?,?,?,?,'OPEN',?,?,?,?,?,?)")
                        .bind(&key).bind(&candle.symbol).bind(side_text).bind(risk.lots).bind(entry)
                        .bind(stop).bind(target).bind(t).bind("Next-bar paper fill at modeled bid/ask open")
                        .bind(risk.estimated_max_loss).bind(margin).bind(candle.timestamp).bind(&key)
                        .execute(&mut **tx).await?.last_insert_rowid();
                        filled_trade = Some(id);
                        event(tx,Some(&key),Some(id),"PAPER_OPEN",json!({"entry":entry,"stop":stop,"target":target,
                        "lots":risk.lots,"estimated_risk":risk.estimated_max_loss,"source":"SIMULATED_OHLC"}),t).await?;
                    } else {
                        reason = Some(risk.reason);
                    }
                } // end portfolio-equity/mark validity gate
            }
        }
        if filled_trade.is_some() {
            sqlx::query("UPDATE paper_intents SET status='FILLED',reason='PAPER_ONLY',processed_at=? WHERE idempotency_key=?")
                .bind(t).bind(&key).execute(&mut **tx).await?;
        } else {
            let msg = reason.unwrap_or_else(|| "Not eligible for simulation".into());
            sqlx::query("UPDATE paper_intents SET status='REJECTED',reason=?,processed_at=? WHERE idempotency_key=?")
                .bind(&msg).bind(t).bind(&key).execute(&mut **tx).await?;
            event(
                tx,
                Some(&key),
                None,
                "PAPER_REJECTED",
                json!({"reason":msg}),
                t,
            )
            .await?;
        }
    }

    // Evaluate all open paper positions using bid OHLC and a conservative
    // adverse-first resolution. Includes positions opened at this bar's open.
    if let (Some(s), Some(sp)) = (spec.as_ref(), spread) {
        let open=sqlx::query("SELECT id,idempotency_key,side,lots,entry,stop,target FROM paper_trades WHERE symbol=? AND status='OPEN'")
            .bind(&candle.symbol).fetch_all(&mut **tx).await?;
        for pos in open {
            let id: i64 = pos.get("id");
            let key: String = pos.get("idempotency_key");
            let Some(side) = side_from_db(&pos.get::<String, _>("side")) else {
                return Err(ApiError::invalid("Corrupted paper side"));
            };
            let entry: f64 = pos.get("entry");
            let lots: f64 = pos.get("lots");
            let stop: f64 = pos.get("stop");
            let target: f64 = pos.get("target");
            if let Some((exit, why)) = calculate_exit(side, entry, stop, target, candle, sp) {
                let direction = if side == Side::Buy { 1.0 } else { -1.0 };
                let pnl = (exit - entry) * direction / s.tick_size * s.tick_value_per_lot * lots;
                if !pnl.is_finite() {
                    return Err(ApiError::invalid("Non-finite paper PnL"));
                }
                sqlx::query("UPDATE paper_trades SET status='CLOSED',pnl=?,closed_at=?,exit_bar_timestamp=?,exit_reason=? WHERE id=? AND status='OPEN'")
                    .bind(pnl).bind(t).bind(candle.timestamp).bind(why).bind(id)
                    .execute(&mut **tx).await?;
                balance += pnl;
                sqlx::query("UPDATE paper_sim_account SET balance=?,updated_at=? WHERE id=1")
                    .bind(balance)
                    .bind(t)
                    .execute(&mut **tx)
                    .await?;
                event(
                    tx,
                    Some(&key),
                    Some(id),
                    "PAPER_CLOSE",
                    json!({"exit":exit,"pnl":pnl,"reason":why}),
                    t,
                )
                .await?;
                if balance <= 0.0 {
                    halt(tx, "Paper equity exhausted", t).await?;
                    return Ok(());
                }
            }
        }
    }

    // No new paper signals when paused. Closing existing paper positions remains enabled.
    if !enabled || assessment.action == Side::Hold {
        return Ok(());
    }
    let Some(f) = assessment.features.as_ref() else {
        return Ok(());
    };
    if !f.atr_14.is_finite() || f.atr_14 <= 0.0 || spec.is_none() || spread.is_none() {
        return Ok(());
    }
    let symbol_busy:i64=sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM paper_trades WHERE symbol=? AND status='OPEN') + (SELECT COUNT(*) FROM paper_intents WHERE symbol=? AND status='PENDING')")
        .bind(&candle.symbol).bind(&candle.symbol).fetch_one(&mut **tx).await?;
    if symbol_busy > 0 {
        return Ok(());
    }
    let side = if assessment.action == Side::Buy {
        "BUY"
    } else {
        "SELL"
    };
    sqlx::query("INSERT OR IGNORE INTO paper_intents(idempotency_key,symbol,signal_candle_time,side,signal_atr,status,created_at) VALUES (?,?,?,?,?,'PENDING',?)")
        .bind(decision_key).bind(&candle.symbol).bind(candle.timestamp).bind(side).bind(f.atr_14).bind(t)
        .execute(&mut **tx).await?;
    event(
        tx,
        Some(decision_key),
        None,
        "PAPER_SIGNAL_QUEUED",
        json!({"side":side,"not_before_candle":candle.timestamp+60}),
        t,
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bar() -> Candle {
        Candle {
            symbol: "EURUSD".into(),
            timeframe: "M1".into(),
            timestamp: 1_700_000_040,
            open: 1.1000,
            high: 1.1040,
            low: 1.0960,
            close: 1.1010,
            tick_volume: 10,
            spread_points: Some(2.0),
        }
    }
    #[test]
    fn both_stop_and_target_hit_means_stop() {
        let b = bar();
        assert_eq!(
            calculate_exit(Side::Buy, 1.1000, 1.0990, 1.1030, &b, 0.0002),
            Some((1.0990, "STOP"))
        );
    }
    #[test]
    fn sell_stop_uses_ask_not_bid() {
        let b = bar();
        assert_eq!(
            calculate_exit(Side::Sell, 1.1000, 1.1020, 1.0970, &b, 0.0002),
            Some((1.1020, "STOP"))
        );
    }
    #[test]
    fn bad_gap_worsens_fill() {
        let mut b = bar();
        b.open = 1.0950;
        b.low = 1.0940;
        b.high = 1.1000;
        assert_eq!(
            calculate_exit(Side::Buy, 1.1000, 1.0990, 1.1030, &b, 0.0002),
            Some((1.0950, "STOP_GAP"))
        );
    }
    async fn test_db() -> sqlx::SqlitePool {
        let _ = tracing_subscriber::fmt().with_test_writer().try_init();
        use sqlx::sqlite::SqlitePoolOptions;
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        sqlx::query("INSERT INTO paper_sim_account(id,initial_equity,balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at) VALUES (1,1000,1000,1,0,0.5,2,1.5,3,100)")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO paper_symbol_specs(symbol,point_size,tick_size,tick_value_per_lot,min_lot,max_lot,lot_step,margin_per_lot,updated_at) VALUES ('EURUSD',0.00001,0.00001,1.0,0.01,10.0,0.01,100.0,100)")
            .execute(&pool).await.unwrap();
        pool
    }
    fn buy_signal(c: &Candle) -> Assessment {
        Assessment {
            symbol: c.symbol.clone(),
            timeframe: "M1".into(),
            candle_timestamp: c.timestamp,
            strategy_version: "test".into(),
            playbook_version: "test".into(),
            action: Side::Buy,
            quant_score: 90.0,
            regime: "TREND_UP".into(),
            reason: "Synthetic unit test".into(),
            features: Some(snail_core::Features {
                ema_5: 1.1,
                ema_15: 1.09,
                ema_50: 1.08,
                ema_5_previous: 1.09,
                ema_15_previous: 1.09,
                rsi_14: 60.0,
                atr_14: 0.001,
                adx_14: 30.0,
            }),
            broker_execution_authorized: false,
        }
    }
    async fn bar_once(pool: &sqlx::SqlitePool, c: &Candle, a: &Assessment, key: &str) {
        let mut tx = pool.begin().await.unwrap();
        on_closed_bar(&mut tx, c, a, key, 100).await.unwrap();
        tx.commit().await.unwrap();
    }
    #[tokio::test]
    async fn next_bar_paper_fill_then_stop_first() {
        let pool = test_db().await;
        let c1 = bar();
        let a = buy_signal(&c1);
        bar_once(&pool, &c1, &a, "sig-1").await;
        let queued: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM paper_intents WHERE status='PENDING'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(queued, 1);
        let never_opened: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM paper_trades")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(never_opened, 0);
        let mut c2 = c1.clone();
        c2.timestamp += 60;
        c2.open = 1.1000;
        c2.high = 1.1004;
        c2.low = 1.0996;
        c2.close = 1.1000;
        let mut hold = buy_signal(&c2);
        hold.action = Side::Hold;
        bar_once(&pool, &c2, &hold, "sig-2").await;
        let open: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM paper_trades WHERE status='OPEN'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(open, 1);
        let mut c3 = c2.clone();
        c3.timestamp += 60;
        c3.high = 1.105;
        c3.low = 1.097;
        c3.close = 1.1;
        bar_once(&pool, &c3, &hold, "sig-3").await;
        let status = sqlx::query("SELECT status,pnl,exit_reason FROM paper_trades LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(status.get::<String, _>("status"), "CLOSED");
        assert_eq!(status.get::<String, _>("exit_reason"), "STOP");
        assert!(status.get::<f64, _>("pnl") < 0.0);
    }
    #[tokio::test]
    async fn active_trade_with_missing_bar_halts_paper_engine() {
        let pool = test_db().await;
        let c1 = bar();
        let a = buy_signal(&c1);
        bar_once(&pool, &c1, &a, "gap-1").await;
        let mut c2 = c1.clone();
        c2.timestamp += 60;
        c2.open = 1.1;
        c2.high = 1.1004;
        c2.low = 1.0996;
        c2.close = 1.1;
        let mut hold = buy_signal(&c2);
        hold.action = Side::Hold;
        bar_once(&pool, &c2, &hold, "gap-2").await;
        let mut c3 = c2.clone();
        c3.timestamp += 120;
        bar_once(&pool, &c3, &hold, "gap-3").await;
        let halted: i64 =
            sqlx::query_scalar("SELECT halted,execution_mode FROM paper_sim_account WHERE id=1")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(halted, 1);
    }
}

// --- v0.5 strictly forward quote paper mode, never broker orders ---
fn near(a: f64, b: f64, tolerance: f64) -> bool {
    a.is_finite() && b.is_finite() && (a - b).abs() <= a.abs().max(b.abs()).max(1e-10) * tolerance
}
fn same_contract(a: &SymbolSpec, b: &SymbolSpec) -> bool {
    a.symbol == b.symbol
        && near(a.point_size, b.point_size, 1e-6)
        && near(a.tick_size, b.tick_size, 1e-6)
        && near(a.min_lot, b.min_lot, 1e-6)
        && near(a.max_lot, b.max_lot, 1e-6)
        && near(a.lot_step, b.lot_step, 1e-6)
        && near(a.tick_value_per_lot, b.tick_value_per_lot, 0.01)
        && near(a.margin_per_lot, b.margin_per_lot, 0.10)
}

use crate::telemetry::QuoteTick;

async fn queue_forward_intent(
    tx: &mut Transaction<'_, Sqlite>,
    candle: &Candle,
    assessment: &Assessment,
    key: &str,
    server_time: i64,
) -> Result<(), ApiError> {
    let row = sqlx::query("SELECT enabled,halted FROM paper_sim_account WHERE id=1")
        .fetch_optional(&mut **tx)
        .await?;
    let Some(row) = row else {
        return Ok(());
    };
    if row.get::<i64, _>("enabled") == 0
        || row.get::<i64, _>("halted") != 0
        || assessment.action == Side::Hold
    {
        return Ok(());
    }
    if let Some(code) =
        crate::autonomy::entry_blocker(tx, chrono::Utc::now().timestamp_millis()).await?
    {
        halt(tx, code, server_time).await?;
        return Ok(());
    }
    let Some(features) = assessment.features.as_ref() else {
        return Ok(());
    };
    if !features.atr_14.is_finite() || features.atr_14 <= 0.0 {
        return Ok(());
    }
    let symbol_busy:i64=sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM paper_trades WHERE symbol=? AND status='OPEN') + (SELECT COUNT(*) FROM paper_intents WHERE symbol=? AND status='PENDING')")
        .bind(&candle.symbol).bind(&candle.symbol).fetch_one(&mut **tx).await?;
    if symbol_busy > 0 {
        return Ok(());
    }
    let side = if assessment.action == Side::Buy {
        "BUY"
    } else {
        "SELL"
    };
    // This decision is not executable until a NEW quote is RECEIVED afterwards.
    let queued=sqlx::query("INSERT OR IGNORE INTO paper_intents(idempotency_key,symbol,signal_candle_time,side,signal_atr,status,created_at,created_at_ms) VALUES (?,?,?,?,?,'PENDING',?,?)")
        .bind(key).bind(&candle.symbol).bind(candle.timestamp).bind(side)
        .bind(features.atr_14).bind(server_time).bind(chrono::Utc::now().timestamp_millis())
        .execute(&mut **tx).await?;
    if queued.rows_affected() == 1 {
        event(
            tx,
            Some(key),
            None,
            "FORWARD_SIGNAL_QUEUED",
            json!({"side":side,"source":"AUDITED_M1","requires":"FRESH_SUBSEQUENT_BID_ASK"}),
            server_time,
        )
        .await?;
    }
    Ok(())
}

/// Processes one newly received quote, atomically with quote persistence.
/// It never contacts MetaTrader or sends orders. Once a paper position exists,
/// exits are evaluated even while new entries are disabled or halted.
#[allow(clippy::too_many_arguments)] // Explicit event/receipt clocks and freshness limits are independently testable.
pub async fn on_forward_quote(
    tx: &mut Transaction<'_, Sqlite>,
    q: &QuoteTick,
    received_ms: i64,
    tick_id: i64,
    previous_event_ms: Option<i64>,
    max_quote_age_ms: i64,
    max_gap_ms: i64,
    max_broker_age_ms: i64,
) -> Result<bool, ApiError> {
    let account=sqlx::query("SELECT initial_equity,balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,execution_mode,peak_equity,max_drawdown_percent,broker_login,broker_server,broker_currency,execution_policy_json FROM paper_sim_account WHERE id=1")
        .fetch_optional(&mut **tx).await?;
    let Some(account) = account else {
        return Ok(false);
    };
    if account.get::<String, _>("execution_mode") != "FORWARD_TICK" {
        return Ok(false);
    }
    let policy: ExecutionPolicy =
        serde_json::from_str(&account.get::<String, _>("execution_policy_json"))?;
    if !policy.valid() {
        return Err(ApiError::invalid("Invalid stored execution policy"));
    }
    let t = received_ms / 1000;
    let mut changed = false;
    let mut balance = account.get::<f64, _>("balance");
    let mut halted = account.get::<i64, _>("halted") != 0;
    if previous_event_ms
        .is_some_and(|previous| q.event_time_ms.saturating_sub(previous) > max_gap_ms)
        && !halted
    {
        let active: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM paper_trades WHERE symbol=? AND status='OPEN'",
        )
        .bind(&q.symbol)
        .fetch_one(&mut **tx)
        .await?;
        if active > 0
            && !crate::supervisor::scheduled_gap(
                tx,
                &q.symbol,
                previous_event_ms.unwrap_or(q.event_time_ms),
                q.event_time_ms,
            )
            .await?
        {
            halt(
                tx,
                "Quote data gap while open forward paper position exists",
                t,
            )
            .await?;
            halted = true;
        }
    }
    let spec_row=sqlx::query("SELECT symbol,point_size,tick_size,tick_value_per_lot,min_lot,max_lot,lot_step,margin_per_lot FROM paper_symbol_specs WHERE symbol=?")
        .bind(&q.symbol).fetch_optional(&mut **tx).await?;
    // Configure paper symbol specs deliberately; do not silently derive a
    // simulatable financial instrument from prices alone.
    let spec = spec_row.as_ref().map(read_spec);
    let open=sqlx::query("SELECT id,idempotency_key,side,lots,entry,stop,target,opened_at_ms,execution_policy_json FROM paper_trades WHERE symbol=? AND status='OPEN' ORDER BY id")
        .bind(&q.symbol).fetch_all(&mut **tx).await?;
    let mut closed_this_tick = false;
    for pos in open {
        let Some(s) = spec.as_ref() else {
            if !halted {
                halt(
                    tx,
                    "Missing paper symbol specification for an open quote position",
                    t,
                )
                .await?;
                halted = true;
            }
            break;
        };
        let side = side_from_db(&pos.get::<String, _>("side"));
        let Some(side) = side else {
            return Err(ApiError::invalid("Corrupt paper position side"));
        };
        let stop: f64 = pos.get("stop");
        let target: f64 = pos.get("target");
        let position_policy: ExecutionPolicy =
            serde_json::from_str(&pos.get::<String, _>("execution_policy_json"))?;
        let opened_ms = pos
            .get::<Option<i64>, _>("opened_at_ms")
            .unwrap_or(received_ms);
        let mark = execution::exit_price(side, q.bid, q.ask, s, &position_policy);
        let trigger = if side == Side::Buy { q.bid } else { q.ask };
        let exit_reason = match side {
            Side::Buy if trigger <= stop => Some("STOP_QUOTE"),
            Side::Buy if trigger >= target => Some("TARGET_QUOTE"),
            Side::Sell if trigger >= stop => Some("STOP_QUOTE"),
            Side::Sell if trigger <= target => Some("TARGET_QUOTE"),
            _ if position_policy.max_holding_ms > 0
                && received_ms - opened_ms >= position_policy.max_holding_ms =>
            {
                Some("TIME_EXIT")
            }
            _ => None,
        };
        if let Some(why) = exit_reason {
            let entry: f64 = pos.get("entry");
            let lots: f64 = pos.get("lots");
            let pnl = execution::net_pnl(
                side,
                entry,
                mark,
                lots,
                received_ms - opened_ms,
                s,
                &position_policy,
            );
            let fees = position_policy.fees(lots, received_ms - opened_ms);
            if !pnl.is_finite() {
                return Err(ApiError::invalid("Non-finite forward paper PnL"));
            }
            let id: i64 = pos.get("id");
            let key: String = pos.get("idempotency_key");
            sqlx::query("UPDATE paper_trades SET status='CLOSED',pnl=?,closed_at=?,closed_at_ms=?,exit_reason=?,exit_source='FORWARD_QUOTE',exit_price=?,fees=? WHERE id=? AND status='OPEN'")
                .bind(pnl).bind(t).bind(received_ms).bind(why).bind(mark).bind(fees).bind(id)
                .execute(&mut **tx).await?;
            balance += pnl;
            sqlx::query("UPDATE paper_sim_account SET balance=?,updated_at=? WHERE id=1")
                .bind(balance)
                .bind(t)
                .execute(&mut **tx)
                .await?;
            event(tx,Some(&key),Some(id),"FORWARD_PAPER_CLOSE",json!({"price":mark,"pnl":pnl,"reason":why,"source_tick_id":tick_id,"source":"RECEIVED_BID_ASK_MODELED_COSTS"}),t).await?;
            changed = true;
            closed_this_tick = true;
        }
    }
    // Continuous portfolio mark-to-market with actual received bid/ask sides. Missing
    // quotes or out-of-date quote/spec values block NEW entries and may halt.
    let rows=sqlx::query("SELECT p.symbol,p.side,p.entry,p.lots,p.risk_money,p.reserved_margin,p.opened_at_ms,p.execution_policy_json,s.tick_size,s.tick_value_per_lot,q.bid,q.ask,q.received_at_ms FROM paper_trades p JOIN paper_symbol_specs s ON p.symbol=s.symbol LEFT JOIN bridge_quote_latest q ON p.symbol=q.symbol WHERE p.status='OPEN'")
        .fetch_all(&mut **tx).await?;
    let mut equity = balance;
    let mut reserved_margin = 0.0;
    let mut used_risk = 0.0;
    let mut marks_valid = true;
    for r in &rows {
        let bid: Option<f64> = r.get("bid");
        let ask: Option<f64> = r.get("ask");
        let mark_ms: Option<i64> = r.get("received_at_ms");
        let (Some(bid), Some(ask), Some(mark_ms)) = (bid, ask, mark_ms) else {
            marks_valid = false;
            break;
        };
        if received_ms.saturating_sub(mark_ms) > max_quote_age_ms || mark_ms > received_ms {
            marks_valid = false;
            break;
        }
        let direction = if r.get::<String, _>("side") == "BUY" {
            1.0
        } else {
            -1.0
        };
        let mark = if direction > 0.0 { bid } else { ask };
        let floating = (mark - r.get::<f64, _>("entry")) * direction / r.get::<f64, _>("tick_size")
            * r.get::<f64, _>("tick_value_per_lot")
            * r.get::<f64, _>("lots");
        if !floating.is_finite() {
            marks_valid = false;
            break;
        }
        let position_policy: ExecutionPolicy =
            serde_json::from_str(&r.get::<String, _>("execution_policy_json"))?;
        let lots = r.get::<f64, _>("lots");
        let elapsed = received_ms
            - r.get::<Option<i64>, _>("opened_at_ms")
                .unwrap_or(received_ms);
        equity += floating
            - position_policy.fees(lots, elapsed)
            - position_policy.adverse_slippage_ticks * r.get::<f64, _>("tick_value_per_lot") * lots;
        reserved_margin += r.get::<Option<f64>, _>("reserved_margin").unwrap_or(0.0);
        if r.get::<Option<f64>, _>("risk_money").is_none() {
            marks_valid = false;
        }
        used_risk += r.get::<Option<f64>, _>("risk_money").unwrap_or(0.0);
    }
    if equity <= 0.0 && !halted {
        halt(tx, "Forward paper equity exhausted", t).await?;
        halted = true;
    }
    let peak = account
        .get::<Option<f64>, _>("peak_equity")
        .unwrap_or(account.get::<f64, _>("initial_equity"))
        .max(if marks_valid { equity } else { 0.0 })
        .max(account.get::<f64, _>("initial_equity"));
    sqlx::query("UPDATE paper_sim_account SET peak_equity=? WHERE id=1")
        .bind(peak)
        .execute(&mut **tx)
        .await?;
    if marks_valid
        && peak > 0.0
        && (peak - equity) / peak * 100.0 >= account.get::<f64, _>("max_drawdown_percent")
        && !halted
    {
        halt(tx, "Forward paper peak-equity drawdown circuit breaker", t).await?;
        halted = true;
    }
    sqlx::query("INSERT INTO paper_valuations(received_at_ms,balance,equity,marks_valid,reserved_margin,open_risk,peak_equity,drawdown_percent) VALUES (?,?,?,?,?,?,?,?)")
        .bind(received_ms).bind(balance).bind(if marks_valid{Some(equity)}else{None}).bind(marks_valid as i64)
        .bind(reserved_margin).bind(used_risk).bind(peak).bind(if marks_valid{Some((peak-equity).max(0.0)/peak*100.0)}else{None})
        .execute(&mut **tx).await?;
    if !halted && crate::supervisor::enforce_losses(tx, equity, marks_valid, received_ms).await? {
        halted = true;
    }
    if account.get::<i64, _>("enabled") == 1 {
        if let Some(code) = crate::autonomy::entry_blocker(tx, received_ms).await? {
            halt(tx, code, t).await?;
            halted = true;
        }
    }
    // Never fill an entry with an unknown mark, stale broker snapshot, or when
    // this very quote was needed to exit an existing position.
    let pending=sqlx::query("SELECT idempotency_key,side,signal_atr,signal_candle_time,created_at_ms FROM paper_intents WHERE symbol=? AND status='PENDING' ORDER BY created_at_ms,idempotency_key")
        .bind(&q.symbol).fetch_all(&mut **tx).await?;
    for p in pending {
        let key: String = p.get("idempotency_key");
        let created: Option<i64> = p.get("created_at_ms");
        let signal_time: i64 = p.get("signal_candle_time");
        let mut reject: Option<String> = None;
        if created.is_none() {
            reject = Some("Legacy bar-replay intent cannot use forward quotes".into());
        } else if received_ms.saturating_sub(created.unwrap_or(0)) > 15000 {
            reject = Some("Forward quote arrived after 15-second intent validity".into());
        } else if received_ms
            <= created
                .unwrap_or(i64::MAX)
                .saturating_add(policy.latency_ms)
            || q.event_time_ms
                <= created
                    .unwrap_or(i64::MAX)
                    .saturating_add(policy.latency_ms)
            || q.event_time_ms < (signal_time + 60) * 1000
        {
            // Waiting for a truly subsequent market event; do not consume intent.
            continue;
        } else if closed_this_tick
            || !marks_valid
            || halted
            || account.get::<i64, _>("enabled") == 0
        {
            reject = Some("Paper paused/halted, marks stale, or same-quote exit".into());
        } else if spec.is_none() {
            reject = Some("Paper symbol not configured".into());
        }
        let open_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM paper_trades WHERE status='OPEN'")
                .fetch_one(&mut **tx)
                .await?;
        let symbol_open: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM paper_trades WHERE status='OPEN' AND symbol=?",
        )
        .bind(&q.symbol)
        .fetch_one(&mut **tx)
        .await?;
        if symbol_open > 0 || open_count >= account.get::<i64, _>("max_positions") {
            reject = Some("Position limit reached".into());
        }
        // Terminal telemetry must be fresh, connected, and include this symbol.
        let broker=sqlx::query("SELECT id,received_at_ms,connected,trade_allowed,equity,free_margin,margin,margin_level,account_login,server,currency FROM broker_account_snapshots ORDER BY id DESC LIMIT 1")
            .fetch_optional(&mut **tx).await?;
        let mut broker_spec = None;
        if reject.is_none() {
            if let Some(b) = broker.as_ref() {
                let age = received_ms.saturating_sub(b.get::<i64, _>("received_at_ms"));
                let healthy = age >= 0
                    && age <= max_broker_age_ms
                    && b.get::<i64, _>("connected") != 0
                    && b.get::<i64, _>("trade_allowed") != 0
                    && b.get::<f64, _>("equity") > 0.0
                    && b.get::<f64, _>("free_margin") > 0.0
                    && (b.get::<f64, _>("margin") == 0.0
                        || b.get::<f64, _>("margin_level") >= 120.0);
                if healthy {
                    broker_spec=sqlx::query("SELECT symbol,point_size,tick_size,tick_value_per_lot,min_lot,max_lot,lot_step,margin_per_lot FROM broker_symbol_snapshots WHERE snapshot_id=? AND symbol=?")
                        .bind(b.get::<i64,_>("id")).bind(&q.symbol).fetch_optional(&mut **tx).await?;
                }
            }
            if broker_spec.is_none() {
                reject = Some("Missing/stale MT5 terminal account or symbol specification".into());
            }
        }
        let nopen = rows.len() as i64;
        let nsym = rows
            .iter()
            .filter(|r| r.get::<String, _>("symbol") == q.symbol)
            .count();
        if reject.is_none() && (nopen >= account.get::<i64, _>("max_positions") || nsym > 0) {
            reject = Some("Paper portfolio capacity/symbol position limit".into());
        }
        if reject.is_none() {
            let Some(side) = side_from_db(&p.get::<String, _>("side")) else {
                return Err(ApiError::invalid("Corrupt forward paper intent side"));
            };
            let broker_spec = broker_spec
                .as_ref()
                .expect("verified terminal-spec query checked");
            let s = read_spec(broker_spec);
            let broker_account = broker.as_ref().expect("present account query checked");
            let login: String = broker_account.get("account_login");
            let server: String = broker_account.get("server");
            let currency: String = broker_account.get("currency");
            if let Some(bound_login) = account.get::<Option<String>, _>("broker_login") {
                if bound_login != login
                    || account.get::<Option<String>, _>("broker_server").as_deref()
                        != Some(server.as_str())
                    || account
                        .get::<Option<String>, _>("broker_currency")
                        .as_deref()
                        != Some(currency.as_str())
                {
                    reject = Some(
                        "MT5 account identity/currency changed; manual paper review required"
                            .into(),
                    );
                }
            }
            if !same_contract(spec.as_ref().expect("configured paper spec checked"), &s) {
                reject = Some(
                    "Paper contract specifications diverge from fresh MT5 terminal metadata".into(),
                );
            }
            let atr: f64 = p.get("signal_atr");
            let price = execution::entry_price(side, q.bid, q.ask, &s, &policy);
            if q.ask - q.bid > atr * 0.25 {
                reject = Some("Current spread exceeds 25% of signal ATR".into());
            }
            let (stop, target) = execution::levels(side, price, atr, &s, &policy);
            let proposal = OrderProposal {
                idempotency_key: key.clone(),
                symbol: q.symbol.clone(),
                side,
                entry: price,
                stop,
                target,
                spread_points: (q.ask - q.bid) / s.point_size,
            };
            let snap = AccountSnapshot {
                equity,
                free_margin: (equity - reserved_margin).max(0.0),
                current_open_risk: used_risk,
                fresh: marks_valid,
            };
            let result = execution::risk_with_costs(
                &proposal,
                &s,
                &snap,
                account.get("risk_percent"),
                account.get("max_open_risk_percent"),
                account.get("min_net_rr"),
                &policy,
            );
            if reject.is_none() {
                match crate::supervisor::entry_capacity(
                    tx,
                    &q.symbol,
                    atr,
                    q.ask - q.bid,
                    received_ms,
                    equity,
                )
                .await?
                {
                    Err(e) => reject = Some(e),
                    Ok(cap) if result.estimated_max_loss > cap + 1e-8 => {
                        reject = Some("Risk group capacity".into())
                    }
                    _ => {}
                }
            }
            if result.approved && reject.is_none() {
                sqlx::query("UPDATE paper_sim_account SET broker_login=COALESCE(broker_login,?),broker_server=COALESCE(broker_server,?),broker_currency=COALESCE(broker_currency,?) WHERE id=1")
                    .bind(&login).bind(&server).bind(&currency).execute(&mut **tx).await?;
                let side_text = if side == Side::Buy { "BUY" } else { "SELL" };
                let id=sqlx::query("INSERT INTO paper_trades(idempotency_key,symbol,side,lots,entry,stop,target,status,opened_at,opened_at_ms,reason,risk_money,reserved_margin,source_decision_key,entry_source,execution_policy_json) VALUES (?,?,?,?,?,?,?,'OPEN',?,?,?,?,?,?,'FORWARD_QUOTE',?)")
                    .bind(&key).bind(&q.symbol).bind(side_text).bind(result.lots).bind(price)
                    .bind(stop).bind(target).bind(t).bind(received_ms)
                    .bind("Forward received quote under versioned execution policy")
                    .bind(result.estimated_max_loss).bind(result.lots*s.margin_per_lot).bind(&key).bind(serde_json::to_string(&policy)?)
                    .execute(&mut **tx).await?.last_insert_rowid();
                sqlx::query("UPDATE paper_intents SET status='FILLED',reason='FORWARD_QUOTE_PAPER',processed_at=? WHERE idempotency_key=?")
                    .bind(t).bind(&key).execute(&mut **tx).await?;
                event(
                    tx,
                    Some(&key),
                    Some(id),
                    "FORWARD_PAPER_OPEN",
                    json!({"entry":price,"lots":result.lots,
                    "stop":stop,"target":target,"risk_money":result.estimated_max_loss,
                    "source_tick_id":tick_id,"source":"RECEIVED_BID_ASK_MODELED_COSTS"}),
                    t,
                )
                .await?;
                let floating = execution::net_pnl(
                    side,
                    price,
                    execution::exit_price(side, q.bid, q.ask, &s, &policy),
                    result.lots,
                    0,
                    &s,
                    &policy,
                );
                equity += floating;
                reserved_margin += result.lots * s.margin_per_lot;
                used_risk += result.estimated_max_loss;
                sqlx::query("INSERT INTO paper_valuations(received_at_ms,balance,equity,marks_valid,reserved_margin,open_risk,peak_equity,drawdown_percent) VALUES(?,?,?,1,?,?,?,?)")
                    .bind(received_ms).bind(balance).bind(equity).bind(reserved_margin).bind(used_risk).bind(peak).bind((peak-equity).max(0.0)/peak*100.0).execute(&mut **tx).await?;
                if crate::supervisor::enforce_losses(tx, equity, true, received_ms).await? {
                    halted = true;
                }
                if equity <= 0.0
                    || (peak - equity) / peak * 100.0
                        >= account.get::<f64, _>("max_drawdown_percent")
                {
                    halt(tx, "Post-entry cost drawdown limit", t).await?;
                    halted = true;
                }
                changed = true;
            } else if reject.is_none() {
                reject = Some(result.reason);
            }
        }
        if let Some(reason) = reject {
            sqlx::query("UPDATE paper_intents SET status='REJECTED',reason=?,processed_at=? WHERE idempotency_key=?")
                .bind(&reason).bind(t).bind(&key).execute(&mut **tx).await?;
            event(
                tx,
                Some(&key),
                None,
                "FORWARD_PAPER_REJECTED",
                json!({"reason":reason}),
                t,
            )
            .await?;
            changed = true;
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod forward_tests {
    use super::*;
    use sqlx::{sqlite::SqlitePoolOptions, Row};
    async fn db() -> sqlx::SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        sqlx::query("INSERT INTO runtime_policy VALUES(1,?,1)")
            .bind(include_str!(
                "../../../examples/operating_policy.example.json"
            ))
            .execute(&pool)
            .await
            .unwrap();
        pool
    }
    async fn seed(pool: &sqlx::SqlitePool, broker_age: i64) {
        crate::autonomy::seed_watchdog(pool, 1_700_000_101_000).await;
        sqlx::query("INSERT INTO paper_sim_account(id,initial_equity,balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at,execution_mode,peak_equity,max_drawdown_percent) VALUES (1,1000,1000,1,0,0.5,2,1.5,3,1,'FORWARD_TICK',1000,5)")
            .execute(pool).await.unwrap();
        sqlx::query("INSERT INTO paper_symbol_specs(symbol,point_size,tick_size,tick_value_per_lot,min_lot,max_lot,lot_step,margin_per_lot,updated_at) VALUES ('EURUSD',0.00001,0.00001,1,0.01,10,0.01,100,1)")
            .execute(pool).await.unwrap();
        let broker_id=sqlx::query("INSERT INTO broker_account_snapshots(received_at_ms,terminal_time_ms,account_login,server,currency,balance,equity,margin,free_margin,margin_level,connected,trade_allowed) VALUES (?,?,'123','demo','USD',1000,1000,0,1000,0,1,1)")
            .bind(broker_age).bind(broker_age).execute(pool).await.unwrap().last_insert_rowid();
        sqlx::query("INSERT INTO broker_symbol_snapshots(snapshot_id,symbol,point_size,tick_size,tick_value_per_lot,min_lot,max_lot,lot_step,margin_per_lot) VALUES (?,'EURUSD',0.00001,0.00001,1,0.01,10,0.01,100)")
            .bind(broker_id).execute(pool).await.unwrap();
        sqlx::query("INSERT INTO paper_intents(idempotency_key,symbol,signal_candle_time,side,signal_atr,status,created_at,created_at_ms) VALUES ('signal1','EURUSD',1700000040,'BUY',0.001,'PENDING',1700000101,1700000101000)")
            .execute(pool).await.unwrap();
    }
    async fn tick(pool: &sqlx::SqlitePool, bid: f64, ask: f64, ts: i64) -> bool {
        let mut tx = pool.begin().await.unwrap();
        let id=sqlx::query("INSERT INTO bridge_ticks(symbol,event_time_ms,received_at_ms,bid,ask) VALUES ('EURUSD',?,?,?,?)")
            .bind(ts-100).bind(ts).bind(bid).bind(ask).execute(&mut *tx).await.unwrap().last_insert_rowid();
        sqlx::query("INSERT INTO bridge_quote_latest(symbol,tick_id,event_time_ms,received_at_ms,bid,ask) VALUES ('EURUSD',?,?,?,?,?) ON CONFLICT(symbol) DO UPDATE SET tick_id=excluded.tick_id,event_time_ms=excluded.event_time_ms,received_at_ms=excluded.received_at_ms,bid=excluded.bid,ask=excluded.ask")
            .bind(id).bind(ts-100).bind(ts).bind(bid).bind(ask).execute(&mut *tx).await.unwrap();
        let q = QuoteTick {
            symbol: "EURUSD".into(),
            event_time_ms: ts - 100,
            bid,
            ask,
        };
        let changed = on_forward_quote(&mut tx, &q, ts, id, None, 5000, 15000, 10000)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        changed
    }
    #[tokio::test]
    async fn global_stop_blocks_entries_but_keeps_exit_accounting() {
        let pool = db().await;
        seed(&pool, 1_700_000_101_500).await;
        tick(&pool, 1.1, 1.1002, 1_700_000_102_000).await;
        let mut tx = pool.begin().await.unwrap();
        crate::autonomy::latch(&mut tx, "Test global stop", 1_700_000_102_100)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        tick(&pool, 1.09, 1.0902, 1_700_000_103_000).await;
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT status FROM paper_trades")
                .fetch_one(&pool)
                .await
                .unwrap(),
            "CLOSED"
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT halted FROM autonomy_control")
                .fetch_one(&pool)
                .await
                .unwrap(),
            1
        );
    }
    #[tokio::test]
    async fn forward_fill_uses_quote_not_historical_bar_open() {
        let pool = db().await;
        seed(&pool, 1_700_000_101_500).await;
        assert!(tick(&pool, 1.1000, 1.1002, 1_700_000_102_000).await);
        let r = sqlx::query("SELECT status,entry,entry_source,opened_at_ms FROM paper_trades")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(r.get::<String, _>("status"), "OPEN");
        assert_eq!(r.get::<String, _>("entry_source"), "FORWARD_QUOTE");
        assert!((r.get::<f64, _>("entry") - 1.1002).abs() < 1e-9);
        assert_eq!(r.get::<i64, _>("opened_at_ms"), 1_700_000_102_000);
        let mark = sqlx::query("SELECT * FROM paper_valuations ORDER BY id DESC LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(mark.get::<f64, _>("equity") < 1000.0);
        assert!(mark.get::<f64, _>("reserved_margin") > 0.0);
        assert!(mark.get::<f64, _>("open_risk") > 0.0);
    }

    #[tokio::test]
    async fn multiple_intents_cannot_overfill_one_symbol() {
        let pool = db().await;
        seed(&pool, 1_700_000_101_500).await;
        sqlx::query("INSERT INTO paper_intents(idempotency_key,symbol,signal_candle_time,side,signal_atr,status,created_at,created_at_ms) VALUES ('signal2','EURUSD',1700000040,'BUY',0.001,'PENDING',1700000101,1700000101001)").execute(&pool).await.unwrap();
        tick(&pool, 1.1, 1.1002, 1_700_000_102_000).await;
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM paper_trades WHERE status='OPEN'")
                .fetch_one(&pool)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM paper_intents WHERE status='REJECTED'"
            )
            .fetch_one(&pool)
            .await
            .unwrap(),
            1
        );
    }
    #[tokio::test]
    async fn costs_and_latency_are_shared_and_cash_reconciles() {
        let pool = db().await;
        seed(&pool, 1_700_000_101_500).await;
        let policy = ExecutionPolicy {
            roundtrip_commission_per_lot: 7.0,
            adverse_slippage_ticks: 2.0,
            latency_ms: 2000,
            ..Default::default()
        };
        sqlx::query("UPDATE paper_sim_account SET execution_policy_json=?")
            .bind(serde_json::to_string(&policy).unwrap())
            .execute(&pool)
            .await
            .unwrap();
        assert!(!tick(&pool, 1.1, 1.1002, 1_700_000_102_000).await);
        assert!(tick(&pool, 1.1, 1.1002, 1_700_000_104_000).await);
        tick(&pool, 1.0970, 1.0972, 1_700_000_106_000).await;
        let r = sqlx::query("SELECT entry,exit_price,lots,pnl,fees FROM paper_trades")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!((r.get::<f64, _>("entry") - 1.10022).abs() < 1e-8);
        assert!((r.get::<f64, _>("exit_price") - 1.09698).abs() < 1e-8);
        assert!((r.get::<f64, _>("fees") - 7.0 * r.get::<f64, _>("lots")).abs() < 1e-8);
        let balance: f64 = sqlx::query_scalar("SELECT balance FROM paper_sim_account")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!((balance - 1000.0 - r.get::<f64, _>("pnl")).abs() < 1e-8);
    }
    #[tokio::test]
    async fn stale_broker_snapshot_rejects_forward_entry() {
        let pool = db().await;
        seed(&pool, 1_700_000_080_000).await;
        assert!(tick(&pool, 1.1000, 1.1002, 1_700_000_102_000).await);
        let status: String =
            sqlx::query_scalar("SELECT status FROM paper_intents WHERE idempotency_key='signal1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(status, "REJECTED");
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM paper_trades")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 0);
    }
    #[tokio::test]
    async fn forward_stop_uses_next_received_bid_and_actual_worse_gap() {
        let pool = db().await;
        seed(&pool, 1_700_000_101_500).await;
        tick(&pool, 1.1000, 1.1002, 1_700_000_102_000).await;
        tick(&pool, 1.0970, 1.0972, 1_700_000_104_000).await;
        let r =
            sqlx::query("SELECT status,pnl,exit_source,exit_price,exit_reason FROM paper_trades")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(r.get::<String, _>("status"), "CLOSED");
        assert_eq!(r.get::<String, _>("exit_source"), "FORWARD_QUOTE");
        assert_eq!(r.get::<String, _>("exit_reason"), "STOP_QUOTE");
        assert!((r.get::<f64, _>("exit_price") - 1.0970).abs() < 1e-9);
        assert!(r.get::<f64, _>("pnl") < 0.0);
    }
}

#[cfg(test)]
mod gap_guard_tests {
    use super::*;
    use sqlx::{sqlite::SqlitePoolOptions, Row};
    #[tokio::test]
    async fn major_gap_halts_new_paper_entries_but_allows_quote_evaluation() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        sqlx::query("INSERT INTO paper_sim_account(id,initial_equity,balance,enabled,halted,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at,execution_mode,peak_equity) VALUES (1,1000,1000,1,0,0.25,1,1.5,3,1,'FORWARD_TICK',1000)")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO paper_symbol_specs(symbol,point_size,tick_size,tick_value_per_lot,min_lot,max_lot,lot_step,margin_per_lot,updated_at) VALUES ('EURUSD',0.00001,0.00001,1,0.01,10,0.01,100,1)")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO paper_trades(idempotency_key,symbol,side,lots,entry,stop,target,status,opened_at,entry_source) VALUES ('risk','EURUSD','BUY',0.01,1.1000,1.0900,1.1100,'OPEN',1,'FORWARD_QUOTE')")
            .execute(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        let q = QuoteTick {
            symbol: "EURUSD".into(),
            event_time_ms: 1_700_000_140_000,
            bid: 1.0990,
            ask: 1.0992,
        };
        on_forward_quote(
            &mut tx,
            &q,
            1_700_000_140_100,
            1,
            Some(1_700_000_110_000),
            5000,
            15000,
            20000,
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        let row = sqlx::query("SELECT halted,enabled FROM paper_sim_account WHERE id=1")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(row.get::<i64, _>("halted"), 1);
        assert_eq!(row.get::<i64, _>("enabled"), 0);
    }
}

/// Latest sampled equity is never advertised as current after its quotes age out.
pub async fn latest_valuation(
    pool: &sqlx::SqlitePool,
    at_ms: i64,
    max_age_ms: i64,
) -> Result<Value, ApiError> {
    let r=sqlx::query("SELECT received_at_ms,balance,equity,marks_valid,reserved_margin,open_risk,drawdown_percent FROM paper_valuations ORDER BY id DESC LIMIT 1").fetch_optional(pool).await?;
    let max_dd: Option<f64> = sqlx::query_scalar(
        "SELECT MAX(drawdown_percent) FROM paper_valuations WHERE marks_valid=1",
    )
    .fetch_one(pool)
    .await?;
    Ok(match r {
        None => json!({"status":"NO_VALUATION","equity":null}),
        Some(r) => {
            let age = at_ms - r.get::<i64, _>("received_at_ms");
            let valid = r.get::<i64, _>("marks_valid") == 1 && age >= 0 && age <= max_age_ms;
            json!({"status":if valid{"FRESH_SAMPLED"}else{"STALE_OR_INCOMPLETE"},"age_ms":age,"equity":if valid{r.get::<Option<f64>,_>("equity")}else{None},
   "last_sampled_equity":r.get::<Option<f64>,_>("equity"),"balance":r.get::<f64,_>("balance"),"open_risk":r.get::<Option<f64>,_>("open_risk"),
   "reserved_margin":r.get::<Option<f64>,_>("reserved_margin"),"drawdown_percent":r.get::<Option<f64>,_>("drawdown_percent"),"max_drawdown_percent":max_dd})
        }
    })
}

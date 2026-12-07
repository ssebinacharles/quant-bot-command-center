//! MT5-terminal-reported telemetry and forward market quotes.
//! This module is receive-only: it cannot send, modify or close broker orders.
use crate::{auth::require_auth, error::ApiError, AppState};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::Row;
use subtle::ConstantTimeEq;

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
pub(crate) fn bridge_auth(headers: &HeaderMap, state: &AppState) -> Result<(), ApiError> {
    let received = headers
        .get("x-snail-bridge-token")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    if state.cfg.bridge_token.len() < 32
        || received.len() != state.cfg.bridge_token.len()
        || !bool::from(received.as_bytes().ct_eq(state.cfg.bridge_token.as_bytes()))
    {
        return Err(ApiError::forbidden());
    }
    Ok(())
}
fn valid_symbol(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '#'))
}
fn finite_positive(x: f64) -> bool {
    x.is_finite() && x > 0.0
}

#[derive(Clone, Debug, Deserialize)]
pub struct QuoteTick {
    pub symbol: String,
    /// MT5 source timestamp in UTC milliseconds, not server receipt time.
    pub event_time_ms: i64,
    pub bid: f64,
    pub ask: f64,
}
impl QuoteTick {
    fn validate(&self, t: i64, max_age: i64) -> Result<(), ApiError> {
        if !valid_symbol(&self.symbol)
            || !finite_positive(self.bid)
            || !finite_positive(self.ask)
            || self.ask < self.bid
            || (self.ask - self.bid) / self.bid > 0.20
        {
            return Err(ApiError::invalid("Malformed or unrealistic bid/ask quote"));
        }
        if self.event_time_ms > t + 2000 || t.saturating_sub(self.event_time_ms) > max_age {
            return Err(ApiError(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Stale or future tick; no paper execution".into(),
            ));
        }
        Ok(())
    }
}

/// Only NEW, fresh, monotonically admitted quotes reach the paper engine.
/// Source quote time and local receipt time are retained separately.
pub async fn ingest_tick(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(q): Json<QuoteTick>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    bridge_auth(&headers, &state)?;
    let _guard = state.ingest_lock.lock().await;
    let t = now_ms();
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let duplicate = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM bridge_ticks WHERE symbol=? AND event_time_ms=? AND bid=? AND ask=?",
    )
    .bind(&q.symbol)
    .bind(q.event_time_ms)
    .bind(q.bid)
    .bind(q.ask)
    .fetch_optional(&mut *tx)
    .await?;
    if duplicate.is_some() {
        return Ok((
            StatusCode::OK,
            Json(json!({"status":"DUPLICATE","paper_transition":false,
            "broker_execution_authorized":false})),
        ));
    }
    q.validate(t, state.cfg.max_tick_age_ms)?;
    let last: Option<i64> =
        sqlx::query_scalar("SELECT event_time_ms FROM bridge_quote_latest WHERE symbol=?")
            .bind(&q.symbol)
            .fetch_optional(&mut *tx)
            .await?;
    if last.is_some_and(|ts| q.event_time_ms < ts) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Out-of-order quote rejected".into(),
        ));
    }
    let id = sqlx::query(
        "INSERT INTO bridge_ticks(symbol,event_time_ms,received_at_ms,bid,ask) VALUES (?,?,?,?,?)",
    )
    .bind(&q.symbol)
    .bind(q.event_time_ms)
    .bind(t)
    .bind(q.bid)
    .bind(q.ask)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    sqlx::query("INSERT INTO bridge_quote_latest(symbol,tick_id,event_time_ms,received_at_ms,bid,ask) VALUES (?,?,?,?,?,?) ON CONFLICT(symbol) DO UPDATE SET tick_id=excluded.tick_id,event_time_ms=excluded.event_time_ms,received_at_ms=excluded.received_at_ms,bid=excluded.bid,ask=excluded.ask")
        .bind(&q.symbol).bind(id).bind(q.event_time_ms).bind(t).bind(q.bid).bind(q.ask)
        .execute(&mut *tx).await?;
    let transition = crate::paper::on_forward_quote(
        &mut tx,
        &q,
        t,
        id,
        last,
        state.cfg.max_tick_age_ms,
        state.cfg.max_forward_quote_gap_ms,
        state.cfg.max_telemetry_age_ms,
    )
    .await?;
    crate::broker::on_quote(&mut tx, &q, t, state.cfg.max_telemetry_age_ms).await?;
    tx.commit().await?;
    Ok((
        StatusCode::OK,
        Json(json!({"status":"RECORDED","tick_id":id,
        "source":"MT5_TERMINAL_REPORTED","paper_transition":transition,
        "broker_execution_authorized":false})),
    ))
}

#[derive(Debug, Deserialize, Serialize)]
struct BrokerSymbol {
    symbol: String,
    point_size: f64,
    tick_size: f64,
    tick_value_per_lot: f64,
    min_lot: f64,
    max_lot: f64,
    lot_step: f64,
    margin_per_lot: f64,
}
#[derive(Debug, Deserialize, Serialize)]
struct BrokerPosition {
    ticket: String,
    symbol: String,
    side: String,
    volume: f64,
    open_price: f64,
    stop_loss: Option<f64>,
    take_profit: Option<f64>,
    profit: f64,
}
#[derive(Debug, Deserialize, Serialize)]
pub struct BrokerSnapshot {
    terminal_time_ms: i64,
    account_login: String,
    server: String,
    currency: String,
    balance: f64,
    equity: f64,
    margin: f64,
    free_margin: f64,
    margin_level: f64,
    connected: bool,
    trade_allowed: bool,
    symbols: Vec<BrokerSymbol>,
    positions: Vec<BrokerPosition>,
    #[serde(default = "unknown_mode")]
    trade_mode: String,
    #[serde(default = "unknown_orders")]
    pending_orders: i64,
}
fn unknown_mode() -> String {
    "UNKNOWN".into()
}
fn unknown_orders() -> i64 {
    -1
}
impl BrokerSnapshot {
    fn validate(&self, t: i64, max_age: i64) -> Result<(), ApiError> {
        if self.terminal_time_ms > t + 2000
            || t.saturating_sub(self.terminal_time_ms) > max_age
            || self.account_login.len() > 32
            || self.account_login.is_empty()
            || self.server.len() > 128
            || self.server.is_empty()
            || self.currency.len() > 10
            || self.currency.is_empty()
            || self.symbols.len() > 64
            || self.positions.len() > 200
            || !matches!(
                self.trade_mode.as_str(),
                "DEMO" | "REAL" | "CONTEST" | "UNKNOWN"
            )
            || self.pending_orders < -1
            || self.margin < 0.0
            || self.margin_level < 0.0
            || ![
                self.balance,
                self.equity,
                self.margin,
                self.free_margin,
                self.margin_level,
            ]
            .iter()
            .all(|x| x.is_finite())
            || self.symbols.iter().any(|s| {
                !valid_symbol(&s.symbol)
                    || ![
                        s.point_size,
                        s.tick_size,
                        s.tick_value_per_lot,
                        s.min_lot,
                        s.max_lot,
                        s.lot_step,
                        s.margin_per_lot,
                    ]
                    .iter()
                    .all(|v| finite_positive(*v))
                    || s.max_lot < s.min_lot
            })
            || self.positions.iter().any(|p| {
                !valid_symbol(&p.symbol)
                    || p.ticket.len() > 30
                    || p.ticket.is_empty()
                    || !matches!(p.side.as_str(), "BUY" | "SELL")
                    || !finite_positive(p.volume)
                    || !finite_positive(p.open_price)
                    || !p.profit.is_finite()
                    || p.stop_loss.is_some_and(|v| !v.is_finite() || v < 0.0)
                    || p.take_profit.is_some_and(|v| !v.is_finite() || v < 0.0)
            })
        {
            return Err(ApiError::invalid(
                "Invalid, stale or excessive MT5 terminal snapshot",
            ));
        }
        Ok(())
    }
}

/// Entire broker-account snapshot, symbols and positions commit together.
/// No order authority follows from this read-only telemetry.
pub async fn ingest_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<BrokerSnapshot>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    bridge_auth(&headers, &state)?;
    let _guard = state.ingest_lock.lock().await;
    let t = now_ms();
    let mut tx = state.pool.begin_with("BEGIN IMMEDIATE").await?;
    let digest = hex::encode(Sha256::digest(serde_json::to_vec(&body)?));
    if let Some(r)=sqlx::query("SELECT terminal_time_ms,source_digest FROM broker_account_snapshots ORDER BY id DESC LIMIT 1").fetch_optional(&mut *tx).await? {
     if r.get::<Option<String>,_>("source_digest").as_deref()==Some(&digest){return Ok((StatusCode::OK,Json(json!({"status":"DUPLICATE"}))));}
     if body.terminal_time_ms<=r.get::<i64,_>("terminal_time_ms"){return Err(ApiError(StatusCode::CONFLICT,"Snapshot chronology conflict".into()));}
    }
    body.validate(t, state.cfg.max_telemetry_age_ms)?;
    let id=sqlx::query("INSERT INTO broker_account_snapshots(received_at_ms,terminal_time_ms,account_login,server,currency,balance,equity,margin,free_margin,margin_level,connected,trade_allowed) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(t).bind(body.terminal_time_ms).bind(&body.account_login).bind(&body.server)
        .bind(&body.currency).bind(body.balance).bind(body.equity).bind(body.margin)
        .bind(body.free_margin).bind(body.margin_level).bind(body.connected as i64)
        .bind(body.trade_allowed as i64).execute(&mut *tx).await?.last_insert_rowid();
    sqlx::query("UPDATE broker_account_snapshots SET source_digest=?,trade_mode=?,pending_orders=? WHERE id=?")
        .bind(digest)
        .bind(&body.trade_mode)
        .bind(body.pending_orders)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for sym in &body.symbols {
        sqlx::query("INSERT INTO broker_symbol_snapshots(snapshot_id,symbol,point_size,tick_size,tick_value_per_lot,min_lot,max_lot,lot_step,margin_per_lot) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(&sym.symbol).bind(sym.point_size).bind(sym.tick_size).bind(sym.tick_value_per_lot)
            .bind(sym.min_lot).bind(sym.max_lot).bind(sym.lot_step).bind(sym.margin_per_lot)
            .execute(&mut *tx).await?;
    }
    for pos in &body.positions {
        sqlx::query("INSERT INTO broker_position_snapshots(snapshot_id,ticket,symbol,side,volume,open_price,stop_loss,take_profit,profit) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(&pos.ticket).bind(&pos.symbol).bind(&pos.side).bind(pos.volume)
            .bind(pos.open_price).bind(pos.stop_loss).bind(pos.take_profit).bind(pos.profit)
            .execute(&mut *tx).await?;
    }
    crate::broker::enforce_account(&mut tx, t, state.cfg.max_telemetry_age_ms).await?;
    tx.commit().await?;
    Ok((
        StatusCode::OK,
        Json(
            json!({"status":"RECORDED","snapshot_id":id,"source":"MT5_TERMINAL_REPORTED",
        "broker_execution_authorized":false}),
        ),
    ))
}

pub async fn broker_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    Ok(Json(latest_broker_status(&state).await?))
}

pub async fn latest_broker_status(state: &AppState) -> Result<Value, ApiError> {
    let row=sqlx::query("SELECT id,received_at_ms,terminal_time_ms,server,currency,balance,equity,margin,free_margin,margin_level,connected,trade_allowed FROM broker_account_snapshots ORDER BY id DESC LIMIT 1")
        .fetch_optional(&state.pool).await?;
    let Some(row) = row else {
        return Ok(
            json!({"status":"NO_TELEMETRY","source":"MT5_TERMINAL_REPORTED","verified":false}),
        );
    };
    let id: i64 = row.get("id");
    let age = now_ms().saturating_sub(row.get::<i64, _>("received_at_ms"));
    let connected = row.get::<i64, _>("connected") != 0;
    let fresh = age <= state.cfg.max_telemetry_age_ms && age >= 0 && connected;
    let positions: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM broker_position_snapshots WHERE snapshot_id=?")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
    let symbols: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM broker_symbol_snapshots WHERE snapshot_id=?")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
    Ok(
        json!({"status":if fresh {"FRESH_TERMINAL_REPORTED"} else {"STALE_OR_DISCONNECTED"},
        "source":"MT5_TERMINAL_REPORTED","verified":false,"snapshot_id":id,"age_ms":age,
        "server":row.get::<String,_>("server"),"currency":row.get::<String,_>("currency"),
        "balance":row.get::<f64,_>("balance"),"equity":row.get::<f64,_>("equity"),
        "margin":row.get::<f64,_>("margin"),"free_margin":row.get::<f64,_>("free_margin"),
        "margin_level":row.get::<f64,_>("margin_level"),
        "trade_allowed":row.get::<i64,_>("trade_allowed")!=0,
        "connected":connected,"open_positions":positions,"symbols":symbols,"broker_execution_authorized":false}),
    )
}

/// Read-only, terminal-reported broker symbol specs for operator comparison.
/// These values are not a license to execute real orders.
pub async fn broker_specs(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    let broker = latest_broker_status(&state).await?;
    if broker["status"] != "FRESH_TERMINAL_REPORTED" {
        return Ok(Json(
            json!({"status":"STALE_OR_EMPTY","results":[],"source":"MT5_TERMINAL_REPORTED","broker_execution_authorized":false}),
        ));
    }
    let id = broker["snapshot_id"].as_i64().unwrap_or_default();
    let rows=sqlx::query("SELECT symbol,point_size,tick_size,tick_value_per_lot,min_lot,max_lot,lot_step,margin_per_lot FROM broker_symbol_snapshots WHERE snapshot_id=? ORDER BY symbol")
        .bind(id).fetch_all(&state.pool).await?;
    let result:Vec<Value>=rows.iter().map(|r|json!({
        "symbol":r.get::<String,_>("symbol"),"point_size":r.get::<f64,_>("point_size"),
        "tick_size":r.get::<f64,_>("tick_size"),"tick_value_per_lot":r.get::<f64,_>("tick_value_per_lot"),
        "min_lot":r.get::<f64,_>("min_lot"),"max_lot":r.get::<f64,_>("max_lot"),
        "lot_step":r.get::<f64,_>("lot_step"),"margin_per_lot":r.get::<f64,_>("margin_per_lot")
    })).collect();
    Ok(Json(
        json!({"status":"FRESH_TERMINAL_REPORTED","account_currency":broker["currency"],
        "results":result,"source":"MT5_TERMINAL_REPORTED","broker_execution_authorized":false}),
    ))
}

/// Snapshot of terminal-reported broker positions with an indicative stop-risk
/// estimate where protective stops and account-currency tick values are known.
/// A stop-risk estimate is NOT guaranteed max loss because markets can gap.
pub async fn broker_positions(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_auth(&headers, &state).await?;
    let broker = latest_broker_status(&state).await?;
    if broker["status"] != "FRESH_TERMINAL_REPORTED" {
        return Ok(Json(
            json!({"status":"STALE_OR_EMPTY","results":[],"total_estimated_stop_risk":null,
            "source":"MT5_TERMINAL_REPORTED","broker_execution_authorized":false}),
        ));
    }
    let snapshot = broker["snapshot_id"].as_i64().unwrap_or_default();
    let rows=sqlx::query("SELECT p.ticket,p.symbol,p.side,p.volume,p.open_price,p.stop_loss,p.take_profit,p.profit,s.tick_size,s.tick_value_per_lot FROM broker_position_snapshots p LEFT JOIN broker_symbol_snapshots s ON s.snapshot_id=p.snapshot_id AND s.symbol=p.symbol WHERE p.snapshot_id=? ORDER BY p.ticket")
        .bind(snapshot).fetch_all(&state.pool).await?;
    let mut result = Vec::new();
    let mut total = 0.0;
    let mut all_known = true;
    for r in rows {
        let side: String = r.get("side");
        let entry: f64 = r.get("open_price");
        let stop: Option<f64> = r.get("stop_loss");
        let tick_size: Option<f64> = r.get("tick_size");
        let tick_value: Option<f64> = r.get("tick_value_per_lot");
        let volume: f64 = r.get("volume");
        let estimate = match (stop, tick_size, tick_value) {
            (Some(stop), Some(size), Some(value))
                if stop > 0.0
                    && size > 0.0
                    && value > 0.0
                    && ((side == "BUY" && stop < entry) || (side == "SELL" && stop > entry)) =>
            {
                let risk = (stop - entry).abs() / size * value * volume;
                if risk.is_finite() {
                    Some(risk)
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(risk) = estimate {
            total += risk;
        } else {
            all_known = false;
        }
        result.push(
            json!({"ticket":r.get::<String,_>("ticket"),"symbol":r.get::<String,_>("symbol"),
            "side":side,"volume":volume,"open_price":entry,"stop_loss":stop,
            "take_profit":r.get::<Option<f64>,_>("take_profit"),"profit":r.get::<f64,_>("profit"),
            "estimated_stop_risk":estimate}),
        );
    }
    Ok(Json(
        json!({"status":if all_known{"ESTIMATED"}else{"RISK_INCOMPLETE"},
        "results":result,"total_estimated_stop_risk":if all_known{Some(total)}else{None},
        "source":"MT5_TERMINAL_REPORTED","warning":"Stops may slip or gap; this is not a maximum loss", "broker_execution_authorized":false}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timestamped_quote_rejects_stale_and_future_data() {
        let mut q = QuoteTick {
            symbol: "EURUSD".into(),
            event_time_ms: 100_000,
            bid: 1.1,
            ask: 1.1002,
        };
        assert!(q.validate(104_000, 5_000).is_ok());
        assert!(q.validate(107_000, 5_000).is_err());
        q.event_time_ms = 110_100;
        assert!(q.validate(100_000, 5_000).is_err());
    }
    #[test]
    fn inverted_quote_never_reaches_paper_engine() {
        let q = QuoteTick {
            symbol: "XAUUSDm".into(),
            event_time_ms: 100_000,
            bid: 3500.5,
            ask: 3500.4,
        };
        assert!(q.validate(100_500, 5_000).is_err());
    }
}

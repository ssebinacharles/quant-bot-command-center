//! Deterministic, clock-injected live-feed admission policy.
//! Historical backfill/replay must use a separate research path, not this API.
use crate::market::{Candle, MarketError};
use thiserror::Error;

#[derive(Debug, PartialEq, Eq)]
pub enum FeedAdmission {
    New,
    Duplicate,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FeedError {
    #[error("invalid candle: {0}")]
    InvalidCandle(#[from] MarketError),
    #[error("invalid data freshness policy")]
    InvalidPolicy,
    #[error("candle is not closed")]
    NotClosed,
    #[error("candle is stale for the live decision engine")]
    Stale,
    #[error("out-of-order candle; live history cannot be rewritten")]
    OutOfOrder,
    #[error("recovery would alter evidence before a previously audited decision")]
    HistoricalRewrite,
}

/// `server_time` is epoch UTC seconds. `timestamp` is the M1 opening time.
/// Clock skew allowance covers only a few seconds, not a broker UTC offset.
/// A repeated candle is allowed only if the database confirms identical OHLC.
pub fn admit_live_candle(
    candle: &Candle,
    server_time: i64,
    max_age_after_close: i64,
    newest_persisted: Option<i64>,
) -> Result<FeedAdmission, FeedError> {
    candle.validate()?;
    if !(1..=3600).contains(&max_age_after_close) {
        return Err(FeedError::InvalidPolicy);
    }
    let bar_close = candle
        .timestamp
        .checked_add(60)
        .ok_or(FeedError::NotClosed)?;
    if bar_close > server_time.saturating_add(3) {
        return Err(FeedError::NotClosed);
    }
    // Idempotent retries may arrive late. They cannot create a new
    // decision, and callers must still verify identical stored OHLC.
    // Out-of-order data is never admitted, even if recent.
    match newest_persisted {
        Some(newest) if candle.timestamp < newest => Err(FeedError::OutOfOrder),
        Some(newest) if candle.timestamp == newest => Ok(FeedAdmission::Duplicate),
        _ if server_time.saturating_sub(bar_close) > max_age_after_close => Err(FeedError::Stale),
        _ => Ok(FeedAdmission::New),
    }
}

/// Accept identical existing history regardless of age; never introduce
/// a missing bar at/before a frozen strategy decision timestamp.
/// This is a *data lineage* rule, not a market-time prediction rule.
pub fn admit_recovery_bar(
    timestamp: i64,
    last_audit: Option<i64>,
    already_identical: bool,
) -> Result<(), FeedError> {
    if already_identical {
        return Ok(());
    }
    if last_audit.is_some_and(|freeze| timestamp <= freeze) {
        return Err(FeedError::HistoricalRewrite);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c() -> Candle {
        Candle {
            symbol: "EURUSDm".into(),
            timeframe: "M1".into(),
            timestamp: 1_700_000_040,
            open: 1.1,
            high: 1.2,
            low: 1.0,
            close: 1.12,
            tick_volume: 20,
            spread_points: Some(8.0),
        }
    }
    #[test]
    fn admits_new_and_idempotent_retries() {
        let x = c();
        let now = x.timestamp + 65;
        assert_eq!(
            admit_live_candle(&x, now, 180, None).unwrap(),
            FeedAdmission::New
        );
        assert_eq!(
            admit_live_candle(&x, now, 180, Some(x.timestamp)).unwrap(),
            FeedAdmission::Duplicate
        );
    }
    #[test]
    fn only_recovers_missing_bars_after_last_frozen_audit() {
        assert_eq!(
            admit_recovery_bar(120, Some(180), false),
            Err(FeedError::HistoricalRewrite)
        );
        assert_eq!(
            admit_recovery_bar(180, Some(180), false),
            Err(FeedError::HistoricalRewrite)
        );
        assert_eq!(admit_recovery_bar(240, Some(180), false), Ok(()));
        assert_eq!(admit_recovery_bar(120, Some(180), true), Ok(()));
    }
    #[test]
    fn rejects_future_unclosed_and_stale() {
        let x = c();
        assert_eq!(
            admit_live_candle(&x, x.timestamp + 20, 180, None).unwrap_err(),
            FeedError::NotClosed
        );
        assert_eq!(
            admit_live_candle(&x, x.timestamp + 60 + 181, 180, None).unwrap_err(),
            FeedError::Stale
        );
    }
    #[test]
    fn late_identical_retry_can_be_checked_against_frozen_history() {
        let x = c();
        let much_later = x.timestamp + 60 + 500;
        assert_eq!(
            admit_live_candle(&x, much_later, 180, Some(x.timestamp)).unwrap(),
            FeedAdmission::Duplicate
        );
        assert_eq!(
            admit_live_candle(&x, much_later, 180, None).unwrap_err(),
            FeedError::Stale
        );
    }
    #[test]
    fn rejects_out_of_order_even_if_recent() {
        let x = c();
        assert_eq!(
            admit_live_candle(&x, x.timestamp + 100, 180, Some(x.timestamp + 60)).unwrap_err(),
            FeedError::OutOfOrder
        );
    }
    #[test]
    fn refuses_invalid_policy_and_bad_ohlc() {
        let mut x = c();
        assert_eq!(
            admit_live_candle(&x, x.timestamp + 65, 0, None).unwrap_err(),
            FeedError::InvalidPolicy
        );
        x.high = 0.0;
        assert!(matches!(
            admit_live_candle(&x, x.timestamp + 65, 180, None),
            Err(FeedError::InvalidCandle(_))
        ));
    }
}

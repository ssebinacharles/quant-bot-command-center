use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candle {
    pub symbol: String,
    pub timeframe: String,
    /// UTC UNIX seconds: start timestamp of a fully CLOSED candle.
    pub timestamp: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub tick_volume: u64,
    pub spread_points: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Side {
    Buy,
    Sell,
    Hold,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum MarketError {
    #[error("unsupported symbol, timeframe or timestamp")]
    InvalidIdentity,
    #[error("invalid OHLC range or non-finite price")]
    InvalidOhlc,
    #[error("invalid spread")]
    InvalidSpread,
}

impl Candle {
    pub fn validate(&self) -> Result<(), MarketError> {
        if self.symbol.is_empty()
            || self.symbol.len() > 32
            || !self
                .symbol
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '#'))
            || self.timeframe != "M1"
            || self.timestamp <= 0
            || self.timestamp > 4_102_444_800
            || self.timestamp % 60 != 0
            || self.tick_volume > i64::MAX as u64
        {
            return Err(MarketError::InvalidIdentity);
        }
        let prices = [self.open, self.high, self.low, self.close];
        if prices.iter().any(|x| !x.is_finite() || *x <= 0.0)
            || self.high < self.low
            || self.high < self.open.max(self.close)
            || self.low > self.open.min(self.close)
        {
            return Err(MarketError::InvalidOhlc);
        }
        if self
            .spread_points
            .map(|s| !s.is_finite() || s < 0.0)
            .unwrap_or(false)
        {
            return Err(MarketError::InvalidSpread);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bad_candle_is_rejected() {
        let c = Candle {
            symbol: "XAUUSDm".into(),
            timeframe: "M1".into(),
            timestamp: 1_700_000_040,
            open: 100.0,
            high: 100.0,
            low: 99.0,
            close: 101.0,
            tick_volume: 12,
            spread_points: Some(3.0),
        };
        assert!(matches!(c.validate(), Err(MarketError::InvalidOhlc)));
    }
}

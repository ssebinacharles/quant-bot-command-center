//! Versioned native-bar contracts. This does not change the legacy M1 admission rules.
use crate::{
    governance::{Closure, TradingWindow},
    Candle,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
pub const DATA_VERSION: &str = "native-bars-v1";
pub const FEATURE_WINDOW: usize = 240;
pub const MAX_SCAN: usize = 16384;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Timeframe {
    M1,
    M5,
    M15,
    H1,
    H4,
    D1,
}
impl Timeframe {
    pub const ALL: [Self; 6] = [Self::M1, Self::M5, Self::M15, Self::H1, Self::H4, Self::D1];
    pub fn seconds(self) -> i64 {
        match self {
            Self::M1 => 60,
            Self::M5 => 300,
            Self::M15 => 900,
            Self::H1 => 3600,
            Self::H4 => 14400,
            Self::D1 => 86400,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::M1 => "M1",
            Self::M5 => "M5",
            Self::M15 => "M15",
            Self::H1 => "H1",
            Self::H4 => "H4",
            Self::D1 => "D1",
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameContract {
    pub timeframe: Timeframe,
    #[serde(default)]
    pub offset_seconds: i64,
}
impl FrameContract {
    pub fn floor(&self, t: i64) -> i64 {
        (t - self.offset_seconds).div_euclid(self.timeframe.seconds()) * self.timeframe.seconds()
            + self.offset_seconds
    }
    pub fn latest_closed(&self, as_of_ms: i64) -> i64 {
        self.floor(as_of_ms.div_euclid(1000)) - self.timeframe.seconds()
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarketContract {
    pub symbol: String,
    pub broker_symbol: String,
    pub point_size: f64,
    pub timeframes: Vec<FrameContract>,
    pub windows: Vec<TradingWindow>,
    #[serde(default)]
    pub closures: Vec<Closure>,
}
fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '#'))
}
fn valid_broker_symbol(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.trim() == s && !s.chars().any(char::is_control)
}
impl MarketContract {
    /// A higher-timeframe native bar is expected when ANY part of its interval trades.
    /// Explicit UTC weekly windows and dated closures; no silent forward-filling.
    pub fn expects(&self, open: i64, seconds: i64) -> bool {
        let end = (open + seconds) * 1000;
        let start = open * 1000;
        let week = (open + 259200).div_euclid(604800) * 604800 - 259200;
        for base in [week, week + 604800] {
            for w in &self.windows {
                let mut a = start.max((base + i64::from(w.start_minute) * 60) * 1000);
                let b = end.min((base + i64::from(w.end_minute) * 60) * 1000);
                if a >= b {
                    continue;
                }
                let mut closures: Vec<_> = self
                    .closures
                    .iter()
                    .filter(|c| c.end_ms > a && c.start_ms < b)
                    .collect();
                closures.sort_by_key(|c| c.start_ms);
                for c in closures {
                    if c.start_ms > a {
                        return true;
                    }
                    a = a.max(c.end_ms);
                    if a >= b {
                        break;
                    }
                }
                if a < b {
                    return true;
                }
            }
        }
        false
    }
    /// Bounded, chronological expected observations ending at a common decision cutoff.
    pub fn expected_tail(&self, f: &FrameContract, as_of_ms: i64, count: usize) -> Vec<i64> {
        let mut out = Vec::with_capacity(count);
        let d = f.timeframe.seconds();
        let mut t = f.latest_closed(as_of_ms);
        for _ in 0..MAX_SCAN {
            if t <= 0 || out.len() >= count {
                break;
            }
            if self.expects(t, d) {
                out.push(t);
            }
            t -= d;
        }
        out.reverse();
        out
    }
    pub fn validate_bar(&self, f: &FrameContract, b: &Candle, now_ms: i64) -> Result<(), String> {
        // Check timestamp bounds before any arithmetic on untrusted bar timestamps.
        let mut common = b.clone();
        common.timeframe = "M1".into();
        common.validate().map_err(|e| e.to_string())?;
        if f.offset_seconds < 0
            || f.offset_seconds >= f.timeframe.seconds()
            || f.offset_seconds % 60 != 0
        {
            return Err("Invalid timeframe alignment".into());
        }
        if b.symbol != self.symbol
            || b.timeframe != f.timeframe.name()
            || f.floor(b.timestamp) != b.timestamp
            || b.timestamp + f.timeframe.seconds() > now_ms.div_euclid(1000)
        {
            return Err("Wrong market/timeframe, misaligned or unclosed candle".into());
        }
        if [b.open, b.high, b.low, b.close]
            .iter()
            .any(|x| !(1e-12..=1e12).contains(x))
            || b.spread_points.is_some_and(|x| x > 1e9)
        {
            return Err("Price or spread exceeds numeric contract bounds".into());
        }
        if !self.expects(b.timestamp, f.timeframe.seconds()) {
            return Err("Candle lies outside configured trading sessions".into());
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataConfig {
    pub source_id: String,
    pub history_bars: usize,
    pub markets: Vec<MarketContract>,
}
impl DataConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !valid_name(&self.source_id)
            || !(240..=2000).contains(&self.history_bars)
            || self.markets.is_empty()
            || self.markets.len() > 16
        {
            return Err("Use a source ID, 240–2000 initial bars and 1–16 markets".into());
        }
        let mut symbols = BTreeSet::new();
        let mut broker_symbols = BTreeSet::new();
        for m in &self.markets {
            if !valid_name(&m.symbol)
                || m.symbol.len() > 32
                || !valid_broker_symbol(&m.broker_symbol)
                || !symbols.insert(&m.symbol)
                || !broker_symbols.insert(&m.broker_symbol)
                || !m.point_size.is_finite()
                || !(1e-12..=1e6).contains(&m.point_size)
            {
                return Err("Invalid/duplicate market identity, alias or point size".into());
            }
            let mut frames = BTreeSet::new();
            if m.timeframes.is_empty()
                || m.timeframes.len() > 6
                || m.timeframes.iter().any(|f| {
                    !frames.insert(f.timeframe)
                        || f.offset_seconds < 0
                        || f.offset_seconds >= f.timeframe.seconds()
                        || f.offset_seconds % 60 != 0
                })
            {
                return Err("Use unique supported timeframes and minute-aligned offsets smaller than each interval".into());
            }
            if m.windows.is_empty()
                || m.windows.len() > 32
                || m.windows
                    .iter()
                    .any(|w| w.start_minute >= w.end_minute || w.end_minute > 10080)
                || m.closures.len() > 100
                || m.closures.iter().any(|c| {
                    c.start_ms < 0
                        || c.start_ms >= c.end_ms
                        || c.end_ms > 4_102_444_800_000
                        || c.start_ms % 60000 != 0
                        || c.end_ms % 60000 != 0
                })
            {
                return Err("Invalid explicit UTC calendar".into());
            }
        }
        Ok(())
    }
    pub fn lane(&self, symbol: &str, tf: Timeframe) -> Option<(&MarketContract, &FrameContract)> {
        let m = self.markets.iter().find(|m| m.symbol == symbol)?;
        Some((m, m.timeframes.iter().find(|f| f.timeframe == tf)?))
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObservedCandle {
    pub sequence: i64,
    pub observed_at_ms: i64,
    pub candle: Candle,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub fn market(tf: Timeframe) -> MarketContract {
        MarketContract {
            symbol: "EURUSD".into(),
            broker_symbol: "EURUSD".into(),
            point_size: 0.00001,
            timeframes: vec![FrameContract {
                timeframe: tf,
                offset_seconds: 0,
            }],
            windows: vec![TradingWindow {
                start_minute: 0,
                end_minute: 10080,
            }],
            closures: vec![],
        }
    }
    pub fn bars(tf: Timeframe, count: usize) -> Vec<ObservedCandle> {
        let d = tf.seconds();
        let start = 1_700_006_400 / d * d;
        (0..count)
            .map(|i| {
                let p = 1.1 + (i as f64 * 0.7).sin() * 0.001 + i as f64 * 0.00001;
                ObservedCandle {
                    sequence: i as i64 + 1,
                    observed_at_ms: (start + (i as i64 + 1) * d) * 1000,
                    candle: Candle {
                        symbol: "EURUSD".into(),
                        timeframe: tf.name().into(),
                        timestamp: start + i as i64 * d,
                        open: p,
                        high: p + 0.0004,
                        low: p - 0.0004,
                        close: p + 0.0001,
                        tick_volume: 100,
                        spread_points: Some(10.0),
                    },
                }
            })
            .collect()
    }
    #[test]
    fn extreme_untrusted_timestamps_and_alignment_do_not_panic() {
        let m = market(Timeframe::M1);
        let mut b = bars(Timeframe::M1, 1).remove(0).candle;
        for timestamp in [i64::MAX, i64::MIN, 0] {
            b.timestamp = timestamp;
            assert!(m
                .validate_bar(&m.timeframes[0], &b, 1_700_000_000_000)
                .is_err());
        }
        let invalid = FrameContract {
            timeframe: Timeframe::D1,
            offset_seconds: i64::MIN,
        };
        let b = bars(Timeframe::D1, 1).remove(0);
        assert!(m
            .validate_bar(&invalid, &b.candle, b.observed_at_ms)
            .is_err());
    }
    #[test]
    fn all_six_contracts_exclude_forming_bar() {
        for tf in Timeframe::ALL {
            let m = market(tf);
            let b = bars(tf, 1).remove(0);
            assert!(m
                .validate_bar(&m.timeframes[0], &b.candle, b.observed_at_ms)
                .is_ok());
            assert!(m
                .validate_bar(&m.timeframes[0], &b.candle, b.observed_at_ms - 1)
                .is_err());
        }
    }
    #[test]
    fn weekend_and_holidays_are_not_fabricated_gaps() {
        let mut m = market(Timeframe::D1);
        m.windows = vec![TradingWindow {
            start_minute: 0,
            end_minute: 7200,
        }];
        let monday = 1_699_833_600;
        assert!(m.expects(monday, 86400));
        assert!(!m.expects(monday + 5 * 86400, 86400));
        m.closures = vec![Closure {
            start_ms: monday * 1000,
            end_ms: (monday + 86400) * 1000,
        }];
        assert!(!m.expects(monday, 86400));
    }
    #[test]
    fn daily_partial_session_and_alignment() {
        let mut m = market(Timeframe::D1);
        m.windows = vec![TradingWindow {
            start_minute: 540,
            end_minute: 1020,
        }];
        let monday = 1_699_833_600;
        assert!(m.expects(monday, 86400));
        assert!(!m.expects(monday, 3600));
        let f = FrameContract {
            timeframe: Timeframe::H4,
            offset_seconds: 3600,
        };
        assert_eq!(f.floor(18000), 18000);
        assert_eq!(f.latest_closed(18000000), 3600);
    }
    #[test]
    fn broker_alias_supports_spaces_without_weakening_canonical_identity() {
        let mut m = market(Timeframe::M1);
        m.symbol = "VOL75".into();
        m.broker_symbol = "Volatility 75 Index".into();
        let mut c = DataConfig {
            source_id: "MT5-source".into(),
            history_bars: 240,
            markets: vec![m],
        };
        assert!(c.validate().is_ok());
        c.markets[0].broker_symbol.push('\n');
        assert!(c.validate().is_err());
    }
    #[test]
    fn config_rejects_duplicate_and_unknown_timeframes() {
        let mut c = DataConfig {
            source_id: "test".into(),
            history_bars: 240,
            markets: vec![market(Timeframe::M1)],
        };
        assert!(c.validate().is_ok());
        c.markets.push(c.markets[0].clone());
        assert!(c.validate().is_err());
        assert!(serde_json::from_str::<Timeframe>("\"H2\"").is_err());
    }
}

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TradingWindow {
    pub start_minute: u32,
    pub end_minute: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Closure {
    pub start_ms: i64,
    pub end_ms: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SymbolPolicy {
    pub risk_group: String,
    pub windows: Vec<TradingWindow>,
    #[serde(default)]
    pub closures: Vec<Closure>,
}
impl SymbolPolicy {
    pub fn market_open(&self, t: i64) -> bool {
        let minute = (t.div_euclid(60000) + 3 * 1440).rem_euclid(10080) as u32;
        self.windows
            .iter()
            .any(|w| minute >= w.start_minute && minute < w.end_minute)
            && !self
                .closures
                .iter()
                .any(|c| t >= c.start_ms && t < c.end_ms)
    }
    pub fn scheduled_gap(&self, from: i64, to: i64) -> bool {
        if to <= from || to - from > 8 * 86400000 {
            return false;
        }
        let a = from.div_euclid(60000) + 1;
        let b = to.div_euclid(60000);
        a < b && (a..b).all(|m| !self.market_open(m * 60000))
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperatingPolicy {
    pub daily_loss_percent: f64,
    pub weekly_loss_percent: f64,
    pub max_group_risk_percent: f64,
    pub max_spread_atr: f64,
    pub symbols: BTreeMap<String, SymbolPolicy>,
}
impl OperatingPolicy {
    pub fn valid(&self) -> bool {
        (0.01..=5.0).contains(&self.daily_loss_percent)
            && (self.daily_loss_percent..=10.0).contains(&self.weekly_loss_percent)
            && (0.01..=5.0).contains(&self.max_group_risk_percent)
            && (0.01..=1.0).contains(&self.max_spread_atr)
            && !self.symbols.is_empty()
            && self.symbols.len() <= 32
            && self.symbols.iter().all(|(n, s)| {
                !n.is_empty()
                    && n.len() <= 32
                    && !s.risk_group.is_empty()
                    && s.risk_group.len() <= 64
                    && !s.windows.is_empty()
                    && s.windows.len() <= 32
                    && s.windows
                        .iter()
                        .all(|w| w.start_minute < w.end_minute && w.end_minute <= 10080)
                    && s.closures.len() <= 100
                    && s.closures
                        .iter()
                        .all(|c| c.start_ms > 0 && c.end_ms > c.start_ms)
            })
    }
    pub fn period_starts(t: i64) -> (i64, i64) {
        let d = t.div_euclid(86400000);
        (d * 86400000, (d - (d + 3).rem_euclid(7)) * 86400000)
    }
    pub fn breach(&self, e: f64, d: f64, w: f64) -> bool {
        ![e, d, w].iter().all(|v| v.is_finite() && *v > 0.0)
            || (d - e) / d * 100.0 >= self.daily_loss_percent
            || (w - e) / w * 100.0 >= self.weekly_loss_percent
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weekend_and_closures() {
        let mut s = SymbolPolicy {
            risk_group: "USD".into(),
            windows: vec![TradingWindow {
                start_minute: 0,
                end_minute: 7200,
            }],
            closures: vec![],
        };
        let monday = 4 * 86400000;
        assert!(s.market_open(monday));
        assert!(!s.market_open(monday + 5 * 86400000));
        s.closures.push(Closure {
            start_ms: monday,
            end_ms: monday + 60000,
        });
        assert!(!s.market_open(monday));
    }
    #[test]
    fn periods_use_utc_monday() {
        let (d, w) = OperatingPolicy::period_starts(4 * 86400000 + 123);
        assert_eq!(d, w);
    }
    #[test]
    fn floating_losses_count() {
        let p: OperatingPolicy = serde_json::from_str(include_str!(
            "../../../examples/operating_policy.example.json"
        ))
        .unwrap();
        assert!(p.breach(989.0, 1000.0, 1000.0));
        assert!(!p.breach(995.0, 1000.0, 1000.0));
    }
}

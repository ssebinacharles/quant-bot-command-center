use crate::{
    indicators::{calculate_features, Features},
    market::{Candle, Side},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StrategyRules {
    pub version: String,
    pub min_quant_score: f64,
    pub max_spread_points: f64,
    pub min_adx: f64,
}
impl Default for StrategyRules {
    fn default() -> Self {
        Self {
            version: "baseline-v1".into(),
            min_quant_score: 80.0,
            max_spread_points: 80.0,
            min_adx: 25.0,
        }
    }
}
impl StrategyRules {
    pub fn valid(&self) -> bool {
        !self.version.is_empty()
            && self.version.len() < 64
            && self.min_quant_score.is_finite()
            && (0.0..=100.0).contains(&self.min_quant_score)
            && self.max_spread_points.is_finite()
            && self.max_spread_points > 0.0
            && self.min_adx.is_finite()
            && (0.0..=100.0).contains(&self.min_adx)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Assessment {
    pub symbol: String,
    pub timeframe: String,
    pub candle_timestamp: i64,
    pub strategy_version: String,
    pub playbook_version: String,
    pub action: Side,
    /// Rule-based score is NOT a calibrated win probability.
    pub quant_score: f64,
    pub regime: String,
    pub reason: String,
    pub features: Option<Features>,
    pub broker_execution_authorized: bool,
}

pub fn assess(bars: &[Candle], rules: &StrategyRules) -> Assessment {
    let last = bars.last();
    let mut result = Assessment {
        symbol: last.map(|c| c.symbol.clone()).unwrap_or_default(),
        timeframe: last
            .map(|c| c.timeframe.clone())
            .unwrap_or_else(|| "M1".into()),
        candle_timestamp: last.map(|c| c.timestamp).unwrap_or(0),
        strategy_version: "rust-quant-v1".into(),
        playbook_version: rules.version.clone(),
        action: Side::Hold,
        quant_score: 0.0,
        regime: "UNKNOWN".into(),
        reason: "Insufficient or invalid closed candles".into(),
        features: None,
        broker_execution_authorized: false,
    };
    if !rules.valid() {
        result.reason = "Invalid playbook configuration".into();
        return result;
    }
    let f = match calculate_features(bars) {
        Some(x) => x,
        None => return result,
    };
    let last_candle = match last {
        Some(x) => x,
        None => return result,
    };
    result.features = Some(f.clone());
    if f.adx_14 < rules.min_adx {
        result.regime = "RANGE_OR_WEAK_TREND".into();
        result.reason = format!("ADX {:.2} below required {:.2}", f.adx_14, rules.min_adx);
        return result;
    }
    let bull = f.ema_5 > f.ema_15 && f.ema_15 > f.ema_50;
    let bear = f.ema_5 < f.ema_15 && f.ema_15 < f.ema_50;
    result.regime = (if bull {
        "TREND_UP"
    } else if bear {
        "TREND_DOWN"
    } else {
        "TRANSITION"
    })
    .into();
    let cross_up = f.ema_5_previous <= f.ema_15_previous && f.ema_5 > f.ema_15;
    let cross_down = f.ema_5_previous >= f.ema_15_previous && f.ema_5 < f.ema_15;
    let long_candidate = bull && cross_up && (50.0..=72.0).contains(&f.rsi_14);
    let short_candidate = bear && cross_down && (28.0..=50.0).contains(&f.rsi_14);
    if !long_candidate && !short_candidate {
        result.reason = "No validated directional crossover on the last closed candle".into();
        return result;
    }
    let spread = match last_candle.spread_points {
        Some(s) if s.is_finite() => s,
        _ => {
            result.reason = "Missing verified spread".into();
            return result;
        }
    };
    if spread > rules.max_spread_points {
        result.reason = format!("Spread {:.1} > max {:.1}", spread, rules.max_spread_points);
        return result;
    }
    // Transparent deterministic score; research must calibrate/replace weights.
    let trend = 35.0;
    let strength = ((f.adx_14 - rules.min_adx) * 2.5).clamp(0.0, 25.0);
    let alignment = 20.0;
    let spread_quality = (20.0 * (1.0 - spread / rules.max_spread_points)).clamp(0.0, 20.0);
    result.quant_score = (trend + strength + alignment + spread_quality).clamp(0.0, 100.0);
    if result.quant_score < rules.min_quant_score {
        result.reason = format!(
            "Score {:.1} < {:.1}",
            result.quant_score, rules.min_quant_score
        );
        return result;
    }
    result.action = if long_candidate {
        Side::Buy
    } else {
        Side::Sell
    };
    result.reason =
        "Closed-bar directional crossover met quant and spread gates; advisory only".into();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_candles_means_hold() {
        let out = assess(&[], &StrategyRules::default());
        assert_eq!(out.action, Side::Hold);
        assert!(!out.broker_execution_authorized);
    }
    #[test]
    fn invalid_rules_fail_closed() {
        let r = StrategyRules {
            min_quant_score: f64::NAN,
            ..Default::default()
        };
        assert_eq!(assess(&[], &r).reason, "Invalid playbook configuration");
    }
}

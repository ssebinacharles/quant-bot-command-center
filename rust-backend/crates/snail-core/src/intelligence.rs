//! Pure, bounded, point-in-time feature and strategy evaluation. No orders or clocks.
use crate::{
    assess,
    indicators::{atr_adx, ema_last, rsi_wilder},
    multidata::{
        DataConfig, FrameContract, MarketContract, ObservedCandle, Timeframe, FEATURE_WINDOW,
    },
    Assessment, Candle, Side, StrategyRules,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub const FEATURE_VERSION: &str = "features-1.2.0";
pub const REGIME_VERSION: &str = "regime-rules-1.1.0";
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Feature {
    pub value: Option<f64>,
    pub unit: String,
    pub family: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub warmup_bars: usize,
    #[serde(default)]
    pub available_bars: usize,
    #[serde(default)]
    pub validity: String,
    #[serde(default)]
    pub required_inputs: Vec<String>,
    #[serde(default)]
    pub calculated_at_ms: i64,
    #[serde(default)]
    pub source_last_closed_open: Option<i64>,
}
pub type FeatureSet = BTreeMap<String, Feature>;
fn put(out: &mut FeatureSet, name: &str, value: Option<f64>, unit: &str, family: &str) {
    out.insert(
        name.into(),
        Feature {
            value: value.filter(|v| v.is_finite()),
            unit: unit.into(),
            family: family.into(),
            version: FEATURE_VERSION.into(),
            warmup_bars: 0,
            available_bars: 0,
            validity: "UNAVAILABLE".into(),
            required_inputs: vec![],
            calculated_at_ms: 0,
            source_last_closed_open: None,
        },
    );
}
fn ratio(a: f64, b: f64) -> Option<f64> {
    if b > 0.0 {
        Some(a / b)
    } else {
        None
    }
}
fn val(f: &FeatureSet, k: &str) -> f64 {
    f.get(k).and_then(|x| x.value).unwrap_or(0.0)
}
fn features(b: &[Candle], point: f64, seconds: i64, cutoff: i64) -> FeatureSet {
    let mut f = FeatureSet::new();
    let n = b.len();
    let Some(last) = b.last() else {
        return f;
    };
    let closes: Vec<_> = b.iter().map(|c| c.close).collect();
    let atr_adx = atr_adx(b, 14);
    let atr = atr_adx.map(|a| a.0);
    let mut add = |name: &str,
                   value: Option<f64>,
                   warmup: usize,
                   unit: &str,
                   family: &str,
                   inputs: &[&str]| {
        put(
            &mut f,
            name,
            if n >= warmup { value } else { None },
            unit,
            family,
        );
        let field = f.get_mut(name).unwrap();
        field.warmup_bars = warmup;
        field.available_bars = n;
        field.validity = if n < warmup {
            "WARMUP"
        } else if field.value.is_some() {
            "READY"
        } else {
            "UNAVAILABLE"
        }
        .into();
        field.required_inputs = inputs.iter().map(|v| (*v).into()).collect();
        field.calculated_at_ms = cutoff;
        field.source_last_closed_open = Some(last.timestamp);
    };
    for p in [5, 15, 20, 50, 100, 200] {
        let e = ema_last(&closes, p);
        add(
            &format!("ema_{p}"),
            e.map(|v| v.0),
            p + 1,
            "price",
            "trend",
            &["close"],
        );
        add(
            &format!("ema_{p}_slope_atr"),
            e.and_then(|v| atr.and_then(|a| ratio(v.0 - v.1, a))),
            (p + 1).max(29),
            "ATR per bar",
            "trend",
            &["close", "high", "low"],
        );
    }
    add(
        "ema_20_50_separation_atr",
        ema_last(&closes, 20)
            .zip(ema_last(&closes, 50))
            .and_then(|(a, b)| atr.and_then(|v| ratio(a.0 - b.0, v))),
        51,
        "ATR",
        "trend",
        &["close", "high", "low"],
    );
    add(
        "adx_14",
        atr_adx.map(|v| v.1),
        29,
        "0–100",
        "trend",
        &["high", "low", "close"],
    );
    add(
        "rsi_14",
        rsi_wilder(&closes, 14),
        15,
        "0–100",
        "momentum",
        &["close"],
    );
    for p in [5, 20] {
        add(
            &format!("roc_{p}_pct"),
            (n > p).then(|| 100.0 * (last.close / b[n - 1 - p].close - 1.0)),
            p + 1,
            "percent",
            "momentum",
            &["close"],
        );
    }
    let vol = (n >= 21).then(|| {
        let returns: Vec<_> = b[n - 21..]
            .windows(2)
            .map(|p| (p[1].close / p[0].close).ln())
            .collect();
        let mean = returns.iter().sum::<f64>() / 20.0;
        (returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / 19.0).sqrt() * 100.0
    });
    add(
        "atr_14",
        atr,
        29,
        "price",
        "volatility",
        &["high", "low", "close"],
    );
    add(
        "atr_pct",
        atr.map(|v| 100.0 * v / last.close),
        29,
        "percent",
        "volatility",
        &["high", "low", "close"],
    );
    add(
        "realized_vol_20_pct",
        vol,
        21,
        "percent per bar (not annualized)",
        "volatility",
        &["close"],
    );
    let range_mean = |x: &[Candle]| {
        x.windows(2)
            .map(|p| {
                (p[1].high - p[1].low)
                    .max((p[1].high - p[0].close).abs())
                    .max((p[1].low - p[0].close).abs())
            })
            .sum::<f64>()
            / (x.len() - 1) as f64
    };
    add(
        "range_expansion",
        (n >= 60)
            .then(|| ratio(range_mean(&b[n - 20..]), range_mean(&b[n - 60..n - 20])))
            .flatten(),
        60,
        "recent / prior true range",
        "volatility",
        &["high", "low", "close"],
    );
    let efficiency = (n >= 21).then(|| {
        let distance = b[n - 21..]
            .windows(2)
            .map(|p| (p[1].close - p[0].close).abs())
            .sum::<f64>();
        if distance > 0.0 {
            (last.close - b[n - 21].close).abs() / distance
        } else {
            0.0
        }
    });
    add(
        "efficiency_20",
        efficiency,
        21,
        "0–1",
        "structure",
        &["close"],
    );
    let channel = (n >= 21).then(|| {
        let prior = &b[n - 21..n - 1];
        (
            prior
                .iter()
                .map(|c| c.high)
                .fold(f64::NEG_INFINITY, f64::max),
            prior.iter().map(|c| c.low).fold(f64::INFINITY, f64::min),
        )
    });
    add(
        "prior_high_20",
        channel.map(|v| v.0),
        21,
        "price",
        "structure",
        &["high"],
    );
    add(
        "prior_low_20",
        channel.map(|v| v.1),
        21,
        "price",
        "structure",
        &["low"],
    );
    add(
        "breakout_20",
        channel.map(|(hi, lo)| {
            if last.close > hi {
                1.0
            } else if last.close < lo {
                -1.0
            } else {
                0.0
            }
        }),
        21,
        "-1 / 0 / +1",
        "structure",
        &["high", "low", "close"],
    );
    add(
        "false_breakout_20",
        channel.map(|(hi, lo)| {
            if last.high > hi && last.close <= hi {
                1.0
            } else if last.low < lo && last.close >= lo {
                -1.0
            } else {
                0.0
            }
        }),
        21,
        "upper rejection +1 / lower rejection -1",
        "structure",
        &["high", "low", "close"],
    );
    let mut highs = vec![];
    let mut lows = vec![];
    if n >= 5 {
        for i in 2..n - 2 {
            if (i - 2..=i + 2).all(|j| j == i || b[i].high > b[j].high) {
                highs.push(i);
            }
            if (i - 2..=i + 2).all(|j| j == i || b[i].low < b[j].low) {
                lows.push(i);
            }
        }
    }
    for (kind, indices) in [("high", &highs), ("low", &lows)] {
        let index = indices.last().copied();
        let level = index.map(|i| if kind == "high" { b[i].high } else { b[i].low });
        add(
            &format!("confirmed_pivot_{kind}"),
            level,
            5,
            "price",
            "structure",
            &["high", "low", "two subsequent closed candles"],
        );
        add(
            &format!("pivot_{kind}_confirmed_close_s"),
            index.map(|i| (b[i + 2].timestamp + seconds) as f64),
            5,
            "UTC seconds",
            "structure",
            &["high", "low", "two subsequent closed candles"],
        );
        add(
            &format!("distance_pivot_{kind}_atr"),
            level.and_then(|v| atr.and_then(|a| ratio(last.close - v, a))),
            29,
            "ATR",
            "structure",
            &["high", "low", "close", "confirmed pivot"],
        );
        let sequence = (indices.len() >= 2).then(|| {
            let a = indices[indices.len() - 2];
            let z = indices[indices.len() - 1];
            let delta = if kind == "high" {
                b[z].high - b[a].high
            } else {
                b[z].low - b[a].low
            };
            if delta > 0.0 {
                1.0
            } else if delta < 0.0 {
                -1.0
            } else {
                0.0
            }
        });
        add(
            &format!("swing_{kind}_sequence"),
            sequence,
            8,
            "higher +1 / equal 0 / lower -1",
            "structure",
            &["two confirmed pivots"],
        );
    }
    let range = last.high - last.low;
    add(
        "body_to_range",
        ratio((last.close - last.open).abs(), range),
        1,
        "ratio",
        "structure",
        &["open", "high", "low", "close"],
    );
    add(
        "upper_wick_to_range",
        ratio(last.high - last.open.max(last.close), range),
        1,
        "ratio",
        "structure",
        &["open", "high", "low", "close"],
    );
    add(
        "lower_wick_to_range",
        ratio(last.open.min(last.close) - last.low, range),
        1,
        "ratio",
        "structure",
        &["open", "high", "low", "close"],
    );
    // Broker tick counts are measured activity, not exchange-traded or real volume.
    let tick_mean = (n >= 21).then(|| {
        b[n - 21..n - 1]
            .iter()
            .map(|c| c.tick_volume as f64)
            .sum::<f64>()
            / 20.0
    });
    add(
        "relative_tick_volume_20",
        tick_mean.and_then(|v| ratio(last.tick_volume as f64, v)),
        21,
        "broker tick count / prior-20 mean",
        "tick_volume",
        &["tick_volume"],
    );
    add(
        "tick_volume_acceleration",
        (n >= 2)
            .then(|| {
                ratio(
                    last.tick_volume as f64 - b[n - 2].tick_volume as f64,
                    b[n - 2].tick_volume as f64,
                )
            })
            .flatten(),
        2,
        "relative change in broker tick count",
        "tick_volume",
        &["tick_volume"],
    );
    add(
        "bar_spread_points",
        last.spread_points,
        1,
        "broker points (bar reported)",
        "execution_quality",
        &["spread_points"],
    );
    add(
        "bar_spread_price",
        last.spread_points.map(|s| s * point),
        1,
        "price",
        "execution_quality",
        &["spread_points", "point_size"],
    );
    add(
        "bar_spread_to_atr",
        last.spread_points
            .and_then(|s| atr.and_then(|a| ratio(s * point, a))),
        29,
        "ratio",
        "execution_quality",
        &["spread_points", "point_size", "high", "low", "close"],
    );
    f
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegimeEvidence {
    pub version: String,
    pub label: String,
    pub votes: BTreeMap<String, String>,
    pub agreement_count: usize,
    pub rule: String,
}
fn classify(f: Option<&FeatureSet>) -> RegimeEvidence {
    let mut r = RegimeEvidence {
        version: REGIME_VERSION.into(),
        label: "UNKNOWN".into(),
        votes: BTreeMap::new(),
        agreement_count: 0,
        rule: "At least 60 complete expected closed bars are required".into(),
    };
    let Some(f) = f else {
        return r;
    };
    let direction = if val(f, "ema_5") > val(f, "ema_15") && val(f, "ema_15") > val(f, "ema_50") {
        "UP"
    } else if val(f, "ema_5") < val(f, "ema_15") && val(f, "ema_15") < val(f, "ema_50") {
        "DOWN"
    } else {
        "MIXED"
    };
    let momentum = if val(f, "rsi_14") > 55.0 && val(f, "roc_20_pct") > 0.0 {
        "UP"
    } else if val(f, "rsi_14") < 45.0 && val(f, "roc_20_pct") < 0.0 {
        "DOWN"
    } else {
        "NEUTRAL"
    };
    let efficiency = val(f, "efficiency_20");
    let strong = val(f, "adx_14") >= 25.0;
    let expanded = val(f, "range_expansion") >= 2.0;
    r.votes.insert("trend_order".into(), direction.into());
    r.votes.insert("momentum".into(), momentum.into());
    r.votes.insert(
        "directional_strength".into(),
        if strong { "STRONG" } else { "WEAK" }.into(),
    );
    r.votes.insert(
        "path_efficiency".into(),
        if efficiency >= 0.35 {
            "DIRECTIONAL"
        } else {
            "CHOPPY"
        }
        .into(),
    );
    r.votes.insert(
        "volatility".into(),
        if expanded {
            "EXPANDED"
        } else {
            "NORMAL_OR_UNDEFINED"
        }
        .into(),
    );
    r.agreement_count = usize::from(direction != "MIXED")
        + usize::from(momentum == direction)
        + usize::from(strong)
        + usize::from(efficiency >= 0.35);
    r.label = if expanded {
        "HIGH_VOLATILITY"
    } else if r.agreement_count == 4 {
        if direction == "UP" {
            "TREND_UP"
        } else {
            "TREND_DOWN"
        }
    } else if !strong && efficiency < 0.2 {
        "RANGE"
    } else {
        "TRANSITION"
    }
    .into();
    r.rule="Volatility expansion >=2 overrides trend; trend requires EMA order, agreeing RSI/ROC, ADX >=25 and efficiency >=0.35; range requires ADX <25 and efficiency <0.2. Agreement is a rule count, not a calibrated probability; feature families may be correlated.".into();
    r
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyEvidence {
    pub model_id: String,
    pub version: String,
    pub role: String,
    pub action: Side,
    pub reason: String,
    pub baseline_assessment: Option<Assessment>,
    pub broker_execution_authorized: bool,
}
pub struct ModelContext<'a> {
    pub bars: &'a [Candle],
    pub rules: &'a StrategyRules,
    pub features: Option<&'a FeatureSet>,
    pub regime: &'a RegimeEvidence,
    pub ready: bool,
    pub timeframe: Timeframe,
}
/// Models return evidence only. Registration grants no execution/risk authority.
pub trait QuantModel {
    fn id(&self) -> &'static str;
    fn evaluate(&self, ctx: &ModelContext<'_>) -> StrategyEvidence;
}
pub struct BaselineModel;
impl QuantModel for BaselineModel {
    fn id(&self) -> &'static str {
        "baseline"
    }
    fn evaluate(&self, c: &ModelContext<'_>) -> StrategyEvidence {
        let mut e = StrategyEvidence {
            model_id: self.id().into(),
            version: "rust-quant-v1".into(),
            role: "BASELINE_REFERENCE".into(),
            action: Side::Hold,
            reason: "Baseline supports M1 only".into(),
            baseline_assessment: None,
            broker_execution_authorized: false,
        };
        if c.timeframe != Timeframe::M1 {
            return e;
        }
        let start = c
            .bars
            .windows(2)
            .rposition(|p| p[1].timestamp - p[0].timestamp != 60)
            .map_or(0, |i| i + 1);
        let a = assess(if c.ready { &c.bars[start..] } else { &[] }, c.rules);
        e.action = a.action;
        e.reason = if c.ready {
            a.reason.clone()
        } else {
            "Point-in-time data is incomplete; no reference signal".into()
        };
        e.baseline_assessment = Some(a);
        e
    }
}
pub struct BreakoutResearchModel;
impl QuantModel for BreakoutResearchModel {
    fn id(&self) -> &'static str {
        "channel-breakout-research"
    }
    fn evaluate(&self, c: &ModelContext<'_>) -> StrategyEvidence {
        let mut e=StrategyEvidence{model_id:self.id().into(),version:"channel-20-v1".into(),role:"RESEARCH_ONLY".into(),action:Side::Hold,reason:"Requires complete data, a prior-20-bar breakout, aligned regime and bar spread/ATR <=0.25".into(),baseline_assessment:None,broker_execution_authorized:false};
        if let Some(f) = c.features.filter(|_| c.ready) {
            if f["bar_spread_to_atr"].value.is_some_and(|s| s <= 0.25) {
                if val(f, "breakout_20") > 0.0 && c.regime.label == "TREND_UP" {
                    e.action = Side::Buy;
                }
                if val(f, "breakout_20") < 0.0 && c.regime.label == "TREND_DOWN" {
                    e.action = Side::Sell;
                }
                if e.action != Side::Hold {
                    e.reason="Research-only channel breakout with regime and spread evidence. No execution permission.".into();
                }
            }
        }
        e
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisInput {
    pub market: MarketContract,
    pub frame: FrameContract,
    pub as_of_ms: i64,
    pub knowledge_sequence: i64,
    pub records: Vec<ObservedCandle>,
    pub baseline_rules: StrategyRules,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeatureSnapshot {
    pub feature_version: String,
    pub as_of_ms: i64,
    pub knowledge_sequence: i64,
    pub symbol: String,
    pub timeframe: Timeframe,
    pub readiness: String,
    pub blockers: Vec<String>,
    pub bar_count: usize,
    pub expected_latest_open: Option<i64>,
    pub latest_closed_open: Option<i64>,
    pub missing_expected: Vec<i64>,
    pub input_sequences: Vec<i64>,
    pub features: Option<FeatureSet>,
    pub regime: RegimeEvidence,
    pub strategies: Vec<StrategyEvidence>,
    pub broker_execution_authorized: bool,
}
pub fn evaluate(input: &AnalysisInput) -> Result<FeatureSnapshot, String> {
    if input.records.len() > 2000
        || input.as_of_ms <= 0
        || input.as_of_ms > 4_102_444_800_000
        || input.knowledge_sequence < 0
    {
        return Err("Invalid snapshot bounds".into());
    }
    DataConfig {
        source_id: "snapshot-validation".into(),
        history_bars: FEATURE_WINDOW,
        markets: vec![input.market.clone()],
    }
    .validate()?;
    if !input.baseline_rules.valid()
        || !input.market.timeframes.iter().any(|f| {
            f.timeframe == input.frame.timeframe && f.offset_seconds == input.frame.offset_seconds
        })
    {
        return Err("Snapshot frame or baseline rules do not match a valid contract".into());
    }
    let expected = input
        .market
        .expected_tail(&input.frame, input.as_of_ms, FEATURE_WINDOW);
    let mut selected: Vec<_> = input
        .records
        .iter()
        .filter(|r| {
            r.sequence <= input.knowledge_sequence
                && r.observed_at_ms <= input.as_of_ms
                && r.candle
                    .timestamp
                    .checked_add(input.frame.timeframe.seconds())
                    .and_then(|t| t.checked_mul(1000))
                    .is_some_and(|t| t <= input.as_of_ms)
                && expected.first().is_some_and(|t| r.candle.timestamp >= *t)
        })
        .collect();
    selected.sort_by_key(|r| r.candle.timestamp);
    let mut seen = BTreeSet::new();
    let mut sequences = BTreeSet::new();
    for r in &selected {
        input
            .market
            .validate_bar(&input.frame, &r.candle, input.as_of_ms)?;
        if r.sequence <= 0
            || r.observed_at_ms < (r.candle.timestamp + input.frame.timeframe.seconds()) * 1000
            || !seen.insert(r.candle.timestamp)
            || !sequences.insert(r.sequence)
        {
            return Err("Invalid or duplicate observation in snapshot".into());
        }
    }
    let bars: Vec<_> = selected.iter().map(|r| r.candle.clone()).collect();
    let last = bars.last().map(|b| b.timestamp);
    let missing: Vec<_> = expected
        .iter()
        .filter(|&&t| bars.first().is_some_and(|b| t >= b.timestamp) && !seen.contains(&t))
        .copied()
        .collect();
    let mut blockers = Vec::new();
    if bars.len() < 60 {
        blockers.push(format!("WARMUP: {} / 60 closed bars", bars.len()));
    }
    if !missing.is_empty() {
        blockers.push(format!(
            "GAPS: {} expected observations absent",
            missing.len()
        ));
    }
    if last.is_none() || last != expected.last().copied() {
        blockers.push("LATEST_EXPECTED_BAR_MISSING".into());
    }
    let ready = blockers.is_empty();
    let f = if missing.is_empty() && last == expected.last().copied() && !bars.is_empty() {
        Some(features(
            &bars,
            input.market.point_size,
            input.frame.timeframe.seconds(),
            input.as_of_ms,
        ))
    } else {
        None
    };
    let regime = classify(f.as_ref().filter(|_| ready));
    let context = ModelContext {
        bars: &bars,
        rules: &input.baseline_rules,
        features: f.as_ref(),
        regime: &regime,
        ready,
        timeframe: input.frame.timeframe,
    };
    let models: [&dyn QuantModel; 2] = [&BaselineModel, &BreakoutResearchModel];
    let strategies = models.iter().map(|m| m.evaluate(&context)).collect();
    Ok(FeatureSnapshot {
        feature_version: FEATURE_VERSION.into(),
        as_of_ms: input.as_of_ms,
        knowledge_sequence: input.knowledge_sequence,
        symbol: input.market.symbol.clone(),
        timeframe: input.frame.timeframe,
        readiness: if ready { "READY" } else { "BLOCKED" }.into(),
        blockers,
        bar_count: bars.len(),
        expected_latest_open: expected.last().copied(),
        latest_closed_open: last,
        missing_expected: missing,
        input_sequences: selected.iter().map(|r| r.sequence).collect(),
        features: f,
        regime,
        strategies,
        broker_execution_authorized: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::multidata::tests::{bars, market};
    fn input(tf: Timeframe) -> AnalysisInput {
        let records = bars(tf, 240);
        let as_of_ms = records.last().unwrap().observed_at_ms;
        AnalysisInput {
            market: market(tf),
            frame: market(tf).timeframes[0].clone(),
            as_of_ms,
            knowledge_sequence: 240,
            records,
            baseline_rules: StrategyRules::default(),
        }
    }
    #[test]
    fn deterministic_replay_all_six_frames() {
        for tf in Timeframe::ALL {
            let i = input(tf);
            let a = evaluate(&i).unwrap();
            assert_eq!(a.readiness, "READY");
            assert_eq!(
                serde_json::to_string(&a).unwrap(),
                serde_json::to_string(&evaluate(&i).unwrap()).unwrap()
            );
            assert_eq!(a.strategies.len(), 2);
            assert!(!a.broker_execution_authorized);
        }
    }
    #[test]
    fn future_and_late_observations_do_not_change_past() {
        let i = input(Timeframe::M1);
        let expected = serde_json::to_value(evaluate(&i).unwrap()).unwrap();
        let mut later = i.clone();
        let mut extra = bars(Timeframe::M1, 241).pop().unwrap();
        extra.candle.close = extra.candle.high;
        later.records.push(extra);
        assert_eq!(
            expected,
            serde_json::to_value(evaluate(&later).unwrap()).unwrap()
        );
        later.records[80].observed_at_ms = i.as_of_ms + 1;
        assert_eq!(evaluate(&later).unwrap().readiness, "BLOCKED");
    }
    #[test]
    fn late_gap_repair_is_not_retroactive() {
        let mut i = input(Timeframe::M5);
        i.records[100].observed_at_ms = i.as_of_ms + 1;
        i.records[100].sequence = 241;
        let a = evaluate(&i).unwrap();
        assert!(a.features.is_none());
        assert_eq!(a.missing_expected.len(), 1);
        i.as_of_ms += 1;
        i.knowledge_sequence = 241;
        assert_eq!(evaluate(&i).unwrap().readiness, "READY");
    }
    #[test]
    fn same_millisecond_knowledge_sequence_excludes_late_fill() {
        let mut i = input(Timeframe::H1);
        i.records[100].sequence = 241;
        assert_eq!(evaluate(&i).unwrap().readiness, "BLOCKED");
        i.knowledge_sequence = 241;
        assert_eq!(evaluate(&i).unwrap().readiness, "READY");
    }
    #[test]
    fn spread_missing_is_unknown_not_zero() {
        let mut i = input(Timeframe::M15);
        i.records.last_mut().unwrap().candle.spread_points = None;
        let a = evaluate(&i).unwrap();
        assert!(a.features.unwrap()["bar_spread_to_atr"].value.is_none());
        assert_eq!(a.strategies[1].action, Side::Hold);
    }
    #[test]
    fn channel_uses_prior_bars_and_pivot_waits_two_bars() {
        let mut i = input(Timeframe::M1);
        let n = i.records.len();
        let previous_max = i.records[n - 21..n - 1]
            .iter()
            .map(|r| r.candle.high)
            .fold(0.0, f64::max);
        let last = &mut i.records[n - 1].candle;
        last.close = previous_max + 0.01;
        last.high = last.close + 0.001;
        let last_high = last.high;
        let a = evaluate(&i).unwrap();
        let f = a.features.unwrap();
        assert_eq!(f["prior_high_20"].value, Some(previous_max));
        assert_eq!(f["breakout_20"].value, Some(1.0));
        assert!(f["confirmed_pivot_high"].value.unwrap() < last_high);
    }
    #[test]
    fn baseline_is_exact_legacy_assessment() {
        let i = input(Timeframe::M1);
        let a = evaluate(&i).unwrap();
        let old = assess(
            &i.records
                .iter()
                .map(|r| r.candle.clone())
                .collect::<Vec<_>>(),
            &i.baseline_rules,
        );
        assert_eq!(
            serde_json::to_value(old).unwrap(),
            serde_json::to_value(a.strategies[0].baseline_assessment.as_ref().unwrap()).unwrap()
        );
    }
    #[test]
    fn flat_series_is_finite_and_range() {
        let mut i = input(Timeframe::D1);
        for r in &mut i.records {
            r.candle.open = 1.0;
            r.candle.close = 1.0;
            r.candle.high = 1.0;
            r.candle.low = 1.0;
        }
        let a = evaluate(&i).unwrap();
        assert_eq!(a.regime.label, "RANGE");
        assert_eq!(
            a.features.as_ref().unwrap()["bar_spread_to_atr"].value,
            None
        );
        assert!(serde_json::to_string(&a).is_ok());
    }
    #[test]
    fn regime_requires_agreement_and_volatility_can_override() {
        let mut f = FeatureSet::new();
        for (k, v) in [
            ("ema_5", 3.0),
            ("ema_15", 2.0),
            ("ema_50", 1.0),
            ("rsi_14", 60.0),
            ("roc_20_pct", 2.0),
            ("adx_14", 35.0),
            ("efficiency_20", 0.6),
            ("range_expansion", 1.0),
        ] {
            put(&mut f, k, Some(v), "test", "test");
        }
        assert_eq!(classify(Some(&f)).label, "TREND_UP");
        f.get_mut("rsi_14").unwrap().value = Some(40.0);
        assert_eq!(classify(Some(&f)).label, "TRANSITION");
        f.get_mut("range_expansion").unwrap().value = Some(2.5);
        assert_eq!(classify(Some(&f)).label, "HIGH_VOLATILITY");
    }
    #[test]
    fn each_feature_has_its_own_warmup_and_cutoff() {
        let mut i = input(Timeframe::M1);
        i.records.drain(..180);
        let a = evaluate(&i).unwrap();
        assert_eq!(a.readiness, "READY");
        let f = a.features.unwrap();
        assert_eq!(f["ema_50"].validity, "READY");
        assert_eq!(f["ema_200"].validity, "WARMUP");
        assert_eq!(f["ema_200"].warmup_bars, 201);
        assert_eq!(f["ema_200"].available_bars, 60);
        assert!(f["ema_200"].value.is_none());
        assert_eq!(f["ema_50"].calculated_at_ms, i.as_of_ms);
        let mut i = input(Timeframe::M1);
        i.records.drain(..39);
        assert_eq!(
            evaluate(&i).unwrap().features.unwrap()["ema_200"].validity,
            "READY"
        );
    }
    #[test]
    fn short_history_exposes_partial_features_but_no_signal() {
        let mut i = input(Timeframe::M1);
        i.records.drain(..226);
        let a = evaluate(&i).unwrap();
        assert_eq!(a.readiness, "BLOCKED");
        let f = a.features.unwrap();
        assert_eq!(f["ema_5"].validity, "READY");
        assert_eq!(f["rsi_14"].validity, "WARMUP");
        assert_eq!(a.regime.label, "UNKNOWN");
        assert!(a.strategies.iter().all(|s| s.action == Side::Hold));
    }
    #[test]
    fn tick_volume_is_relative_measured_activity_with_unknown_zero_denominator() {
        let mut i = input(Timeframe::M5);
        i.records.last_mut().unwrap().candle.tick_volume = 500;
        let f = evaluate(&i).unwrap().features.unwrap();
        assert_eq!(f["relative_tick_volume_20"].value, Some(5.0));
        assert!(f["relative_tick_volume_20"]
            .unit
            .contains("broker tick count"));
        for r in &mut i.records {
            r.candle.tick_volume = 0;
        }
        let f = evaluate(&i).unwrap().features.unwrap();
        assert!(f["relative_tick_volume_20"].value.is_none());
        assert_eq!(f["relative_tick_volume_20"].validity, "UNAVAILABLE");
    }
    #[test]
    fn low_pivot_is_visible_only_after_two_completed_following_bars() {
        let mut i = input(Timeframe::M15);
        let n = i.records.len();
        for (j, r) in i.records.iter_mut().enumerate() {
            let price = 1.0 + j as f64 * 0.001;
            r.candle.open = price;
            r.candle.close = price;
            r.candle.high = price + 0.001;
            r.candle.low = price - 0.001;
        }
        i.records[n - 3].candle.low = 0.5;
        let f = evaluate(&i).unwrap().features.unwrap();
        assert_eq!(f["confirmed_pivot_low"].value, Some(0.5));
        assert_eq!(
            f["pivot_low_confirmed_close_s"].value,
            Some((i.as_of_ms / 1000) as f64)
        );
        i.as_of_ms -= Timeframe::M15.seconds() * 1000;
        assert!(
            evaluate(&i).unwrap().features.unwrap()["confirmed_pivot_low"]
                .value
                .is_none()
        );
    }
    #[test]
    fn new_features_are_prefix_invariant_on_every_native_frame() {
        for tf in Timeframe::ALL {
            let i = input(tf);
            let expected = serde_json::to_value(evaluate(&i).unwrap()).unwrap();
            let mut with_future = i.clone();
            let mut future = bars(tf, 241).pop().unwrap();
            future.candle.close = 1000.0;
            future.candle.high = 1001.0;
            with_future.records.push(future);
            assert_eq!(
                expected,
                serde_json::to_value(evaluate(&with_future).unwrap()).unwrap()
            );
        }
    }
}

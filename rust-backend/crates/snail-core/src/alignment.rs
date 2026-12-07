//! Common-cutoff, receive-time-aware market evidence. No order authority.
use crate::{
    intelligence::{evaluate, AnalysisInput, FeatureSnapshot},
    multidata::{DataConfig, MarketContract, ObservedCandle, Timeframe, FEATURE_WINDOW},
    StrategyRules,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const ALIGNMENT_VERSION: &str = "aligned-market-1.2.0";
pub fn default_required_features() -> Vec<String> {
    ["ema_200", "ema_50", "rsi_14", "atr_14", "adx_14"]
        .iter()
        .map(|v| (*v).into())
        .collect()
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlignmentInput {
    pub market: MarketContract,
    pub as_of_ms: i64,
    pub knowledge_sequence: i64,
    pub records: Vec<ObservedCandle>,
    pub required_timeframes: Vec<Timeframe>,
    pub required_features: Vec<String>,
    pub baseline_rules: StrategyRules,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeframeEvidence {
    pub required: bool,
    pub ready: bool,
    pub data_fresh: bool,
    pub trend_direction: String,
    pub momentum_state: String,
    pub structure_state: String,
    pub volatility_state: String,
    pub missing_information: Vec<String>,
    pub snapshot: FeatureSnapshot,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlignedMarketSnapshot {
    pub version: String,
    pub symbol: String,
    pub as_of_ms: i64,
    pub knowledge_sequence: i64,
    pub readiness: String,
    pub reasons_for_abstention: Vec<String>,
    pub required_timeframes: Vec<Timeframe>,
    pub required_features: Vec<String>,
    pub frames: Vec<TimeframeEvidence>,
    pub required_ready: usize,
    pub evidence_completeness: f64,
    pub up_votes: usize,
    pub down_votes: usize,
    pub neutral_votes: usize,
    pub directional_agreement: Option<f64>,
    pub conflicting_evidence: Vec<String>,
    pub higher_timeframe_context: Vec<String>,
    pub lower_timeframe_confirmation: Vec<String>,
    pub setup_quality: String,
    pub uncertainty: String,
    pub broker_execution_authorized: bool,
}
pub fn align(input: &AlignmentInput) -> Result<AlignedMarketSnapshot, String> {
    DataConfig {
        source_id: "alignment-validation".into(),
        history_bars: FEATURE_WINDOW,
        markets: vec![input.market.clone()],
    }
    .validate()?;
    let required: BTreeSet<_> = input.required_timeframes.iter().copied().collect();
    let names: BTreeSet<_> = input.required_features.iter().collect();
    if input.records.len() > 12_000
        || required.is_empty()
        || required.len() != input.required_timeframes.len()
        || names.is_empty()
        || names.len() != input.required_features.len()
        || names.len() > 64
        || names.iter().any(|n| n.is_empty() || n.len() > 100)
        || required
            .iter()
            .any(|tf| !input.market.timeframes.iter().any(|f| f.timeframe == *tf))
    {
        return Err("Invalid alignment requirements or bounded evidence".into());
    }
    if input.records.iter().any(|r| {
        r.candle.symbol != input.market.symbol
            || !input
                .market
                .timeframes
                .iter()
                .any(|f| f.timeframe.name() == r.candle.timeframe)
    }) {
        return Err("Mixed market or unconfigured timeframe in alignment evidence".into());
    }
    let mut frames = vec![];
    let mut blockers = vec![];
    let mut contracts = input.market.timeframes.clone();
    contracts.sort_by_key(|f| f.timeframe);
    for frame in contracts {
        let tf = frame.timeframe;
        let snapshot = evaluate(&AnalysisInput {
            market: input.market.clone(),
            frame,
            as_of_ms: input.as_of_ms,
            knowledge_sequence: input.knowledge_sequence,
            records: input
                .records
                .iter()
                .filter(|r| r.candle.timeframe == tf.name())
                .cloned()
                .collect(),
            baseline_rules: input.baseline_rules.clone(),
        })?;
        let mut missing = snapshot.blockers.clone();
        for name in &input.required_features {
            if snapshot
                .features
                .as_ref()
                .and_then(|f| f.get(name))
                .is_none_or(|f| f.validity != "READY" || f.value.is_none_or(|v| !v.is_finite()))
            {
                missing.push(format!("FEATURE_NOT_READY:{name}"));
            }
        }
        let ready = missing.is_empty();
        if required.contains(&tf) && !ready {
            blockers.extend(missing.iter().map(|b| format!("{}:{b}", tf.name())));
        }
        let value = |key: &str| {
            snapshot
                .features
                .as_ref()
                .and_then(|f| f.get(key))
                .and_then(|f| f.value)
        };
        let trend = match value("ema_15").zip(value("ema_50")) {
            Some((a, b)) if snapshot.readiness == "READY" => {
                if a > b {
                    "UP"
                } else if a < b {
                    "DOWN"
                } else {
                    "NEUTRAL"
                }
            }
            _ => "UNKNOWN",
        };
        let momentum = match value("rsi_14").zip(value("roc_20_pct")) {
            Some((r, v)) if snapshot.readiness == "READY" => {
                if r > 55.0 && v > 0.0 {
                    "UP"
                } else if r < 45.0 && v < 0.0 {
                    "DOWN"
                } else {
                    "NEUTRAL"
                }
            }
            _ => "UNKNOWN",
        };
        let structure = match value("breakout_20") {
            Some(v) if snapshot.readiness == "READY" => {
                if v > 0.0 {
                    "BREAKOUT_UP"
                } else if v < 0.0 {
                    "BREAKOUT_DOWN"
                } else {
                    "INSIDE_PRIOR_RANGE"
                }
            }
            _ => "UNKNOWN",
        };
        let volatility = match value("range_expansion") {
            Some(v) if snapshot.readiness == "READY" => {
                if v >= 2.0 {
                    "EXPANDED"
                } else if v <= 0.5 {
                    "CONTRACTED"
                } else {
                    "NORMAL"
                }
            }
            _ => "UNKNOWN",
        };
        frames.push(TimeframeEvidence {
            required: required.contains(&tf),
            ready,
            data_fresh: snapshot.latest_closed_open.is_some()
                && snapshot.latest_closed_open == snapshot.expected_latest_open,
            trend_direction: trend.into(),
            momentum_state: momentum.into(),
            structure_state: structure.into(),
            volatility_state: volatility.into(),
            missing_information: missing,
            snapshot,
        });
    }
    let required_ready = frames.iter().filter(|f| f.required && f.ready).count();
    let vote_count = |direction: &str| {
        frames
            .iter()
            .filter(|f| f.ready && f.trend_direction == direction)
            .count()
    };
    let up = vote_count("UP");
    let down = vote_count("DOWN");
    let neutral = vote_count("NEUTRAL");
    let mut conflicts = vec![];
    if up > 0 && down > 0 {
        conflicts.push("CROSS_TIMEFRAME_DIRECTION_DISAGREEMENT".into());
    }
    for f in &frames {
        if f.ready
            && matches!(f.trend_direction.as_str(), "UP" | "DOWN")
            && matches!(f.momentum_state.as_str(), "UP" | "DOWN")
            && f.trend_direction != f.momentum_state
        {
            conflicts.push(format!(
                "{}:TREND_MOMENTUM_DISAGREEMENT",
                f.snapshot.timeframe.name()
            ));
        }
    }
    let context = |higher: bool| {
        frames
            .iter()
            .filter(|f| {
                if higher {
                    matches!(f.snapshot.timeframe, Timeframe::H4 | Timeframe::D1)
                } else {
                    matches!(f.snapshot.timeframe, Timeframe::M1 | Timeframe::M5)
                }
            })
            .map(|f| {
                format!(
                    "{}:{}:{}",
                    f.snapshot.timeframe.name(),
                    f.trend_direction,
                    if f.ready { "READY" } else { "INCOMPLETE" }
                )
            })
            .collect()
    };
    let ready = blockers.is_empty();
    Ok(AlignedMarketSnapshot {
        version: ALIGNMENT_VERSION.into(),
        symbol: input.market.symbol.clone(),
        as_of_ms: input.as_of_ms,
        knowledge_sequence: input.knowledge_sequence,
        readiness: if ready { "READY" } else { "BLOCKED" }.into(),
        reasons_for_abstention: blockers,
        required_timeframes: required.into_iter().collect(),
        required_features: names.into_iter().cloned().collect(),
        evidence_completeness: required_ready as f64 / input.required_timeframes.len() as f64,
        required_ready,
        up_votes: up,
        down_votes: down,
        neutral_votes: neutral,
        directional_agreement: (up + down > 0).then(|| up.max(down) as f64 / (up + down) as f64),
        higher_timeframe_context: context(true),
        lower_timeframe_confirmation: context(false),
        setup_quality: if !ready {
            "ABSTAIN_INCOMPLETE"
        } else if !conflicts.is_empty() {
            "CONFLICTING_EVIDENCE"
        } else if up + down > 0 {
            "DIRECTIONAL_EVIDENCE"
        } else {
            "NEUTRAL_EVIDENCE"
        }
        .into(),
        uncertainty:
            "Rule-based evidence counts; no calibrated probability or executable setup is implied"
                .into(),
        conflicting_evidence: conflicts,
        frames,
        broker_execution_authorized: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::multidata::{
        tests::{bars, market},
        FrameContract,
    };
    fn input() -> AlignmentInput {
        let cutoff = 1_800_000_000_i64 / 86400 * 86400 * 1000;
        let mut market = market(Timeframe::M1);
        market.timeframes = Timeframe::ALL
            .iter()
            .map(|&timeframe| FrameContract {
                timeframe,
                offset_seconds: 0,
            })
            .collect();
        let mut records = vec![];
        for tf in Timeframe::ALL {
            for (i, mut r) in bars(tf, 240).into_iter().enumerate() {
                r.candle.timestamp = cutoff / 1000 - (240 - i as i64) * tf.seconds();
                r.observed_at_ms = (r.candle.timestamp + tf.seconds()) * 1000;
                r.sequence = records.len() as i64 + 1;
                records.push(r);
            }
        }
        AlignmentInput {
            market,
            as_of_ms: cutoff,
            knowledge_sequence: records.len() as i64,
            records,
            required_timeframes: Timeframe::ALL.to_vec(),
            required_features: default_required_features(),
            baseline_rules: StrategyRules::default(),
        }
    }
    fn encoded(i: &AlignmentInput) -> serde_json::Value {
        serde_json::to_value(align(i).unwrap()).unwrap()
    }
    #[test]
    fn all_six_share_cutoff_and_known_completed_evidence() {
        let i = input();
        let a = align(&i).unwrap();
        assert_eq!(a.readiness, "READY");
        assert_eq!(a.required_ready, 6);
        assert_eq!(a.evidence_completeness, 1.0);
        assert!(!a.broker_execution_authorized);
        for f in a.frames {
            assert_eq!(f.snapshot.as_of_ms, i.as_of_ms);
            assert_eq!(f.snapshot.knowledge_sequence, i.knowledge_sequence);
            assert_eq!(
                (f.snapshot.latest_closed_open.unwrap() + f.snapshot.timeframe.seconds()) * 1000,
                i.as_of_ms
            );
            assert!(f.ready && f.data_fresh);
        }
    }
    #[test]
    fn future_candles_and_late_receipts_cannot_change_frozen_alignment() {
        let i = input();
        let expected = encoded(&i);
        let mut later = i.clone();
        for tf in Timeframe::ALL {
            let mut r = later
                .records
                .iter()
                .find(|r| r.candle.timeframe == tf.name())
                .unwrap()
                .clone();
            r.candle.timestamp = i.as_of_ms / 1000;
            r.candle.high = 1000.0;
            r.candle.close = 900.0;
            r.observed_at_ms = i.as_of_ms + tf.seconds() * 1000;
            r.sequence = later.records.len() as i64 + 1;
            later.records.push(r);
        }
        assert_eq!(expected, encoded(&later));
        later.records[100].observed_at_ms = i.as_of_ms + 1;
        assert_eq!(align(&later).unwrap().readiness, "BLOCKED");
        assert_eq!(expected, encoded(&i));
    }
    #[test]
    fn missing_required_frame_blocks_but_optional_frame_is_explicit() {
        let mut i = input();
        i.records.retain(|r| r.candle.timeframe != "H4");
        let a = align(&i).unwrap();
        assert_eq!(a.readiness, "BLOCKED");
        assert!(a
            .reasons_for_abstention
            .iter()
            .any(|r| r.starts_with("H4:")));
        i.required_timeframes = vec![Timeframe::M1];
        let a = align(&i).unwrap();
        assert_eq!(a.readiness, "READY");
        assert_eq!(a.evidence_completeness, 1.0);
        assert!(a
            .frames
            .iter()
            .any(|f| f.snapshot.timeframe == Timeframe::H4 && !f.ready && !f.required));
    }
    #[test]
    fn stale_required_frame_and_unknown_feature_abstain() {
        let mut i = input();
        let index = i
            .records
            .iter()
            .rposition(|r| r.candle.timeframe == "H1")
            .unwrap();
        i.records.remove(index);
        let a = align(&i).unwrap();
        assert_eq!(a.readiness, "BLOCKED");
        assert!(
            !a.frames
                .iter()
                .find(|f| f.snapshot.timeframe == Timeframe::H1)
                .unwrap()
                .data_fresh
        );
        let mut i = input();
        i.required_features.push("nonexistent_feature".into());
        assert_eq!(align(&i).unwrap().readiness, "BLOCKED");
    }
    #[test]
    fn sixty_bar_baseline_does_not_satisfy_ema200_alignment() {
        let mut i = input();
        let minimum = i.as_of_ms / 1000 - 60 * 60;
        i.records
            .retain(|r| r.candle.timeframe != "M1" || r.candle.timestamp >= minimum);
        let a = align(&i).unwrap();
        assert_eq!(a.readiness, "BLOCKED");
        assert!(a
            .reasons_for_abstention
            .contains(&"M1:FEATURE_NOT_READY:ema_200".into()));
        let f = a
            .frames
            .iter()
            .find(|f| f.snapshot.timeframe == Timeframe::M1)
            .unwrap();
        assert_eq!(f.snapshot.readiness, "READY");
        assert!(!f.ready);
    }
    #[test]
    fn same_millisecond_sequence_ceiling_blocks_later_gap_fill() {
        let mut i = input();
        i.records[100].sequence = i.knowledge_sequence + 1;
        assert_eq!(align(&i).unwrap().readiness, "BLOCKED");
        i.knowledge_sequence += 1;
        assert_eq!(align(&i).unwrap().readiness, "READY");
    }
    #[test]
    fn directional_disagreement_is_evidence_not_automatic_consensus() {
        let mut i = input();
        for (index, r) in i.records.iter_mut().enumerate() {
            let direction = if r.candle.timeframe == "D1" {
                1.0
            } else {
                -1.0
            };
            let price = 2.0 + direction * (index % 240) as f64 * 0.001;
            r.candle.open = price;
            r.candle.close = price;
            r.candle.high = price + 0.001;
            r.candle.low = price - 0.001;
        }
        let a = align(&i).unwrap();
        assert_eq!(a.readiness, "READY");
        assert_eq!(a.up_votes, 1);
        assert_eq!(a.down_votes, 5);
        assert!(a
            .conflicting_evidence
            .contains(&"CROSS_TIMEFRAME_DIRECTION_DISAGREEMENT".into()));
        assert_eq!(a.setup_quality, "CONFLICTING_EVIDENCE");
        assert!(!a.broker_execution_authorized);
    }
    #[test]
    fn mixed_markets_duplicate_frames_and_observations_are_rejected() {
        let mut i = input();
        i.records[0].candle.symbol = "OTHER".into();
        assert!(align(&i).is_err());
        let mut i = input();
        i.required_timeframes.push(Timeframe::M1);
        assert!(align(&i).is_err());
        let mut i = input();
        i.records.push(i.records[0].clone());
        assert!(align(&i).is_err());
    }
    #[test]
    fn input_roundtrip_replays_identically() {
        let i = input();
        let raw = serde_json::to_string(&i).unwrap();
        let copy: AlignmentInput = serde_json::from_str(&raw).unwrap();
        assert_eq!(encoded(&i), encoded(&copy));
    }
}

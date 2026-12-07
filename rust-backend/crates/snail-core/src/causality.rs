//! Sampled prefix-invariance diagnostic. It is not a general proof against leakage.
use crate::{
    backtest::{replay, ReplayConfig, ReplayReport},
    Candle,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CausalityReport {
    pub passed: bool,
    pub cutoffs: Vec<i64>,
    pub equity_points_compared: usize,
    pub closed_trades_compared: usize,
    pub failures: Vec<String>,
    pub limitations: Vec<String>,
}

fn compare(full: &ReplayReport, part: &ReplayReport, cutoff: i64) -> Result<bool, String> {
    let full_equity: Vec<_> = full
        .equity_curve
        .iter()
        .filter(|p| p.timestamp <= cutoff)
        .collect();
    // A close at cutoff and the following bar's open can share a timestamp.
    // Exclude those boundary trades from both sides instead of conflating phases.
    let full_trades: Vec<_> = full.trades.iter().filter(|t| t.exit_bar < cutoff).collect();
    let part_trades: Vec<_> = part.trades.iter().filter(|t| t.exit_bar < cutoff).collect();
    let encode = |v| serde_json::to_value(v).map_err(|e| format!("Comparison serialization: {e}"));
    let eq = encode(full_equity)? == encode(part.equity_curve.iter().collect())?;
    Ok(eq
        && serde_json::to_value(full_trades).map_err(|e| e.to_string())?
            == serde_json::to_value(part_trades).map_err(|e| e.to_string())?)
}

pub fn audit(bars: &[Candle], cfg: &ReplayConfig) -> Result<CausalityReport, String> {
    let times: Vec<_> = bars
        .iter()
        .map(|b| b.timestamp)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if times.len() < 240 || bars.len() > 100_000 {
        return Err(
            "Causality audit needs at least 240 timestamps and at most 100,000 bars".into(),
        );
    }
    let mut config = cfg.clone();
    config.liquidate_at_end = false;
    let full = replay(bars, &config)?;
    let cuts: Vec<_> = [times.len() / 4, times.len() / 2, times.len() * 3 / 4]
        .into_iter()
        .filter(|i| *i >= 60 && *i < times.len())
        .map(|i| times[i])
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut report=CausalityReport{passed:false,cutoffs:cuts,equity_points_compared:0,closed_trades_compared:0,failures:vec![],limitations:vec![
        "Sampled prefix check only; untested cutoffs and untriggered branches may contain leakage.".into(),
        "Does not establish data authenticity, AI training chronology, freedom from strategy-selection bias or profitability.".into(),
        "End liquidation is disabled; trades closing exactly at a cutoff are excluded because bar-close and next-open timestamps can coincide. Research audits use pre-holdout data only.".into()]};
    for cutoff in &report.cutoffs {
        let prefix: Vec<_> = bars
            .iter()
            .filter(|b| b.timestamp < *cutoff)
            .cloned()
            .collect();
        let part = replay(&prefix, &config)?;
        report.equity_points_compared += part.equity_curve.len();
        report.closed_trades_compared +=
            part.trades.iter().filter(|t| t.exit_bar < *cutoff).count();
        if !compare(&full, &part, *cutoff)? {
            report
                .failures
                .push(format!("Future-data sensitivity at cutoff {cutoff}"));
        }
    }
    report.passed = !report.cutoffs.is_empty() && report.failures.is_empty();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Vec<Candle>, ReplayConfig) {
        let mut cfg: ReplayConfig =
            serde_json::from_str(include_str!("../../../examples/replay_config.example.json"))
                .unwrap();
        cfg.rules.min_quant_score = 0.0;
        cfg.rules.min_adx = 0.0;
        let bars = (0..600)
            .map(|i| {
                let close = 1.1 + 0.0005 * (i as f64 / 4.0).sin() + i as f64 * 0.00001;
                Candle {
                    symbol: "EURUSD".into(),
                    timeframe: "M1".into(),
                    timestamp: 1700000040 + i * 60,
                    open: close,
                    high: close + 0.0003,
                    low: close - 0.0003,
                    close,
                    tick_volume: 100,
                    spread_points: Some(2.0),
                }
            })
            .collect();
        (bars, cfg)
    }
    #[test]
    fn prefix_audit_compares_real_trades_and_equity() {
        let (bars, cfg) = fixture();
        let r = audit(&bars, &cfg).unwrap();
        assert!(r.passed, "{:?}", r.failures);
        assert_eq!(r.cutoffs.len(), 3);
        assert!(r.equity_points_compared > 0);
        assert!(r.closed_trades_compared > 0);
    }
    #[test]
    fn comparator_detects_changed_past_equity() {
        let (bars, cfg) = fixture();
        let full = replay(&bars, &cfg).unwrap();
        let mut part = replay(&bars[..300], &cfg).unwrap();
        assert!(compare(&full, &part, bars[300].timestamp).unwrap());
        part.equity_curve[0].equity += 1.0;
        assert!(!compare(&full, &part, bars[300].timestamp).unwrap());
    }
    #[test]
    fn short_history_is_not_a_pass() {
        let (bars, cfg) = fixture();
        assert!(audit(&bars[..100], &cfg).is_err());
    }
}

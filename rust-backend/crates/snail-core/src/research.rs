//! Chronological parameter selection and a final holdout excluded from selection.
use crate::{
    backtest::{replay, ClosedTrade, ReplayConfig, ReplayReport},
    Candle,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DatasetKind {
    Synthetic,
    OperatorReportedBroker,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchPlan {
    pub dataset_label: String,
    pub dataset_kind: DatasetKind,
    pub candidates: Vec<ReplayConfig>,
    pub train_minutes: usize,
    pub test_minutes: usize,
    pub holdout_minutes: usize,
    pub min_closed_trades: usize,
    pub min_independent_days: usize,
    pub max_drawdown_percent: f64,
    pub stress_cost_multiplier: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Score {
    pub candidate: usize,
    pub net_pnl: f64,
    pub drawdown: f64,
    pub trades: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fold {
    pub train_end: i64,
    pub test_start: i64,
    pub test_end: i64,
    pub selected: usize,
    pub training_scores: Vec<Score>,
    pub test: ReplayReport,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResearchReport {
    pub schema: String,
    #[serde(default)]
    pub causality: Option<crate::causality::CausalityReport>,
    pub dataset_label: String,
    pub dataset_kind: DatasetKind,
    pub selected_candidate: usize,
    pub selected_config: ReplayConfig,
    pub final_selection_scores: Vec<Score>,
    pub folds: Vec<Fold>,
    pub holdout: ReplayReport,
    pub stressed_holdout: ReplayReport,
    pub independent_days: usize,
    pub lower_mean_r_95: Option<f64>,
    pub paper_candidate_qualified: bool,
    pub rejection_reasons: Vec<String>,
    pub limitations: Vec<String>,
}
fn window(
    bars: &[Candle],
    c: &ReplayConfig,
    start: i64,
    end: i64,
    warm: bool,
    m: f64,
) -> Result<ReplayReport, String> {
    let mut c = c.clone();
    c.trade_start_timestamp = Some(start);
    c.liquidate_at_end = true;
    c.roundtrip_commission_per_lot *= m;
    c.execution.roundtrip_commission_per_lot *= m;
    c.execution.adverse_slippage_ticks *= m;
    c.execution.financing_per_lot_day *= m;
    let first = if warm { start - 240 * 60 } else { start };
    let bars: Vec<_> = bars
        .iter()
        .filter(|b| b.timestamp >= first && b.timestamp < end)
        .map(|b| {
            let mut b = b.clone();
            b.spread_points = b.spread_points.map(|v| v * m);
            b
        })
        .collect();
    replay(&bars, &c)
}
fn select(
    bars: &[Candle],
    p: &ResearchPlan,
    start: i64,
    end: i64,
) -> Result<(usize, Vec<Score>), String> {
    let mut scores = vec![];
    for (i, c) in p.candidates.iter().enumerate() {
        let r = window(bars, c, start, end, false, 1.0)?;
        scores.push(Score {
            candidate: i,
            net_pnl: r.realized_pnl,
            drawdown: r.max_marked_equity_drawdown_percent,
            trades: r.closed_trades,
        });
    }
    let best = scores
        .iter()
        .filter(|s| s.trades > 0 && s.drawdown <= p.max_drawdown_percent)
        .max_by(|a, b| {
            a.net_pnl
                .total_cmp(&b.net_pnl)
                .then_with(|| b.candidate.cmp(&a.candidate))
        })
        .map(|s| s.candidate)
        .unwrap_or(0);
    Ok((best, scores))
}
pub fn lower_mean_r(trades: &[ClosedTrade]) -> (usize, Option<f64>) {
    let mut days: BTreeMap<i64, Vec<f64>> = BTreeMap::new();
    for t in trades {
        days.entry(t.exit_bar.div_euclid(86400))
            .or_default()
            .push(t.r_multiple);
    }
    let n = days.len();
    if n < 2 {
        return (n, None);
    }
    let clusters: Vec<_> = days.values().collect();
    let mut seed = 0x5aa15aa1_u64;
    let mut samples = Vec::with_capacity(2000);
    for _ in 0..2000 {
        let (mut sum, mut count) = (0.0, 0);
        for _ in 0..n {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let d = clusters[(seed as usize) % n];
            sum += d.iter().sum::<f64>();
            count += d.len();
        }
        samples.push(sum / count as f64);
    }
    samples.sort_by(f64::total_cmp);
    (n, Some(samples[49]))
}
pub fn evaluate(bars: &[Candle], p: &ResearchPlan) -> Result<ResearchReport, String> {
    if p.dataset_label.is_empty()
        || p.dataset_label.len() > 200
        || p.candidates.is_empty()
        || p.candidates.len() > 8
        || bars.len() > 100000
        || bars.len() * p.candidates.len() > 400000
        || !(240..=100000).contains(&p.train_minutes)
        || !(60..=100000).contains(&p.test_minutes)
        || !(60..=100000).contains(&p.holdout_minutes)
        || p.min_closed_trades < 20
        || p.min_independent_days < 20
        || !(0.1..=20.0).contains(&p.max_drawdown_percent)
        || !(1.5..=5.0).contains(&p.stress_cost_multiplier)
    {
        return Err(
            "Invalid research plan or workload; require at least 20 trades and 20 exit days".into(),
        );
    }
    let times: Vec<_> = bars
        .iter()
        .map(|b| b.timestamp)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if times.len() < p.train_minutes + p.test_minutes + p.holdout_minutes {
        return Err("Insufficient chronology for train/test/untouched holdout".into());
    }
    let hold = times.len() - p.holdout_minutes;
    if (hold - p.train_minutes) / p.test_minutes > 50 {
        return Err("At most 50 walk-forward folds".into());
    }
    let base = &p.candidates[0];
    for c in &p.candidates {
        if c.initial_equity != base.initial_equity
            || serde_json::to_string(&c.specs).unwrap()
                != serde_json::to_string(&base.specs).unwrap()
        {
            return Err("Candidates must share capital and contract specs".into());
        }
        c.policy()?;
    }
    let mut folds = vec![];
    let mut split = p.train_minutes;
    while split + p.test_minutes <= hold {
        let (selected, training_scores) =
            select(bars, p, times[split - p.train_minutes], times[split])?;
        let end = times[split + p.test_minutes - 1] + 60;
        let test = window(bars, &p.candidates[selected], times[split], end, true, 1.0)?;
        folds.push(Fold {
            train_end: times[split],
            test_start: times[split],
            test_end: end,
            selected,
            training_scores,
            test,
        });
        split += p.test_minutes;
    }
    let (selected, final_selection_scores) = select(bars, p, times[0], times[hold])?;
    let cfg = p.candidates[selected].clone();
    let end = times.last().copied().unwrap_or(0) + 60;
    let holdout = window(bars, &cfg, times[hold], end, true, 1.0)?;
    let stressed_holdout = window(bars, &cfg, times[hold], end, true, p.stress_cost_multiplier)?;
    let (days, lower) = lower_mean_r(&holdout.trades);
    let pre_holdout: Vec<_> = bars
        .iter()
        .filter(|b| b.timestamp < times[hold])
        .cloned()
        .collect();
    let causality = crate::causality::audit(&pre_holdout, &cfg)?;
    let mut reasons = vec![];
    if !causality.passed {
        reasons.push("Causality audit failed".into());
    }
    if matches!(p.dataset_kind, DatasetKind::Synthetic) {
        reasons.push("Synthetic data cannot qualify a strategy".into());
    }
    if holdout.closed_trades < p.min_closed_trades {
        reasons.push("Insufficient holdout trades".into());
    }
    if days < p.min_independent_days {
        reasons.push("Insufficient UTC exit days".into());
    }
    if !lower.is_some_and(|v| v > 0.0) {
        reasons.push("Lower confidence bound is not positive".into());
    }
    if holdout.realized_pnl <= 0.0 || stressed_holdout.realized_pnl <= 0.0 {
        reasons.push("Holdout/stressed net result not positive".into());
    }
    if holdout.max_marked_equity_drawdown_percent > p.max_drawdown_percent
        || stressed_holdout.max_marked_equity_drawdown_percent > p.max_drawdown_percent
    {
        reasons.push("Drawdown gate exceeded".into());
    }
    if folds.iter().map(|f| f.test.realized_pnl).sum::<f64>() <= 0.0 {
        reasons.push("Walk-forward aggregate not positive".into());
    }
    Ok(ResearchReport{schema:"snail.research.v1.1".into(),causality:Some(causality),dataset_label:p.dataset_label.clone(),dataset_kind:p.dataset_kind.clone(),selected_candidate:selected,selected_config:cfg,final_selection_scores,folds,holdout,stressed_holdout,independent_days:days,lower_mean_r_95:lower,paper_candidate_qualified:reasons.is_empty(),rejection_reasons:reasons,limitations:vec!["Hashes identify data, not authenticity. Provenance is operator reported.".into(),"Exit days are clustering units, not proof of independence. Bootstrap does not eliminate repeated-search bias.".into(),"OHLC research and modeled costs do not certify forward fills, latency, profitability or live authority.".into()]})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_returns_have_no_edge() {
        assert_eq!(lower_mean_r(&[]), (0, None));
    }
    #[test]
    fn holdout_does_not_change_selection() {
        let mut p: ResearchPlan =
            serde_json::from_str(include_str!("../../../examples/research_plan.example.json"))
                .unwrap();
        p.train_minutes = 240;
        p.test_minutes = 60;
        p.holdout_minutes = 120;
        let mut b: Vec<_> = (0..600)
            .map(|i| Candle {
                symbol: "EURUSD".into(),
                timeframe: "M1".into(),
                timestamp: 1700000040 + i * 60,
                open: 1.1,
                high: 1.101,
                low: 1.099,
                close: 1.1,
                tick_volume: 100,
                spread_points: Some(10.0),
            })
            .collect();
        assert!(evaluate(&b[..100], &p).is_err());
        let a = evaluate(&b, &p).unwrap();
        for v in &mut b[480..] {
            v.high = 1.105;
            v.low = 1.095;
        }
        let z = evaluate(&b, &p).unwrap();
        assert_eq!(
            serde_json::to_string(&a.final_selection_scores).unwrap(),
            serde_json::to_string(&z.final_selection_scores).unwrap()
        );
        assert!(!a.paper_candidate_qualified && !z.paper_candidate_qualified);
        assert_eq!(a.holdout.open_positions, 0);
    }
}

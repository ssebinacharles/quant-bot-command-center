//! Portfolio OHLC research replay. Each timestamp has OPEN, INTRABAR and CLOSE
//! phases. No symbol's completed high/low/close can finance another OPEN.
use crate::{
    execution::{self, ExecutionPolicy},
    market::{Candle, Side},
    risk::{AccountSnapshot, OrderProposal, SymbolSpec},
    strategy::{assess, StrategyRules},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReplayConfig {
    pub initial_equity: f64,
    pub risk_percent: f64,
    pub max_open_risk_percent: f64,
    pub min_net_rr: f64,
    #[serde(default)]
    pub roundtrip_commission_per_lot: f64,
    #[serde(default)]
    pub execution: ExecutionPolicy,
    #[serde(default)]
    pub trade_start_timestamp: Option<i64>,
    #[serde(default)]
    pub liquidate_at_end: bool,
    pub rules: StrategyRules,
    pub specs: Vec<SymbolSpec>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClosedTrade {
    pub symbol: String,
    pub action: Side,
    pub entry_bar: i64,
    pub exit_bar: i64,
    pub entry: f64,
    pub exit: f64,
    pub lots: f64,
    pub initial_risk_cash: f64,
    pub pnl: f64,
    pub r_multiple: f64,
    pub reason: String,
    #[serde(default)]
    pub fees: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EquityPoint {
    pub timestamp: i64,
    pub balance: f64,
    pub equity: f64,
    pub reserved_margin: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReplayReport {
    pub mode: String,
    pub initial_equity: f64,
    pub final_realized_equity: f64,
    pub realized_pnl: f64,
    pub closed_trades: usize,
    pub wins: usize,
    pub win_rate_percent: Option<f64>,
    pub max_closed_equity_drawdown_percent: f64,
    pub open_positions: usize,
    pub trades: Vec<ClosedTrade>,
    pub assumptions: Vec<String>,
    #[serde(default)]
    pub final_marked_equity: f64,
    #[serde(default)]
    pub max_marked_equity_drawdown_percent: f64,
    #[serde(default)]
    pub total_fees: f64,
    #[serde(default)]
    pub equity_curve: Vec<EquityPoint>,
}
#[derive(Clone, Debug)]
struct Pending {
    side: Side,
    signal_at: i64,
    atr: f64,
    id: String,
}
#[derive(Clone, Debug)]
struct Position {
    side: Side,
    opened_at: i64,
    entry: f64,
    stop: f64,
    target: f64,
    lots: f64,
    risk_cash: f64,
    reserved_margin: f64,
}

impl ReplayConfig {
    pub fn policy(&self) -> Result<ExecutionPolicy, String> {
        let mut p = self.execution.clone();
        if !self.roundtrip_commission_per_lot.is_finite() || self.roundtrip_commission_per_lot < 0.0
        {
            return Err("Invalid commission".into());
        }
        if self.roundtrip_commission_per_lot > 0.0 {
            if p.roundtrip_commission_per_lot > 0.0
                && p.roundtrip_commission_per_lot != self.roundtrip_commission_per_lot
            {
                return Err("Conflicting legacy and execution commission".into());
            }
            p.roundtrip_commission_per_lot = self.roundtrip_commission_per_lot;
        }
        if !p.valid() || p.latency_ms != 0 {
            return Err("OHLC replay requires valid policy and zero latency; use quote replay to model latency".into());
        }
        Ok(p)
    }
}
fn valuation(
    balance: f64,
    open: &BTreeMap<String, Position>,
    marks: &BTreeMap<String, (i64, f64, f64)>,
    specs: &BTreeMap<String, &SymbolSpec>,
    policy: &ExecutionPolicy,
    t: i64,
) -> Result<(f64, f64), String> {
    let mut equity = balance;
    let mut margin = 0.0;
    for (sym, p) in open {
        let (ts, bid, ask) = marks.get(sym).ok_or("Missing mark for open position")?;
        if *ts > t || t - ts > 60 {
            return Err(
                "Stale/future portfolio valuation; cannot infer missing market path".into(),
            );
        }
        let s = specs[sym];
        let exit = execution::exit_price(p.side, *bid, *ask, s, policy);
        equity += execution::net_pnl(
            p.side,
            p.entry,
            exit,
            p.lots,
            (t - p.opened_at) * 1000,
            s,
            policy,
        );
        margin += p.reserved_margin;
    }
    Ok((equity, margin))
}
fn close_trade(
    sym: &str,
    p: Position,
    exit: f64,
    t: i64,
    reason: &str,
    spec: &SymbolSpec,
    policy: &ExecutionPolicy,
) -> ClosedTrade {
    let elapsed = (t - p.opened_at).max(0) * 1000;
    let pnl = execution::net_pnl(p.side, p.entry, exit, p.lots, elapsed, spec, policy);
    ClosedTrade {
        symbol: sym.into(),
        action: p.side,
        entry_bar: p.opened_at,
        exit_bar: t,
        entry: p.entry,
        exit,
        lots: p.lots,
        initial_risk_cash: p.risk_cash,
        pnl,
        r_multiple: pnl / p.risk_cash,
        reason: reason.into(),
        fees: policy.fees(p.lots, elapsed),
    }
}
/// Timestamp groups must be chronological; symbols within a group may arrive in
/// any order. Opening candidates share remaining risk and margin equally.
pub fn replay(bars: &[Candle], cfg: &ReplayConfig) -> Result<ReplayReport, String> {
    let policy = cfg.policy()?;
    if !cfg.initial_equity.is_finite()
        || cfg.initial_equity <= 0.0
        || !cfg.rules.valid()
        || !cfg.risk_percent.is_finite()
        || !(0.0..=1.5).contains(&cfg.risk_percent)
        || !cfg.max_open_risk_percent.is_finite()
        || !(0.0..=5.0).contains(&cfg.max_open_risk_percent)
        || !cfg.min_net_rr.is_finite()
        || cfg.min_net_rr < 1.0
    {
        return Err("Invalid replay configuration".into());
    }
    let specs: BTreeMap<_, _> = cfg.specs.iter().map(|s| (s.symbol.clone(), s)).collect();
    if specs.is_empty() || specs.len() != cfg.specs.len() {
        return Err("Missing/duplicate symbol specifications".into());
    }
    for s in specs.values() {
        if ![
            s.point_size,
            s.tick_size,
            s.tick_value_per_lot,
            s.min_lot,
            s.max_lot,
            s.lot_step,
            s.margin_per_lot,
        ]
        .iter()
        .all(|x| x.is_finite() && *x > 0.0)
            || s.max_lot < s.min_lot
        {
            return Err("Invalid instrument metadata".into());
        }
    }
    let mut seen = BTreeSet::new();
    let mut last = None;
    for b in bars {
        b.validate().map_err(|e| e.to_string())?;
        if !specs.contains_key(&b.symbol) || b.spread_points.is_none() {
            return Err("Every bar needs instrument metadata and spread".into());
        }
        if last.is_some_and(|t| b.timestamp < t) || !seen.insert((b.timestamp, b.symbol.clone())) {
            return Err("Replay requires unique chronological events".into());
        }
        last = Some(b.timestamp);
    }
    let mut history: BTreeMap<String, Vec<Candle>> = BTreeMap::new();
    let mut pending: BTreeMap<String, Pending> = BTreeMap::new();
    let mut open: BTreeMap<String, Position> = BTreeMap::new();
    let mut marks: BTreeMap<String, (i64, f64, f64)> = BTreeMap::new();
    let mut balance = cfg.initial_equity;
    let mut closed_peak = balance;
    let mut peak = balance;
    let mut closed_dd = 0.0_f64;
    let mut marked_dd = 0.0_f64;
    let mut trades = Vec::new();
    let mut curve = Vec::new();
    let mut index = 0;
    while index < bars.len() {
        let t = bars[index].timestamp;
        let start = index;
        while index < bars.len() && bars[index].timestamp == t {
            index += 1;
        }
        let group: BTreeMap<_, _> = bars[start..index]
            .iter()
            .map(|b| (b.symbol.clone(), b))
            .collect();
        // First observe ONLY opens, for all symbols. Session gaps with a position
        // require quote data, not an assumed missing high/low path.
        for (sym, b) in &group {
            let gap = history
                .get(sym)
                .and_then(|h| h.last())
                .is_some_and(|p| t - p.timestamp != 60);
            if gap {
                if open.contains_key(sym) {
                    return Err(format!(
                        "Missing/session-gap OHLC while {sym} open; use quote replay"
                    ));
                }
                history.remove(sym);
                pending.remove(sym);
            }
            let spread = b.spread_points.unwrap_or_default() * specs[sym].point_size;
            marks.insert(sym.clone(), (t, b.open, b.open + spread));
        }
        // Opening gaps on pre-existing positions are known before new entries.
        for (sym, b) in &group {
            if let Some(p) = open.get(sym) {
                let s = specs[sym];
                let sp = b.spread_points.unwrap_or_default() * s.point_size;
                if let Some(reason) =
                    execution::quote_exit(p.side, p.stop, p.target, b.open, b.open + sp)
                {
                    let raw = if reason == "TARGET" {
                        p.target
                    } else {
                        if p.side == Side::Buy {
                            b.open
                        } else {
                            b.open + sp
                        }
                    };
                    let exit = raw
                        - execution::direction(p.side)
                            * policy.adverse_slippage_ticks
                            * s.tick_size;
                    let tr = close_trade(
                        sym,
                        open.remove(sym).expect("present"),
                        exit,
                        t,
                        &format!("{reason}_GAP"),
                        s,
                        &policy,
                    );
                    balance += tr.pnl;
                    trades.push(tr);
                }
            }
        }
        let (opening_equity, margin) = valuation(balance, &open, &marks, &specs, &policy, t)?;
        peak = peak.max(opening_equity);
        marked_dd = marked_dd.max((peak - opening_equity).max(0.0) / peak * 100.0);
        let candidates: Vec<_> = group
            .keys()
            .filter_map(|sym| pending.remove(sym).map(|p| (sym.clone(), p)))
            .filter(|(sym, p)| {
                !open.contains_key(sym)
                    && p.signal_at + 60 == t
                    && p.atr > 0.0
                    && cfg.trade_start_timestamp.is_none_or(|v| t >= v)
            })
            .collect();
        let n = candidates.len().max(1) as f64;
        let used: f64 = open.values().map(|p| p.risk_cash).sum();
        let per_risk = ((opening_equity * cfg.max_open_risk_percent / 100.0 - used).max(0.0) / n)
            .min((opening_equity * cfg.risk_percent / 100.0).max(0.0));
        // Fixed equal quotas make entry sizing independent of iteration order.
        for (sym, p) in candidates {
            if opening_equity <= 0.0 {
                continue;
            }
            let b = group[&sym];
            let s = specs[&sym];
            let sp = b.spread_points.unwrap_or_default() * s.point_size;
            let entry = execution::entry_price(p.side, b.open, b.open + sp, s, &policy);
            let (stop, target) = execution::levels(p.side, entry, p.atr, s, &policy);
            let order = OrderProposal {
                idempotency_key: p.id,
                symbol: sym.clone(),
                side: p.side,
                entry,
                stop,
                target,
                spread_points: b.spread_points.unwrap_or_default(),
            };
            let a = AccountSnapshot {
                equity: opening_equity,
                free_margin: (opening_equity - margin).max(0.0) / n,
                current_open_risk: 0.0,
                fresh: true,
            };
            let pct = 100.0 * per_risk / opening_equity;
            let risk = execution::risk_with_costs(
                &order,
                s,
                &a,
                pct.min(1.5),
                pct.min(5.0),
                cfg.min_net_rr,
                &policy,
            );
            if risk.approved {
                open.insert(
                    sym,
                    Position {
                        side: p.side,
                        opened_at: t,
                        entry,
                        stop,
                        target,
                        lots: risk.lots,
                        risk_cash: risk.estimated_max_loss,
                        reserved_margin: risk.lots * s.margin_per_lot,
                    },
                );
            }
        }
        // Only after ALL opening orders are sized may intrabar outcomes affect cash.
        for (sym, b) in &group {
            let s = specs[sym];
            let sp = b.spread_points.unwrap_or_default() * s.point_size;
            if let Some(p) = open.get(sym) {
                let outcome = execution::bar_exit(p.side, p.stop, p.target, b, sp).or_else(|| {
                    if policy.max_holding_ms > 0
                        && (t + 60 - p.opened_at) * 1000 >= policy.max_holding_ms
                    {
                        Some((
                            if p.side == Side::Buy {
                                b.close
                            } else {
                                b.close + sp
                            },
                            "TIME_EXIT",
                        ))
                    } else {
                        None
                    }
                });
                if let Some((raw, reason)) = outcome {
                    let exit = raw
                        - execution::direction(p.side)
                            * policy.adverse_slippage_ticks
                            * s.tick_size;
                    let tr = close_trade(
                        sym,
                        open.remove(sym).expect("present"),
                        exit,
                        t + 60,
                        reason,
                        s,
                        &policy,
                    );
                    balance += tr.pnl;
                    trades.push(tr);
                }
            }
            marks.insert(sym.clone(), (t + 60, b.close, b.close + sp));
        }
        let (equity, margin) = valuation(balance, &open, &marks, &specs, &policy, t + 60)?;
        peak = peak.max(equity);
        marked_dd = marked_dd.max((peak - equity).max(0.0) / peak * 100.0);
        closed_peak = closed_peak.max(balance);
        closed_dd = closed_dd.max((closed_peak - balance).max(0.0) / closed_peak * 100.0);
        curve.push(EquityPoint {
            timestamp: t + 60,
            balance,
            equity,
            reserved_margin: margin,
        });
        for (sym, b) in &group {
            let h = history.entry(sym.clone()).or_default();
            h.push((*b).clone());
            if h.len() > 240 {
                h.remove(0);
            }
            if !open.contains_key(sym) && balance > 0.0 {
                let a = assess(h, &cfg.rules);
                if a.action != Side::Hold {
                    if let Some(f) = a.features {
                        pending.insert(
                            sym.clone(),
                            Pending {
                                side: a.action,
                                signal_at: t,
                                atr: f.atr_14,
                                id: format!("{sym}:{t}:{}", cfg.rules.version),
                            },
                        );
                    }
                }
            }
        }
    }
    if cfg.liquidate_at_end {
        let t = bars.last().map(|b| b.timestamp + 60).unwrap_or(0);
        for (sym, p) in std::mem::take(&mut open) {
            let (_, bid, ask) = marks[&sym];
            let exit = execution::exit_price(p.side, bid, ask, specs[&sym], &policy);
            let tr = close_trade(&sym, p, exit, t, "END_OF_WINDOW", specs[&sym], &policy);
            balance += tr.pnl;
            trades.push(tr);
        }
        if let Some(point) = curve.last_mut() {
            point.balance = balance;
            point.equity = balance;
            point.reserved_margin = 0.0;
        }
        closed_peak = closed_peak.max(balance);
        closed_dd = closed_dd.max((closed_peak - balance).max(0.0) / closed_peak * 100.0);
    }
    let wins = trades.iter().filter(|t| t.pnl > 0.0).count();
    let count = trades.len();
    Ok(ReplayReport{mode:"BAR_SIMULATOR_ONLY".into(),initial_equity:cfg.initial_equity,
        final_realized_equity:balance,realized_pnl:balance-cfg.initial_equity,
        closed_trades:count,wins,win_rate_percent:if count>0{Some(wins as f64/count as f64*100.0)}else{None},
        max_closed_equity_drawdown_percent:closed_dd,open_positions:open.len(),
        final_marked_equity:curve.last().map(|p|p.equity).unwrap_or(balance),
        max_marked_equity_drawdown_percent:marked_dd,total_fees:trades.iter().map(|t|t.fees).sum(),
        trades,equity_curve:curve,assumptions:vec![
            "Timestamp OPEN/INTRABAR/CLOSE phases; equal remaining-risk/margin quotas for simultaneous candidates".into(),
            "Executable bid/ask convention, shared stop/target, commission/slippage/linear financing model".into(),
            "OHLC stop-first except observed opening gap; entry bar open is a research assumption, not forward execution".into(),
            "Drawdown sampled at opens and closes, not true intrabar worst-case; open positions marked, not silently discarded".into(),
            "Static contract/account-currency inputs; missing open-position paths invalidate the run; not profitability evidence".into()]})
}
#[cfg(test)]
mod tests {
    use super::*;
    fn cfg() -> ReplayConfig {
        ReplayConfig {
            initial_equity: 1000.0,
            risk_percent: 0.25,
            max_open_risk_percent: 1.0,
            min_net_rr: 1.5,
            roundtrip_commission_per_lot: 7.0,
            execution: ExecutionPolicy::default(),
            trade_start_timestamp: None,
            liquidate_at_end: false,
            rules: StrategyRules::default(),
            specs: vec![SymbolSpec {
                symbol: "EURUSD".into(),
                point_size: 0.00001,
                tick_size: 0.00001,
                tick_value_per_lot: 1.0,
                min_lot: 0.01,
                max_lot: 10.0,
                lot_step: 0.01,
                margin_per_lot: 1500.0,
            }],
        }
    }
    fn bar() -> Candle {
        Candle {
            symbol: "EURUSD".into(),
            timeframe: "M1".into(),
            timestamp: 1_700_000_040,
            open: 1.1,
            high: 1.102,
            low: 1.099,
            close: 1.101,
            tick_volume: 10,
            spread_points: Some(2.0),
        }
    }
    #[test]
    fn refuses_duplicate_and_unknown_cost_data() {
        let c = cfg();
        let b = bar();
        assert!(replay(&[b.clone(), b.clone()], &c).is_err());
        let mut b = b;
        b.spread_points = None;
        assert!(replay(&[b], &c).is_err());
    }
    #[test]
    fn quote_latency_cannot_masquerade_as_ohlc_accuracy() {
        let mut c = cfg();
        c.execution.latency_ms = 50;
        assert!(replay(&[bar()], &c).is_err());
    }
    #[test]
    fn future_mark_cannot_size_portfolio() {
        let c = cfg();
        let specs = c.specs.iter().map(|s| (s.symbol.clone(), s)).collect();
        let mut open = BTreeMap::new();
        open.insert(
            "EURUSD".into(),
            Position {
                side: Side::Buy,
                opened_at: 60,
                entry: 1.1,
                stop: 1.09,
                target: 1.12,
                lots: 0.1,
                risk_cash: 10.0,
                reserved_margin: 10.0,
            },
        );
        let mut marks = BTreeMap::new();
        marks.insert("EURUSD".into(), (180, 1.1, 1.1002));
        assert!(valuation(1000.0, &open, &marks, &specs, &c.execution, 120).is_err());
    }
    #[test]
    fn floating_loss_counts_before_close() {
        let c = cfg();
        let specs = c.specs.iter().map(|s| (s.symbol.clone(), s)).collect();
        let mut open = BTreeMap::new();
        open.insert(
            "EURUSD".into(),
            Position {
                side: Side::Buy,
                opened_at: 60,
                entry: 1.1,
                stop: 1.0,
                target: 1.2,
                lots: 1.0,
                risk_cash: 100.0,
                reserved_margin: 100.0,
            },
        );
        let mut marks = BTreeMap::new();
        marks.insert("EURUSD".into(), (120, 1.09, 1.0902));
        let (eq, _) = valuation(1000.0, &open, &marks, &specs, &c.execution, 120).unwrap();
        assert!(eq.abs() < 1e-7);
    }
}

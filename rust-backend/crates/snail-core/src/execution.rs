//! Shared, deterministic execution assumptions. Inputs use bid bars/quotes.
//! This models costs; it does not promise attainable broker fills.
use crate::{check_risk, AccountSnapshot, Candle, OrderProposal, RiskResult, Side, SymbolSpec};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ExecutionPolicy {
    pub stop_atr: f64,
    pub target_r: f64,
    pub roundtrip_commission_per_lot: f64,
    pub adverse_slippage_ticks: f64,
    pub financing_per_lot_day: f64,
    pub latency_ms: i64,
    pub max_holding_ms: i64,
}
impl Default for ExecutionPolicy {
    fn default() -> Self {
        Self {
            stop_atr: 1.5,
            target_r: 2.4,
            roundtrip_commission_per_lot: 0.0,
            adverse_slippage_ticks: 0.0,
            financing_per_lot_day: 0.0,
            latency_ms: 0,
            max_holding_ms: 0,
        }
    }
}
impl ExecutionPolicy {
    pub fn valid(&self) -> bool {
        [
            self.stop_atr,
            self.target_r,
            self.roundtrip_commission_per_lot,
            self.adverse_slippage_ticks,
            self.financing_per_lot_day,
        ]
        .iter()
        .all(|v| v.is_finite())
            && (0.1..=20.0).contains(&self.stop_atr)
            && (1.0..=20.0).contains(&self.target_r)
            && self.roundtrip_commission_per_lot >= 0.0
            && self.adverse_slippage_ticks >= 0.0
            && self.financing_per_lot_day >= 0.0
            && (0..=60_000).contains(&self.latency_ms)
            && (0..=604_800_000).contains(&self.max_holding_ms)
            && (self.financing_per_lot_day == 0.0 || self.max_holding_ms > 0)
    }
    pub fn fees(&self, lots: f64, elapsed_ms: i64) -> f64 {
        lots * (self.roundtrip_commission_per_lot
            + self.financing_per_lot_day * elapsed_ms.max(0) as f64 / 86_400_000.0)
    }
}
pub fn direction(side: Side) -> f64 {
    if side == Side::Buy {
        1.0
    } else {
        -1.0
    }
}
pub fn entry_price(
    side: Side,
    bid: f64,
    ask: f64,
    spec: &SymbolSpec,
    policy: &ExecutionPolicy,
) -> f64 {
    (if side == Side::Buy { ask } else { bid })
        + direction(side) * policy.adverse_slippage_ticks * spec.tick_size
}
pub fn exit_price(
    side: Side,
    bid: f64,
    ask: f64,
    spec: &SymbolSpec,
    policy: &ExecutionPolicy,
) -> f64 {
    (if side == Side::Buy { bid } else { ask })
        - direction(side) * policy.adverse_slippage_ticks * spec.tick_size
}
pub fn levels(
    side: Side,
    entry: f64,
    atr: f64,
    spec: &SymbolSpec,
    policy: &ExecutionPolicy,
) -> (f64, f64) {
    let distance = (policy.stop_atr * atr).max(2.0 * spec.tick_size);
    let tick = spec.tick_size;
    match side {
        Side::Buy => (
            ((entry - distance) / tick).floor() * tick,
            ((entry + distance * policy.target_r) / tick).ceil() * tick,
        ),
        Side::Sell => (
            ((entry + distance) / tick).ceil() * tick,
            ((entry - distance * policy.target_r) / tick).floor() * tick,
        ),
        Side::Hold => (entry, entry),
    }
}
pub fn net_pnl(
    side: Side,
    entry: f64,
    exit: f64,
    lots: f64,
    elapsed_ms: i64,
    spec: &SymbolSpec,
    policy: &ExecutionPolicy,
) -> f64 {
    (exit - entry) * direction(side) / spec.tick_size * spec.tick_value_per_lot * lots
        - policy.fees(lots, elapsed_ms)
}
/// Entry/stop/target are already expressed on executable price sides. Charge
/// fees and an adverse exit allowance once; do not subtract spread a second time.
pub fn risk_with_costs(
    order: &OrderProposal,
    spec: &SymbolSpec,
    account: &AccountSnapshot,
    risk_percent: f64,
    portfolio_percent: f64,
    min_rr: f64,
    policy: &ExecutionPolicy,
) -> RiskResult {
    if !policy.valid() || !spec.tick_value_per_lot.is_finite() || spec.tick_value_per_lot <= 0.0 {
        return RiskResult {
            approved: false,
            lots: 0.0,
            estimated_max_loss: 0.0,
            planned_net_rr: None,
            reason: "Invalid execution cost policy".into(),
        };
    }
    let fee_price =
        policy.fees(1.0, policy.max_holding_ms) * spec.tick_size / spec.tick_value_per_lot;
    let allowance = fee_price + policy.adverse_slippage_ticks * spec.tick_size;
    let mut priced = order.clone();
    priced.stop -= direction(order.side) * allowance;
    priced.target -= direction(order.side) * allowance;
    priced.spread_points = 0.0;
    check_risk(
        &priced,
        spec,
        account,
        risk_percent,
        portfolio_percent,
        min_rr,
    )
}
pub fn quote_exit(side: Side, stop: f64, target: f64, bid: f64, ask: f64) -> Option<&'static str> {
    let mark = if side == Side::Buy { bid } else { ask };
    match side {
        Side::Buy if mark <= stop => Some("STOP"),
        Side::Buy if mark >= target => Some("TARGET"),
        Side::Sell if mark >= stop => Some("STOP"),
        Side::Sell if mark <= target => Some("TARGET"),
        _ => None,
    }
}
/// Opening gaps happen before intrabar ambiguity. Otherwise stop wins.
pub fn bar_exit(
    side: Side,
    stop: f64,
    target: f64,
    c: &Candle,
    spread: f64,
) -> Option<(f64, &'static str)> {
    let offset = if side == Side::Sell { spread } else { 0.0 };
    let (o, h, l) = (c.open + offset, c.high + offset, c.low + offset);
    match side {
        Side::Buy if o <= stop => Some((o, "STOP_GAP")),
        Side::Sell if o >= stop => Some((o, "STOP_GAP")),
        Side::Buy if o >= target => Some((target, "TARGET_GAP")),
        Side::Sell if o <= target => Some((target, "TARGET_GAP")),
        Side::Buy if l <= stop => Some((stop, "STOP")),
        Side::Sell if h >= stop => Some((stop, "STOP")),
        Side::Buy if h >= target => Some((target, "TARGET")),
        Side::Sell if l <= target => Some((target, "TARGET")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spec() -> SymbolSpec {
        SymbolSpec {
            symbol: "TEST".into(),
            point_size: 0.01,
            tick_size: 0.01,
            tick_value_per_lot: 1.0,
            min_lot: 0.01,
            max_lot: 10.0,
            lot_step: 0.01,
            margin_per_lot: 100.0,
        }
    }
    #[test]
    fn commission_is_in_the_risk_budget() {
        let s = spec();
        let p = ExecutionPolicy {
            roundtrip_commission_per_lot: 7.0,
            ..Default::default()
        };
        let o = OrderProposal {
            idempotency_key: "1".into(),
            symbol: s.symbol.clone(),
            side: Side::Buy,
            entry: 100.0,
            stop: 99.0,
            target: 103.0,
            spread_points: 10.0,
        };
        let a = AccountSnapshot {
            equity: 1000.0,
            free_margin: 1000.0,
            current_open_risk: 0.0,
            fresh: true,
        };
        let r = risk_with_costs(&o, &s, &a, 0.5, 1.0, 1.5, &p);
        assert!(r.approved);
        assert!(r.lots * (100.0 + 7.0) <= 5.0 + 1e-8);
    }
    #[test]
    fn cash_loss_is_never_clipped_and_spread_paid_once() {
        let s = spec();
        let p = ExecutionPolicy::default();
        let entry = entry_price(Side::Buy, 100.0, 100.1, &s, &p);
        assert!((net_pnl(Side::Buy, entry, 100.0, 1.0, 0, &s, &p) + 10.0).abs() < 1e-8);
        assert!(net_pnl(Side::Buy, 100.0, 80.0, 1.0, 0, &s, &p) < -1000.0);
    }
    #[test]
    fn opening_target_precedes_later_low() {
        let b = Candle {
            symbol: "TEST".into(),
            timeframe: "M1".into(),
            timestamp: 60,
            open: 105.0,
            high: 106.0,
            low: 95.0,
            close: 100.0,
            tick_volume: 1,
            spread_points: Some(1.0),
        };
        assert_eq!(
            bar_exit(Side::Buy, 98.0, 104.0, &b, 0.01),
            Some((104.0, "TARGET_GAP"))
        );
    }
}

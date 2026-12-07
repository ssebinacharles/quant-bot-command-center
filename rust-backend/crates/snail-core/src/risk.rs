//! Capital-at-risk gate. Pure functions; reject uncertain broker metadata.
//! Money estimates rely on broker-supplied tick/point/volume/margin specifications.
use crate::market::Side;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SymbolSpec {
    pub symbol: String,
    pub point_size: f64,
    pub tick_size: f64,
    /// In account currency, per tradeable lot and per tick.
    pub tick_value_per_lot: f64,
    pub min_lot: f64,
    pub max_lot: f64,
    pub lot_step: f64,
    pub margin_per_lot: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountSnapshot {
    pub equity: f64,
    pub free_margin: f64,
    pub current_open_risk: f64,
    /// Verified broker snapshot must be timely for new orders.
    pub fresh: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OrderProposal {
    pub idempotency_key: String,
    pub symbol: String,
    pub side: Side,
    pub entry: f64,
    pub stop: f64,
    pub target: f64,
    pub spread_points: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RiskResult {
    pub approved: bool,
    pub lots: f64,
    pub estimated_max_loss: f64,
    pub planned_net_rr: Option<f64>,
    pub reason: String,
}
impl RiskResult {
    fn reject(reason: &str) -> Self {
        Self {
            approved: false,
            lots: 0.0,
            estimated_max_loss: 0.0,
            planned_net_rr: None,
            reason: reason.into(),
        }
    }
}

pub fn check_risk(
    order: &OrderProposal,
    spec: &SymbolSpec,
    account: &AccountSnapshot,
    risk_percent: f64,
    max_open_risk_percent: f64,
    min_net_rr: f64,
) -> RiskResult {
    let valid = [
        order.entry,
        order.stop,
        order.target,
        order.spread_points,
        spec.point_size,
        spec.tick_size,
        spec.tick_value_per_lot,
        spec.min_lot,
        spec.max_lot,
        spec.lot_step,
        spec.margin_per_lot,
        account.equity,
        account.free_margin,
        account.current_open_risk,
        risk_percent,
        max_open_risk_percent,
        min_net_rr,
    ]
    .iter()
    .all(|v| v.is_finite());
    if !valid || !account.fresh {
        return RiskResult::reject("Invalid or stale broker/account data");
    }
    if order.idempotency_key.is_empty()
        || order.symbol != spec.symbol
        || order.side == Side::Hold
        || order.entry <= 0.0
        || order.stop <= 0.0
        || order.target <= 0.0
        || account.equity <= 0.0
        || account.free_margin < 0.0
        || account.current_open_risk < 0.0
        || spec.point_size <= 0.0
        || spec.tick_size <= 0.0
        || spec.tick_value_per_lot <= 0.0
        || spec.min_lot <= 0.0
        || spec.max_lot < spec.min_lot
        || spec.lot_step <= 0.0
        || spec.margin_per_lot <= 0.0
        || order.spread_points < 0.0
        || !(0.0..=1.5).contains(&risk_percent)
        || !(0.0..=5.0).contains(&max_open_risk_percent)
        || min_net_rr < 1.0
    {
        return RiskResult::reject("Missing specifications or risk limits out of bounds");
    }
    let (stop_dist, target_dist) = match order.side {
        Side::Buy if order.stop < order.entry && order.target > order.entry => {
            (order.entry - order.stop, order.target - order.entry)
        }
        Side::Sell if order.stop > order.entry && order.target < order.entry => {
            (order.stop - order.entry, order.entry - order.target)
        }
        _ => return RiskResult::reject("Stop/target on wrong side of entry"),
    };
    // Use a conservative full spread cost in both reward and risk estimate.
    let spread_cost = order.spread_points * spec.point_size;
    let risk_dist = stop_dist + spread_cost;
    let net_reward_dist = target_dist - spread_cost;
    if risk_dist <= 0.0 || net_reward_dist <= 0.0 {
        return RiskResult::reject("Non-positive net reward");
    }
    let rr = net_reward_dist / risk_dist;
    if rr < min_net_rr {
        return RiskResult::reject("Net R:R below configured minimum");
    }
    let per_lot_loss = risk_dist / spec.tick_size * spec.tick_value_per_lot;
    if !per_lot_loss.is_finite() || per_lot_loss <= 0.0 {
        return RiskResult::reject("Cannot price stop loss");
    }
    let trade_budget = account.equity * risk_percent / 100.0;
    let portfolio_budget =
        (account.equity * max_open_risk_percent / 100.0 - account.current_open_risk).max(0.0);
    let budget = trade_budget.min(portfolio_budget);
    if budget <= 0.0 {
        return RiskResult::reject("Risk capacity exhausted");
    }
    let max_by_risk = budget / per_lot_loss;
    let max_by_margin = account.free_margin / (spec.margin_per_lot * 1.25);
    let allowed = max_by_risk.min(max_by_margin).min(spec.max_lot);
    // Never round UP to broker minimum if it would exceed the risk budget.
    if allowed + 1e-10 < spec.min_lot {
        return RiskResult::reject("Minimum lot exceeds risk or margin budget");
    }
    let steps = ((allowed - spec.min_lot) / spec.lot_step + 1e-9).floor();
    let lots = spec.min_lot + steps * spec.lot_step;
    let loss = lots * per_lot_loss;
    if !lots.is_finite()
        || !loss.is_finite()
        || lots < spec.min_lot
        || lots > spec.max_lot + 1e-9
        || loss > budget + 1e-7
    {
        return RiskResult::reject("Volume normalization exceeded hard limit");
    }
    RiskResult {
        approved: true,
        lots,
        estimated_max_loss: loss,
        planned_net_rr: Some(rr),
        reason: "Passes deterministic projected-risk/margin gates (not a broker guarantee)".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> (OrderProposal, SymbolSpec, AccountSnapshot) {
        (
            OrderProposal {
                idempotency_key: "M1:1".into(),
                symbol: "XAUUSDm".into(),
                side: Side::Buy,
                entry: 3000.0,
                stop: 2995.0,
                target: 3015.0,
                spread_points: 10.0,
            },
            SymbolSpec {
                symbol: "XAUUSDm".into(),
                point_size: 0.01,
                tick_size: 0.01,
                tick_value_per_lot: 0.1,
                min_lot: 0.01,
                max_lot: 100.0,
                lot_step: 0.01,
                margin_per_lot: 500.0,
            },
            AccountSnapshot {
                equity: 1000.0,
                free_margin: 800.0,
                current_open_risk: 0.0,
                fresh: true,
            },
        )
    }
    #[test]
    fn ten_dollars_rejects_min_lot_instead_of_forcing_it() {
        let (o, s, mut a) = example();
        a.equity = 10.0;
        a.free_margin = 10.0;
        assert!(!check_risk(&o, &s, &a, 0.25, 1.0, 1.5).approved);
    }
    #[test]
    fn unknown_broker_snapshot_rejects() {
        let (o, s, mut a) = example();
        a.fresh = false;
        assert!(!check_risk(&o, &s, &a, 0.5, 2.0, 1.5).approved);
    }
    #[test]
    fn approved_risk_stays_within_budget() {
        let (o, s, a) = example();
        let r = check_risk(&o, &s, &a, 0.5, 2.0, 1.5);
        assert!(r.approved);
        assert!(r.estimated_max_loss <= 5.0 + 1e-7);
    }
    #[test]
    fn wrong_sided_stop_rejects() {
        let (mut o, s, a) = example();
        o.stop = 3010.0;
        assert!(!check_risk(&o, &s, &a, 0.5, 2.0, 1.5).approved);
    }
}

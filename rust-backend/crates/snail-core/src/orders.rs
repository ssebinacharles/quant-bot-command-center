//! Cumulative broker evidence, never an acknowledgement-as-fill assumption.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Deal {
    pub ticket: String,
    pub position_id: String,
    pub symbol: String,
    pub side: String,
    pub entry: String,
    pub volume: f64,
    pub price: f64,
    pub profit: f64,
    pub commission: f64,
    pub swap: f64,
    pub fee: f64,
    pub time_ms: i64,
    pub magic: i64,
}
#[derive(Debug, PartialEq)]
pub struct Reconciliation {
    pub status: &'static str,
    pub entered: f64,
    pub exited: f64,
    pub realized_pnl: f64,
}
pub fn reconcile(
    symbol: &str,
    side: &str,
    requested: f64,
    magic: i64,
    deals: &[Deal],
    remaining: f64,
    protected: bool,
) -> Result<Reconciliation, String> {
    if !requested.is_finite()
        || requested <= 0.0
        || !remaining.is_finite()
        || remaining < 0.0
        || deals.len() > 5000
    {
        return Err("Invalid quantities".into());
    }
    let mut seen = BTreeSet::new();
    let mut positions = BTreeSet::new();
    let (mut entered, mut exited, mut pnl) = (0.0, 0.0, 0.0);
    for d in deals {
        if d.symbol != symbol
            || !seen.insert(&d.ticket)
            || d.ticket.is_empty()
            || d.position_id.is_empty()
            || d.time_ms <= 0
            || ![d.volume, d.price, d.profit, d.commission, d.swap, d.fee]
                .iter()
                .all(|x| x.is_finite())
            || d.volume <= 0.0
            || d.price <= 0.0
        {
            return Err("Malformed or duplicate deals".into());
        }
        positions.insert(&d.position_id);
        match d.entry.as_str() {
            "IN" if d.side == side && d.magic == magic => entered += d.volume,
            "OUT" if d.side != side && matches!(d.side.as_str(), "BUY" | "SELL") => {
                exited += d.volume
            }
            _ => return Err("Reversal, direction or origin mismatch".into()),
        }
        pnl += d.profit + d.commission + d.swap + d.fee;
    }
    if positions.len() > 1
        || entered > requested + 1e-8
        || exited > entered + 1e-8
        || !pnl.is_finite()
    {
        return Err("Contradictory cumulative fills".into());
    }
    let consistent = (entered - exited - remaining).abs() < 1e-8;
    let status = if entered == 0.0 || !consistent || remaining > 0.0 && !protected {
        "UNKNOWN"
    } else if remaining < 1e-8 {
        "CLOSED"
    } else if entered + 1e-8 < requested {
        "PARTIAL"
    } else {
        "OPEN"
    };
    Ok(Reconciliation {
        status,
        entered,
        exited,
        realized_pnl: pnl,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn deal(t: &str, e: &str, v: f64) -> Deal {
        Deal {
            ticket: t.into(),
            position_id: "p".into(),
            symbol: "EURUSD".into(),
            side: if e == "IN" { "BUY" } else { "SELL" }.into(),
            entry: e.into(),
            volume: v,
            price: 1.1,
            profit: 0.0,
            commission: -0.1,
            swap: 0.0,
            fee: 0.0,
            time_ms: 1,
            magic: 10,
        }
    }
    #[test]
    fn ack_is_not_fill() {
        assert_eq!(
            reconcile("EURUSD", "BUY", 0.2, 10, &[], 0.0, true)
                .unwrap()
                .status,
            "UNKNOWN"
        );
    }
    #[test]
    fn partial_close_and_replay() {
        let mut ds = vec![deal("1", "IN", 0.1)];
        assert_eq!(
            reconcile("EURUSD", "BUY", 0.2, 10, &ds, 0.1, true)
                .unwrap()
                .status,
            "PARTIAL"
        );
        assert_eq!(
            reconcile("EURUSD", "BUY", 0.2, 10, &ds, 0.0, true)
                .unwrap()
                .status,
            "UNKNOWN"
        );
        ds.push(deal("2", "OUT", 0.1));
        assert_eq!(
            reconcile("EURUSD", "BUY", 0.2, 10, &ds, 0.0, true)
                .unwrap()
                .status,
            "CLOSED"
        );
        assert_eq!(
            reconcile("EURUSD", "BUY", 0.2, 10, &ds, 0.0, true)
                .unwrap()
                .realized_pnl,
            -0.2
        );
        ds.push(ds[0].clone());
        assert!(reconcile("EURUSD", "BUY", 0.2, 10, &ds, 0.0, true).is_err());
    }
    #[test]
    fn unsupported_evidence_fails() {
        let mut d = deal("1", "IN", 0.1);
        assert_eq!(
            reconcile("EURUSD", "BUY", 0.1, 10, &[d.clone()], 0.1, false)
                .unwrap()
                .status,
            "UNKNOWN"
        );
        d.magic = 11;
        assert!(reconcile("EURUSD", "BUY", 0.1, 10, &[d], 0.1, true).is_err());
    }
}

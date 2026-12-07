//! Closed-bar indicators: EMA (5/15/50), Wilder RSI/ATR/ADX.
//! Values are derived exclusively from supplied chronological candles.
use crate::market::Candle;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Features {
    pub ema_5: f64,
    pub ema_15: f64,
    pub ema_50: f64,
    pub ema_5_previous: f64,
    pub ema_15_previous: f64,
    pub rsi_14: f64,
    pub atr_14: f64,
    pub adx_14: f64,
}

pub(crate) fn ema_last(values: &[f64], period: usize) -> Option<(f64, f64)> {
    if values.len() < period + 1 {
        return None;
    }
    let mut ema = values[..period].iter().sum::<f64>() / period as f64;
    let k = 2.0 / (period as f64 + 1.0);
    let mut prev = ema;
    for &v in &values[period..] {
        prev = ema;
        ema += k * (v - ema);
    }
    Some((ema, prev))
}

pub(crate) fn rsi_wilder(closes: &[f64], period: usize) -> Option<f64> {
    if closes.len() <= period {
        return None;
    }
    let mut gain = 0.0;
    let mut loss = 0.0;
    for i in 1..=period {
        let delta = closes[i] - closes[i - 1];
        gain += delta.max(0.0);
        loss += (-delta).max(0.0);
    }
    gain /= period as f64;
    loss /= period as f64;
    for i in (period + 1)..closes.len() {
        let delta = closes[i] - closes[i - 1];
        gain = (gain * (period as f64 - 1.0) + delta.max(0.0)) / period as f64;
        loss = (loss * (period as f64 - 1.0) + (-delta).max(0.0)) / period as f64;
    }
    if gain == 0.0 && loss == 0.0 {
        return Some(50.0);
    }
    if loss == 0.0 {
        return Some(100.0);
    }
    Some(100.0 - 100.0 / (1.0 + gain / loss))
}

pub(crate) fn atr_adx(bars: &[Candle], period: usize) -> Option<(f64, f64)> {
    // We require at least 2*period+1 bars to seed Wilder ADX.
    if bars.len() < 2 * period + 1 {
        return None;
    }
    let mut trs = Vec::with_capacity(bars.len() - 1);
    let mut plus = Vec::with_capacity(bars.len() - 1);
    let mut minus = Vec::with_capacity(bars.len() - 1);
    for i in 1..bars.len() {
        let curr = &bars[i];
        let prev = &bars[i - 1];
        trs.push(
            (curr.high - curr.low)
                .max((curr.high - prev.close).abs())
                .max((curr.low - prev.close).abs()),
        );
        let up = curr.high - prev.high;
        let down = prev.low - curr.low;
        plus.push(if up > down && up > 0.0 { up } else { 0.0 });
        minus.push(if down > up && down > 0.0 { down } else { 0.0 });
    }
    let n = period as f64;
    let mut tr_sum = trs[..period].iter().sum::<f64>();
    let mut plus_sum = plus[..period].iter().sum::<f64>();
    let mut minus_sum = minus[..period].iter().sum::<f64>();
    let mut dx = Vec::with_capacity(trs.len() - period + 1);
    for i in (period - 1)..trs.len() {
        if i >= period {
            tr_sum = tr_sum - tr_sum / n + trs[i];
            plus_sum = plus_sum - plus_sum / n + plus[i];
            minus_sum = minus_sum - minus_sum / n + minus[i];
        }
        let pd = if tr_sum > 0.0 {
            100.0 * plus_sum / tr_sum
        } else {
            0.0
        };
        let md = if tr_sum > 0.0 {
            100.0 * minus_sum / tr_sum
        } else {
            0.0
        };
        let denom = pd + md;
        dx.push(if denom > 0.0 {
            100.0 * (pd - md).abs() / denom
        } else {
            0.0
        });
    }
    if dx.len() < period {
        return None;
    }
    let mut adx = dx[..period].iter().sum::<f64>() / n;
    for x in &dx[period..] {
        adx = (adx * (n - 1.0) + x) / n;
    }
    Some((tr_sum / n, adx))
}

pub fn calculate_features(bars: &[Candle]) -> Option<Features> {
    // Refuse insufficient or mixed instrument history; order and integrity matter.
    if bars.len() < 60 {
        return None;
    }
    let sym = &bars[0].symbol;
    let tf = &bars[0].timeframe;
    if bars
        .iter()
        .any(|b| &b.symbol != sym || &b.timeframe != tf || b.validate().is_err())
    {
        return None;
    }
    if bars
        .windows(2)
        .any(|pair| pair[1].timestamp - pair[0].timestamp != 60)
    {
        return None;
    }
    let closes: Vec<f64> = bars.iter().map(|b| b.close).collect();
    let (ema_5, ema_5_previous) = ema_last(&closes, 5)?;
    let (ema_15, ema_15_previous) = ema_last(&closes, 15)?;
    let (ema_50, _) = ema_last(&closes, 50)?;
    let rsi_14 = rsi_wilder(&closes, 14)?;
    let (atr_14, adx_14) = atr_adx(bars, 14)?;
    Some(Features {
        ema_5,
        ema_15,
        ema_50,
        ema_5_previous,
        ema_15_previous,
        rsi_14,
        atr_14,
        adx_14,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flat_prices_are_neutral_and_stable() {
        let bars: Vec<Candle> = (0..80)
            .map(|i| Candle {
                symbol: "EURUSD".into(),
                timeframe: "M1".into(),
                timestamp: 1_700_000_040 + i * 60,
                open: 1.1,
                high: 1.1,
                low: 1.1,
                close: 1.1,
                tick_volume: 5,
                spread_points: Some(2.0),
            })
            .collect();
        let f = calculate_features(&bars).expect("complete bars");
        assert!((f.rsi_14 - 50.0).abs() < 1e-8);
        assert!(f.adx_14.abs() < 1e-8);
        assert!(f.atr_14.abs() < 1e-8);
    }
    #[test]
    fn missing_bar_causes_hold_by_missing_features() {
        let mut bars: Vec<Candle> = (0..80)
            .map(|i| Candle {
                symbol: "EURUSD".into(),
                timeframe: "M1".into(),
                timestamp: 1_700_000_040 + i * 60,
                open: 1.1,
                high: 1.1,
                low: 1.1,
                close: 1.1,
                tick_volume: 5,
                spread_points: Some(2.0),
            })
            .collect();
        bars.remove(10);
        assert!(calculate_features(&bars).is_none());
    }
}

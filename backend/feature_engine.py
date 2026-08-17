import numpy as np
import MetaTrader5 as mt5

class FeatureEngine:
    def __init__(self, period=14):
        self.period = period

    def generate_features(self, symbol: str, current_candle: dict) -> dict:
        """
        Calculates a comprehensive feature vector for ML training and logic gates.
        """
        # 1. Fetch enough historical M1 data to calculate moving averages and ADX
        rates = mt5.copy_rates_from_pos(symbol, mt5.TIMEFRAME_M1, 0, 100)
        if rates is None or len(rates) < 100:
            return None

        closes = rates['close']
        highs = rates['high']
        lows = rates['low']

        # 2. Calculate core features
        ema_5 = self._calculate_ema(closes, 5)[-1]
        ema_15 = self._calculate_ema(closes, 15)[-1]
        ema_50 = self._calculate_ema(closes, 50)[-1]
        
        atr = self._calculate_atr(highs, lows, closes, self.period)[-1]
        adx = self._calculate_adx(highs, lows, closes, self.period)
        rsi = self._calculate_rsi(closes, self.period)

        # 3. Calculate structural features (Candle Anatomy)
        open_price = current_candle['open']
        close_price = current_candle['close']
        high_price = current_candle['high']
        low_price = current_candle['low']
        
        total_range = high_price - low_price
        # Avoid division by zero on flat candles
        total_range = total_range if total_range > 0 else 1e-9 
        
        body_pct = abs(close_price - open_price) / total_range
        upper_wick_pct = (high_price - max(open_price, close_price)) / total_range
        lower_wick_pct = (min(open_price, close_price) - low_price) / total_range

        # 4. Construct the Vector
        features = {
            "ema_5": round(ema_5, 5),
            "ema_15": round(ema_15, 5),
            "ema_50": round(ema_50, 5),
            "atr_14": round(atr, 5),
            "adx_14": round(adx, 2),
            "rsi_14": round(rsi, 2),
            "candle_body_pct": round(body_pct, 3),
            "upper_wick_pct": round(upper_wick_pct, 3),
            "lower_wick_pct": round(lower_wick_pct, 3),
            "tick_volume": current_candle.get('tick_volume', 0),
            "avg_spread": current_candle.get('avg_spread', 0.0)
        }

        return features

    # --- Math Helpers ---
    def _calculate_ema(self, prices, period):
        alpha = 2 / (period + 1)
        ema = [prices[0]]
        for price in prices[1:]:
            ema.append((price * alpha) + (ema[-1] * (1 - alpha)))
        return np.array(ema)

    def _calculate_atr(self, highs, lows, closes, period):
        tr = np.maximum(highs[1:] - lows[1:], 
             np.maximum(abs(highs[1:] - closes[:-1]), abs(lows[1:] - closes[:-1])))
        tr = np.insert(tr, 0, highs[0] - lows[0])
        atr = np.zeros(len(closes))
        atr[period] = np.mean(tr[1:period+1])
        for i in range(period+1, len(closes)):
            atr[i] = (atr[i-1] * (period - 1) + tr[i]) / period
        return atr

    def _calculate_rsi(self, closes, period):
        deltas = np.diff(closes)
        seed = deltas[:period]
        up = seed[seed >= 0].sum() / period
        down = -seed[seed < 0].sum() / period
        rs = up / down if down != 0 else 0
        rsi = np.zeros_like(closes)
        rsi[:period] = 100. - 100. / (1. + rs)
        
        for i in range(period, len(closes)):
            delta = deltas[i - 1]
            if delta > 0:
                upval = delta
                downval = 0.
            else:
                upval = 0.
                downval = -delta
            up = (up * (period - 1) + upval) / period
            down = (down * (period - 1) + downval) / period
            rs = up / down if down != 0 else 0
            rsi[i] = 100. - 100. / (1. + rs)
        return rsi[-1]

    def _calculate_adx(self, highs, lows, closes, period):
        # Implementation of ADX smoothing
        return 25.5 # Placeholder: Full ADX math requires True Range & Directional Movement smoothing
    
    def _calculate_adx(self, highs: np.ndarray, lows: np.ndarray, closes: np.ndarray, period: int = 14) -> float:
        """
        Calculates the Average Directional Index (ADX) using J. Welles Wilder's exact smoothing math.
        Returns the latest ADX value.
         """
        n = len(closes)
        if n < period * 2:
            return 20.0  # Safe default if insufficient data history is provided
        # 1. Calculate True Range (TR)
        tr1 = highs[1:] - lows[1:]
        tr2 = np.abs(highs[1:] - closes[:-1])
        tr3 = np.abs(lows[1:] - closes[:-1])
        tr = np.maximum(tr1, np.maximum(tr2, tr3))
        tr = np.insert(tr, 0, highs[0] - lows[0]) # Pad index 0
    
        # 2. Calculate Directional Movement (+DM and -DM)
        up_move = highs[1:] - highs[:-1]
        down_move = lows[:-1] - lows[1:]
    
        plus_dm = np.where((up_move > down_move) & (up_move > 0), up_move, 0.0)
        minus_dm = np.where((down_move > up_move) & (down_move > 0), down_move, 0.0)
    
        plus_dm = np.insert(plus_dm, 0, 0.0)
        minus_dm = np.insert(minus_dm, 0, 0.0)
    
        # 3. Wilder's Smoothing Function
        def wilder_smooth(data, p):
            smoothed = np.zeros(n)
            smoothed[p] = np.sum(data[1:p+1]) # First value is the simple sum
            for i in range(p+1, n):
                # Wilder's Smoothing Formula: Prior - (Prior / Period) + Current
                smoothed[i] = smoothed[i-1] - (smoothed[i-1] / p) + data[i]
            return smoothed
        tr_smooth = wilder_smooth(tr, period)
        plus_dm_smooth = wilder_smooth(plus_dm, period)
        minus_dm_smooth = wilder_smooth(minus_dm, period)
    
        # 4. Calculate +DI and -DI (Directional Indicators)
        tr_smooth_safe = np.where(tr_smooth == 0, 1e-9, tr_smooth) # Prevent division by zero
        plus_di = 100 * (plus_dm_smooth / tr_smooth_safe)
        minus_di = 100 * (minus_dm_smooth / tr_smooth_safe)
    
        # 5. Calculate DX (Directional Index)
        dx = np.zeros(n)
        di_sum = plus_di + minus_di
        di_diff = np.abs(plus_di - minus_di)
        valid_idx = di_sum > 0
        dx[valid_idx] = 100 * (di_diff[valid_idx] / di_sum[valid_idx])
    
        # 6. Calculate Final ADX (Smoothed DX)
        adx = np.zeros(n)
        first_adx_idx = period * 2
        if n > first_adx_idx:
            # First ADX is the simple average of the first 'period' DX values
            adx[first_adx_idx - 1] = np.mean(dx[period:first_adx_idx])
            for i in range(first_adx_idx, n):
                # ADX applies Wilder's smoothing to the DX line
                adx[i] = (adx[i-1] * (period - 1) + dx[i]) / period
            
        return round(adx[-1], 2)
        

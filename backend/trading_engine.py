import logging
import threading
import os
import json
from groq import Groq
import django
import MetaTrader5 as mt5
import numpy as np
from datetime import datetime, timedelta, timezone

# ==========================================
# 1. DJANGO SETUP & IMPORTS
# ==========================================
os.environ.setdefault('DJANGO_SETTINGS_MODULE', 'core.settings')
django.setup()

from alpha_engine.models import TradeLog

logger = logging.getLogger("trading_engine")

# ==========================================
# 2. RECONCILIATION & EXECUTION
# ==========================================
class TradeReconciler:
    """
    Monitors open database trades, detects when MT5 closes them (SL/TP/Manual),
    and updates the database record with exit price, closed status, and realized PnL.
    """
    def sync_closed_trades(self):
        open_db_trades = TradeLog.objects.filter(status="OPEN")
        if not open_db_trades.exists():
            return

        now = datetime.now(timezone.utc)
        from_date = now - timedelta(days=7)
        history_deals = mt5.history_deals_get(from_date, now)

        if history_deals is None or len(history_deals) == 0:
            return

        deals_by_position = {}
        for deal in history_deals:
            pos_id = deal.position_id
            if pos_id not in deals_by_position:
                deals_by_position[pos_id] = []
            deals_by_position[pos_id].append(deal)

        for trade in open_db_trades:
            ticket = trade.ticket
            
            active_positions = mt5.positions_get(ticket=ticket)
            if active_positions and len(active_positions) > 0:
                continue  # Still open in MT5, skip

            if ticket in deals_by_position:
                deals = deals_by_position[ticket]
                exit_deals = [d for d in deals if d.entry == 1]
                
                if exit_deals:
                    last_exit = exit_deals[-1]
                    total_pnl = sum(d.profit + d.swap + d.commission for d in deals)
                    
                    trade.status = "CLOSED"
                    trade.exit_price = last_exit.price
                    trade.pnl = round(total_pnl, 2)
                    trade.save()
                    
                    logger.info(f"Reconciled Trade #{ticket}: Closed at {last_exit.price} | PnL: ${total_pnl:.2f}")


class OrderExecutor:
    def __init__(self, magic_number=777777, risk_percent=1.0):
        self.magic_number = magic_number
        self.risk_percent = risk_percent 

    def _get_filling_mode(self, symbol: str):
        symbol_info = mt5.symbol_info(symbol)
        if symbol_info is None:
            return mt5.ORDER_FILLING_FOK
        
        filling = symbol_info.filling_mode
        if filling & 1: return mt5.ORDER_FILLING_FOK
        elif filling & 2: return mt5.ORDER_FILLING_IOC
        else: return mt5.ORDER_FILLING_RETURN

    def calculate_dynamic_lot_size(self, symbol: str, order_type: int, entry_price: float, sl_price: float) -> float:
        account_info = mt5.account_info()
        symbol_info = mt5.symbol_info(symbol)

        if account_info is None or symbol_info is None or entry_price == sl_price:
            return 0.01 

        equity = account_info.equity
        target_risk_usd = equity * (self.risk_percent / 100.0)
        potential_loss_1lot = mt5.order_calc_profit(order_type, symbol, 1.0, entry_price, sl_price)

        if potential_loss_1lot is None or potential_loss_1lot >= 0:
            return symbol_info.volume_min

        loss_per_lot = abs(potential_loss_1lot)
        raw_lots = target_risk_usd / loss_per_lot
        volume_step = symbol_info.volume_step
        min_vol = symbol_info.volume_min
        max_vol = symbol_info.volume_max

        steps = round(raw_lots / volume_step)
        calculated_lots = steps * volume_step
        normalized_lots = max(min_vol, min(max_vol, calculated_lots))

        return round(normalized_lots, 2)

    def has_open_position(self, symbol: str) -> bool:
        positions = mt5.positions_get(symbol=symbol)
        if positions is None:
            return True
        for pos in positions:
            if pos.magic == self.magic_number:
                return True
        return False

    def execute_trade(self, symbol: str, order_type: int, price: float, sl_price: float, tp_price: float):
        if self.has_open_position(symbol):
            logger.info(f"Trade blocked: {symbol} already has an active position.")
            return None

        filling_type = self._get_filling_mode(symbol)
        lot_size = self.calculate_dynamic_lot_size(symbol, order_type, price, sl_price)

        request = {
            "action": mt5.TRADE_ACTION_DEAL,
            "symbol": symbol,
            "volume": float(lot_size),
            "type": order_type,
            "price": float(price),
            "sl": float(sl_price),
            "tp": float(tp_price),
            "deviation": 10,
            "magic": self.magic_number,
            "comment": "Pro Universal Engine",
            "type_time": mt5.ORDER_TIME_GTC,
            "type_filling": filling_type,
        }

        result = mt5.order_send(request)
        
        if result.retcode != mt5.TRADE_RETCODE_DONE:
            logger.error(f"Order failed: {result.comment} (Code: {result.retcode})")
            return None
            
        logger.info(f"Trade executed! {symbol} Ticket: {result.order}, Size: {lot_size}, SL: {sl_price}, TP: {tp_price}")
        
        try:
            trade_type_str = "BUY" if order_type == mt5.ORDER_TYPE_BUY else "SELL"
            TradeLog.objects.create(
                ticket=result.order,
                symbol=symbol,
                order_type=trade_type_str,
                lot_size=lot_size,
                entry_price=result.price,
                stop_loss=sl_price,
                take_profit=tp_price
            )
        except Exception as e:
            logger.error(f"Failed to save trade to database: {e}")

        return result

# ==========================================
# 3. AGGREGATOR & FEATURE ENGINES
# ==========================================
class DataAggregator:
    def __init__(self, timeframe_seconds=60):
        self.tf_ms = timeframe_seconds * 1000
        self.active_candles = {}

    def process_tick(self, tick_data: dict):
        sym = tick_data["symbol"]
        price = tick_data["bid"]
        vol = tick_data["volume"]
        ts = tick_data["timestamp"]

        candle_ts = (ts // self.tf_ms) * self.tf_ms

        if sym not in self.active_candles or self.active_candles[sym]["timestamp"] != candle_ts:
            completed_candle = self.active_candles.get(sym)
            self.active_candles[sym] = {
                "symbol": sym, "timestamp": candle_ts,
                "open": price, "high": price, "low": price,
                "close": price, "volume": vol
            }
            return completed_candle
        else:
            self.active_candles[sym]["high"] = max(self.active_candles[sym]["high"], price)
            self.active_candles[sym]["low"] = min(self.active_candles[sym]["low"], price)
            self.active_candles[sym]["close"] = price
            self.active_candles[sym]["volume"] += vol
            return None

class MarketRegimeDetector:
    def __init__(self, adx_trend_threshold=25, rsi_ob=75, rsi_os=25):
        self.adx_trend_threshold = adx_trend_threshold
        self.rsi_ob = rsi_ob
        self.rsi_os = rsi_os

    def classify(self, features: dict) -> str:
        if not features: return "UNKNOWN"
        adx, rsi = features.get("adx_14", 0), features.get("rsi_14", 50)
        ema_5, ema_15, ema_50 = features.get("ema_5", 0), features.get("ema_15", 0), features.get("ema_50", 0)
        
        bullish_alignment = (ema_5 > ema_15) and (ema_15 > ema_50)
        bearish_alignment = (ema_5 < ema_15) and (ema_15 < ema_50)

        if adx < 20:
            return "LOW_VOLATILITY" if features.get("tick_volume", 0) < 100 else "RANGE"

        if adx >= self.adx_trend_threshold:
            if bullish_alignment: return "BULL_CLIMAX" if rsi >= self.rsi_ob else "TREND_UP"
            elif bearish_alignment: return "BEAR_CLIMAX" if rsi <= self.rsi_os else "TREND_DOWN"
            
        if adx >= self.adx_trend_threshold and not (bullish_alignment or bearish_alignment):
            return "HIGH_VOLATILITY"

        return "UNKNOWN"

class QuantScore:
    def evaluate(self, candidate: dict, features: dict, regime: str) -> int:
        if not candidate or not features: return 0
        score = 0
        direction = candidate["direction"]
        
        # 1. Trend Alignment (20)
        if (direction == "BUY" and regime == "TREND_UP") or (direction == "SELL" and regime == "TREND_DOWN"): score += 20
        elif regime == "RANGE": score += 10 

        # 2. Structure (20)
        body, lower_wick, upper_wick = features.get("candle_body_pct", 0), features.get("lower_wick_pct", 0), features.get("upper_wick_pct", 0)
        if direction == "BUY":
            if body >= 0.50: score += 10
            if lower_wick >= 0.30: score += 10
        elif direction == "SELL":
            if body >= 0.50: score += 10
            if upper_wick >= 0.30: score += 10

        # 3. Momentum (15)
        ema_5, ema_15, ema_50 = features.get("ema_5", 0), features.get("ema_15", 0), features.get("ema_50", 0)
        if direction == "BUY" and (ema_5 > ema_15 > ema_50): score += 15
        elif direction == "SELL" and (ema_5 < ema_15 < ema_50): score += 15
        elif abs(ema_5 - ema_15) > 0.0001: score += 8

        # 4. Volatility & Liquidity (10)
        atr = features.get("atr_14", 0.0)
        if atr > 0.0003: score += 10
        elif atr > 0.0001: score += 5

        # 5. Volume (10)
        if features.get("tick_volume", 0) >= 150: score += 10
        elif features.get("tick_volume", 0) >= 80: score += 5

        # 6. RSI (5) & ADX Freshness (5)
        rsi, adx = features.get("rsi_14", 50), features.get("adx_14", 0)
        if direction == "BUY" and (30 <= rsi <= 60): score += 5
        elif direction == "SELL" and (40 <= rsi <= 70): score += 5
        
        if 25 <= adx <= 38: score += 5
        elif adx > 38: score += 2

        # Note: Add liquidity spread score here if avg_spread is passed.
        return min(score, 100)

# ==========================================
# 4. CORE STRATEGY PIPELINE
# ==========================================
class ScalperStrategy:
    def __init__(self):
        self.executor = OrderExecutor(magic_number=101010, risk_percent=1.0)
        self.aggregator = DataAggregator(timeframe_seconds=60)
        self.regime_detector = MarketRegimeDetector()
        self.quant_scorer = QuantScore()
        
        # Initialize the new modules
        self.ai_reasoner = GroqAIReasoner()
        self.trade_gate = TradeGate(min_quant_score=80, min_ai_confidence=75)
        
    def evaluate_tick(self, tick_data: dict):
        completed_candle = self.aggregator.process_tick(tick_data)
        if completed_candle:
            self._analyze_candle(completed_candle)

    # --- Math Helpers ---
    def _calculate_ema(self, prices, period):
        alpha = 2 / (period + 1)
        ema = [prices[0]]
        for price in prices[1:]:
            ema.append((price * alpha) + (ema[-1] * (1 - alpha)))
        return np.array(ema)

    def _calculate_atr(self, highs, lows, closes, period=14):
        tr = np.maximum(highs[1:] - lows[1:], 
             np.maximum(np.abs(highs[1:] - closes[:-1]), np.abs(lows[1:] - closes[:-1])))
        tr = np.insert(tr, 0, highs[0] - lows[0])
        atr = np.zeros(len(closes))
        atr[period] = np.mean(tr[1:period+1])
        for i in range(period+1, len(closes)):
            atr[i] = (atr[i-1] * (period - 1) + tr[i]) / period
        return atr

    def _calculate_rsi(self, prices, period=14):
        deltas = np.diff(prices)
        seed = deltas[:period]
        up = seed[seed >= 0].sum() / period
        down = -seed[seed < 0].sum() / period
        rs = up / down if down != 0 else 0
        rsi = np.zeros(len(prices))
        rsi[:period] = 100. - 100. / (1. + rs)

        for i in range(period, len(prices)):
            delta = deltas[i - 1]
            if delta > 0:
                upval, downval = delta, 0.
            else:
                upval, downval = 0., -delta

            up = (up * (period - 1) + upval) / period
            down = (down * (period - 1) + downval) / period
            rs = up / down if down != 0 else 0
            rsi[i] = 100. - 100. / (1. + rs)
        return rsi

    def _calculate_adx(self, highs, lows, closes, period=14):
        # Uses simplified Wilder's smoothing logic for brevity
        n = len(closes)
        if n < period * 2: return 20.0
        
        up_move = highs[1:] - highs[:-1]
        down_move = lows[:-1] - lows[1:]
        
        plus_dm = np.where((up_move > down_move) & (up_move > 0), up_move, 0.0)
        minus_dm = np.where((down_move > up_move) & (down_move > 0), down_move, 0.0)
        plus_dm = np.insert(plus_dm, 0, 0.0)
        minus_dm = np.insert(minus_dm, 0, 0.0)
        
        tr = np.maximum(highs - lows, np.maximum(np.abs(highs - np.roll(closes, 1)), np.abs(lows - np.roll(closes, 1))))
        tr[0] = highs[0] - lows[0]

        # Simple moving average approximation for ADX in this simplified block
        plus_di = 100 * (np.convolve(plus_dm, np.ones(period)/period, mode='same') / (np.convolve(tr, np.ones(period)/period, mode='same') + 1e-9))
        minus_di = 100 * (np.convolve(minus_dm, np.ones(period)/period, mode='same') / (np.convolve(tr, np.ones(period)/period, mode='same') + 1e-9))
        
        dx = 100 * np.abs(plus_di - minus_di) / (plus_di + minus_di + 1e-9)
        adx = np.convolve(dx, np.ones(period)/period, mode='valid')
        return round(adx[-1], 2)

    # --- Setup Generator ---
    def find_setup(self, symbol: str, features: dict, regime: str) -> dict | None:
        if regime in ["UNKNOWN", "LOW_VOLATILITY", "HIGH_VOLATILITY"]:
            return None

        rsi = features.get("rsi_14", 50)
        lower_wick, upper_wick = features.get("lower_wick_pct", 0), features.get("upper_wick_pct", 0)
        body = features.get("candle_body_pct", 0)
        ema_5 = features.get("ema_5", 0)

        if regime == "TREND_UP" and 35 <= rsi <= 65 and lower_wick >= 0.25 and body >= 0.35:
            return {"symbol": symbol, "direction": "BUY", "setup_type": "TREND_PULLBACK", "entry_price": ema_5}
            
        elif regime == "TREND_DOWN" and 35 <= rsi <= 65 and upper_wick >= 0.25 and body >= 0.35:
            return {"symbol": symbol, "direction": "SELL", "setup_type": "TREND_PULLBACK", "entry_price": ema_5}
            
        elif regime == "RANGE":
            if rsi < 35 and lower_wick >= 0.40: return {"symbol": symbol, "direction": "BUY", "setup_type": "RANGE_BOUNCE", "entry_price": ema_5}
            elif rsi > 65 and upper_wick >= 0.40: return {"symbol": symbol, "direction": "SELL", "setup_type": "RANGE_BOUNCE", "entry_price": ema_5}

        return None

    # --- The Pipeline ---
    def _analyze_candle(self, candle: dict):
        symbol = candle["symbol"]
        rates = mt5.copy_rates_from_pos(symbol, mt5.TIMEFRAME_M1, 0, 210)
        if rates is None or len(rates) < 205: return

        closes, highs, lows = rates['close'], rates['high'], rates['low']
        
        # 1. Feature Extraction
        ema_5 = self._calculate_ema(closes, 5)[-1]
        ema_15 = self._calculate_ema(closes, 15)[-1]
        ema_50 = self._calculate_ema(closes, 50)[-1]
        atr_14 = self._calculate_atr(highs, lows, closes, 14)[-1]
        rsi_14 = self._calculate_rsi(closes, 14)[-1]
        adx_14 = self._calculate_adx(highs, lows, closes, 14)

        c_open, c_high, c_low, c_close = candle["open"], candle["high"], candle["low"], candle["close"]
        total_range = c_high - c_low + 1e-9
        
        features = {
            "timestamp": candle["timestamp"],
            "ema_5": ema_5, "ema_15": ema_15, "ema_50": ema_50,
            "atr_14": atr_14, "rsi_14": rsi_14, "adx_14": adx_14,
            "tick_volume": candle["volume"],
            "candle_body_pct": abs(c_close - c_open) / total_range,
            "lower_wick_pct": (min(c_open, c_close) - c_low) / total_range,
            "upper_wick_pct": (c_high - max(c_open, c_close)) / total_range,
        }

        # 2. Market Regime Detection
        regime = self.regime_detector.classify(features)
        
        # 3. Candidate Generation
        candidate = self.find_setup(symbol, features, regime)
        if not candidate:
            return

        # 4. Quant Scoring
        score = self.quant_scorer.evaluate(candidate, features, regime)
        logger.info(f"Generated Setup on {symbol}: {candidate['direction']} | Regime: {regime} | Quant Score: {score}/100")
        
        # 5. Non-Blocking AI Execution
        # If the score is viable, hand it off to a background thread so the tick stream isn't blocked
        if score >= 60:
            threading.Thread(
                target=self._threaded_ai_execution, 
                args=(symbol, candidate, features, regime, score),
                daemon=True # Daemon threads die when the main program exits
            ).start()
        else:
            logger.debug(f"Setup discarded on {symbol}: Score {score} too low.")

    def _threaded_ai_execution(self, symbol, candidate, features, regime, score):
        """Runs in a background thread to prevent API latency from blocking MT5 ticks"""
        logger.info(f"[{symbol}] Requesting Groq AI Analysis in background...")
        
        # 1. Ask the AI
        ai_analysis = self.ai_reasoner.analyze_setup(symbol, candidate, features, regime, score)
        logger.info(f"[{symbol}] AI Reasoner: {ai_analysis}")

        # 2. Ask the TradeGate
        approved, gate_message = self.trade_gate.request_permission(symbol, score, ai_analysis)
        
        # 3. Execute if approved
        if approved:
            # Re-fetch the current tick because price might have moved while the AI was thinking
            current_tick = mt5.symbol_info_tick(symbol)
            if current_tick is None:
                logger.error(f"[{symbol}] Failed to fetch fresh tick for execution.")
                return

            digits = mt5.symbol_info(symbol).digits
            atr_14 = features.get("atr_14", 0.0010)
            
            if candidate["direction"] == "BUY":
                price = current_tick.ask
                sl = round(price - (atr_14 * 1.5), digits)
                tp = round(price + (atr_14 * 3.0), digits)
                order_type = mt5.ORDER_TYPE_BUY
            else:
                price = current_tick.bid
                sl = round(price + (atr_14 * 1.5), digits)
                tp = round(price - (atr_14 * 3.0), digits)
                order_type = mt5.ORDER_TYPE_SELL

            logger.info(f"EXECUTION AUTHORIZED: {gate_message}")
            self.executor.execute_trade(symbol, order_type, price, sl, tp)
        else:
            logger.info(f"[{symbol}] Setup blocked by TradeGate: {gate_message}")

class GroqAIReasoner:
    def __init__(self, model="llama3-70b-8192"):
        # Assumes GROQ_API_KEY is exported in your environment variables
        self.api_key = os.environ.get("GROQ_API_KEY")
        if not self.api_key:
            logger.warning("GROQ_API_KEY not found. AI reasoning will be disabled.")
        
        self.client = Groq(api_key=self.api_key)
        self.model = model

    def analyze_setup(self, symbol: str, candidate: dict, features: dict, regime: str, quant_score: int) -> dict:
        if not self.api_key:
            return {"ai_confidence": 0, "rationale": "API Key missing", "approved": True} # Fallback

        # Structuring the prompt with strict output parameters
        sys_prompt = """
        You are an elite quantitative trading AI. Your task is to review a proposed scalping setup.
        Analyze the provided technical features, the market regime, and the base quant score.
        You must decide if the trade is statistically sound.
        
        CRITICAL INSTRUCTION: You must respond ONLY with a valid JSON object. No markdown formatting, no conversational text.
        Schema: {"ai_confidence": integer (0-100), "rationale": "string under 20 words", "approved": boolean}
        """

        user_prompt = f"""
        Symbol: {symbol}
        Direction: {candidate['direction']} | Setup Type: {candidate['setup_type']}
        Market Regime: {regime}
        Base Quant Score: {quant_score}/100
        
        Indicators:
        - RSI (14): {features.get('rsi_14', 0):.2f}
        - ADX (14): {features.get('adx_14', 0):.2f}
        - EMA Alignment: 5({features.get('ema_5',0):.5f}) | 15({features.get('ema_15',0):.5f}) | 50({features.get('ema_50',0):.5f})
        - Vol (Tick): {features.get('tick_volume', 0)}
        - Candle Structure: Body {features.get('candle_body_pct',0)*100:.1f}%, Lower Wick {features.get('lower_wick_pct',0)*100:.1f}%, Upper Wick {features.get('upper_wick_pct',0)*100:.1f}%
        """

        try:
            response = self.client.chat.completions.create(
                messages=[
                    {"role": "system", "content": sys_prompt},
                    {"role": "user", "content": user_prompt}
                ],
                model=self.model,
                temperature=0.1, # Keep generation highly deterministic
                max_tokens=150
            )
            
            raw_output = response.choices[0].message.content.strip()
            
            # Clean potential markdown wrapping if the LLM disobeys the prompt
            if raw_output.startswith("```json"):
                raw_output = raw_output[7:-3].strip()
                
            ai_decision = json.loads(raw_output)
            return ai_decision

        except Exception as e:
            logger.error(f"Groq AI Reasoner failed: {e}")
            return {"ai_confidence": 0, "rationale": f"API Error", "approved": False}
        
class TradeGate:
    def __init__(self, min_quant_score=75, min_ai_confidence=70, require_ai_approval=True):
        self.min_quant_score = min_quant_score
        self.min_ai_confidence = min_ai_confidence
        self.require_ai_approval = require_ai_approval

    def request_permission(self, symbol: str, quant_score: int, ai_analysis: dict) -> tuple[bool, str]:
        # 1. Base Quant Check
        if quant_score < self.min_quant_score:
            return False, f"Rejected: Quant Score ({quant_score}) below threshold ({self.min_quant_score})."

        # 2. AI Veto Check
        if self.require_ai_approval:
            if not ai_analysis.get("approved", False):
                return False, f"Rejected: AI Veto - {ai_analysis.get('rationale', 'No reason provided')}"
            
            if ai_analysis.get("ai_confidence", 0) < self.min_ai_confidence:
                return False, f"Rejected: AI Confidence ({ai_analysis.get('ai_confidence')}%) below threshold."

        # 3. Macro Risk / Limit Checks (Can be expanded later)
        # e.g., check max open trades, daily drawdown limits, etc.

        return True, "TradeGate Approved"

# ==========================================
# 5. BOT CONTROL STATE
# ==========================================
class BotState:
    def __init__(self):
        self.is_active = True

    def toggle(self, status: bool = None):
        if status is not None:
            self.is_active = status
        else:
            self.is_active = not self.is_active
        return self.is_active

bot_state = BotState()
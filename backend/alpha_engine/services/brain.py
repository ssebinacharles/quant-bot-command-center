"""
Quant-first Market Brain for the Quant Bot Command Center.

Pipeline:
    market data
        -> regime detection
        -> candidate generation
        -> deterministic quant score
        -> hard trade gate
        -> Groq confirmation
        -> final trade gate
        -> execution payload

Groq is a confirmation/reasoning layer. It cannot bypass deterministic
risk gates.
"""

from __future__ import annotations

import json
import math
import os
from typing import Any, Dict, Iterable, List, Optional, Tuple

from groq import Groq


class MarketBrainService:
    MIN_QUANT_SCORE = 80.0
    MIN_TRADE_CONFIDENCE = 80.0
    MIN_EXPECTED_RR = 2.0
    MAX_SPREAD_POINTS = 80.0
    MAX_OPEN_POSITIONS = 3
    REVERSAL_MIN_SCORE = 85.0

    def __init__(
        self,
        min_quant_score: float = MIN_QUANT_SCORE,
        min_trade_confidence: float = MIN_TRADE_CONFIDENCE,
        min_expected_rr: float = MIN_EXPECTED_RR,
        max_spread_points: float = MAX_SPREAD_POINTS,
        max_open_positions: int = MAX_OPEN_POSITIONS,
    ):
        self.min_quant_score = float(min_quant_score)
        self.min_trade_confidence = float(min_trade_confidence)
        self.min_expected_rr = float(min_expected_rr)
        self.max_spread_points = float(max_spread_points)
        self.max_open_positions = int(max_open_positions)

        self.api_key = os.getenv("GROQ_API_KEY", "").strip()
        self.client: Optional[Groq] = Groq(api_key=self.api_key) if self.api_key else None

    # ------------------------------------------------------------------
    # Helpers
    # ------------------------------------------------------------------

    @staticmethod
    def _num(value: Any, default: float = 0.0) -> float:
        try:
            result = float(value)
            return result if math.isfinite(result) else default
        except (TypeError, ValueError):
            return default

    @staticmethod
    def _upper(value: Any, default: str = "") -> str:
        return str(value if value is not None else default).strip().upper()

    @staticmethod
    def _clamp(value: float, low: float, high: float) -> float:
        return max(low, min(high, value))

    @staticmethod
    def _bool(value: Any) -> bool:
        if isinstance(value, bool):
            return value
        return str(value).strip().lower() in {"1", "true", "yes", "y"}

    # ------------------------------------------------------------------
    # 1. Regime detection
    # ------------------------------------------------------------------

    def detect_regime(
        self,
        rsi: float = 50.0,
        atr: float = 1.0,
        price: Optional[float] = None,
        ema_fast: Optional[float] = None,
        ema_slow: Optional[float] = None,
        ema_fast_slope: Optional[float] = None,
        adx: Optional[float] = None,
        atr_percentile: Optional[float] = None,
        m5_bias: Optional[str] = None,
        structure_bias: Optional[str] = None,
        **kwargs,
    ) -> Tuple[str, float]:

        rsi = self._num(rsi, 50.0)
        self._num(atr, 1.0)
        self._num(price, 0.0)

        ema_fast = self._num(
            ema_fast if ema_fast is not None else kwargs.get("ema_5"), 0.0
        )
        ema_slow = self._num(
            ema_slow if ema_slow is not None else kwargs.get("ema_15"), 0.0
        )
        ema_fast_slope = self._num(
            ema_fast_slope if ema_fast_slope is not None else kwargs.get("ema_slope"), 0.0
        )
        adx = self._num(adx if adx is not None else kwargs.get("adx_14"), 0.0)
        atr_percentile = self._clamp(
            self._num(
                atr_percentile
                if atr_percentile is not None
                else kwargs.get("atr_percentile"),
                0.50,
            ),
            0.0,
            1.0,
        )

        m5_bias = self._upper(
            m5_bias if m5_bias is not None else kwargs.get("m5_trend")
        )
        structure_bias = self._upper(
            structure_bias
            if structure_bias is not None
            else kwargs.get("market_structure")
        )

        ema_bull = ema_fast > 0 and ema_slow > 0 and ema_fast > ema_slow
        ema_bear = ema_fast > 0 and ema_slow > 0 and ema_fast < ema_slow
        strong_trend = adx >= 23.0
        high_vol = atr_percentile >= 0.80
        low_vol = atr_percentile <= 0.20

        bull_climax = (
            rsi >= 75.0
            and ema_bull
            and (strong_trend or abs(ema_fast_slope) > 0)
        )
        bear_climax = (
            rsi <= 25.0
            and ema_bear
            and (strong_trend or abs(ema_fast_slope) > 0)
        )

        if bull_climax:
            return "BULL_CLIMAX", 0.40
        if bear_climax:
            return "BEAR_CLIMAX", 0.40
        if high_vol and not (ema_bull or ema_bear):
            return "HIGH_VOLATILITY", 0.35
        if low_vol and not (ema_bull or ema_bear):
            return "LOW_VOLATILITY", 0.50

        if ema_bull and strong_trend:
            return "TRENDING_UP", 1.00
        if ema_bear and strong_trend:
            return "TRENDING_DOWN", 1.00

        if ema_bull and rsi >= 55.0 and m5_bias in {"", "BUY", "BULLISH", "UP"}:
            return "TRENDING_UP", 0.85
        if ema_bear and rsi <= 45.0 and m5_bias in {"", "SELL", "BEARISH", "DOWN"}:
            return "TRENDING_DOWN", 0.85

        if structure_bias in {"BUY", "BULLISH", "UP"} and ema_bull and rsi >= 50.0:
            return "TRENDING_UP", 0.80
        if structure_bias in {"SELL", "BEARISH", "DOWN"} and ema_bear and rsi <= 50.0:
            return "TRENDING_DOWN", 0.80

        return "RANGING", 0.50

    # ------------------------------------------------------------------
    # 2. Candidate generation
    # ------------------------------------------------------------------

    def _candidate_signal(
        self,
        market_data: Dict[str, Any],
        regime: str,
    ) -> str:

        rsi = self._num(market_data.get("rsi_14"), 50.0)
        ema_fast = self._num(
            market_data.get("ema_5", market_data.get("ema_fast")), 0.0
        )
        ema_slow = self._num(
            market_data.get("ema_15", market_data.get("ema_slow")), 0.0
        )
        m5_bias = self._upper(
            market_data.get("m5_bias", market_data.get("m5_trend"))
        )
        structure = self._upper(
            market_data.get(
                "structure_bias", market_data.get("market_structure")
            )
        )
        momentum = self._upper(market_data.get("momentum_bias"))
        rejection = self._upper(market_data.get("rejection_signal"))

        if regime == "TRENDING_UP":
            pullback = (
                ema_fast > ema_slow
                and m5_bias in {"", "BUY", "BULLISH", "UP"}
                and 48.0 <= rsi <= 68.0
            )
            if pullback or momentum in {"BUY", "BULLISH", "UP"}:
                return "BUY"

        if regime == "TRENDING_DOWN":
            pullback = (
                ema_fast > 0
                and ema_slow > 0
                and ema_fast < ema_slow
                and m5_bias in {"", "SELL", "BEARISH", "DOWN"}
                and 32.0 <= rsi <= 52.0
            )
            if pullback or momentum in {"SELL", "BEARISH", "DOWN"}:
                return "SELL"

        # Reversal requires explicit structure/rejection confirmation.
        if regime == "BULL_CLIMAX":
            if structure in {"SELL", "BEARISH", "DOWN"} or rejection in {
                "SELL", "BEARISH", "DOWN"
            }:
                return "SELL"

        if regime == "BEAR_CLIMAX":
            if structure in {"BUY", "BULLISH", "UP"} or rejection in {
                "BUY", "BULLISH", "UP"
            }:
                return "BUY"

        return "HOLD"

    # ------------------------------------------------------------------
    # 3. Quant score
    # ------------------------------------------------------------------

    def compute_quant_score(
        self,
        market_data: Dict[str, Any],
        candidate: str,
        regime: str,
    ) -> float:

        if candidate not in {"BUY", "SELL"}:
            return 0.0

        score = 0.0

        rsi = self._num(market_data.get("rsi_14"), 50.0)
        adx = self._num(market_data.get("adx_14"), 0.0)
        atr_pct = self._num(market_data.get("atr_percentile"), 0.50)

        ema_fast = self._num(
            market_data.get("ema_5", market_data.get("ema_fast")), 0.0
        )
        ema_slow = self._num(
            market_data.get("ema_15", market_data.get("ema_slow")), 0.0
        )
        ema_slope = self._num(market_data.get("ema_slope"), 0.0)

        m5_bias = self._upper(
            market_data.get("m5_bias", market_data.get("m5_trend"))
        )
        structure = self._upper(
            market_data.get(
                "structure_bias", market_data.get("market_structure")
            )
        )
        momentum = self._upper(market_data.get("momentum_bias"))
        volume_bias = self._upper(market_data.get("volume_bias"))

        # Trend alignment: 20
        if candidate == "BUY" and ema_fast > ema_slow > 0:
            score += 20
        elif candidate == "SELL" and 0 < ema_fast < ema_slow:
            score += 20

        # Structure: 20
        structure_match = (
            candidate == "BUY" and structure in {"BUY", "BULLISH", "UP"}
        ) or (
            candidate == "SELL" and structure in {"SELL", "BEARISH", "DOWN"}
        )
        if structure_match:
            score += 20
        elif not structure:
            score += 8

        # Momentum: 15
        momentum_match = (
            candidate == "BUY" and momentum in {"BUY", "BULLISH", "UP"}
        ) or (
            candidate == "SELL" and momentum in {"SELL", "BEARISH", "DOWN"}
        )
        if momentum_match:
            score += 15
        elif not momentum:
            score += 5

        # M5: 15
        m5_match = (
            candidate == "BUY" and m5_bias in {"BUY", "BULLISH", "UP"}
        ) or (
            candidate == "SELL" and m5_bias in {"SELL", "BEARISH", "DOWN"}
        )
        if m5_match:
            score += 15
        elif not m5_bias:
            score += 5

        # ADX: 10
        if adx >= 25:
            score += 10
        elif adx >= 20:
            score += 6
        else:
            score += 2

        # Volatility quality: 10
        if 0.25 <= atr_pct <= 0.75:
            score += 10
        elif 0.15 <= atr_pct < 0.85:
            score += 6
        else:
            score += 2

        # RSI: 5
        if candidate == "BUY" and 45 <= rsi <= 68:
            score += 5
        elif candidate == "SELL" and 32 <= rsi <= 55:
            score += 5
        elif regime == "BULL_CLIMAX" and candidate == "SELL" and rsi >= 70:
            score += 5
        elif regime == "BEAR_CLIMAX" and candidate == "BUY" and rsi <= 30:
            score += 5

        # Volume: 5
        volume_match = (
            candidate == "BUY"
            and volume_bias in {"BUY", "BULLISH", "UP", "HIGH"}
        ) or (
            candidate == "SELL"
            and volume_bias in {"SELL", "BEARISH", "DOWN", "HIGH"}
        )
        if volume_match:
            score += 5

        # EMA slope penalty.
        if ema_slope != 0:
            if candidate == "BUY" and ema_slope < 0:
                score -= 5
            if candidate == "SELL" and ema_slope > 0:
                score -= 5

        return self._clamp(score, 0.0, 100.0)

    # ------------------------------------------------------------------
    # 4. Expected R:R
    # ------------------------------------------------------------------

    def calculate_expected_rr(
        self,
        market_data: Dict[str, Any],
        candidate: str,
    ) -> float:

        explicit = self._num(market_data.get("expected_rr"), 0.0)
        if explicit > 0:
            return explicit

        atr = self._num(market_data.get("atr_14"), 0.0)
        if atr <= 0:
            return 0.0

        stop_distance = self._num(
            market_data.get("stop_distance"),
            atr * 1.20,
        )
        target_distance = self._num(
            market_data.get("target_distance"),
            atr * 2.40,
        )

        if stop_distance <= 0:
            return 0.0

        return target_distance / stop_distance

    # ------------------------------------------------------------------
    # 5. Dynamic exits
    # ------------------------------------------------------------------

    def evaluate_active_exits(
        self,
        active_positions: Iterable[Dict[str, Any]],
        market_data: Dict[str, Any],
        regime: str,
    ) -> Optional[Dict[str, Any]]:

        rsi = self._num(market_data.get("rsi_14"), 50.0)
        ema_fast = self._num(
            market_data.get("ema_5", market_data.get("ema_fast")), 0.0
        )
        ema_slow = self._num(
            market_data.get("ema_15", market_data.get("ema_slow")), 0.0
        )
        momentum = self._upper(market_data.get("momentum_bias"))
        structure = self._upper(
            market_data.get(
                "structure_bias", market_data.get("market_structure")
            )
        )

        for pos in active_positions:
            ticket = pos.get("ticket")
            pos_type = self._upper(pos.get("type"))
            profit = self._num(pos.get("profit"), 0.0)

            if pos_type not in {"BUY", "SELL"}:
                continue

            # Profit protection.
            if pos_type == "SELL" and profit > 0:
                rsi_exhausted = (
                    rsi <= 30.0
                    and momentum in {"BUY", "BULLISH", "UP"}
                )
                structure_reversed = structure in {"BUY", "BULLISH", "UP"}

                if rsi_exhausted or structure_reversed:
                    return {
                        "status": "close_request",
                        "action": "CLOSE",
                        "ticket": ticket,
                        "entry_allowed": False,
                        "reasoning": (
                            f"SELL thesis weakened: RSI={rsi:.1f}, "
                            f"momentum={momentum or 'UNKNOWN'}, "
                            f"structure={structure or 'UNKNOWN'}."
                        ),
                    }

            if pos_type == "BUY" and profit > 0:
                rsi_exhausted = (
                    rsi >= 70.0
                    and momentum in {"SELL", "BEARISH", "DOWN"}
                )
                structure_reversed = structure in {"SELL", "BEARISH", "DOWN"}

                if rsi_exhausted or structure_reversed:
                    return {
                        "status": "close_request",
                        "action": "CLOSE",
                        "ticket": ticket,
                        "entry_allowed": False,
                        "reasoning": (
                            f"BUY thesis weakened: RSI={rsi:.1f}, "
                            f"momentum={momentum or 'UNKNOWN'}, "
                            f"structure={structure or 'UNKNOWN'}."
                        ),
                    }

            # Loss-side invalidation.
            if pos_type == "BUY" and profit < 0:
                ema_invalidated = (
                    ema_fast > 0
                    and ema_slow > 0
                    and ema_fast < ema_slow
                )

                if regime == "BEAR_CLIMAX" or ema_invalidated:
                    return {
                        "status": "close_request",
                        "action": "CLOSE",
                        "ticket": ticket,
                        "entry_allowed": False,
                        "reasoning": (
                            f"BUY thesis invalidated: regime={regime}, "
                            f"EMA bearish={ema_invalidated}."
                        ),
                    }

            if pos_type == "SELL" and profit < 0:
                ema_invalidated = (
                    ema_fast > 0
                    and ema_slow > 0
                    and ema_fast > ema_slow
                )

                if regime == "BULL_CLIMAX" or ema_invalidated:
                    return {
                        "status": "close_request",
                        "action": "CLOSE",
                        "ticket": ticket,
                        "entry_allowed": False,
                        "reasoning": (
                            f"SELL thesis invalidated: regime={regime}, "
                            f"EMA bullish={ema_invalidated}."
                        ),
                    }

        return None

    # ------------------------------------------------------------------
    # 6. Hard gate
    # ------------------------------------------------------------------

    def _hard_trade_gate(
        self,
        market_data: Dict[str, Any],
        candidate: str,
        quant_score: float,
        expected_rr: float,
        active_positions_count: int,
    ) -> Tuple[bool, str]:

        if candidate not in {"BUY", "SELL"}:
            return False, "No actionable candidate."

        if quant_score < self.min_quant_score:
            return (
                False,
                f"Quant score {quant_score:.1f} below "
                f"minimum {self.min_quant_score:.1f}.",
            )

        if expected_rr < self.min_expected_rr:
            return (
                False,
                f"Expected R:R {expected_rr:.2f} below "
                f"minimum {self.min_expected_rr:.2f}.",
            )

        spread_points = self._num(
            market_data.get("spread_points"), 0.0
        )

        if spread_points > self.max_spread_points:
            return (
                False,
                f"Spread {spread_points:.1f} exceeds "
                f"limit {self.max_spread_points:.1f}.",
            )

        if active_positions_count >= self.max_open_positions:
            return (
                False,
                f"Maximum active positions reached "
                f"({active_positions_count}/{self.max_open_positions}).",
            )

        if self._bool(market_data.get("cooldown_active", False)):
            return False, "Cooldown is active."

        if self._bool(market_data.get("news_block", False)):
            return False, "News risk block is active."

        if self._bool(market_data.get("risk_block", False)):
            return False, "Risk manager blocked new entries."

        return True, "Hard trade gate passed."

    # ------------------------------------------------------------------
    # 7. Groq confirmation
    # ------------------------------------------------------------------

    def _ask_groq(
        self,
        market_data: Dict[str, Any],
        candidate: str,
        regime: str,
        quant_score: float,
        expected_rr: float,
        active_positions_count: int,
    ) -> Dict[str, Any]:

        if self.client is None:
            return {
                "action": "HOLD",
                "trade_confidence": 0.0,
                "reasoning": "GROQ_API_KEY is not configured.",
            }

        feature_snapshot = {
            "symbol": market_data.get("symbol", "XAUUSD"),
            "current_price": market_data.get("current_price"),
            "rsi_14": market_data.get("rsi_14"),
            "atr_14": market_data.get("atr_14"),
            "adx_14": market_data.get("adx_14"),
            "ema_5": market_data.get("ema_5"),
            "ema_15": market_data.get("ema_15"),
            "ema_50": market_data.get("ema_50"),
            "ema_slope": market_data.get("ema_slope"),
            "atr_percentile": market_data.get("atr_percentile"),
            "m5_bias": market_data.get(
                "m5_bias", market_data.get("m5_trend")
            ),
            "m15_bias": market_data.get("m15_bias"),
            "structure_bias": market_data.get(
                "structure_bias",
                market_data.get("market_structure"),
            ),
            "momentum_bias": market_data.get("momentum_bias"),
            "volume_bias": market_data.get("volume_bias"),
            "spread_points": market_data.get("spread_points"),
        }

        prompt = f"""
You are the confirmation layer inside a deterministic quantitative
trading system.

Candidate: {candidate}
Regime: {regime}
Quant score: {quant_score:.1f}/100
Expected R:R: {expected_rr:.2f}
Active positions: {active_positions_count}/{self.max_open_positions}

Market telemetry:
{json.dumps(feature_snapshot, separators=(",", ":"), default=str)}

Rules:
- Confirm BUY only if evidence supports BUY.
- Confirm SELL only if evidence supports SELL.
- Otherwise return HOLD.
- trade_confidence means confidence in BUY/SELL, not confidence in HOLD.
- RSI alone is never enough.
- Reversal trades require structure/rejection confirmation.
- Do not invent missing data.
- Be conservative.

Return ONLY valid JSON:
{{
  "action": "BUY" | "SELL" | "HOLD",
  "trade_confidence": 0-100,
  "reasoning": "under 25 words"
}}
"""

        try:
            completion = self.client.chat.completions.create(
                model="llama-3.3-70b-versatile",
                temperature=0.0,
                max_tokens=200,
                response_format={"type": "json_object"},
                messages=[
                    {
                        "role": "system",
                        "content": (
                            "You are a conservative quantitative "
                            "trade confirmation engine. JSON only."
                        ),
                    },
                    {
                        "role": "user",
                        "content": prompt,
                    },
                ],
            )

            raw = completion.choices[0].message.content or "{}"
            parsed = json.loads(raw)

            action = self._upper(
                parsed.get("action"), "HOLD"
            )
            if action not in {"BUY", "SELL", "HOLD"}:
                action = "HOLD"

            confidence = self._clamp(
                self._num(
                    parsed.get("trade_confidence"), 0.0
                ),
                0.0,
                100.0,
            )

            return {
                "action": action,
                "trade_confidence": confidence,
                "reasoning": str(
                    parsed.get(
                        "reasoning",
                        "No AI thesis provided.",
                    )
                ).strip(),
            }

        except Exception as exc:
            return {
                "action": "HOLD",
                "trade_confidence": 0.0,
                "reasoning": (
                    f"Groq unavailable: {type(exc).__name__}."
                ),
            }

    # ------------------------------------------------------------------
    # 8. Deterministic fallback
    # ------------------------------------------------------------------

    def _fallback_confirmation(
        self,
        candidate: str,
        quant_score: float,
        regime: str,
    ) -> Dict[str, Any]:

        if candidate in {"BUY", "SELL"} and quant_score >= 85.0:
            return {
                "action": candidate,
                "trade_confidence": min(quant_score, 90.0),
                "reasoning": (
                    f"Deterministic fallback confirms {candidate} "
                    f"with strong quant score in {regime}."
                ),
            }

        return {
            "action": "HOLD",
            "trade_confidence": 0.0,
            "reasoning": (
                f"Fallback HOLD: insufficient evidence in {regime} "
                f"(quant score {quant_score:.1f})."
            ),
        }

    # ------------------------------------------------------------------
    # 9. Risk multiplier
    # ------------------------------------------------------------------

    def calculate_risk_multiplier(
        self,
        regime_multiplier: float,
        quant_score: float,
        trade_confidence: float,
    ) -> float:

        quality = self._clamp(
            ((quant_score + trade_confidence) / 2.0) / 100.0,
            0.0,
            1.0,
        )

        return self._clamp(
            regime_multiplier * quality,
            0.25,
            1.00,
        )

    # ------------------------------------------------------------------
    # 10. Main pipeline
    # ------------------------------------------------------------------

    def analyze_market_and_positions(
        self,
        market_data: Dict[str, Any],
        active_positions: List[Dict[str, Any]],
    ) -> Dict[str, Any]:

        market_data = dict(market_data or {})
        active_positions = active_positions or []

        rsi = self._num(market_data.get("rsi_14"), 50.0)
        atr = self._num(market_data.get("atr_14"), 0.0)

        regime, regime_multiplier = self.detect_regime(
            rsi=rsi,
            atr=atr,
            price=market_data.get("current_price"),
            ema_fast=market_data.get(
                "ema_5", market_data.get("ema_fast")
            ),
            ema_slow=market_data.get(
                "ema_15", market_data.get("ema_slow")
            ),
            ema_fast_slope=market_data.get("ema_slope"),
            adx=market_data.get("adx_14"),
            atr_percentile=market_data.get("atr_percentile"),
            m5_bias=market_data.get(
                "m5_bias", market_data.get("m5_trend")
            ),
            structure_bias=market_data.get(
                "structure_bias",
                market_data.get("market_structure"),
            ),
        )

        market_data["market_regime"] = regime

        print(
            f"📊 Regime: {regime} | "
            f"Regime Risk Multiplier: {regime_multiplier:.2f}"
        )

        # Exit checks have priority.
        exit_signal = self.evaluate_active_exits(
            active_positions,
            market_data,
            regime,
        )

        if exit_signal:
            return exit_signal

        # Candidate.
        candidate = self._candidate_signal(
            market_data,
            regime,
        )

        if candidate == "HOLD":
            return {
                "status": "HOLD",
                "action": "HOLD",
                "entry_allowed": False,
                "confidence_score": 0.0,
                "trade_confidence": 0.0,
                "quant_score": 0.0,
                "expected_rr": 0.0,
                "market_regime": regime,
                "risk_multiplier": regime_multiplier,
                "reasoning": (
                    f"No deterministic candidate in {regime}. "
                    f"RSI={rsi:.1f}."
                ),
                "lots": 0.0,
            }

        quant_score = self.compute_quant_score(
            market_data,
            candidate,
            regime,
        )

        expected_rr = self.calculate_expected_rr(
            market_data,
            candidate,
        )

        print(
            f"🧮 Candidate: {candidate} | "
            f"Quant Score: {quant_score:.1f} | "
            f"Expected R:R: {expected_rr:.2f}"
        )

        # Hard gate BEFORE Groq.
        allowed, gate_reason = self._hard_trade_gate(
            market_data,
            candidate,
            quant_score,
            expected_rr,
            len(active_positions),
        )

        if not allowed:
            return {
                "status": "HOLD",
                "action": "HOLD",
                "entry_allowed": False,
                "confidence_score": 0.0,
                "trade_confidence": 0.0,
                "quant_score": quant_score,
                "expected_rr": expected_rr,
                "market_regime": regime,
                "risk_multiplier": regime_multiplier,
                "reasoning": (
                    f"Trade rejected by hard gate: {gate_reason}"
                ),
                "lots": 0.0,
            }

        # Groq confirmation.
        if self.client is not None:
            ai = self._ask_groq(
                market_data,
                candidate,
                regime,
                quant_score,
                expected_rr,
                len(active_positions),
            )
        else:
            ai = self._fallback_confirmation(
                candidate,
                quant_score,
                regime,
            )

        ai_action = self._upper(
            ai.get("action"), "HOLD"
        )

        trade_confidence = self._clamp(
            self._num(
                ai.get("trade_confidence"), 0.0
            ),
            0.0,
            100.0,
        )

        # Groq must agree with the deterministic candidate.
        if ai_action != candidate:
            return {
                "status": "HOLD",
                "action": "HOLD",
                "entry_allowed": False,
                "confidence_score": trade_confidence,
                "trade_confidence": trade_confidence,
                "quant_score": quant_score,
                "expected_rr": expected_rr,
                "market_regime": regime,
                "risk_multiplier": regime_multiplier,
                "reasoning": (
                    f"AI disagreed with candidate. "
                    f"Candidate={candidate}, "
                    f"AI={ai_action}, "
                    f"trade confidence={trade_confidence:.1f}%."
                ),
                "lots": 0.0,
            }

        if trade_confidence < self.min_trade_confidence:
            return {
                "status": "HOLD",
                "action": "HOLD",
                "entry_allowed": False,
                "confidence_score": trade_confidence,
                "trade_confidence": trade_confidence,
                "quant_score": quant_score,
                "expected_rr": expected_rr,
                "market_regime": regime,
                "risk_multiplier": regime_multiplier,
                "reasoning": (
                    f"AI trade confidence {trade_confidence:.1f}% "
                    f"is below required "
                    f"{self.min_trade_confidence:.1f}%."
                ),
                "lots": 0.0,
            }

        effective_multiplier = self.calculate_risk_multiplier(
            regime_multiplier,
            quant_score,
            trade_confidence,
        )

        return {
            "status": "approved",
            "action": candidate,
            "entry_allowed": True,
            "confidence_score": trade_confidence,
            "trade_confidence": trade_confidence,
            "quant_score": quant_score,
            "expected_rr": expected_rr,
            "market_regime": regime,
            "risk_multiplier": effective_multiplier,
            "reasoning": (
                f"[{regime}] "
                f"{ai.get('reasoning', 'AI confirmation passed.')}"
            ),

            # Compatibility with your existing OrderExecutor.
            # Replace with RiskEngine sizing later.
            "lots": 0.01,
        }

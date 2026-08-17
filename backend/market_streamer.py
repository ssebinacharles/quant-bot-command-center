import os
import asyncio
import logging
from typing import Dict
from fastapi import FastAPI, WebSocket, WebSocketDisconnect
from pydantic import BaseModel
import MetaTrader5 as mt5

# --- DJANGO SETUP FOR POSTGRESQL & DB MODELS ---
import django
os.environ.setdefault('DJANGO_SETTINGS_MODULE', 'core.settings')
django.setup()

from alpha_engine.models import MarketFeatureStore, TradeLog
from backend.feature_engine import FeatureEngine
from trading_engine import (
    DataAggregator,
    MarketRegimeDetector,
    ScalperStrategy,
    QuantScore,
    GroqReasoner,
    TradeGate,
    RiskEngine,
    OrderExecutor,
    bot_state
)

logging.basicConfig(level=logging.INFO)
logger = logging.getLogger("market_streamer")

app = FastAPI(title="Quant Bot Market Streamer Bridge")

# ==========================================
# PIPELINE MODULE INITIALIZATION
# ==========================================
feature_engine = FeatureEngine()
regime_detector = MarketRegimeDetector()
strategy = ScalperStrategy()
quant_score = QuantScore()
groq_reasoner = GroqReasoner()
trade_gate = TradeGate()
risk_engine = RiskEngine()
executor = OrderExecutor()


# ==========================================
# LIFECYCLE HANDLERS
# ==========================================
@app.on_event("startup")
async def startup_event():
    if not mt5.initialize():
        logger.error(f"Failed to initialize MetaTrader 5: {mt5.last_error()}")
    else:
        logger.info("MetaTrader 5 initialized successfully on local machine.")

@app.on_event("shutdown")
async def shutdown_event():
    mt5.shutdown()
    logger.info("MetaTrader 5 connection closed.")


# ==========================================
# ASYNC CANDLE PIPELINE (Phase 1 Data Flow)
# ==========================================
async def process_completed_candle(sym: str, completed_candle: dict):
    """
    Executes Phase 1 data ingestion and routes candidates through 
    the full quant pipeline asynchronously.
    """
    try:
        # 1. Feature Engineering
        features = await asyncio.to_thread(feature_engine.generate_features, sym, completed_candle)
        if not features:
            return

        # 2. Store Immutable Market Feature Snapshot (PostgreSQL Phase 1)
        feature_record = await asyncio.to_thread(
            MarketFeatureStore.objects.create,
            symbol=sym,
            timestamp=completed_candle["timestamp"],
            features=features
        )

        # 3. Market Regime Detection
        regime = regime_detector.classify(features)
        feature_record.market_regime = regime
        await asyncio.to_thread(feature_record.save)

        # 4. Strategy Setup Identification
        candidate = strategy.find_setup(sym, features, regime)
        if not candidate:
            return

        # 5. Deterministic Quant Score
        score = quant_score.evaluate(candidate, features, regime)

        # 6. Groq AI Reasoning
        ai_validation = await asyncio.to_thread(
            groq_reasoner.validate, candidate, features, regime, score
        )

        # 7. Trade Gate Check
        if trade_gate.check_permissions(score, ai_validation, features):
            # 8. Dynamic Risk Engine
            risk_params = risk_engine.calculate_parameters(candidate, features)

            metadata = {
                "regime": regime,
                "score": score,
                "ai_conf": ai_validation.get("confidence", 0.0),
                "ai_reasoning": ai_validation.get("reasoning", ""),
                "feature_record": feature_record
            }

            # 9. Order Execution (MT5)
            await asyncio.to_thread(executor.execute, candidate, risk_params, metadata)

    except Exception as e:
        logger.error(f"Pipeline error for symbol {sym}: {e}", exc_info=True)


# ==========================================
# 1. WEBSOCKET MULTI-SYMBOL LIVE TICK STREAM
# ==========================================
@app.websocket("/ws/ticks/{symbols}")
async def websocket_tick_stream(websocket: WebSocket, symbols: str):
    """
    Streams live tick data for multiple symbols to UI and feeds the pipeline.
    Example endpoint: ws://127.0.0.1:8000/ws/ticks/EURUSD,GBPUSD,XAUUSD
    """
    await websocket.accept()

    symbol_list = [s.strip().upper() for s in symbols.split(",")]
    active_symbols = []

    for sym in symbol_list:
        if mt5.symbol_select(sym, True):
            active_symbols.append(sym)
            logger.info(f"Subscribed to {sym}")
        else:
            await websocket.send_json({"error": f"Symbol {sym} not found or unable to select."})

    if not active_symbols:
        await websocket.send_json({"error": "No valid symbols to stream."})
        await websocket.close()
        return

    # Per-symbol state containers
    last_tick_times = {sym: 0 for sym in active_symbols}
    data_aggregators: Dict[str, DataAggregator] = {sym: DataAggregator(sym) for sym in active_symbols}

    try:
        while True:
            for sym in active_symbols:
                tick = mt5.symbol_info_tick(sym)
                if tick is not None and tick.time_msc != last_tick_times[sym]:
                    last_tick_times[sym] = tick.time_msc
                    spread = round(tick.ask - tick.bid, 5)

                    payload = {
                        "symbol": sym,
                        "bid": tick.bid,
                        "ask": tick.ask,
                        "spread": spread,
                        "volume": tick.volume,
                        "timestamp": tick.time_msc,
                    }

                    # 1. Unconditional real-time stream to React UI
                    await websocket.send_json(payload)

                    # 2. Process Tick for Candle Aggregation
                    completed_candle = data_aggregators[sym].process_tick(payload)

                    # 3. Trigger Quant Pipeline when candle completes & bot is active
                    if completed_candle and bot_state.is_active:
                        asyncio.create_task(process_completed_candle(sym, completed_candle))

            # Yield control briefly to keep WebSocket responsive
            await asyncio.sleep(0.001)

    except WebSocketDisconnect:
        logger.info(f"Client disconnected from stream: {active_symbols}")
    except Exception as e:
        logger.error(f"Stream error for {active_symbols}: {e}")
        await websocket.close()


# ==========================================
# 2. LOCAL MT5 HEALTH CHECK ENDPOINT
# ==========================================
@app.get("/health")
def health_check():
    terminal_info = mt5.terminal_info()
    account_info = mt5.account_info()

    if terminal_info is None or account_info is None:
        return {
            "status": "degraded",
            "mt5_connected": False,
            "error": mt5.last_error()
        }

    return {
        "status": "healthy",
        "mt5_connected": True,
        "account": {
            "login": account_info.login,
            "server": account_info.server,
            "balance": account_info.balance,
            "equity": account_info.equity,
            "leverage": account_info.leverage,
        },
        "terminal": {
            "trade_allowed": terminal_info.trade_allowed,
            "connected": terminal_info.connected,
            "ping_last": terminal_info.ping_last
        }
    }


# ==========================================
# CONTROL ENDPOINTS
# ==========================================
class ToggleRequest(BaseModel):
    active: bool

@app.get("/control/status")
def get_bot_status():
    positions = mt5.positions_get()
    bot_positions = [p for p in positions if p.magic == executor.magic_number] if positions else []

    return {
        "bot_active": bot_state.is_active,
        "open_positions_count": len(bot_positions),
        "mt5_connected": mt5.terminal_info() is not None
    }

@app.post("/control/toggle")
def toggle_bot_state(req: ToggleRequest):
    new_state = bot_state.toggle(req.active)
    state_str = "ACTIVE" if new_state else "PAUSED"
    logger.info(f"Bot state changed to: {state_str}")
    return {"status": "success", "bot_active": new_state}

@app.post("/control/close-all")
def emergency_close_all():
    logger.warning("EMERGENCY PANIC BUTTON TRIGGERED! Liquidating all open bot positions...")
    result = executor.close_all_positions()
    return result
import os
import time
import logging
import MetaTrader5 as mt5

# ==========================================
# 1. DJANGO INITIALIZATION
# ==========================================
# This must happen before we import anything from the engine
os.environ.setdefault('DJANGO_SETTINGS_MODULE', 'core.settings')
import django
django.setup()

from trading_engine import ScalperStrategy, TradeReconciler, bot_state

# ==========================================
# 2. LOGGING SETUP
# ==========================================
logging.basicConfig(
    level=logging.INFO,
    format="%(asctime)s [%(levelname)s] %(message)s",
    handlers=[
        logging.FileHandler("bot_execution.log"),
        logging.StreamHandler()
    ]
)
logger = logging.getLogger("run_bot")

# ==========================================
# 3. CONFIGURATION
# ==========================================
# Define the assets you want the bot to monitor
TARGET_SYMBOLS = ["EURUSD", "GBPUSD", "XAUUSD", "US30"]
RECONCILIATION_INTERVAL_SECONDS = 5.0

def main():
    logger.info("Starting Pro Universal Engine...")

    # Initialize MT5 Connection
    if not mt5.initialize():
        logger.error(f"MT5 Initialization failed. Error code: {mt5.last_error()}")
        return

    logger.info("Successfully connected to MetaTrader 5.")

    # Enable symbols in Market Watch
    for symbol in TARGET_SYMBOLS:
        if not mt5.symbol_select(symbol, True):
            logger.warning(f"Failed to select {symbol}. Check if it exists in your broker.")

    # Instantiate our core engine components
    strategy = ScalperStrategy()
    reconciler = TradeReconciler()
    
    last_reconciliation = time.time()
    
    logger.info("Listening for live market ticks...")

    # ==========================================
    # 4. MAIN EVENT LOOP
    # ==========================================
    try:
        while True:
            # Check if bot is disabled via Django / BotState
            if not bot_state.is_active:
                time.sleep(1) # Sleep to save CPU while paused
                continue
                
            # Stream live ticks
            for symbol in TARGET_SYMBOLS:
                tick = mt5.symbol_info_tick(symbol)
                
                if tick:
                    # Package tick data matching the aggregator's requirements
                    tick_data = {
                        "symbol": symbol,
                        "bid": tick.bid,
                        "ask": tick.ask,
                        "volume": tick.volume,
                        # MT5 provides time_msc (milliseconds), which matches our Aggregator math
                        "timestamp": tick.time_msc 
                    }
                    
                    # Feed tick to the strategy
                    strategy.evaluate_tick(tick_data)
            
            # Periodically sync closed trades with PostgreSQL
            current_time = time.time()
            if current_time - last_reconciliation > RECONCILIATION_INTERVAL_SECONDS:
                reconciler.sync_closed_trades()
                last_reconciliation = current_time

            # Tiny sleep to prevent this while-loop from maxing out 100% of a CPU core
            time.sleep(0.01) 

    except KeyboardInterrupt:
        logger.info("Shutdown signal received (Ctrl+C).")
    finally:
        mt5.shutdown()
        logger.info("MT5 connection closed. Engine gracefully shut down.")

if __name__ == "__main__":
    main()
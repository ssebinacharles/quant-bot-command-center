import MetaTrader5 as mt5
import pandas as pd
import requests
import time
import logging

# ==========================================
# CONFIGURATION
# ==========================================
logging.basicConfig(level=logging.INFO, format='%(asctime)s - %(levelname)s - %(message)s')

SYMBOL = "XAUUSD"
TIMEFRAME = mt5.TIMEFRAME_M5  # 5-minute candles
DJANGO_EXECUTE_URL = "http://127.0.0.1:8000/api/alpha/execute/" # Ensure this matches your urls.py exactly
POLLING_RATE = 1.0  # Seconds between ticks

# ==========================================
# PANDAS INDICATOR MATH (Bypassing pandas-ta)
# ==========================================
def calculate_rsi(series, period=14):
    """Calculates Relative Strength Index using Wilder's Smoothing."""
    delta = series.diff()
    gain = (delta.where(delta > 0, 0)).ewm(alpha=1/period, adjust=False).mean()
    loss = (-delta.where(delta < 0, 0)).ewm(alpha=1/period, adjust=False).mean()
    rs = gain / loss
    return 100 - (100 / (1 + rs))

def calculate_atr(df, period=14):
    """Calculates Average True Range using Wilder's Smoothing."""
    high_low = df['high'] - df['low']
    high_close = (df['high'] - df['close'].shift()).abs()
    low_close = (df['low'] - df['close'].shift()).abs()
    
    tr = pd.concat([high_low, high_close, low_close], axis=1).max(axis=1)
    return tr.ewm(alpha=1/period, adjust=False).mean()

# ==========================================
# MT5 INITIALIZATION
# ==========================================
def initialize_mt5():
    if not mt5.initialize():
        logging.error(f"MT5 initialization failed. Error code: {mt5.last_error()}")
        quit()
    
    if not mt5.symbol_select(SYMBOL, True):
        logging.error(f"Failed to select {SYMBOL}")
        mt5.shutdown()
        quit()
        
    logging.info(f"Successfully connected to MT5. Streaming {SYMBOL}...")

# ==========================================
# DATA EXTRACTION
# ==========================================
def get_market_telemetry():
    """Fetches live price, account data, and calculates indicators."""
    account_info = mt5.account_info()
    if account_info is None:
        logging.error("Failed to retrieve account info.")
        return None

    tick = mt5.symbol_info_tick(SYMBOL)
    if tick is None:
        logging.error(f"Failed to retrieve tick for {SYMBOL}")
        return None

    rates = mt5.copy_rates_from_pos(SYMBOL, TIMEFRAME, 0, 50)
    if rates is None or len(rates) < 50:
        logging.warning("Not enough candle data for indicator calculation.")
        return None

    # DataFrame construction
    df = pd.DataFrame(rates)
    df['time'] = pd.to_datetime(df['time'], unit='s')
    
    # Calculate indicators using our pure pandas functions
    df['RSI_14'] = calculate_rsi(df['close'], period=14)
    df['ATR_14'] = calculate_atr(df, period=14)

    latest_rsi = df['RSI_14'].iloc[-1]
    latest_atr = df['ATR_14'].iloc[-1]

    positions = mt5.positions_get(symbol=SYMBOL)
    active_positions = []
    if positions:
        for pos in positions:
            active_positions.append({
                "ticket": pos.ticket,
                "type": "BUY" if pos.type == mt5.POSITION_TYPE_BUY else "SELL",
                "volume": pos.volume,
                "open_price": pos.price_open,
                "profit": pos.profit
            })

    payload = {
        "symbol": SYMBOL,
        "current_price": tick.ask,
        "balance": account_info.balance,
        "equity": account_info.equity,
        "rsi_14": round(latest_rsi, 2) if not pd.isna(latest_rsi) else 50.0,
        "atr_14": round(latest_atr, 5) if not pd.isna(latest_atr) else 1.5,
        "active_positions": active_positions
    }

    return payload

# ==========================================
# MAIN STREAMING LOOP
# ==========================================
def stream_to_django():
    initialize_mt5()
    
    try:
        while True:
            telemetry = get_market_telemetry()
            
            if telemetry:
                try:
                    response = requests.post(DJANGO_EXECUTE_URL, json=telemetry)
                    
                    if response.status_code == 200:
                        decision = response.json()
                        logging.info(f"Price: {telemetry['current_price']} | Django Action: {decision.get('action')} | Reason: {decision.get('reasoning')}")
                    else:
                        logging.warning(f"Django returned status code {response.status_code}: {response.text}")
                        
                except requests.exceptions.ConnectionError:
                    logging.error("Failed to connect to Django. Is the server running?")
            
            time.sleep(POLLING_RATE)
            
    except KeyboardInterrupt:
        logging.info("Shutting down MT5 bridge...")
        mt5.shutdown()

if __name__ == "__main__":
    stream_to_django()
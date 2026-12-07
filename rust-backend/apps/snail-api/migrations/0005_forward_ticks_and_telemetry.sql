-- v0.5: forward bid/ask paper ledger and read-only MT5 telemetry.
-- Existing v0.4 simulated accounts remain BAR_REPLAY and cannot silently switch.
ALTER TABLE paper_sim_account ADD COLUMN execution_mode TEXT NOT NULL DEFAULT 'BAR_REPLAY'
    CHECK(execution_mode IN ('BAR_REPLAY','FORWARD_TICK'));
ALTER TABLE paper_sim_account ADD COLUMN peak_equity REAL;
-- Bind a forward paper account to the first observed MT5 account identity;
-- manual account switching cannot silently carry risk/PnL into a new broker account.
ALTER TABLE paper_sim_account ADD COLUMN broker_login TEXT;
ALTER TABLE paper_sim_account ADD COLUMN broker_server TEXT;
ALTER TABLE paper_sim_account ADD COLUMN broker_currency TEXT;
ALTER TABLE paper_sim_account ADD COLUMN max_drawdown_percent REAL NOT NULL DEFAULT 5.0
    CHECK(max_drawdown_percent>0 AND max_drawdown_percent<=20);
ALTER TABLE paper_intents ADD COLUMN created_at_ms INTEGER;
ALTER TABLE paper_trades ADD COLUMN opened_at_ms INTEGER;
ALTER TABLE paper_trades ADD COLUMN closed_at_ms INTEGER;
ALTER TABLE paper_trades ADD COLUMN entry_source TEXT NOT NULL DEFAULT 'BAR_REPLAY';
ALTER TABLE paper_trades ADD COLUMN exit_source TEXT;
ALTER TABLE paper_trades ADD COLUMN exit_price REAL;
-- Every unique quote is append-only. Tick timestamps are source time in UTC ms.
CREATE TABLE bridge_ticks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    symbol TEXT NOT NULL,
    event_time_ms INTEGER NOT NULL CHECK(event_time_ms>0),
    received_at_ms INTEGER NOT NULL CHECK(received_at_ms>0),
    bid REAL NOT NULL CHECK(bid>0),
    ask REAL NOT NULL CHECK(ask>=bid),
    source TEXT NOT NULL DEFAULT 'MT5_TERMINAL_UNVERIFIED',
    UNIQUE(symbol,event_time_ms,bid,ask)
);
CREATE INDEX idx_bridge_ticks_symbol_time ON bridge_ticks(symbol,event_time_ms DESC,id DESC);
CREATE TABLE bridge_quote_latest(
    symbol TEXT PRIMARY KEY,
    tick_id INTEGER NOT NULL REFERENCES bridge_ticks(id),
    event_time_ms INTEGER NOT NULL,
    received_at_ms INTEGER NOT NULL,
    bid REAL NOT NULL,
    ask REAL NOT NULL
);
-- Evidence from the terminal, not independent broker confirmation.
CREATE TABLE broker_account_snapshots(
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    received_at_ms INTEGER NOT NULL,
    terminal_time_ms INTEGER NOT NULL,
    account_login TEXT NOT NULL,
    server TEXT NOT NULL,
    currency TEXT NOT NULL,
    balance REAL NOT NULL,
    equity REAL NOT NULL,
    margin REAL NOT NULL,
    free_margin REAL NOT NULL,
    margin_level REAL NOT NULL,
    connected INTEGER NOT NULL CHECK(connected IN (0,1)),
    trade_allowed INTEGER NOT NULL CHECK(trade_allowed IN (0,1)),
    source TEXT NOT NULL DEFAULT 'MT5_TERMINAL_REPORTED'
);
CREATE INDEX idx_broker_account_snapshots_time ON broker_account_snapshots(received_at_ms DESC);
CREATE TABLE broker_symbol_snapshots(
    snapshot_id INTEGER NOT NULL REFERENCES broker_account_snapshots(id),
    symbol TEXT NOT NULL,
    point_size REAL NOT NULL,
    tick_size REAL NOT NULL,
    tick_value_per_lot REAL NOT NULL,
    min_lot REAL NOT NULL,
    max_lot REAL NOT NULL,
    lot_step REAL NOT NULL,
    margin_per_lot REAL NOT NULL,
    PRIMARY KEY(snapshot_id,symbol)
);
CREATE TABLE broker_position_snapshots(
    snapshot_id INTEGER NOT NULL REFERENCES broker_account_snapshots(id),
    ticket TEXT NOT NULL,
    symbol TEXT NOT NULL,
    side TEXT NOT NULL CHECK(side IN ('BUY','SELL')),
    volume REAL NOT NULL,
    open_price REAL NOT NULL,
    stop_loss REAL,
    take_profit REAL,
    profit REAL NOT NULL,
    PRIMARY KEY(snapshot_id,ticket)
);

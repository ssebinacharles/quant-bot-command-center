-- PAPER ONLY: explicit operator setup; no default account, broker access or real orders.
CREATE TABLE paper_sim_account (
    id INTEGER PRIMARY KEY CHECK (id=1),
    initial_equity REAL NOT NULL CHECK(initial_equity>0),
    balance REAL NOT NULL CHECK(balance>=0),
    enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN (0,1)),
    halted INTEGER NOT NULL DEFAULT 0 CHECK(halted IN (0,1)),
    halt_reason TEXT,
    risk_percent REAL NOT NULL CHECK(risk_percent>0 AND risk_percent<=1.5),
    max_open_risk_percent REAL NOT NULL CHECK(max_open_risk_percent>0 AND max_open_risk_percent<=5),
    min_net_rr REAL NOT NULL CHECK(min_net_rr>=1),
    max_positions INTEGER NOT NULL CHECK(max_positions BETWEEN 1 AND 25),
    updated_at INTEGER NOT NULL
);
CREATE TABLE paper_symbol_specs (
    symbol TEXT PRIMARY KEY,
    point_size REAL NOT NULL CHECK(point_size>0),
    tick_size REAL NOT NULL CHECK(tick_size>0),
    tick_value_per_lot REAL NOT NULL CHECK(tick_value_per_lot>0),
    min_lot REAL NOT NULL CHECK(min_lot>0),
    max_lot REAL NOT NULL CHECK(max_lot>=min_lot),
    lot_step REAL NOT NULL CHECK(lot_step>0),
    margin_per_lot REAL NOT NULL CHECK(margin_per_lot>0),
    source TEXT NOT NULL DEFAULT 'OPERATOR_SUPPLIED_UNVERIFIED',
    updated_at INTEGER NOT NULL
);
CREATE TABLE paper_intents (
    idempotency_key TEXT PRIMARY KEY,
    symbol TEXT NOT NULL,
    signal_candle_time INTEGER NOT NULL,
    side TEXT NOT NULL CHECK(side IN ('BUY','SELL')),
    signal_atr REAL NOT NULL CHECK(signal_atr>0),
    status TEXT NOT NULL CHECK(status IN ('PENDING','FILLED','REJECTED','EXPIRED')),
    reason TEXT,
    created_at INTEGER NOT NULL,
    processed_at INTEGER
);
CREATE INDEX idx_paper_intents_pending ON paper_intents(symbol,status,signal_candle_time);
ALTER TABLE paper_trades ADD COLUMN risk_money REAL;
ALTER TABLE paper_trades ADD COLUMN reserved_margin REAL;
ALTER TABLE paper_trades ADD COLUMN entry_bar_timestamp INTEGER;
ALTER TABLE paper_trades ADD COLUMN exit_bar_timestamp INTEGER;
ALTER TABLE paper_trades ADD COLUMN exit_reason TEXT;
ALTER TABLE paper_trades ADD COLUMN source_decision_key TEXT;
CREATE INDEX idx_paper_trades_symbol ON paper_trades(symbol,status);
CREATE TABLE paper_feed_cursor (
    symbol TEXT PRIMARY KEY,
    last_timestamp INTEGER NOT NULL
);
CREATE TABLE paper_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    intent_key TEXT,
    trade_id INTEGER,
    event_type TEXT NOT NULL,
    details_json TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_paper_events_time ON paper_events(created_at,id);

-- Last verified closed-bar prices for conservative cross-market paper exposure.
CREATE TABLE paper_marks(
  symbol TEXT PRIMARY KEY,
  bid_close REAL NOT NULL CHECK(bid_close>0),
  spread_points REAL NOT NULL CHECK(spread_points>=0),
  event_timestamp INTEGER NOT NULL
);

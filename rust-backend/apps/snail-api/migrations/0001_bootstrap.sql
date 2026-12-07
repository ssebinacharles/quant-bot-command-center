PRAGMA foreign_keys=ON;
CREATE TABLE IF NOT EXISTS auth_sessions (
  token_hash TEXT PRIMARY KEY,
  username TEXT NOT NULL,
  expires_at INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_auth_sessions_expiry ON auth_sessions (expires_at);

CREATE TABLE IF NOT EXISTS market_candles (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  symbol TEXT NOT NULL,
  timeframe TEXT NOT NULL,
  timestamp INTEGER NOT NULL,
  open REAL NOT NULL,
  high REAL NOT NULL,
  low REAL NOT NULL,
  close REAL NOT NULL,
  tick_volume INTEGER NOT NULL,
  spread_points REAL,
  received_at INTEGER NOT NULL,
  UNIQUE(symbol, timeframe, timestamp)
);
CREATE INDEX IF NOT EXISTS idx_market_candles_range ON market_candles(symbol, timeframe, timestamp DESC);

CREATE TABLE IF NOT EXISTS decision_audits (
  idempotency_key TEXT PRIMARY KEY,
  symbol TEXT NOT NULL,
  timeframe TEXT NOT NULL,
  candle_timestamp INTEGER NOT NULL,
  strategy_version TEXT NOT NULL,
  playbook_version TEXT NOT NULL,
  action TEXT NOT NULL,
  quant_score REAL NOT NULL,
  regime TEXT NOT NULL,
  reason TEXT NOT NULL,
  features_json TEXT,
  broker_execution_authorized INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_decision_audits_symbol ON decision_audits(symbol,candle_timestamp DESC);

CREATE TABLE IF NOT EXISTS strategy_playbooks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  version TEXT NOT NULL UNIQUE,
  status TEXT NOT NULL CHECK(status IN ('DRAFT','APPROVED','ACTIVE','REJECTED','RETIRED')),
  rules_json TEXT NOT NULL,
  content_hash TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  approved_at INTEGER
);
-- No code path auto-activates a DRAFT playbook.

CREATE TABLE IF NOT EXISTS paper_trades (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  idempotency_key TEXT NOT NULL UNIQUE,
  symbol TEXT NOT NULL,
  side TEXT NOT NULL,
  lots REAL NOT NULL,
  entry REAL NOT NULL,
  stop REAL NOT NULL,
  target REAL NOT NULL,
  status TEXT NOT NULL CHECK(status IN ('OPEN','CLOSED','REJECTED')),
  pnl REAL,
  opened_at INTEGER NOT NULL,
  closed_at INTEGER,
  reason TEXT
);
CREATE INDEX IF NOT EXISTS idx_paper_trades_status ON paper_trades(status);

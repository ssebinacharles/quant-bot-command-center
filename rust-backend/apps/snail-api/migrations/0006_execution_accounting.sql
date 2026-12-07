ALTER TABLE paper_sim_account RENAME TO paper_sim_account_previous;
CREATE TABLE paper_sim_account (
 id INTEGER PRIMARY KEY CHECK(id=1), initial_equity REAL NOT NULL CHECK(initial_equity>0), balance REAL NOT NULL,
 enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN(0,1)), halted INTEGER NOT NULL DEFAULT 0 CHECK(halted IN(0,1)), halt_reason TEXT,
 risk_percent REAL NOT NULL CHECK(risk_percent>0 AND risk_percent<=1.5), max_open_risk_percent REAL NOT NULL CHECK(max_open_risk_percent>0 AND max_open_risk_percent<=5),
 min_net_rr REAL NOT NULL CHECK(min_net_rr>=1), max_positions INTEGER NOT NULL CHECK(max_positions BETWEEN 1 AND 25), updated_at INTEGER NOT NULL,
 execution_mode TEXT NOT NULL DEFAULT 'BAR_REPLAY' CHECK(execution_mode IN('BAR_REPLAY','FORWARD_TICK')), peak_equity REAL,broker_login TEXT,broker_server TEXT,broker_currency TEXT,
 max_drawdown_percent REAL NOT NULL DEFAULT 5 CHECK(max_drawdown_percent>0 AND max_drawdown_percent<=20), execution_policy_json TEXT NOT NULL DEFAULT '{}'
);
INSERT INTO paper_sim_account(id,initial_equity,balance,enabled,halted,halt_reason,risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at,execution_mode,peak_equity,broker_login,broker_server,broker_currency,max_drawdown_percent)
SELECT id,initial_equity,balance,0,CASE WHEN execution_mode='BAR_REPLAY' THEN 1 ELSE halted END,
 CASE WHEN execution_mode='BAR_REPLAY' THEN 'Legacy OHLC paper history frozen; use a separate forward-paper account' ELSE halt_reason END,
 risk_percent,max_open_risk_percent,min_net_rr,max_positions,updated_at,execution_mode,peak_equity,broker_login,broker_server,broker_currency,max_drawdown_percent FROM paper_sim_account_previous;
DROP TABLE paper_sim_account_previous;
ALTER TABLE paper_trades ADD COLUMN fees REAL NOT NULL DEFAULT 0;
ALTER TABLE paper_trades ADD COLUMN execution_policy_json TEXT NOT NULL DEFAULT '{}';
CREATE TABLE paper_valuations(id INTEGER PRIMARY KEY AUTOINCREMENT,received_at_ms INTEGER NOT NULL,balance REAL NOT NULL,equity REAL,marks_valid INTEGER NOT NULL CHECK(marks_valid IN(0,1)),reserved_margin REAL,open_risk REAL,peak_equity REAL,drawdown_percent REAL);
CREATE INDEX idx_paper_valuations_time ON paper_valuations(received_at_ms,id);

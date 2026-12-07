-- Demo-only execution: no LIVE mode or live-enable setting exists.
ALTER TABLE broker_account_snapshots ADD COLUMN trade_mode TEXT NOT NULL DEFAULT 'UNKNOWN';
ALTER TABLE broker_account_snapshots ADD COLUMN pending_orders INTEGER NOT NULL DEFAULT -1;
CREATE TABLE demo_mandate (
 id INTEGER PRIMARY KEY CHECK(id=1), account_login TEXT NOT NULL, server TEXT NOT NULL, currency TEXT NOT NULL,
 executor_id TEXT NOT NULL, risk_percent REAL NOT NULL CHECK(risk_percent>0 AND risk_percent<=0.25),
 daily_loss_percent REAL NOT NULL CHECK(daily_loss_percent>0 AND daily_loss_percent<=1),
 weekly_loss_percent REAL NOT NULL CHECK(weekly_loss_percent>0 AND weekly_loss_percent<=3),
 max_drawdown_percent REAL NOT NULL CHECK(max_drawdown_percent>0 AND max_drawdown_percent<=5),
 initial_equity REAL NOT NULL, peak_equity REAL NOT NULL, enabled INTEGER NOT NULL DEFAULT 0,
 halt_reason TEXT, created_at_ms INTEGER NOT NULL, job_id TEXT NOT NULL REFERENCES research_jobs(id)
);
CREATE TABLE demo_periods(kind TEXT NOT NULL,period_start_ms INTEGER NOT NULL,anchor_equity REAL NOT NULL,PRIMARY KEY(kind,period_start_ms));
CREATE TABLE broker_commands (
 id INTEGER PRIMARY KEY AUTOINCREMENT, decision_key TEXT NOT NULL UNIQUE REFERENCES decision_audits(idempotency_key),
 job_id TEXT NOT NULL REFERENCES research_jobs(id), created_at_ms INTEGER NOT NULL, expires_at_ms INTEGER NOT NULL,
 request_json TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('READY','DISPATCHED','UNKNOWN','PARTIAL','OPEN','CLOSED','REJECTED','EXPIRED')),
 dispatched_at_ms INTEGER, executor_id TEXT, last_evidence_ms INTEGER, entered_volume REAL NOT NULL DEFAULT 0,
 exited_volume REAL NOT NULL DEFAULT 0, realized_pnl REAL NOT NULL DEFAULT 0, detail TEXT
);
CREATE TABLE broker_events(event_id TEXT PRIMARY KEY,command_id INTEGER NOT NULL REFERENCES broker_commands(id),received_at_ms INTEGER NOT NULL,payload_json TEXT NOT NULL);
CREATE TABLE broker_deals(ticket TEXT PRIMARY KEY,command_id INTEGER NOT NULL REFERENCES broker_commands(id),payload_json TEXT NOT NULL);
CREATE INDEX idx_broker_commands_status ON broker_commands(status);

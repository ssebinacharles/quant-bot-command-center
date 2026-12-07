CREATE TABLE runtime_policy(id INTEGER PRIMARY KEY CHECK(id=1),policy_json TEXT NOT NULL,updated_at_ms INTEGER NOT NULL);
CREATE TABLE risk_periods(kind TEXT NOT NULL,period_start_ms INTEGER NOT NULL,anchor_equity REAL NOT NULL,PRIMARY KEY(kind,period_start_ms));
CREATE TABLE operation_events(id INTEGER PRIMARY KEY AUTOINCREMENT,created_at_ms INTEGER NOT NULL,event_type TEXT NOT NULL,detail_json TEXT NOT NULL);
CREATE TABLE recovery_reviews(id INTEGER PRIMARY KEY AUTOINCREMENT,created_at_ms INTEGER NOT NULL,reason TEXT NOT NULL);
ALTER TABLE broker_account_snapshots ADD COLUMN source_digest TEXT;

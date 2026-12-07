-- Separate batch acceptance from historical recovery and retain retry evidence.
ALTER TABLE data_lanes ADD COLUMN last_batch_complete INTEGER NOT NULL DEFAULT 0 CHECK(last_batch_complete IN (0,1));
ALTER TABLE data_lanes ADD COLUMN last_recovery_error TEXT;
ALTER TABLE data_lanes ADD COLUMN recovery_failures INTEGER NOT NULL DEFAULT 0;
ALTER TABLE data_lanes ADD COLUMN recovery_retry_after_ms INTEGER;

CREATE TABLE aligned_market_snapshots (
 id TEXT PRIMARY KEY,
 config_id TEXT NOT NULL REFERENCES data_configs(id),
 symbol TEXT NOT NULL,
 as_of_ms INTEGER NOT NULL,
 knowledge_sequence INTEGER NOT NULL,
 engine_hash TEXT NOT NULL,
 input_sha256 TEXT NOT NULL,
 result_sha256 TEXT NOT NULL,
 input_json TEXT NOT NULL,
 snapshot_json TEXT NOT NULL,
 created_at_ms INTEGER NOT NULL
);
CREATE INDEX aligned_snapshot_market ON aligned_market_snapshots(config_id,symbol,created_at_ms DESC);
CREATE TRIGGER aligned_snapshots_no_update BEFORE UPDATE ON aligned_market_snapshots BEGIN SELECT RAISE(ABORT,'aligned snapshots are immutable'); END;
CREATE TRIGGER aligned_snapshots_no_delete BEFORE DELETE ON aligned_market_snapshots BEGIN SELECT RAISE(ABORT,'aligned snapshots are immutable'); END;

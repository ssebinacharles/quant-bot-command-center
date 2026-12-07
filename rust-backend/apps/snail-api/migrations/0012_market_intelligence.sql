-- v1.1: independent, immutable native-timeframe history; never a trading queue.
CREATE TABLE data_configs (
 id TEXT PRIMARY KEY, config_json TEXT NOT NULL, created_at_ms INTEGER NOT NULL
);
CREATE TABLE data_active (id INTEGER PRIMARY KEY CHECK(id=1), config_id TEXT NOT NULL REFERENCES data_configs(id));
CREATE TABLE data_lanes (
 config_id TEXT NOT NULL REFERENCES data_configs(id), symbol TEXT NOT NULL, timeframe TEXT NOT NULL,
 history_start INTEGER NOT NULL, next_open INTEGER NOT NULL,
 last_attempt_ms INTEGER, last_success_ms INTEGER, last_error TEXT, consecutive_failures INTEGER NOT NULL DEFAULT 0,
 last_snapshot_id TEXT,
 PRIMARY KEY(config_id,symbol,timeframe)
);
CREATE TABLE native_candles (
 id INTEGER PRIMARY KEY AUTOINCREMENT, config_id TEXT NOT NULL REFERENCES data_configs(id),
 symbol TEXT NOT NULL, timeframe TEXT NOT NULL, open_time INTEGER NOT NULL, observed_at_ms INTEGER NOT NULL,
 candle_json TEXT NOT NULL,
 UNIQUE(config_id,symbol,timeframe,open_time)
);
CREATE INDEX native_candle_pit ON native_candles(config_id,symbol,timeframe,open_time DESC);
CREATE TABLE feature_snapshots (
 id TEXT PRIMARY KEY, config_id TEXT NOT NULL REFERENCES data_configs(id), symbol TEXT NOT NULL, timeframe TEXT NOT NULL,
 as_of_ms INTEGER NOT NULL, knowledge_sequence INTEGER NOT NULL, engine_hash TEXT NOT NULL, input_sha256 TEXT NOT NULL,
 result_sha256 TEXT NOT NULL, input_json TEXT NOT NULL, snapshot_json TEXT NOT NULL, created_at_ms INTEGER NOT NULL
);
CREATE INDEX feature_snapshot_lane ON feature_snapshots(config_id,symbol,timeframe,created_at_ms DESC);
-- Application-level idempotence plus SQL protection against historical rewrites.
CREATE TRIGGER native_candles_no_update BEFORE UPDATE ON native_candles BEGIN SELECT RAISE(ABORT,'native history is immutable'); END;
CREATE TRIGGER native_candles_no_delete BEFORE DELETE ON native_candles BEGIN SELECT RAISE(ABORT,'native history is immutable'); END;
CREATE TRIGGER feature_snapshots_no_update BEFORE UPDATE ON feature_snapshots BEGIN SELECT RAISE(ABORT,'feature snapshots are immutable'); END;
CREATE TRIGGER feature_snapshots_no_delete BEFORE DELETE ON feature_snapshots BEGIN SELECT RAISE(ABORT,'feature snapshots are immutable'); END;
CREATE TRIGGER data_configs_no_update BEFORE UPDATE ON data_configs BEGIN SELECT RAISE(ABORT,'data contracts are immutable'); END;
CREATE TRIGGER data_configs_no_delete BEFORE DELETE ON data_configs BEGIN SELECT RAISE(ABORT,'data contracts are immutable'); END;

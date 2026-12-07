CREATE TABLE autonomy_control (
 id INTEGER PRIMARY KEY CHECK(id=1),
 halted INTEGER NOT NULL DEFAULT 0 CHECK(halted IN (0,1)),
 revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0),
 reason TEXT,
 updated_at_ms INTEGER NOT NULL DEFAULT 0
);
INSERT INTO autonomy_control(id) VALUES(1);
ALTER TABLE service_state ADD COLUMN last_watchdog_ms INTEGER;

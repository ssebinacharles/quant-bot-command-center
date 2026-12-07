-- Basic persistent administrator login throttling for a single-instance deployment.
-- A reverse proxy must add IP limits before public exposure.
CREATE TABLE IF NOT EXISTS login_throttle (
  identity TEXT PRIMARY KEY,
  failures INTEGER NOT NULL,
  window_started INTEGER NOT NULL,
  blocked_until INTEGER NOT NULL
);

# v0.9 — Recovery and operational supervision

- A canonical database-path OS lock prevents a second API process from sharing the ledger. This is single-host protection, not distributed fencing; do not copy databases or run multiple sidecars/accounts in parallel.
- Startup pauses all entry engines, rejects old intents, expires unsent commands and changes dispatched commands to UNKNOWN. Research jobs requeue synchronously before workers start. Accepted broker fills, open paper positions and loss anchors remain intact.
- A two-second watchdog blocks entries after stale feed/telemetry, unknown broker outcomes or lost policy. Freshness is independently checked during ingestion/dispatch. Watchdog database failure terminates the service; restart stays paused.
- Authenticated emergency-stop and recovery endpoints preserve drawdown/loss history. Broker-native stops continue; stop does not flatten exposure.
- Post-entry paper valuation immediately includes spread, fees and modeled slippage. Later intents use updated equity, margin, position count and risk.
- Scheduled research evaluates locally recorded history, bounded queue/CPU workload, source/build hashes, errors and job status. It never changes an active policy automatically.
- `python tools/database.py backup SOURCE NEW_BACKUP` uses SQLite's consistent backup API, including committed WAL records. `restore BACKUP NEW_DATABASE` verifies integrity, revokes sessions, disables entries/schedules, retains losses and requires order reconciliation. Destinations must not exist. Stop the old API/sidecar before restoration and never run the old and restored databases together.

Fault tests cover process exclusion, startup preservation, stalled feeds, committed-WAL backup, restoration and refusing to overwrite a database. Actual unattended terminal soak testing remains pending.

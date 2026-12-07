# Operations runbook

## Ownership and deployment

One API process owns one canonical SQLite database path. One sidecar owns one local journal and dedicated demo account. File locks prevent duplicate local owners, not independent hosts or copied databases. Do not run old and restored services simultaneously against the same account. Keep the bridge token private; telemetry and deal evidence are trusted terminal reports, not independently authenticated broker statements.

The API and sidecar require local loopback access. Do not expose the development API publicly. Native stops should be confirmed in the terminal after actual demo acceptance testing. The system does not automatically transfer funds or choose accounts.

## Normal start

1. Confirm the correct database and local executor journal are present. Check no second instance owns the account.
2. Start API; it pauses entries, rejects stale paper intents, expires READY commands and marks previously DISPATCHED outcomes UNKNOWN.
3. Start the selected feed/sidecar. Keep `execute_demo=false` unless the demo pilot has been intentionally enabled.
4. Confirm source timestamps, symbol specs, positions, loss limits, engine fingerprint and research evidence. An engine/source change invalidates prior activation evidence.
5. Resolve halts explicitly. Recovery leaves entries paused; enabling is a separate action.

Research computation continues independently. An interrupted RUNNING research job is queued on startup. CPU evaluation happens outside the write transaction; all trading writes use immediate transactions. Scheduled jobs never promote themselves.

## Incident: stale feed or disconnected terminal

The watchdog checks every two seconds; ingestion/dispatch also check freshness. New entries stop. Native broker stops remain broker-side. Paper exits continue when fresh quotes arrive. The next observed quote may model a gap; it cannot reconstruct missing fills. Do not report outage-period sampled PNL as complete tick evidence.

Restore connectivity and validate timestamps/calendar before recovery. A stale market during an explicitly closed session does not satisfy a fresh-entry condition. Do not rewrite source times to make old data appear new.

## Incident: UNKNOWN / lost response

- Stop new entries and inspect the demo terminal. Do not resend, delete the command or recreate the journal.
- Keep the sidecar running with the same executor identity/journal to retrieve cumulative deal history and position inventory.
- Accepted deals are immutable and deduplicated by ticket. Partial closes remain unresolved until the known entry/exit volumes match current inventory.
- No deals plus an acknowledgement is UNKNOWN, even if an order-send retcode was returned. A preflight failure that was journaled before sending can resolve as REJECTED.
- If a command's delivery was lost, the journal is missing, a request was rejected after sending, or complete history cannot be obtained, automatic resolution may remain blocked indefinitely. This release has no unsafe force-clear endpoint. Retain the ledger and perform an engineering/broker evidence review; do not declare it flat by assumption.
- UNKNOWN can reconcile into OPEN/PARTIAL/CLOSED when valid evidence arrives. Clearing the halt still requires flatness and preserved loss guards.

Emergency stop is an entry inhibit. It cannot retract a request already dispatched, cancel broker-native orders or flatten positions. Manage any urgent existing exposure directly in the broker terminal; subsequent external activity may itself require reconciliation.

## Risk-limit halt

Daily and weekly anchors and peak equity persist across restarts and recovery. Daily/weekly periods are UTC; calendar rollovers follow the next applicable period. Recovering does not replenish the balance or reset the high-water mark. A drawdown beyond the hard mandate may make the existing pilot permanently ineligible until reviewed in a future engineering change. Do not create a new database to disguise losses.

The demo mandate's account identity and risk limits are immutable. It is bound to one qualified research job in this release. Policy activation can update paper evaluation while paused/flat; switching an already bound demo mandate to another job/build requires a separately reviewed migration, which is not supplied as an automatic control. This restricts unattended self-modification deliberately.

## Backup and restore

From the project root:

```powershell
python tools/database.py backup rust-backend/snail.db C:\SnailBackups\snail-2026-11-12.db
python tools/database.py verify C:\SnailBackups\snail-2026-11-12.db
```

Destinations must not exist. SQLite's backup API includes committed WAL data. Also preserve the sidecar journal, its consistent SQLite/WAL state, configuration and exact source/build fingerprint. Stop the sidecar before copying its journal; use SQLite backup tooling if copying while it is running. Do not share secrets or backups publicly.

To restore, stop the old API and executor, preserve their originals, and use a **new** destination:

```powershell
python tools/database.py restore C:\SnailBackups\snail-2026-11-12.db C:\SnailData\restored.db
```

Set `DATABASE_URL` to the restored database. Restore revokes login sessions, pauses engines/schedules, retains accepted fills/loss history and marks uncertain sends UNKNOWN. Start only this recovered instance, reconcile against current broker history and review. An old snapshot cannot prove that later broker activity never happened.

## Observability

Operations shows service heartbeat, build hash, release gates, research jobs, schedule state, paper/demo status, last 100 commands and operation events. Durable tables contain full history. No Slack/email alerting, remote paging or 24/7 monitoring service is configured. Add externally monitored health and storage alerts only after choosing the deployment environment; an unattended production system still needs these acceptance tests and operational ownership.

## v1.0.1 global stop and completed-scan interlock

Check Operations → Entry interlock before enabling an account. `GLOBAL_STOP_LATCHED` remains effective before account creation and across restarts. `SUPERVISOR_NOT_READY`, `SUPERVISOR_STALE`, `SUPERVISOR_BUILD_MISMATCH` and `CLOCK_MOVED_BACKWARD` block new entries independently of strategy/risk checks. A resumed watchdog does not clear a stop caused by an interrupted scan.

To recover: retain the incident record; reconcile positions, deals and unknown outcomes; pause the accounts; confirm fresh correct telemetry and an operating supervisor; record a review reason and clear the current stop revision. Then use the separate account recovery/enable controls if their own gates pass. Recovery does not reset balances, period anchors, peaks or loss limits. Repeating an outdated review fails. A healthy API readiness response alone is not permission to trade.

A restored v1.0.1 ledger is globally stopped with an invalid scan timestamp. Earlier-schema restores remain paused and receive the new migration on startup. No automatic restoration of trading permission is supplied. The entry stop cannot retract a dispatched request or flatten a position; continue supported protection and reconciliation.

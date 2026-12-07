# v1.0.1 — durable entry control and research causality

An operator stop previously relied on configured paper/demo accounts, and API readiness only checked database access. This patch stores a global stop independently of account setup and requires a recent successful supervisor scan at each supported forward-entry path. An interrupted scan latches the stop even after the watchdog resumes.

Authenticated recovery checks the current stop revision, paused/flat state, unresolved commands and applicable demo telemetry/loss limits. Clearing the global stop cannot enable an account or reset its loss history. Paper exit accounting and broker reconciliation remain available. Database restores latch the stop and invalidate scan freshness.

Research now includes a sampled pre-holdout prefix-invariance diagnostic. It compares equity and closed trades across three cutoffs with terminal liquidation disabled. Exact cutoff trade timestamps are excluded to avoid conflating close/open phases. Counts and limitations are reported. This is a diagnostic, not a proof of bias-free or profitable trading.

Added files: autonomy migration/controller, core causality module, regression tests, dashboard controls, source packaging utility, system charts, open-source review and master target specification v2.1. Earlier v0.5–v1.0 snapshots are retained byte-for-byte in the cumulative package.

## Operator impact

- Back up the ledger and sidecar journal before upgrading. Keep the old service stopped.
- Startup stays paused. Source changes invalidate build-bound research; old activation cannot silently authorize this build.
- `GET /api/alpha/autonomy/` returns the entry/supervisor blockers and stop revision. Authentication is required.
- `POST /api/alpha/autonomy/recover/` takes `reason` and `expected_revision`. It only clears the global latch after review checks. Separate account recovery/enablement still applies.
- `/health/ready` returns 503 if a current successful supervisor scan is unavailable, stale or inconsistent. A deliberately stopped but healthy process can still return readiness 200; inspect autonomy status for trading permission.
- Scan freshness is checked against server milliseconds. No scan, a mismatched build, backward time, or age over 10 seconds blocks new entries. It is not a real-time guarantee or a mechanism to retract an in-flight broker request.
- The current demo mandate cannot automatically migrate to another research job/build. A previously configured demo ledger may require separately reviewed migration, not a new database that hides losses.

Validation and limitations are recorded in `RELEASE_STATUS.md`. General self-healing, operational AI, additional strategies, dynamic broker exits and funded execution are not supplied by this patch.

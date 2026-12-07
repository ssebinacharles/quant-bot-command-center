# Milestone 1 — market intelligence hardening

Software version: **1.2.0**. This is an engineering checkpoint through roadmap Milestones 0–1, not completion of the master platform directive.

## What changed and why

1. Native synchronization now checks committed coverage of the requested range. A nonempty partial batch reports `batch_complete=false`, missing requested opens and an explicit error. A successful bounded batch still does not imply that the entire historical lane is recovered.
2. Recovery errors, failure counts and bounded exponential retry deadlines are persisted independently of tail batches. A successful tail does not clear an older recovery failure. The Python worker backs off by configuration, instrument, timeframe and purpose, and honors server deadlines after restart while continuing tail collection.
3. Feature records expose version, warmup, available bars, validity, required inputs, calculation cutoff and source's last closed open. Short but complete histories expose partial feature readiness without enabling signals. EMA200 requires 201 bars; insufficient observations yield null/WARMUP.
4. The existing feature engine adds EMA20/100/200, normalized EMA slopes and separation, confirmed low pivots and confirmation times, swing direction sequences, pivot distances, prior-channel rejection, candle body/wick ratios and relative broker tick volume/acceleration. Unconfirmed pivots, flat ATR and zero volume denominators remain unavailable. Tick counts are never labelled exchange volume.
5. `AlignmentInput` / `AlignedMarketSnapshot` evaluate all configured native frames with one cutoff and observation-sequence ceiling. Required frames/features fail closed; optional incompleteness and directional contradictions remain visible. Context/confirmation, evidence completeness and directional vote counts are deterministic diagnostics, not calibrated probabilities or order authorization.
6. Authenticated API capture/history/replay, immutable SQL storage and React controls are integrated with actual records. Later history repair cannot rewrite frozen aligned evidence. Replay verifies frozen input/result hashes and requires the recorded engine build.
7. Docker packaging includes the history worker in the engine fingerprint, pins the Rust toolchain, excludes host frontend dependencies and gives the non-root frontend ownership of copied configuration/assets. Optional BuildKit CA secrets support trusted proxy builds without embedding session certificates.
8. Source packaging normalizes new ZIP files to readable Unix permissions and executable shebang entrypoints, with stable entry metadata. All historical source ZIP bytes are preserved and archive integrity, snapshot hashes and file modes are checked during packaging.

## Created files

- `rust-backend/crates/snail-core/src/alignment.rs`
- `rust-backend/apps/snail-api/migrations/0013_aligned_market_snapshots.sql`
- `frontend/.dockerignore`
- `tools/browser_smoke.cjs`, `tools/docker_smoke.py`, `tests/test_market_migration.py`
- `docs/IMPLEMENTATION_STATUS.md`, `ARCHITECTURE.md`, `ENGINEERING_DECISIONS.md`, `TESTING_MATRIX.md`, this file, `M1_API.md`, `SOURCE_INVENTORY.json`, `MASTER_ENGINEERING_DIRECTIVE.md`, and preserved `RELEASE_STATUS_V110.md`
- Fresh baseline / milestone validation logs, preservation hashes, browser screenshots and release results under `validation/`.

## Modified files

Core `intelligence.rs` and `lib.rs`; API `intelligence.rs` and `main.rs`; `market-sync/mt5_history.py`; `frontend/src/Intelligence.jsx`; `tests/test_market_sync.py`; `tools/intelligence_http_checks.py`; `tools/package_release.py`; backend/frontend Dockerfiles and root `.dockerignore`; Rust and frontend version manifests/lockfile package identities; README and engineering/release records. `validation/m1-changed-files.json` provides the exact final list.

No third-party dependency versions changed. Twenty original safety, execution and research modules remain byte-identical to v1.1.0; see `validation/m1-safety-preservation.json`. The global autonomy interlock, watchdog freshness, reviewed recovery, account halts and minimum-lot rejection remain in force.

## Database and API

Migration **0013** adds four recovery-state columns to `data_lanes` and a new immutable `aligned_market_snapshots` table, index and update/delete protections. Migrations 0001–0012 are unchanged. Upgrades are additive and existing native observations and per-lane evidence are retained. Back up and stop services before upgrading; old binaries must not be used to write an upgraded database.

New authenticated contracts:

- `POST /api/alpha/intelligence/aligned/` — capture a common-cutoff snapshot.
- `GET /api/alpha/intelligence/aligned/?symbol=EURUSD` — recent evidence metadata.
- `GET /api/alpha/intelligence/aligned/{id}/replay` — verify frozen inputs/results.

Existing synchronization and status contracts gain additive recovery/alignment fields. Update the worker together with the backend; the older worker does not understand per-purpose retry semantics. Existing per-lane capture/replay routes remain available. See `M1_API.md` for exact request/response meanings.

## Tests and commands

Fourteen new Rust tests cover common-cutoff alignment, optional/required frames, stale evidence, unknown features, future/late observations, same-millisecond sequence bounds, mixed inputs, direction disagreement, exact roundtrip replay, per-feature warmup, low-pivot confirmation, relative tick volume and all-frame feature causality. Three new Python worker tests cover partial nonempty batches, restart-aware backoff and independent purpose retries. The existing empty-response test now verifies that a server-recorded failure is not reported back a second time and double-counted.

An additional Python upgrade test starts with a populated v1.1 ledger, applies migration 0013 and verifies byte-preserved native/snapshot evidence, conservative defaults and SQL immutability. Docker smoke tests run the actual API/nginx image pair with temporary authentication, database and network, verifying source fingerprints and persisted aligned replay without a broker.

The compiled HTTP suite adds fourteen named checks for partial recovery truthfulness, durable retry evidence, tail independence, blocked/ready alignment, late repair, matching cutoff/sequence, hash replay, history/status, fail-closed missing features, SQL immutability and configuration isolation. Browser checks exercise actual login/API/UI, gap abstention, repair, aligned capture/replay/history and mobile layout with a disposable synthetic database.

Executed: clean `npm ci --ignore-scripts --no-audit --no-fund`; `cargo fmt --all -- --check`; `cargo test --locked --workspace`; `cargo clippy --locked --workspace --all-targets -- -D warnings`; `cargo build --locked --workspace`; `python -m unittest discover -s tests -v`; `python tools/http_smoke.py`; `npm run lint`; `npm run build`; `node tools/browser_smoke.cjs`; Docker build/runtime diagnostics; `git diff --check` and a source-preservation comparison. Actual results and any unresolved external gate are in `RELEASE_STATUS.md` and `validation/m1-results.json`.

## Limitations and continuation

This foundation has not been connected to new executable strategies. Existing baseline trading remains separately guarded. The new alignment route is research/advisory only. Native calendars/offsets remain declared UTC contracts rather than automatic broker calendar discovery. The rolling feature window is 240 bars; EMA warmup metadata states seeding requirements, not statistical convergence. Structural events can correctly remain unavailable. Agreement/evidence scores are not calibrated trading probabilities.

Actual MT5/Windows acceptance, real provider calls, broker contract/calendar verification, forward paper performance and unattended soak remain external acceptance work. No funded execution, broker trade or profitability claim is made.

**Next milestone: Milestone 2.** Extend regime labels and evidence, session/microstructure/event context, cross-market relationships, uncertainty and abstention. Preserve the completed M1 contracts and all safety gates. Then implement the strategy registry and independent research strategies in Milestone 3; portfolio, execution, operational AI and release qualification remain Milestones 4–10. Resume from these engineering records without repeating the baseline audit.

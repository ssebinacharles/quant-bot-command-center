# Release status — Snail AI v1.1.0

Engineering verification completed on **13 November 2026**. This is a cumulative source release built on the verified v1.0.1 package, adding the seven requested market-data/intelligence requirements. Read `RELEASE_V11.md` for the implementation map and `V11_MARKET_DATA.md` for contracts and setup.

## Verified here

| Check | Result | Evidence |
|---|---|---|
| Rust workspace tests | **78 passed, 0 failed**: 30 API + 48 core | `validation/v11-rust.txt` |
| Python SQLite/adapter/recovery/history-worker tests | **34 passed** | `validation/v11-python.txt` |
| Actual compiled HTTP workflow | **39 named checks passed**, plus endpoint/status assertions, on a disposable fixture ledger | `validation/v11-http.txt` |
| Rust formatting | Passed | `validation/v11-fmt.txt` |
| Clippy, all targets, warnings denied | Passed | `validation/v11-clippy.txt` |
| Locked Rust workspace build | Passed, Linux debug binaries | `validation/v11-rust-build.txt` |
| Frontend dependency reuse | All **163 installed package versions** matched the lockfile, with no missing nonoptional packages | `validation/v11-frontend-dependencies.json` |
| ESLint | Passed | `validation/v11-frontend-lint.txt` |
| Vite production build | Passed | `validation/v11-frontend-build.txt` |
| Original baseline/risk/stop/demo source preservation | Selected original modules are byte-identical to v1.0.1 | `validation/v11-baseline-preservation.json` |

Toolchain: Rust **1.99.1**, Node **24.22.1**, Python **3.12.14**. Rust checks ran with locked offline dependencies. Frontend checks reused the existing dependency tree after exact installed-version checks; a clean `npm ci` was not repeated. The included check scripts/CI retain clean-install instructions for independent reproduction.

All market/account fixtures are synthetic or mocked. No actual MT5 connection, broker trade, API-credit purchase, deployment or message was made. A passing research fixture does not qualify a strategy or establish future profitability.

The v1.1 HTTP tests cover authentication and configuration concurrency; two markets across all six intervals; complete versus gapped readiness; persistent repair cursors; late repair without rewriting an earlier snapshot; exact serialized input/output replay; duplicate delivery without refreshing observation time; rejection of conflicting, unclosed and mixed-market bars; durable error visibility; separation from trading queues; isolated configuration generations; historical evidence preservation; and configuration/snapshot survival across API restart. Earlier stop, recovery, research, paper/demo and revocation checks also pass.

Core tests exercise all timeframe contracts, scheduled closures and partial-day sessions, malformed timestamps/alignment, broker aliases containing spaces, deterministic feature/replay behavior, future/late observations, same-millisecond knowledge ceilings, missing spread, prior-bar breakouts, pivot confirmation, the original baseline reference and regime disagreement/volatility overrides. Python tests additionally cover UTC conversion, broker aliases/point sizes, missing history, terminal identity, error reporting, continued tail collection after history failure and read-only worker restrictions.

## Outstanding acceptance and explicit limits

| Area | State |
|---|---|
| Browser rendering, interactions and mobile layout | **Unverified**: local Chromium startup was denied by the execution environment; the cloud browser could not reach the local fixture. See `validation/v11-browser.txt`. |
| Windows build / MQL5 EA compilation / real terminal history worker | **Unverified**; source and runbooks supplied, no Windows installer or precompiled executable |
| Actual broker history conventions, symbol specifications and calendars | Must be checked against the chosen terminal; samples are not broker-certified |
| Long-running synchronization, disk growth and operational soak | Not measured; history/snapshot storage is append-only, no automatic retention |
| Distributed ingestion, fencing and external provenance attestation | Not implemented |
| Automatic broker-timezone/DST conversion and exchange-calendar discovery | Not implemented; v1.1 uses explicit fixed UTC grids and declared sessions/closures |
| Docker deployment | Existing scaffold; not executed here |
| Operational AI agents, adaptive portfolio allocation and automatic strategy promotion | Remain future milestones |
| Historical/prospective profitability | Unverified; no genuine broker performance evidence supplied or generated |
| Funded trading | Unavailable; existing guarded demo path remains default-off and separately reviewed |

## Autonomy boundary

The new worker automatically synchronizes every configured market/timeframe, retries bounded gaps, publishes errors and resumes from durable server cursors. The service computes and records features, regimes and strategy evidence. Snapshots can be replayed from their frozen inputs. No new route can authorize an order or change risk limits.

The original supervised paper/demo workflow and v1.0.1 stop controls remain. Operator configuration, research activation, incident recovery and release changes remain reviewed. A data configuration change creates a fresh data generation; it never enables a trading account or clears a loss/stop condition. Current feature readiness does not mean all historical gaps are resolved or a worker is healthy; all three states are displayed separately.

Demo remains restricted to request/instant execution with FOK, native SL/TP and one unresolved command/position. An entry stop cannot recall already dispatched requests or flatten existing exposure. Exact local replay is not a claim of identical floating-point output across platforms or of genuine source provenance.

The cumulative archive preserves the **seven prior snapshot bytes** and adds an eighth v1.1.0 snapshot. `current/` contains the integrated source; previous snapshots are historical engineering checkpoints. Archive integrity and all snapshot SHA-256 values are verified during packaging. `validation/v11-results.json` records this release's checks. Earlier validation files describe their historical releases.

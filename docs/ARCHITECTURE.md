# Architecture

The canonical backend is `rust-backend/`, a three-member Rust workspace. `snail-core` owns pure quantitative functions; `snail-api` owns Axum routes, SQLx migrations, auth, persistence and supervised workers; `snail-backtest` exposes replay/research CLIs. React in `frontend/` calls authenticated `/api/alpha` contracts. Python's `market-sync/` worker reads native MT5 candles; the separate `broker-adapter/` is the only Python trading adapter. The MQL5 bridges are receive-only quote/account telemetry publishers.

## Existing operational boundaries

Native history → explicit source/calendar validation → transactionally persisted immutable observations → pure per-timeframe features/regime/reference models → frozen input/result snapshots → exact same-engine replay. This intelligence path grants no execution permission.

The legacy M1 live pathway is separate: admitted fresh closed M1 candle → baseline assessment → paper candidate / controlled demo evaluation → global autonomy interlock, fresh watchdog/account/quote checks, risk and supervised policy → durable intent/reservation → native MT5 demo protection and cumulative deal reconciliation. Unknown outcomes never authorize resubmission. Historical synchronization does not enqueue trades.

AI HTTP helpers are currently disconnected. A provider configuration or dashboard status does not mean an agent is operating. Research uses durable jobs, controlled costs/chronology and reviewed paper activation; its current baseline scope is M1.

## Milestone 1 integration boundary

Common-cutoff alignment must load raw observations once under a consistent database transaction and knowledge ceiling, call the existing per-lane evaluator, and retain its full inputs. Every required frame and required feature must be ready; directional conflict is explicit evidence, not a requirement for mechanical agreement. Results remain research/advisory only. A new immutable table and routes provide capture, history and replay; the existing frontend gains real contract-driven controls without a design replacement.

## Evidence and deterministic replay

Event time and receive time are distinct. Future candles, later receipts and observations beyond the frozen sequence ceiling cannot enter an earlier result. Snapshot IDs are content-addressed using configuration, engine hash and frozen input hash. Changing features produces a different engine fingerprint. Old evidence stays immutable and requires its preserved engine to replay; it is not silently reinterpreted.

Fixed UTC sessions/closures and native bar offsets are operator-supplied. Automatic broker timezone/DST discovery and exchange calendar provenance are not implemented. Floating-point exact replay is verified on the same build/platform, not certified across architectures.

See `IMPLEMENTATION_STATUS.md` for the target pipeline's missing stages and `MASTER_ENGINEERING_DIRECTIVE.md` for the acceptance contract.

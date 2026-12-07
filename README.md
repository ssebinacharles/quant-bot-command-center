# Snail AI v1.2.0 — market intelligence engineering checkpoint

This release completes the local engineering work for **Milestones 0–1** of the supplied master directive. It adds truthful partial-history recovery, independent retry state, feature-specific warmup, confirmed structure and tick-volume features, and immutable common-cutoff multi-timeframe capture/replay integrated into the existing command centre. Read `docs/MILESTONE_1.md`, `docs/IMPLEMENTATION_STATUS.md` and `docs/RELEASE_STATUS.md` for scope, actual validation and the pending Milestones 2–10. The master platform is not complete.

This is the integrated source release covering v0.5 through v1.0, with the v1.0.1 safety patch and v1.1 multi-market data and quantitative intelligence foundation. It provides automated forward-paper trading, reproducible research, a guarded MT5 **demo-only** executor and operational controls. **It is not a certified profitable or production live-trading system. Real-money execution is unavailable.**

Open `docs/WINDOWS_QUICKSTART.md` to run it. Start with paper trading. See `docs/RELEASE_STATUS.md` for the exact checks passed and the checks still outstanding.

## Bundle contents

| Milestone | Cumulative addition |
|---|---|
| v0.5 | Forward quotes, broker telemetry, shared costs, causal portfolio replay and marked equity |
| v0.6 | Trading sessions/closures, risk groups, daily/weekly loss limits, persistent recovery review |
| v0.7 | Training/test folds, untouched final holdout, stressed costs, clustered bootstrap, build-bound activation |
| v0.8 | Durable demo command lifecycle, MT5 sidecar, native SL/TP, cumulative fill/fee reconciliation |
| v0.9 | Process lock, restart pauses, stale-feed watchdog, scheduled research, consistent backup/restore |
| v1.0 | Integrated Operations dashboard, readiness/status endpoints, runbooks and local verification |
| v1.0.1 | Durable global stop, supervisor entry interlock, reviewed recovery and sampled causality checks |
| v1.1 | Six-timeframe native history, persistent gap recovery, versioned features/regimes, strategy interface and point-in-time replay dashboard |
| v1.2 | Hardened recovery, feature-specific warmup, confirmed structure/tick activity, immutable aligned market snapshots and real API/UI replay |

`current/` is the source to use. The outer bundle's `versions/` folder contains nine independently extractable source snapshots. `VERSION_MANIFEST.json` records their hashes and the source commits where available. Do not merge snapshots together. Earlier versions are historical engineering checkpoints with fewer controls; they are not deployment alternatives.

There is no Windows installer or precompiled `.exe` in this release. Compile the source with the included toolchain definition. No credentials, broker databases, profitable sample strategy or funded account configuration is supplied.

See `docs/SYSTEM_FLOW.md` for the implementation chart, `docs/MASTER_TARGET_SPECIFICATION.md` for the complete target and `docs/OPEN_SOURCE_BENCHMARKS.md` for the public engineering references. Planned capabilities are explicitly labeled.

## Start market intelligence

Follow `docs/V11_MARKET_DATA.md`: sign in → **Intelligence** → configure your actual markets/calendars → run `market-sync/mt5_history.py` on the Windows MT5 machine → inspect readiness and replay snapshots. All six intervals (M1, M5, M15, H1, H4, D1) are supported for every configured market. No AI API credits are required for this milestone.

The history worker is read-only. It maintains a separate native-timeframe ledger and does not replace the existing M1 candle/quote feed used for paper and demo trading. Feature readiness, full history recovery and worker freshness are separate states. The original M1 strategy remains intact; the additional breakout model is research-only.

In **Intelligence**, select a market and use **Capture all timeframes** to freeze one cutoff and knowledge sequence across its configured frames. **Replay aligned evidence** verifies the frozen input/result hashes. All configured frames and EMA200 readiness are required by default; partial histories abstain. Inspect the individual feature warmup and validity columns, rather than treating the 60-bar baseline status as readiness for every feature. See `docs/M1_API.md` for requirements and retry semantics. Update the worker and backend together for v1.2.

## How it operates

- Closed M1 bars produce deterministic EMA/RSI/ATR/ADX assessments. A rule score is not a calibrated probability. AI provider adapters are advisory scaffolding; no LLM changes risk or sends orders.
- New timestamped bid/ask quotes drive paper accounting. Stale data, gaps, missing specifications, excessive spread or exhausted risk capacity block new entries.
- Research runs inside the service from supplied candles. Training chooses among a bounded set of candidates; test folds and final holdout remain separate. Imported claimed statistics cannot activate a policy.
- Qualified research can be explicitly activated while paused and flat. This updates the selected rules, costs and risk settings within the configured mandate. Schedules only generate evaluation jobs; they never promote candidates.
- A separately configured, initially paused demo mandate can issue short-lived commands. Both API and sidecar verify the demo account. A committed command and local journal reservation prevent blind retries after ambiguous broker responses.
- Broker-native SL/TP manages accepted demo positions. Cumulative deals and position inventory resolve partial/full fills and closes. UNKNOWN outcomes pause sending until reconciled.
- Global entry stop is independent of account creation. A missing/stale supervisor scan blocks supported forward-entry paths, and an interrupted scan latches the stop. Recovery checks the current stop revision and leaves accounts paused.
- Research includes a sampled pre-holdout causality diagnostic; a pass is not proof of all bias absence.
- Service restart pauses all new entries. It preserves balances, open positions, fill evidence and loss anchors. Recovery is an explicit operator review, not a reset of losses.

## Local build and checks

Prerequisites: Rust/rustup (toolchain pinned in `rust-backend/rust-toolchain.toml`), Node satisfying `frontend/package.json`, Python 3.10+ for tools; Windows MT5 and its Python package for the history worker or optional demo sidecar.

The Rust workspace is in `rust-backend/`, not the directory where you downloaded the Rust archive. From the repository root, run:

```bash
cd rust-backend
cargo check --locked --workspace
```

Running Cargo from the archive/download directory will fail with “could not find `Cargo.toml`”; change to this repository's `rust-backend/` directory first.

```bash
cd rust-backend
cargo build --locked --workspace
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cd ../frontend
npm ci --ignore-scripts --no-audit --no-fund
npm run lint
npm run build
```

From the project root, `bash tools/check.sh` or `powershell -File tools/check.ps1` runs Rust, Python, actual HTTP fixture and frontend checks. The HTTP script creates its own temporary database; it never uses a user trading ledger or connects to MT5.

The optional Docker scaffold uses `docker compose -f ops/compose.yml up --build` after configuring secrets. Docker deployment has not been validated in this environment. Run only one API per ledger and one executor per dedicated account.

## Research commands

```bash
cd rust-backend
cargo run --locked -p snail-backtest --bin snail-backtest -- examples/synthetic_m1_smoke.ndjson examples/replay_config.example.json replay-manifest.json
cargo run --locked -p snail-backtest --bin snail-research -- YOUR_BARS.ndjson YOUR_PLAN.json research-report.json
```

The small synthetic fixture is a replay smoke test; it is not long enough for the full research plan. For activation, submit candles and a reviewed plan through **Operations → Research** so the service computes and stores the evidence. A CLI report is useful for independent review but is not a promotion credential.

The default example is explicitly SYNTHETIC and cannot qualify. Changing its label does not create real market evidence. Use accurately sourced history and measured broker costs. A data/build fingerprint proves reproducibility, not authenticity of the supplied data.

## Operating documents

- `docs/V11_MARKET_DATA.md` — multi-timeframe configuration, read-only worker, feature definitions and replay API.
- `docs/RELEASE_V11.md` — implemented v1.1 scope and upgrade sequence.
- `docs/WINDOWS_QUICKSTART.md` — source build, credentials, first paper run and optional sidecar setup.
- `docs/OPERATIONS_RUNBOOK.md` — restart, incident handling, UNKNOWN orders, backup and recovery.
- `docs/V10_API.md` — control/data/research routes and authentication.
- `docs/PROFITABILITY_AND_RELEASE_GATES.md` — what helps evaluate profitability and what remains unproven.
- `docs/RELEASE_STATUS.md` — verification evidence and material restrictions.
- `docs/RELEASE_V05.md` through `RELEASE_V10.md` — milestone notes. Older V02/V03/V04/V05 documents describe historical interfaces/limitations; current runbooks take precedence.

## Material restrictions

This is a supervised research/paper/demo pilot: no production uptime guarantee, no distributed fencing, no independent broker certification and no proven strategy edge. Broker telemetry is terminal-reported. Backtests use OHLC assumptions; sampled paper quotes do not reproduce all market ticks or guaranteed fills. Stop orders and risk limits cannot guarantee maximum loss during gaps.

The demo adapter deliberately supports only request/instant execution with FOK and native SL/TP. Market/exchange execution, reversals, timed exits, changed specifications, unresolved external activity and uncertain responses block progress. Some broker symbols will not satisfy these constraints. Browser rendering, Windows compilation, actual MT5 acceptance, long-duration terminal recovery and profitable forward performance still require validation before extending this system.

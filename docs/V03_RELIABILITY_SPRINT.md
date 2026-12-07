# Snail AI v0.3 — P0 reliability sprint

This package is a direct continuation of Snail AI Rust v0.2. It is **not** a
complete quant execution platform or a demonstration of profitability.

## Changes implemented in source

### P0 — Atomic ingestion and reproducible frozen decisions

- `snail-api/src/handlers.rs`: `ingest_candle` now runs the watermark lookup,
  candle insertion, indicator assessment, and decision audit insertion inside
  **one SQLite transaction**. If a database write fails, the whole transaction
  rolls back. `INSERT OR IGNORE` on audits was removed: an unexpected audit-key
  conflict must fail the operation instead of leaving a potentially unaudited
  candle behind.
- Exact duplicate retries still return `DUPLICATE`, after comparing frozen
  OHLC, tick volume and spread. Late retries are permitted to reach this
  comparison without being mistaken for *new* stale data.
- Atomicity guarantees are **single-instance SQLite only**. The API mutex does
  not coordinate multiple processes. Do not run multiple writers/replicas.

### P0 — Warm-up, gap recovery and explicit UTC policy

- The warm-up bridge now uploads older closed bars from MT5 shift **2** onward,
  leaving the latest closed bar for the live endpoint, so the initial audit
  isn't accidentally swallowed by the history-only endpoint.
- If a bridge sees a gap after an acknowledged bar, it counts **actual MT5
  candle bars** using `iBarShift` (not elapsed calendar minutes). It submits
  intermediate bars through the history-only endpoint before the latest bar.
  Market closures/weekends do not become fictitious missing bars.
- History recovery is atomic and can insert only *new* bars with timestamps
  **after the latest frozen decision** for the symbol. Existing identical
  historical candles can be replayed safely. New bars at/before an existing
  audit are blocked to protect decision reproducibility. Data conflicts roll
  back the entire recovery batch.
- The bridge requires explicit `ConfirmBrokerUTCOffset=true` and an operator-
  verified `BrokerUtcOffsetMinutes`. Positive values mean broker wall time is
  **ahead of UTC** (e.g., UTC+2 => 120). It converts the timestamp sent to the
  API. Changing daylight-saving offsets must be managed by the operator; the
  bridge does **not** infer them automatically. If MT5 timestamps for your
  broker are already UTC, use 0 **after verification**.
- A 409/422 live candle rejection now halts only the affected symbol until
  operator correction/restart, rather than pretending delivery succeeded.

### P0 — Truthful dashboard

- `snail-api` overview associates a decision only with the **exact latest
  recorded candle** for that instrument. Old decisions no longer appear as a
  current strategy result for new unaudited candles.
- The overview returns `recent_decisions` and per-symbol
  `market_readiness` (`contiguous_closed_m1`, `feature_ready`, `fresh`).
- React's live agent bridge displays **quant decision audits** (BUY/SELL/HOLD,
  score, advisory), not paper-trade records labelled as decisions.
- The resolution grid displays `STALE FEED`, `WARMUP n/60`, latest audited
  action or `NO AUDIT`. It doesn't invent live RSI values if unavailable.

## What has been tested here

- **PASS:** three Python stdlib tests executing the actual SQLite migration
  scripts; covered unique bar constraints, schema availability and a SQL
  transaction rolled back after an injected audit-insertion failure.
- **SOURCE-ADDED, NOT EXECUTED:** Rust pure-core tests for late duplicates and
  recovery fences, plus two Tokio/SQLx integration tests of the *real Rust
  handler*, including audit failure injection and duplicate protection.
- **NOT RUN:** Cargo, rustfmt, Clippy, MetaEditor/MQL5, and Vite production
  build (toolchain/dependency constraints in authoring environment).
- **NOT RUN:** MT5 integration, recovery against a broker, AI provider calls,
  or VPS deployment.

To run the available smoke test:

```bash
python -m unittest discover -v -s tests
```

To verify on a Windows machine with the Rust and Node toolchains installed:

```powershell
cd rust-backend
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace
cd ../frontend
npm ci
npm run lint
npm run build
```

Then compile `mt5-bridge/SnailAI_ReadOnly_Bridge.mq5` in MetaEditor and check
startup logs for correct timestamp conversion. Set `ConfirmBrokerUTCOffset`
only after confirming the offset with your broker and UTC clock. Test one
symbol first, on **demo**, before expanding the market list.

## Still missing / deferred, by explicit priority

- **P1:** broker-verified account/symbol/position data; realistic portfolio
  exposure; advanced features/regimes; durable, risk-checked paper execution;
  actual position management; full backtests and research calibration.
- **P2:** live AI orchestration, approved-and-activated playbooks, secure demo
  order bridge, reconciliation, distributed operations and monitoring.
- **Not allowed in v0.3:** autonomous broker orders, automatic activation of
  draft playbooks, execution based on unverified research or fake dashboard
  figures.

## Known limitations

1. `market_readiness` counts 60 **consecutive 60-second** M1 bars. After a real
   market session break it intentionally reports WARMUP until 60 consecutive
   bars have accumulated again. This can be conservative.
2. API transactions are serialized inside one instance; SQLite with multiple
   API writers is not yet supported. Durable order execution is absent.
3. Every history-recovery bar is immutable once decision audit evidence has
   been frozen. To repair older missing history, stop ingestion, archive the
   DB, rebuild offline and regenerate research/audits; never silently rewrite
   the active database.
4. The UTC offset configuration is a **manual broker-specific operational
   obligation**; it may change due to daylight saving. Never loosen API
   freshness checks to conceal a timezone mismatch.
5. This sprint improves observability and correctness but does not establish
   a profitable strategy or safe readiness for funded trading.

# Snail AI v0.2 — targeted audit remediation

## Source and disposition

Based on the 458-line uploaded `Snail AI Rust inspection — v0.1`, plus direct
source inspection of the local v0.1 package. The audit accurately identified the
absence of live feed freshness enforcement, single-market bridge assumptions,
non-persisted backtest output, password echoing and incomplete broker/execution
infrastructure. This v0.2 addresses **only verified foundational defects**.

## Changes actually made

1. **Live-feed gate:** `snail-core/src/feed.rs` has a clock-injected `admit_live_candle`
   function with unit tests for invalid, stale, unclosed, duplicate and out-of-order
   M1 bars. The Rust API invokes it before inserting a new bar.
2. **Monotonicity/idempotency:** The API locks the ingestion critical section within
   one instance and enforces per-symbol monotonic M1 timestamps. Identical retries
   return `DUPLICATE` and do not create a second decision. Conflicts return 409.
3. **Multi-market MT5 read bridge:** `SymbolsCSV` allows up to 16 selected broker
   symbols, with bounded web requests per timer cycle. The bridge primes up to
   120 historical M1 candles per symbol via a separate route that cannot create
   historical live decisions. No order functions exist.
4. **Saved replay results:** migrations add `backtest_runs`, the Rust CLI can emit
   `research-manifest.json` with SHA-256 input/config digests, and authenticated
   GET/POST APIs store/return it. The UI can now display these real calculations.
   **Operator submissions are not independently certified.**
5. **Security:** password input is now hidden with `rpassword`; the administrator
   login is temporarily locked after repeated failures, using SQLite to persist
   the throttle across app restarts.
6. **Replay margin:** static margin reservations are shared across simultaneously
   held symbols. It remains an approximation, not broker margin accounting.

## Confirmed remaining gaps — NOT finished

- Rust Cargo compilation, Clippy, MT5 compilation, and browser/Vite integration
  could not be performed in the current isolated environment.
- No order-submission route, demo or live execution EA, durable order queue,
  reconciliation worker, managed protective stops, or portfolio-correlation gates.
- Broker-verified account, position, symbol-spec and quote telemetry remain missing.
- Multiple timeframes, macro event data, advanced multi-strategy signals,
  tick-level testing, walk-forward experiments, Monte Carlo and calibrated models
  remain unimplemented.
- Groq/Cerebras/OpenAI provider adapters remain unconnected to real decision
  pipelines; no automatic playbook promotion.
- Public deployment requires TLS, reverse-proxy/IP rate limiting, backup/restore,
  alerting, and a real distributed ingestion lock if multiple API replicas exist.
- SQLite is still the development database; don't mistake it for a ready-made
  high-volume market-data warehouse.
- Backtest history imported through the API is marked `OPERATOR_IMPORTED_UNVERIFIED`.

## Test matrix

| Check | Result |
|---|---|
| SQLite migrations 0001–0003 execute cleanly | PASSED via Python sqlite3 |
| Candle uniqueness constraint | PASSED via sqlite3 |
| Backtest run persistence schema | PASSED via sqlite3 |
| Login throttle schema | PASSED via sqlite3 |
| Rust unit tests | NOT RUN: no Cargo/rustc |
| MQL5 compiler | NOT RUN: no MetaEditor |
| React production build | NOT RUN: npm cache incomplete |
| MT5 demo execution | NOT APPLICABLE: no order bridge exists |

## Required verification on Windows

```powershell
cd rust-backend
cargo fmt --all
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace
cargo run -p snail-api --bin snail-api
```

Then open another terminal:

```powershell
cd frontend
npm ci
npm run lint
npm run build
npm run dev
```

MetaEditor: compile `mt5-bridge/SnailAI_ReadOnly_Bridge.mq5`, enter the configured
API URL/token and a small comma-separated broker symbol list. Check the MT5
Experts tab and confirm Rust returns `RECORDED`, `DUPLICATE`, or a documented
quality rejection. No broker orders are allowed or expected.

**Avoid spending on OpenAI/Groq/Cerebras APIs until data contracts and the
risk/execution simulation are testable.**

# Snail AI v0.4 — Opt-in, OHLC bar-simulated paper ledger

This is an **incremental implementation on the v0.3 Rust baseline**, not a project rewrite. The MQL5 read-only bridge still cannot place, modify, or close broker orders. The OpenAI/Groq/Cerebras adapters remain disconnected from execution. The simulator uses audited Rust quant signals only.

## Implemented

- Migration `0004_paper_engine.sql` adds an explicit paper account, operator-supplied (unverified) symbol specifications, pending intents, risk/margin reservations, per-symbol feed cursors, latest mark prices, and append-only simulator events.
- No account is automatically funded or enabled. Operators must authenticate and create a PAPER account, add per-symbol specs, then enable it.
- Signals become `PENDING` and can fill only on the **immediately following M1 candle**. A missed next candle expires the intent. Duplicated candle submissions are filtered by the existing ingestion gate.
- Risk and lot size pass through the pre-existing fail-closed `check_risk`, accounting for estimated open risk, reserved margin and conservatively marked floating losses across symbols. If a mark from any open position is over 180 seconds away from the current bar, new fills are rejected.
- Buy entries use candle open + supplied spread; sell entries use candle open. Exit logic uses bid OHLC for buys and approximated ask OHLC for sells. If stop and target both touch within a single bar, stop wins. A worse opening gap is filled at the opening price.
- Existing positions continue to be simulated when new paper entries are disabled. A missing candle while a paper position is open halts paper trading, and requires manual investigation; it cannot be automatically re-enabled through the API.
- Candle, strategy audit and paper ledger updates are in **one SQLite transaction** in a single API instance. Warm-up history never creates trades.
- `/api/alpha/command/overview/` now shows paper-account status, pending intents, actual stored simulated PnL and a recent paper-event feed; frontend risk view labels them PAPER ONLY.

## Important distinction — this is NOT tick-level forward paper execution

The MT5 bridge delivers a candle **after it closes**. The simulator reconstructs a fill at the next bar's historical open **once that bar has completed**. That is a closed-bar execution model, useful as an early strategy/software test. It is **not a live timestamped paper fill** and must not be presented as proof of attainable forward executions. Realistic forward-paper trading requires authenticated, timestamped bid/ask tick delivery, order-entry timing, spread and slippage modeling, and an intrabar event loop. Profitability cannot be inferred from this module.

## Operator-controlled endpoints (bearer-authenticated)

All URLs are relative to the Rust API listening at `http://127.0.0.1:3000`:

| Method | Path | Purpose |
|---|---|---|
| POST | `/api/alpha/paper/setup/` | Create a simulated account exactly once (initially paused) |
| POST | `/api/alpha/paper/symbols/` | Configure a symbol's explicitly unverified simulated specifications |
| POST | `/api/alpha/paper/enable/` | Enable or pause new simulated entries |
| GET | `/api/alpha/paper/status/` | Inspect account, symbol specs, queued/open/closed counts |
| GET | `/api/alpha/trades/` | Read simulated trade ledger |
| GET | `/api/alpha/command/overview/` | Read performance and paper event history |

Configure after signing in via `/api/auth/login/` and including `Authorization: Bearer <token>` in every request. Never put this token in the React bundle or a committed file.

**Example account payload (illustrative simulator funding, not broker money):**

```json
{"initial_equity":1000.0,"risk_percent":0.25,"max_open_risk_percent":1.0,"min_net_rr":1.5,"max_positions":3}
```

**Symbol payload:** same JSON fields as `SymbolSpec`: `symbol`, `point_size`, `tick_size`, `tick_value_per_lot`, `min_lot`, `max_lot`, `lot_step`, `margin_per_lot`. All positive. Values **must be obtained from the exact instrument/account configuration** before even using them to interpret a simulator. The backend presently labels these `OPERATOR_SUPPLIED_UNVERIFIED`; they must never authorize a broker trade.

**Enable payload:**

```json
{"enabled":true}
```

No immediate trades are created by enabling. Closed bars must arrive, indicators must be ready, the deterministic strategy must produce BUY or SELL, and the next bar's simulated risk check must approve. `false` disables new entries and rejects pending intents; currently open paper trades remain managed by incoming bars. Data-quality halts are non-resettable via API.

## Known limitations

- Not yet real forward paper trading, tick-accurate backtesting, correlated portfolio VAR, or broker-equity accounting.
- Simulated tick values and margin specs are operator-supplied and not broker verified.
- No financing, commission, real slippage, partial fills, swaps, broker rejections, or gaps during off-market closures beyond a strict halt on active positions.
- No automatic research playbook activation, AI trading loop, production kill switch, or MT5 broker order authority.
- SQLite state is synchronized by the single-process ingestion lock. **Do not run multiple API replicas** until a distributed/per-symbol writer lease exists.
- If the strategy produces only HOLD decisions, the simulator correctly creates no paper trades.
- Once paper data exists, do not change the underlying calculation version or mutate frozen bar history and compare results as though the strategy is unchanged.

## Verification

`python -m unittest discover -s tests -v` checks actual SQLite migrations, constraints, atomic failure rollback, default disabled account and intent uniqueness. Rust unit/integration tests in `paper.rs` cover stop-first OHLC behavior, next-bar fills, and gap halts, **but were not run in the authoring environment** because `cargo`/`rustc` are absent. npm dependency installation also lacks one or more cached packages here.

On a machine with Rust, run:

```powershell
cd rust-backend
cargo fmt --all
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace
cd ..\frontend
npm ci
npm run lint
npm run build
```

Do not integrate the MQL5 bridge or consider the paper outcomes credible until the Rust build and these integration tests pass.

## Next milestone

Add timestamped multi-market bid/ask ticks, broker symbol/account telemetry, stateful forward paper execution, comprehensive risk and portfolio accounting, persisted realistic backtests, and verification of all dashboard sources. MT5 demo order execution is a **later, separately authorized and tested** milestone.

# Snail AI Rust v0.5 — Forward quote paper, account telemetry, and risk gates

**Build on v0.4**, preserve the existing React Command Center and all Rust modules.

## Scope / honesty

This release adds a **real-time, read-only, sampled bid/ask feed** from MT5 and an opt-in forward-paper simulator which enters/exits on **subsequently received quotes**. This fixes the misleading v0.4 behavior of reconstructing fills at a bar's historical open after the bar has closed.

It does **not** capture every market tick (the EA polls a quote snapshot at an operator-configured interval), execute MT5 orders, provide fill latency/slippage/commission/financing models, guarantee account-currency conversion across all instruments, or independently verify the MT5 terminal's report with the broker's server. Paper PnL is hypothetical and cannot establish strategy profitability. A future CopyTicks streaming bridge or broker market-data feed will be needed for full tick-level research.

## Implemented

- `0005_forward_ticks_and_telemetry.sql`: append-only received ticks with unique quote identity and receipt/source timestamps, latest quote pointer, atomic MT5 terminal account/symbol/position snapshot tables, paper execution source/exit price/clock provenance, drawdown and account identity binding.
- `POST /api/bridge/market/tick`: high-entropy bridge-secret authentication, freshness and event-time checks, monotonic chronology, duplicate idempotency; quote plus any resulting paper transition commits **in a single SQLite transaction**.
- `POST /api/bridge/broker/snapshot`: terminal-reported account equity, free margin, margin, account currency, positions, and symbol sizing/margin specs; one transaction. This is read-only evidence, NOT broker authorization.
- `GET /api/alpha/broker/telemetry/`, `/specs/`, and `/positions/`: administrator-authenticated terminal snapshot visibility. Stale data is marked, not quietly labeled healthy.
- New MQL5 EA `SnailAI_QuoteTelemetry_ReadOnly.mq5`: multi-market polling, authenticated quote delivery and periodic account snapshots. It contains **no broker order functions**.
- `FORWARD_TICK` paper mode for *newly created* paper accounts. The preexisting v0.4 `BAR_REPLAY` mode is retained for previously established accounts; no silent mode conversion.
- Forward paper entries use the first qualifying quote received **after** the M1 audit, using ask for BUY and bid for SELL. Exits use bid for BUY and ask for SELL, at the received quote price, not a historical stop price.
- Fail-closed new entries on stale quotes or account snapshots, missing/changed MT5 account identity, unknown or materially inconsistent symbol specifications, spread >25% of signal ATR, missing open-position marks, free-margin/risk exhaustion, same-symbol position, stale/unknown portfolio state, and configured peak-equity drawdown.
- Existing forward positions remain paper-managed when new entries are disabled; a major quote gap while open triggers a non-resettable paper halt for new entries. Any stop crossing still closes on the **next observed quote**, at that quote's actual price.
- Frontend terminal Risk view now distinguishes the PAPER execution model from MT5-terminal telemetry and displays terminal-reported broker equity/free margin only while the report is fresh.

## Setup

1. **Backup the v0.4 directory and SQLite database**. The SQLite migration is forward-only; do not use the upgraded DB with an old server binary.
2. Install Rust stable, MetaTrader 5, and Node 22 on the development machine. Configure `rust-backend/.env`: `SNAIL_ADMIN_PASSWORD_HASH`, `SNAIL_BRIDGE_TOKEN` (at least 32 random characters), `MAX_TICK_AGE_MS=5000`, `MAX_BROKER_TELEMETRY_AGE_MS=20000`, `MAX_FORWARD_QUOTE_GAP_MS=15000`.
3. Run the Rust API from `rust-backend` (`cargo run -p snail-api --bin snail-api`); migrations are automatically applied. Ensure its `SNAIL_LISTEN` address is private or behind TLS.
4. In MT5, compile and run **both read-only EAs on different charts**: `SnailAI_ReadOnly_Bridge.mq5` for closed M1 candles and `SnailAI_QuoteTelemetry_ReadOnly.mq5` for quote/account snapshots. Configure **the same** strong bridge token, exactly matching `SymbolsCSV`, and independently verify each EA's time offset. Whitelist `http://127.0.0.1:3000` under MT5 **Tools → Options → Expert Advisors → Allow WebRequest** for local testing. For remote access require authenticated HTTPS and reverse-proxy limits; don't expose bridge token over the open internet.
5. Sign in to the Rust dashboard or API (`POST /api/auth/login/`), retrieve `/api/alpha/broker/telemetry/` and `/api/alpha/broker/specs/` and verify freshness, server, account currency and symbol information. Account snapshots and quotes are visible even when paper trading is disabled.
6. Create a **new, separate paper-only SQLite database** if your earlier paper account is in `BAR_REPLAY`; don't overwrite historical simulated ledger records. With bearer auth, `POST /api/alpha/paper/setup/` with:

```json
{
  "initial_equity": 1000.0,
  "risk_percent": 0.25,
  "max_open_risk_percent": 1.0,
  "min_net_rr": 1.5,
  "max_positions": 3,
  "max_drawdown_percent": 5.0,
  "execution_mode": "FORWARD_TICK"
}
```

7. Explicitly register each paper symbol using `POST /api/alpha/paper/symbols/` with **the exact numbers returned by** `/api/alpha/broker/specs/`. This registration is paper-only and is checked against the latest terminal snapshot before every new simulated fill. Diverging specs cause rejection rather than blind sizing.
8. In the private UI/API, opt in using `POST /api/alpha/paper/enable/` body `{"enabled":true}`. Existing open positions remain managed when paused; a data-quality `halted` flag is deliberately not resettable via API. The setup endpoint can only create an account once and never adds real funds.
9. Confirm the complete forward chain: MQL5 closed candle -> SQLite audit -> pending paper intent -> fresh later quote -> paper-only entry/exit -> persisted events -> dashboard. No entry occurs if the M1 strategy returns HOLD.

## API contract

| Request | Meaning |
|---|---|
| `POST /api/bridge/market/tick` | Body `{"symbol":"EURUSDm","event_time_ms":...,"bid":...,"ask":...}`; bridge token header; stale/future rejected, duplicates acknowledged. Source time is **UTC epoch milliseconds**, not MQL `datetime` seconds. |
| `POST /api/bridge/broker/snapshot` | `terminal_time_ms`, `account_login`, `server`, `currency`, `balance`, `equity`, `margin`, `free_margin`, `margin_level`, `connected`, `trade_allowed`, `symbols` (size specs), `positions` (tickets, open price, SL, TP, PnL). Bridge authenticated. |
| `GET /api/alpha/broker/telemetry/` | Admin bearer required. `FRESH_TERMINAL_REPORTED` or `STALE_OR_DISCONNECTED`; no order authority. |
| `GET /api/alpha/broker/specs/` | Admin bearer required. Latest fresh terminal-reported specs for paper symbol registration. |
| `GET /api/alpha/broker/positions/` | Admin bearer required. Full terminal-reported open-position snapshot, with indicative stop-risk where specification and SL are known; a missing SL makes total risk unknown. |
| `POST /api/alpha/paper/setup/` | One-time simulated account configuration; paused by default. Defaults to `FORWARD_TICK` for new accounts; existing upgraded records remain `BAR_REPLAY`. |
| `POST /api/alpha/paper/enable/` | Allows or pauses **new paper-only** entries; never enables broker execution. |

## Risk boundaries and limitations

- The MT5 terminal's account snapshot is **terminal-reported evidence**, not independently reconciled broker confirmation. The forward paper account has a separate fictional initial balance; it does not debit any real broker account.
- Per-order risk sizing is from an existing pure-Rust, conservative lot calculator. Float-driven approximations and current-contract tick values still require verification and currency conversion research; no live orders are permitted.
- If the minimum broker lot exceeds the risk budget, the paper signal is rejected. There is no forced min lot or Martingale.
- The hard drawdown gate is based on paper peak equity and conservatively marked portfolio positions. It halts **new** paper entries, not reliably protects against price gaps beyond stop limits.
- The quote bridge polls the last visible quote every `PollSeconds` seconds; market movement between polls is not observed, and the simulator cannot know an intervening SL/TP sequence. No claims of tick-accurate market replay, guaranteed fills or achievable PnL are made.
- A running single API instance and SQLite transaction lock are required; concurrent replicas need shared leases. Quote storage will grow over time; arrange measured backups, retention and a higher-throughput database before large-scale production monitoring.
- The API cannot submit, change, or close broker orders. Live-capital operation requires a separately designed, reviewed and authorized demo bridge, a broker-confirmed execution ledger, and substantially more testing.

## Verification checklist

```powershell
cd rust-backend
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --workspace
cd ..
python -m unittest discover -s tests -v
cd frontend
npm ci
npm run lint
npm run build
```

In MetaEditor compile `SnailAI_ReadOnly_Bridge.mq5` and `SnailAI_QuoteTelemetry_ReadOnly.mq5`. Validate HTTP 200 success, duplicate tick HTTP 200, stale tick HTTP 422, out-of-order tick HTTP 409, account not connected, stale symbol specs, open risk overload, cross-market stale marks, paper drawdown halt, and terminal account switching. Then test several full demo sessions across all target symbols and market closures.

**Authoring environment constraints:** SQLite migration/contracts passed, but a Rust compiler, MT5/MetaEditor, and complete npm registry dependencies are not available here. The code is a development milestone, not a tested trading release.

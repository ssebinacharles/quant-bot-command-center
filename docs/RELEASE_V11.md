# Snail AI v1.1.0 — multi-market data and intelligence foundation

Released 13 November 2026. This cumulative source release builds on v1.0.1 and retains the earlier v0.5–v1.0 milestones. See `RELEASE_STATUS.md` for executed checks and remaining acceptance work.

## Implemented milestone

| Requirement | Implementation | Main source |
|---|---|---|
| M1, M5, M15, H1, H4, D1 contracts | Typed intervals, native bar alignment, symbol aliases, point sizes, explicit UTC weekly sessions and dated closures | `rust-backend/crates/snail-core/src/multidata.rs` |
| History synchronization and gap recovery | Durable per-market/timeframe cursor, bounded recovery plus recent-bar requests, retries and reported failures, immutable/idempotent ingestion | `rust-backend/apps/snail-api/src/intelligence.rs`, `market-sync/mt5_history.py` |
| Versioned feature engine | Trend, momentum, volatility, price structure and candle-spread quality, with units and unknown values | `rust-backend/crates/snail-core/src/intelligence.rs` |
| Evidence-based regime classification | Separate trend-order, momentum, directional-strength, path-efficiency and volatility rules; visible votes and thresholds | Same core module |
| Distinct strategy models | `QuantModel` interface, unchanged original baseline formula, separate channel-breakout research model | Same core module; original `strategy.rs` retained |
| Point-in-time snapshots and replay | Server observation time, monotonic knowledge sequence, closed-bar cutoff, frozen inputs/rules/outputs, hashes and exact replay endpoint | Core evaluator and API; migration `0012_market_intelligence.sql` |
| Connected dashboard | Intelligence tab: six-timeframe matrix, recovery/readiness, feature values, regime evidence, strategy evidence, capture/history/replay and configuration | `frontend/src/Intelligence.jsx` |

## Trading compatibility

The original M1 feed, strategy, backtesting/research, paper accounting, guarded demo commands, reconciliation and v1.0.1 global-stop interlocks remain present. The new native-timeframe ledger is separate from the old M1 trading ledger. Historical synchronization never calls order creation, paper execution or demo dispatch.

The original `strategy.rs`, M1 `market.rs` and risk rules are unchanged. The new baseline reference calls the original assessment with default baseline rules and the same trailing contiguous M1 convention. It is explicitly labeled a **reference**, not the active playbook's trading decision. The channel-breakout model returns research evidence only and cannot be activated through this interface. Registering another `QuantModel` in Rust grants no risk or execution authority.

All new reports set `broker_execution_authorized=false`. No AI provider calls or credits are needed. This milestone adds a data and research foundation, not proof of profitable trading or a production-autonomy certification.

## Operating sequence

1. Back up the v1.0.1 SQLite ledger using the existing backup tool. Stop the old API before running a new build against it.
2. Build v1.1.0 and start the API. Migration 0012 creates new tables without rewriting prior trading records. Startup still leaves trading accounts paused. Build-bound prior research cannot silently qualify the new build.
3. Sign in, select **Intelligence**, and edit the market data contract. The EURUSD/XAUUSD example has illustrative point sizes and Monday–Friday UTC hours; verify them against your terminal before saving.
4. Start the read-only Windows MT5 history worker as described in `V11_MARKET_DATA.md`. It obtains the active contract and all recovery ranges from the API.
5. Review every configured timeframe. A complete current feature window and complete historical synchronization are displayed separately. Resolve reported gaps/calendar mismatches; do not fill missing bars with invented prices.
6. Capture and replay a snapshot. Check its recorded cutoff, knowledge sequence, input data, rules and output evidence.
7. If using the existing paper/demo pilot, continue operating its existing M1 candle/quote/telemetry bridge and reviewed controls. The new history worker does not replace that feed or enable trading.

## Interpretation

A feature window contains up to 240 expected native closed bars and requires at least 60 observations without internal gaps, including the latest expected closed bar. Session closures do not count as missing observations. Historical gaps outside that window remain visible through the recovery cursor even if current features are ready. A stopped worker can leave a valid historical snapshot; the UI separately shows worker freshness and whether that snapshot still covers the latest required bar.

Regimes are rule-based labels, not forecasts or win probabilities. The independent calculations use related market prices and are not claimed to be statistically independent. The candidate model has no demonstrated edge. Candle spread is not a live executable quote, measured market impact or fill estimate.

Exact serialized replay was tested locally. Cross-platform floating-point bit identity, actual MT5 execution of the worker, production uptime, broker behavior and profitability remain separate acceptance tasks. See the current release status.

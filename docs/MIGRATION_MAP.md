# Python → Rust migration register

This package **does not embed the old Python runtime**. Retain the original ZIP
separately for parity tests and database migration after rotating any exposed keys.

| Python component from Snail snapshot | Rust replacement | Stage |
|---|---|---|
| `market_streamer.py` | `mt5-bridge/SnailAI_ReadOnly_Bridge.mq5` + `/api/bridge/market/candle` | M1 closed-bar ingest present, tick stream future |
| `feature_engine.py` / `candle_features.py` | `snail-core::indicators` | EMA5/15/50, RSI, ATR, ADX implemented; parity tests needed |
| `trading_engine.py` signal candidates | `snail-core::strategy` | Baseline closed-bar gate only, not the entire strategy catalog |
| `services/brain.py` | `snail-core::strategy` + `snail-api::ai` | AI client adapters exist; no AI order authority |
| `risk_manager/` | `snail-core::risk` | Hard per-order + open-risk/margin gates; verified broker account feed pending |
| `execution_bridge/` | Future Rust order state machine + MQL5 execution bridge | NOT IMPLEMENTED. Current bridge read-only |
| `TradeMemory`, `MarketCandle`, audit models | SQLite migrations + command read model | New isolated schema, NOT a Django data migration |
| Django `views.py` / `urls.py` | `snail-api::handlers` | Main dashboard routes implemented; parity pending |
| `DeepResearchBatch`, `StrategyPlaybook` | Rust AI adapters + DRAFT-only playbook store | Automated research scheduling/approval pending |
| `TradeReconciler` | Future Rust reconciler | NOT IMPLEMENTED |
| `run_bot.py` | Future Rust trading worker | NOT IMPLEMENTED |
| Django authentication/session | Rust Argon2 + revocable bearer token | Basic admin login; rate limiting/TLS before internet exposure |
| React/Vite | Preserved frontend with new Rust API adapter | New adapter implemented; build verification pending |

## Gaps before decommissioning Python

- Migrate historical Django rows with **verified** one-to-one ticket/order/deal mapping.
- Symbol/broker settings import (point, tick, lot, margin, account currency conversion).
- MT5 read account/positions/deals and a secure **demo-only** order bridge, with
  idempotency and durable reconciliation on reconnect.
- Portfolio correlation, factor exposure, quote freshness and aggregate drawdown guards.
- Multi-timeframe / cross-market feature history; document data sources.
- Actual OpenAI/Groq/Cerebras advisory jobs, spend controls and versioned test results.
- Playbook proposal validation, walk-forward, quarantine, explicit activation.
- Full frontend account/equity analytics from broker-verified or reconciled paper data.
- Security hardening: HTTPS, admin login rate limiting, audit events, backups, tests.

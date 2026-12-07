# v0.8 — Demo order lifecycle

The receive-only bridge remains available. An optional Windows/Python MT5 sidecar adds **demo-only** sending, disabled in its configuration and API by default. No code path enables REAL or CONTEST accounts.

- Qualified current-engine research, exact account/specification matching, explicit immutable risk mandate, sessions/spread limits and fresh quotes precede command creation.
- Maximum configured demo risk 0.25% per trade, daily loss 1%, weekly loss 3%, equity drawdown 5%. These are entry circuit breakers, not guarantees against gaps.
- One unresolved command or position per account. Three-second commands are durably marked dispatched before delivery. They are never redelivered.
- A FULL-synchronous local SQLite reservation precedes the sidecar's sole `order_send` call. Timeouts, missing replies and crashes do not cause retries.
- Cumulative deal history handles partial entries/exits, costs and duplicate evidence. An acknowledgement without deals remains UNKNOWN and pauses sending.
- Broker-native SL/TP only. Request/instant execution and FOK only; market/exchange execution, reversals, timed exits, external activity and missing metadata fail closed. Price-dependent specification changes require reevaluation rather than silently changing the research assumptions.
- Stop/pause blocks new entries; it does not flatten open positions or cancel a call already dispatched. Review broker exposure directly during any incident.

Unit/integration tests use fixtures and mock terminals. **No actual Windows terminal or broker acceptance was tested in this environment.** Source implementation is not certification for funded trading.

Authoritative MT5 interfaces reviewed: [order_send](https://www.mql5.com/en/docs/python_metatrader5/mt5ordersend_py), [order_check](https://www.mql5.com/en/docs/python_metatrader5/mt5ordercheck_py), [history_deals_get](https://www.mql5.com/en/docs/python_metatrader5/mt5historydealsget_py). The official documentation explicitly distinguishes successful checks from successful execution.

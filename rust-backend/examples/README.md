# Backtester example

Run with your own CLOSED M1 candle records, in chronological NDJSON order.
The symbol metadata in `replay_config.example.json` is **illustrative**, not
reliable broker data. Retrieve all volume, tick-value, currency conversion, and
margin properties from the actual terminal; never use the example for orders.

Each NDJSON row must contain `symbol`, `timeframe: "M1"`, `timestamp` (UTC unix
seconds at the bar START), `open`, `high`, `low`, `close`, `tick_volume`, and
`spread_points`. Sort by `(timestamp, symbol)` with one row per closed candle.

For a **synthetic, non-trading smoke test** included with this package:

`cargo run -p snail-backtest -- examples/synthetic_m1_smoke.ndjson examples/replay_config.example.json smoke-manifest.json`

For a **real** research run, substitute your own closed M1 records and verified
broker specifications. The manifest can then be uploaded to the authenticated
`POST /api/alpha/backtest-runs/` endpoint to record it in SQLite.

**A synthetic fixture is bundled for software smoke testing only.** It must not
be presented as empirical evidence for profitability. Genuine research requires
recorded market data and broker-specific symbols.

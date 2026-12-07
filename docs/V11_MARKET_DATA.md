# v1.1 market data, feature and replay contract

## Data source and timeframe contract

`DataConfig` supports 1–16 unique market/alias pairs and any nonempty subset of M1, M5, M15, H1, H4 and D1 for each market. The example configures all six. Its `source_id` identifies an operator-reported dataset generation; it is not a broker authenticity certificate.

Each timeframe has `offset_seconds`, a fixed UTC grid offset, in minute increments smaller than the interval. Zero aligns H4 to 00:00/04:00/etc. UTC and D1 to 00:00 UTC. All incoming candles must match that grid. `timestamp` is UTC epoch **seconds at bar open**; server observation/cutoff times are epoch **milliseconds**. OHLC must be finite, within 1e-12–1e12, with valid bounds. Canonical symbols use the existing ASCII identity contract; broker aliases may include interior spaces (for example, `Volatility 75 Index`) and other non-control characters. Only bars whose entire configured interval has closed are accepted.

Use native broker candles. v1.1 does not silently aggregate M1 into higher intervals. Broker aliases, actual point size, native bar boundaries and sessions must match the saved contract. Unsupported variable-length bars, automatic broker-timezone/DST transitions and automatic exchange-holiday discovery are not implemented. If native historical bar boundaries vary across the requested range, do not label them as a fixed-grid dataset; use a compatible source/range or extend and version the calendar contract first. A mismatch blocks ingestion instead of moving timestamps.

Weekly windows use UTC minutes from Monday 00:00, with an exclusive end (0–10080). Dated closures use inclusive `start_ms` and exclusive `end_ms`, aligned to minutes. A higher-timeframe bar is expected when any part of its interval intersects a trading window outside the closures. The calendar cannot infer missing-tick intervals or holidays. A genuinely sparse market can leave unresolved gaps that require source/calendar review.

## History and recovery

`history_bars` is the **initial target per lane**, from 240 to 2000 expected bars. The initial start is anchored when the configuration is saved. All subsequently synchronized bars are retained; it is not a rolling deletion window. This bounded initial download does not mean all history available in MT5 has been imported. Existing larger M1 research imports remain separate.

For every configured market/timeframe, SQLite stores the anchored start, next unresolved prefix timestamp, last attempt/success, error/failure count and latest snapshot reference. Each plan contains at most a 512-slot recovery range and, if necessary, a separate newest-bar request. Recovering old gaps cannot prevent recent-bar collection. A cursor advances only across present bars or explicitly closed sessions. It never advances merely because the terminal returned an empty or partial response. Verification work is capped at 16,384 calendar slots per batch; further progress occurs on later polls. Initial configuration is rejected when its expected history cannot be resolved inside that bound.

The worker retries failed lanes with capped backoff, continues other lanes, publishes failures and resumes from server cursors after restart. Server plan time is the admission cutoff used by the worker. Source errors do not create candles. Identical retries preserve original observation times; conflicting candles return HTTP 409 and cannot overwrite history. Batches are atomic. SQL triggers also reject direct update/delete of native candles and saved feature snapshots.

A revised configuration has a new hash and an isolated dataset. Previous data and snapshots remain queryable. `expected_config_id` prevents accidental overwriting of a concurrent configuration edit. Workers using old plans receive 409 and fetch the active plan next cycle. Reusing an older exact configuration as a new generation is rejected; use a new source ID when deliberately starting a new generation.

## Windows MT5 worker

Use an already signed-in terminal and the official MetaTrader5 Python package. Actual Windows/MT5 acceptance is not claimed by this release; unit tests inject read-only fakes.

```powershell
# From current/; use your Python environment and actual terminal path/server.
python -m pip install MetaTrader5
# Set SNAIL_BRIDGE_TOKEN securely in this process environment to match the API.
# Do not paste secrets into source, commit them, or put them on the command line.
python market-sync/mt5_history.py `
  --terminal-path "C:\Program Files\MetaTrader 5\terminal64.exe" `
  --expected-server "YOUR-EXACT-BROKER-SERVER" `
  --api-url "http://127.0.0.1:3000"
```

Optional flags: `--expected-login YOUR_LOGIN`, `--poll-seconds 5` (2–30), and `--once`. Record the installed Python/MT5 package and terminal versions during acceptance. The terminal must expose enough chart history. The worker checks the signed-in server, optional login and actual symbol point size. It selects configured symbols into Market Watch and calls read-only history APIs. It never logs in using a password or calls order submission. Remote API origins require HTTPS; redirects carrying bridge credentials are refused.

Run one history worker per active source. It can coexist with the legacy MQL5 M1/quote/telemetry bridge because the two ingestion ledgers are separate. Do not expect the new history worker to forward ticks, reconcile accounts or drive orders.

Official implementation references:
- [MetaQuotes copy_rates_range](https://www.mql5.com/en/docs/python_metatrader5/mt5copyratesrange_py): UTC times, inclusive open-time range and terminal chart-history limits.
- [MetaQuotes copy_rates_from_pos](https://www.mql5.com/en/docs/python_metatrader5/mt5copyratesfrompos_py): current-bar numbering. The range worker excludes still-forming intervals using its versioned contract and server cutoff.

## Feature definitions — features-1.1.0

All computations use the selected chronological closed bars, capped at 240. EMA is seeded with the period's simple average; RSI/ATR/ADX reuse the existing Wilder primitives. Session gaps are preserved as real price jumps. No annualization, synthetic prices, AI confidence or hidden future bars are inserted.

| Family | Feature | Definition / unit |
|---|---|---|
| Trend | EMA 5/15/50 | Price units; fixed-window initialization |
| Trend | EMA 5 slope / ATR | Change from previous EMA value divided by ATR 14; unknown when ATR is zero |
| Trend | ADX 14 | Wilder directional strength, 0–100 |
| Momentum | RSI 14 | Wilder RSI, neutral 50 for flat prices |
| Momentum | ROC 5/20 | Percentage close change over 5/20 observations |
| Volatility | ATR 14, ATR % | True range in price units and percent of last close |
| Volatility | Realized volatility 20 | Sample standard deviation of 20 log returns, percent per observed bar; not annualized |
| Volatility | Range expansion | Mean true range of the last 19 transitions divided by the preceding 39 transitions; undefined with zero denominator |
| Structure | Efficiency 20 | Absolute 20-step displacement divided by sum of absolute steps; zero for a flat path |
| Structure | Prior high/low 20 | Highest high / lowest low of 20 bars **excluding** the current bar |
| Structure | Breakout 20 | +1 above prior high, −1 below prior low, otherwise 0 |
| Structure | Confirmed pivot high | Strict local high with two preceding and two subsequent closed bars; ties do not qualify |
| Structure | Pivot confirmation time | Close time of the second following bar, not the pivot's own time |
| Execution quality | Candle spread, price spread, spread/ATR | Broker-reported bar spread in points, multiplied by configured point size; no live-fill claim |

Missing spread and zero-ATR ratios are represented as `null`, not silently converted to zero. Feature values carry their family and unit. Regime labels use trend order, RSI/ROC agreement, ADX, efficiency and range expansion. Their precise thresholds and override precedence are stored with the output. A four-condition agreement count is not a probability.

## Point-in-time semantics

There are two clocks: market close time and server observation time. A bar is available only if its close and its first server observation are no later than the requested cutoff. A monotonic SQLite row sequence additionally disambiguates same-millisecond arrivals. Snapshot inputs record that knowledge ceiling, selected observation IDs, the contract and baseline rules. Historical backfill observed today does not count as knowledge yesterday.

Automatic snapshots are saved when new data changes a lane, the latest expected bar changes, or the engine build changes. Identical duplicate retries do not create new observations. Explicit captures can save a new point-in-time review. The API does not rewrite earlier snapshots after gaps are filled.

Replay recomputes the frozen serialized input and compares its SHA-256 and the output's SHA-256 and exact JSON. JSON float parsing enables round-trip preservation. The endpoint refuses a different engine fingerprint. Preserved source releases support historical investigation, but matching source fingerprints alone do not guarantee identical floating-point results across operating systems/toolchains. A mismatch is reported, not suppressed. These internal hashes are reproducibility/integrity checks; a database administrator can still tamper with the database and they are not externally anchored provenance proofs.

Snapshots retain complete bounded inputs for independent review. Storage is append-only and grows over time. Monitor disk usage and use the existing consistent backup tool. Automatic retention/pruning and distributed ingestion are outside v1.1. Do not manually delete audit rows to resolve a source conflict.

## API routes

Operator routes require the existing bearer session. Bridge routes require `x-snail-bridge-token`.

| Method | Route | Purpose |
|---|---|---|
| GET | `/api/alpha/intelligence/` | Current contract, every lane, common-cutoff alignment and saved evidence |
| POST | `/api/alpha/intelligence/config/` | `{expected_config_id, config}`; initially use `null` |
| GET | `/api/bridge/intelligence/plan` | Bounded repair/tail requests for every configured lane |
| POST | `/api/bridge/intelligence/batch` | `{config_id, source_id, symbol, timeframe, from_open, to_open, bars, error?}` |
| POST | `/api/alpha/intelligence/snapshots/` | `{symbol, timeframe, as_of_ms?, knowledge_sequence?}`; defaults to current knowledge |
| GET | `/api/alpha/intelligence/snapshots/` | Up to 50 recent metadata records; optional `symbol` and `timeframe` filters; includes historical generations |
| GET | `/api/alpha/intelligence/snapshots/{id}/replay` | Frozen inputs, result and hash comparisons; no orders or mutation |

`as_of_ms` must be between active-contract creation and server time. `knowledge_sequence` cannot exceed observations available at that cutoff. A failed replay never becomes an execution credential. All new outputs explicitly withhold broker execution authority.

## Broker acceptance checklist

- Verify every symbol alias, point size, native UTC grid, trading session and holiday against the actual source; include H4/D1 boundary checks.
- Confirm all configured lanes synchronize and inspect any persistent gaps. Check terminal history limits before changing a calendar.
- Disconnect the terminal, restart the worker, and observe stale-worker/error states and cursor recovery without duplicate/corrected history.
- Compare selected feature values to independent calculations on the exact frozen input window.
- Replay saved snapshots before and after late history repairs and API restarts.
- Check browser interaction and small-screen layout in your actual browser. Automated local lint/build and HTTP evidence are not a substitute for that acceptance check.
- Continue separate paper/demo qualification; this milestone has no measured profitability result or funded trading path.

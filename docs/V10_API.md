# v1.0 control API

Base URL: `http://127.0.0.1:3000`. Dashboard dev proxy forwards `/api` and `/health`. Admin routes require `Authorization: Bearer <session token>`; bridge routes require `x-snail-bridge-token`. Keep both private. Tokens remain in browser memory and expire/revoke server-side.

| Method | Path | Purpose |
|---|---|---|
| POST | `/api/auth/login/` | `{username,password}` → bearer token |
| POST | `/api/auth/logout/` | Revoke token; HTTP 204 |
| GET | `/api/alpha/system/` | Build/version, heartbeat, gates, job counts, schedule |
| GET | `/api/alpha/operations/` | Saved session/risk policy, latest operation events |
| POST | `/api/alpha/operations/policy/` | OperatingPolicy; paused/flat configuration |
| POST | `/api/alpha/operations/stop/` | `{reason}`; inhibit entries, preserve existing exposure |
| GET | `/api/alpha/paper/status/` | Paper account/counters/specs |
| POST | `/api/alpha/paper/setup/` | Initial capital/risk/cost config; once per ledger, initially paused |
| POST | `/api/alpha/paper/symbols/` | SymbolSpec, compared against actual feed metadata at entry |
| POST | `/api/alpha/paper/enable/` | `{enabled}` |
| POST | `/api/alpha/paper/recover/` | `{acknowledgement}`; 10–1000 characters, leaves paused |
| GET / POST | `/api/alpha/research/jobs/` | List / submit `{bars,plan}`; max 16 MiB body |
| GET | `/api/alpha/research/jobs/{id}` | Locally computed report, hashes, errors |
| POST | `/api/alpha/research/activate/` | `{job_id,acknowledge_paper_only:true,reason}`; qualified current build only |
| POST | `/api/alpha/research/schedule/` | `{plan,every_seconds}`; 3600–604800 seconds, broker-reported data label |
| POST | `/api/alpha/research/schedule/disable/` | Disable subsequent scheduled evaluations |
| GET | `/api/alpha/demo/` | Mandate and latest commands/fill volumes/costs |
| POST | `/api/alpha/demo/setup/` | Mandate identity/risk caps/`acknowledge_demo_only`; initially paused |
| POST | `/api/alpha/demo/control/` | `{enabled,reason}` |
| POST | `/api/alpha/demo/recover/` | `{reason}`; flat, reconciled, intact limits, leaves paused |
| POST | `/api/bridge/market/history` | Array of 1–240 closed M1 candles within seven days; warmup only |
| POST | `/api/bridge/market/candle` | One new closed M1 candle; atomic decision audit |
| POST | `/api/bridge/market/tick` | `{symbol,event_time_ms,bid,ask}`; idempotent fresh quote processing |
| POST | `/api/bridge/broker/snapshot` | Complete terminal account/spec/position snapshot; include `trade_mode`/`pending_orders` for demo |
| POST | `/api/bridge/demo/claim` | Executor identity → one durably dispatched command or null; never redelivered |
| POST | `/api/bridge/demo/pending` | Same identity → unresolved requests for evidence collection, never permission to resend |
| POST | `/api/bridge/demo/evidence` | Cumulative deal/position evidence; unique event ID, immutable known fills |

Existing `/command/overview/`, `/decisions/`, `/backtest-runs/`, `/risk/preview/`, `/broker/telemetry/`, `/broker/specs/`, `/broker/positions/` read/research interfaces remain. Imported backtest manifests are labeled unverified and cannot activate policies. DRAFT playbooks cannot bypass the research activation route.

## Candle example

```json
{"symbol":"EURUSD","timeframe":"M1","timestamp":1700000040,"open":1.1,"high":1.101,"low":1.099,"close":1.1,"tick_volume":100,"spread_points":10}
```

This is synthetic schema data. Candle time is UTC seconds at the start of a fully closed minute. Quote/snapshot/evidence times are UTC milliseconds. Sessions use minutes from Monday 00:00 UTC; holidays use millisecond intervals. Historical research data goes to the research job endpoint, not the live-candle endpoint.

New ingestion returns HTTP 200. Identical retries do not refresh source freshness or execute again; conflicts return 409, stale new quotes return 422, bad config returns 400, missing auth 401/403. Research jobs return 202 and may later fail. The UI must display errors rather than infer success from a submitted request.


## v1.1 additions

See `V11_MARKET_DATA.md` for authenticated intelligence/configuration/snapshot routes and bridge synchronization routes. These are receive-only/research paths and do not widen any order or risk authority.

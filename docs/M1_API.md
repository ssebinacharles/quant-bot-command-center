# Milestone 1 API contracts

All `/api/alpha` routes require the existing bearer session. Bridge routes require `x-snail-bridge-token`. The new routes grant no execution permission.

## Capture aligned evidence

`POST /api/alpha/intelligence/aligned/`

```json
{"symbol":"EURUSD"}
```

Optional fields: `as_of_ms`, `knowledge_sequence`, `required_timeframes`, `required_features`. The cutoff must be between active-configuration creation and server time. The sequence cannot exceed observations available by the cutoff. Omitted requirements default to every configured timeframe and `ema_200`, `ema_50`, `rsi_14`, `atr_14`, `adx_14`. Explicit requirements must be nonempty and unique; required frames must be configured. Unknown required feature names produce blocked evidence, never approval.

Response: `id`, `snapshot`, `broker_execution_authorized:false`. The snapshot includes version, symbol, common cutoff/knowledge sequence, full frame snapshots, required readiness, abstention reasons, directional evidence counts, explicit contradictions, higher/lower context and uncertainty. `READY` only means its declared required evidence exists; it is not a signal, risk approval or authorization.

`GET /api/alpha/intelligence/aligned/?symbol=EURUSD` returns up to 50 records with IDs, cutoff, sequence and engine/input/result hashes. It is a recent history view, not an unbounded export. `GET /api/alpha/intelligence/aligned/{id}/replay` reevaluates frozen full inputs and compares both hashes and serialized result. It returns HTTP 409 if the recorded engine differs. Preserve the cumulative release to replay older engine versions.

Existing `GET /api/alpha/intelligence/` now includes `alignment_version` and the latest saved `aligned_snapshots` per active market. Its `current` flag checks the engine and latest expected bars of required frames against the current status cutoff. A saved snapshot's readiness always describes its own recorded cutoff. Old-generation records stay queryable by the aligned history/replay routes.

## Synchronization state

`POST /api/bridge/intelligence/batch` retains existing fields and accepts optional `purpose:"RECOVERY"` or `"TAIL"`. Legacy requests infer recovery when the requested range covers the current cursor. Responses distinguish:

| Field | Meaning |
|---|---|
| `status:"RECORDED"` | The transaction committed. It does not assert complete requested coverage or history recovery. |
| `batch_complete` | No reported source error and every expected scheduled candle in this request's range is committed. Previously committed duplicates count as coverage. |
| `batch_error`, `missing_requested` | This request's failure evidence, including partially populated ranges. |
| `next_open`, `recovery_complete` | Contiguous committed recovery cursor and whether it is beyond the latest closed grid interval. |
| `recovery_error`, `recovery_failures`, `recovery_retry_after_ms` | Persistent recovery-specific evidence, retained across successful tail batches. |
| `last_error` | Current batch error or retained unresolved recovery error for operator visibility. |

`GET /api/bridge/intelligence/plan` adds `not_before_ms` to requests and recovery retry evidence per lane. Deadlines use server time from `as_of_ms`; a restarted worker can honor them without assuming its wall clock matches the server. Retry delay is 2, 4, 8, 16, 32 then at most 60 seconds. A fully covered bounded recovery chunk can legitimately leave later chunks pending. TAIL plans continue during deferred historical recovery when there is a distinct latest interval.

Python's local transport/fetch backoff is keyed by configuration, symbol, timeframe and purpose using a monotonic clock. `--once` reports failure for errors/deferred work; successful acceptance of one bounded batch does not certify complete historical recovery. Production MT5 conventions and calendars still require terminal acceptance tests.

## Feature metadata

Each feature map entry retains `value`, `unit`, `family` and adds `version`, `warmup_bars`, `available_bars`, `validity`, `required_inputs`, `calculated_at_ms`, `source_last_closed_open`. Values are finite or null. Validity is READY, WARMUP or UNAVAILABLE. Inputs and calculation cutoff are tied to the enclosing immutable snapshot and its frozen records. Older snapshot metadata can be absent when reading historical evidence; it is never retroactively recomputed as though previously known.

# v0.5 — Trustworthy evaluation foundation

Built cumulatively on the supplied forward-paper prototype. Shared bid/ask entry, ATR stop/target, commission, adverse slippage, financing and time-exit policy now drive forward paper and offline research. New paper setup accepts `execution_policy`; each position freezes its policy. Zero costs remain the explicit default and must be replaced with measured broker assumptions before research conclusions.

OHLC replay uses timestamp-wide opening/intrabar/closing phases and equal risk/margin quotas for simultaneous entries. Future/stale marks fail the run, missing spread is rejected, open positions are marked, and reported drawdown is sampled rather than an intrabar guarantee. OHLC latency must be zero; forward quotes enforce configured latency.

Economic losses can produce a negative simulated balance; they are no longer clipped. Old BAR_REPLAY accounts are paused/frozen on migration. Preserve them for historical reference and create a separate forward database. Never run an older binary against an upgraded database.

Fixed a supplied Rust test compilation error (`ApiError: Debug`), SQLite integer-zero/floating aggregation mismatch and frontend lint failures. Rust is now compiled in this build environment. All v0.5 checks are recorded in `validation/`; MQL5 compilation and actual broker sessions remain external gates.

The dashboard defaults to recorded data, not synthetic visuals. No broker order authority exists in this milestone.

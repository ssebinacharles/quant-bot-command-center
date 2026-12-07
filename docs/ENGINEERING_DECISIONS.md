# Engineering decisions

## 2026-11-13: preserve source and distinguish claims from evidence

The attached cumulative ZIP is the source baseline, SHA-256 `6ef3b4f21ce7da6b385b714d4fa4ea0ee2a3273220691edbc1157263b8db3f33`. Original `current/` was committed as `a4d194b`; historical version ZIPs remain byte-preserved. `SOURCE_INVENTORY.json` inventories all 177 baseline files. Previously recorded validation logs are retained and clearly distinct from fresh checks.

## Preserve execution boundaries

Milestone 1 extends receive-only intelligence. It does not authorize multi-timeframe strategy execution or alter global stops, reviewed recovery, account halts, broker calls or risk limits. A future strategy integration must explicitly consume validated aligned evidence while retaining every downstream interlock.

## Honest recovery state

Batch acceptance, requested-range coverage, contiguous historical recovery and feature freshness are separate facts. A nonempty partial response is not proof of complete recovery. A successful latest-bar request must not reset the retry schedule for an unresolved older gap. Retry state must be per configuration/market/frame/request purpose and must survive worker restarts through server evidence.

## Feature readiness and bounded evidence

Each feature records its own version, inputs, warmup, available bars, validity and cutoff. EMA200 requires at least 201 bars because the shared EMA function also computes a previous value; 60 bars cannot initialize it. Structural events without a confirmed pivot are unavailable, not fabricated zeros. Tick-volume features are explicitly broker tick counts, never exchange volume. All input windows remain bounded.

## Common decision cutoff

Aligned snapshots evaluate every configured native frame from the same cutoff and observation sequence. Required frames/features are explicit and fail closed. Optional frames may be incomplete without satisfying required evidence. Direction votes are deterministic diagnostics, not calibrated probabilities, and disagreement alone does not mechanically invalidate a setup. No synthetic data enters operational displays.

## Add migrations; preserve historical evidence

The existing 12 migrations are unchanged. New aligned evidence uses an additional migration and SQL immutability triggers. Replay uses frozen full inputs and matching engine fingerprints instead of rebuilding old decisions from subsequently repaired history.

## Container checks expose packaging defects

The original API image omitted the MT5 history worker from its copied engine-hash inputs. Copy the complete filtered source tree and pin Rust 1.99.1; select the toolchain explicitly for production compilation so development-only rustfmt/Clippy components are not downloaded by `rust-toolchain.toml`. Optional per-RUN CA secrets configure cargo and TLS trust without embedding session trust files. The slim builder and single source COPY reduce VFS disk duplication.

The frontend Docker context initially included host `node_modules`; add a local `.dockerignore`. The archive's files extract with restrictive permissions, which caused nginx's non-root runtime to reject its root-owned copied configuration. Assign copied nginx configuration and built assets to the nginx account. Validate container startup separately from image build success.

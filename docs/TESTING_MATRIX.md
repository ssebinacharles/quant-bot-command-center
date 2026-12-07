# Testing matrix

Only commands actually executed are evidence. New logs will be recorded under `validation/m1-*`; historical `v11-*` files describe the uploaded release.

| Gate | Command / scope | Fresh audit result |
|---|---|---|
| Python contracts/adapter/recovery | `python -m unittest discover -s tests -v` | 34 baseline tests passed |
| Frontend clean install | `npm ci --ignore-scripts --no-audit --no-fund` | Passed, lockfile retained |
| Frontend lint/build | `npm run lint`, `npm run build` | Both passed |
| Rust formatting | `cargo fmt --all -- --check` | Passed baseline |
| Rust workspace tests | `cargo test --locked --workspace` | 78 baseline tests passed |
| Rust lint/build | `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo build --locked --workspace` | Both passed baseline |
| Compiled HTTP integration | `python tools/http_smoke.py` on disposable synthetic database | 39 named baseline checks passed |

## v1.2 current validation

Rust: **92 passed** (30 API, 62 core). Python: **38 passed**. Compiled HTTP: **53 named checks passed**, plus individual endpoint/status assertions. Chromium: actual login, six-frame blocked/ready captures, immutable replay, evidence history, feature metadata and 390-pixel mobile layout pass, with no page exceptions or horizontal page overflow. All fixtures are synthetic and use disposable databases.

Formatting, Clippy with warnings denied, locked builds, ESLint and production frontend build are checked separately. A disk-capacity failure during the first final Clippy run was resolved by removing only task-generated caches; the final Clippy run passes. Initial Docker attempts also exposed disk capacity, toolchain-component proxy trust and non-root copied-file permissions; final container outcomes are recorded in `RELEASE_STATUS.md` rather than inferred from a successful compile.

Browser reproduction requires Playwright and Chromium outside the application's production dependencies: `SNAIL_CHROMIUM=/path/to/chromium node tools/browser_smoke.cjs`. Set `SNAIL_PLAYWRIGHT_MODULE` to the installed Playwright module path if it is not available through Node's module search. Build the backend and install frontend dependencies first. Screenshots under `validation/m1-browser-*-synthetic.png` show the test fixture, not genuine market performance.

## Milestone 1 required regression coverage

- Partial batch, missing prefix, duplicate response, transactional rollback and recovery completion are distinct.
- Recovery failure survives successful tail ingestion; retry schedule is per-purpose, bounded, restart-aware and clock-safe.
- Per-feature warmup boundaries, unavailable spread/pivots/zero tick-volume denominator and finite outputs.
- Confirmed swing highs/lows use two following completed bars and retain confirmation time.
- All six native frames share a cutoff and knowledge sequence; forming/future/late bars cannot change a frozen snapshot.
- Missing/stale required frame/feature blocks alignment; optional-frame absence and directional conflict stay explicit.
- Prefix/perturbation tests cover new features and aligned outputs.
- Real authenticated capture/list/replay contracts, immutable rows, identical hashes, late history repair and generation isolation.
- Full legacy interlock, loss, unknown-order, recovery and restart regressions remain mandatory.

## External acceptance remains required

Actual Windows MT5 worker, MQL5 compilation, demo order lifecycle and reconciliation need a configured demo terminal. Provider API behavior needs configured keys and bounded real requests. Docker/VPS, persistent soak/disk growth, forward paper evidence and security/performance qualification require their respective environments. No external test is inferred from mocks or synthetic HTTP fixtures.

# Release status — Snail AI v1.2.0

Verified on **13 November 2026**. This cumulative source checkpoint implements the supplied directive's **Milestones 0–1**. The complete autonomous platform remains unfinished; Milestones 2–10 are pending. `MILESTONE_1.md` describes behavior, files, migration, APIs, tests, limitations and the next milestone. The original v1.1.0 release record is preserved as `RELEASE_STATUS_V110.md`.

## Actual verification

| Check | Result | Evidence |
|---|---|---|
| Fresh uploaded baseline | 78 Rust tests, 34 Python tests, 39 named HTTP checks; format/lint/build and clean frontend installation passed | `validation/m0-*` |
| Current Rust workspace | **92 tests passed**, zero failed: 30 API + 62 core | `validation/m1-rust.txt` |
| Python adapter, worker, recovery and upgrade contracts | **38 tests passed**, zero failed | `validation/m1-python.txt` |
| Compiled API integration | **53 named checks passed**, plus endpoint/status assertions | `validation/m1-http.txt` |
| Formatting / Clippy | Passed; all targets, warnings denied | `validation/m1-fmt.txt`, `m1-clippy.txt` |
| Locked workspace build | Passed, Rust 1.99.1 | `validation/m1-build.txt` |
| Frontend lint / production build | Passed, Node 24.22.1; existing dependency versions retained | `validation/m1-frontend-lint.txt`, `m1-frontend-build.txt` |
| Actual Chromium UI | Login, required-gap abstention, repair, six-frame capture/replay/history and feature metadata passed; desktop and 390-pixel mobile layout, no page exceptions or page overflow | `validation/m1-browser.txt`, `m1-browser-*-synthetic.png` |
| Docker API / frontend images | Both built successfully from supplied source | `validation/m1-docker-api.txt`, `m1-docker-frontend.txt` |
| Running container pair | Non-root nginx serves React and public assets, proxies health/auth/API; API applies migration and stores/replays blocked aligned evidence | `validation/m1-docker-runtime.txt`, `m1-docker-results.json` |
| Native/container fingerprint parity | Passed; history worker and matching backend source are included | `validation/m1-native-engine.json`, `m1-docker-results.json` |
| Safety / execution / research preservation | **20 original modules byte-identical**; all 12 original migrations and third-party lock entries unchanged | `validation/m1-safety-preservation.json`; source comparison |

All market/account data used for checks is synthetic or mocked and stored in disposable fixture databases. Browser screenshots are synthetic test evidence. No actual MT5 connection, broker trade, external AI request, live market performance result or VPS deployment occurred.

## Implementation and safety boundary

Synchronization distinguishes committed batch coverage, complete historical recovery, feature freshness and retry state. Recovery cursor advancement only follows committed validated candles. Server retry evidence survives worker restarts; per-purpose local retries keep historical failures from stopping latest-bar collection or being hidden by successful tail responses.

Feature-specific warmup, EMA20/100/200 and slopes/separation, confirmed low/high structure evidence, rejection/wick measures and relative broker tick activity are integrated into the existing bounded native feature engine. Sixty bars can satisfy the original baseline while EMA200 correctly remains WARMUP. Tick counts remain labelled as tick activity.

Typed aligned snapshots evaluate configured native intervals at one cutoff and receive-sequence ceiling. Required missing/stale frames or unavailable features cause explicit abstention. Optional missing evidence and conflicting directions stay observable. New evidence is immutable; later repairs cannot rewrite earlier frozen inputs/results. Capture/list/replay use actual authenticated APIs and the existing React design.

Alignment remains research/advisory evidence. No new strategy can submit an order through it. The existing global stop, watchdog freshness, reviewed recovery, account halts, unknown-outcome blocks and deterministic risk/execution controls are preserved. Funded trading remains unavailable.

## Resolved verification failures

Initial concurrent container builds exhausted the small VFS workspace; the first final Clippy attempt also reported disk exhaustion. Only task-generated caches were cleared, and final checks pass. A slim pinned Rust builder and one filtered source copy reduce image-build duplication. A subsequent API build exposed development-toolchain component downloads using an untrusted proxy certificate; explicit production toolchain selection and optional per-RUN trust resolved it. The frontend's first runtime check found nginx could not read root-owned mode-0600 source files; ownership of copied configuration/assets is now assigned to nginx. A frontend `.dockerignore` also excludes host dependencies and build output. Failed attempt logs are retained where useful; final successful results are reported separately.

## Remaining acceptance gates

- Windows build, MQL5 compilation, actual MT5 history worker and broker-specific native bar/calendar/specification acceptance.
- Actual supervised demo fills, partial outcomes, fee reconciliation and controlled position-management acceptance on a configured terminal.
- Real OpenAI/Groq/Cerebras requests, provider failure policy, structured reviews, usage accounting and operational AI loops.
- Advanced regimes and session/event/cross-market context; eight independent strategies and registry/selector; portfolio allocation/correlation/stress; complete execution/position policy; governed research/adaptation and autonomy levels.
- Extended forward paper tests, operational soak/disk growth, backup/restore on production-scale data, security/performance qualification and VPS deployment.

The local container pair was exercised; this is not production Docker/VPS qualification or a broker-connected platform. Images remain local and are not published. The deliverable is source, not a Windows installer or precompiled trading executable.

## Reproduction and resume

Use Rust 1.99.1 and Node >=22.12. `tools/check.sh` or `tools/check.ps1` runs the baseline local suite. Browser checks additionally need Playwright and Chromium; run `node tools/browser_smoke.cjs` after builds/install. Build Docker images as `snail-ai-m1-api:local` and `snail-ai-m1-frontend:local`, then run `python tools/docker_smoke.py`. Environments using an inspecting proxy may pass `--secret id=proxy_ca,src=/path/to/trusted-ca-bundle` to each build; no session CA is embedded in image layers.

Apply the additive migration through normal API startup after taking a database backup and stopping prior processes. Historical source snapshots are preserved for audit/replay, not deployment rollback into an upgraded ledger. Snapshot equality is checked locally; cross-platform floating-point equivalence and source authenticity are not certified.

Resume at **Milestone 2**, using `IMPLEMENTATION_STATUS.md`, `ARCHITECTURE.md`, `ENGINEERING_DECISIONS.md`, `TESTING_MATRIX.md` and the unchanged master directive. Keep the repository buildable and preserve all execution gates. No later milestone is marked complete by this checkpoint.

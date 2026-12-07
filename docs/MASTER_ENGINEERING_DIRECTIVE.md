# SNAIL AI — MASTER ENGINEERING AND IMPLEMENTATION DIRECTIVE

## Project identity

**Project:** Snail AI
**Target:** Autonomous, Multi-Market Quantitative Intelligence Platform
**Implementation foundation:** Existing Snail AI Rust v1.1.0 codebase
**Primary language:** Rust
**Supporting languages:** Python, JavaScript/TypeScript, SQL
**Frontend:** Existing React command centre
**Market connectivity:** MetaTrader 5 through the existing MT5 integration
**AI providers:** OpenAI, Groq and Cerebras through independent provider adapters
**Deployment target:** Docker-compatible services and VPS deployment

---

# 1. YOUR ROLE

Act as the principal software architect, senior Rust engineer, quantitative researcher, algorithmic trading systems engineer, AI infrastructure engineer and frontend integration engineer responsible for completing Snail AI.

You are not being asked to create another architecture proposal, produce another conceptual specification or generate disconnected example modules.

You are being asked to inspect, improve, integrate, test and complete the existing Snail AI project.

Work directly inside the supplied repository.

Your responsibility is to turn the existing codebase into a cohesive, production-engineered autonomous, multi-market quantitative intelligence platform.

You must understand the existing implementation before modifying it.

Do not assume that a feature described in documentation already exists in the source code.

Do not claim that functionality is complete merely because an interface, struct, trait, API endpoint or frontend component exists.

A feature is complete only when its implementation is integrated, its behaviour is tested and its acceptance criteria are satisfied.

---

# 2. THE SYSTEM WE ARE BUILDING

Snail AI must become an autonomous quantitative intelligence platform capable of:

1. Observing multiple financial markets simultaneously.
2. Processing multiple native market timeframes.
3. Understanding market structure, momentum, volatility, liquidity and trading conditions.
4. Classifying market regimes using multiple independent sources of evidence.
5. Maintaining multiple independent quantitative strategies.
6. Determining which strategies are suitable for current market conditions.
7. Identifying, evaluating and ranking trading opportunities.
8. Managing aggregate portfolio exposure and capital allocation.
9. Applying strict deterministic risk controls.
10. Evaluating execution quality before and after orders.
11. Executing approved trading decisions through controlled broker interfaces.
12. Managing positions throughout their lifecycle.
13. Using AI agents for contextual analysis, adversarial review and research.
14. Learning from recorded trading and research evidence.
15. Testing strategy modifications before promotion.
16. Detecting performance deterioration and operational failures.
17. Reproducing historical decisions through deterministic replay.
18. Operating under explicit autonomy levels and strict supervision.
19. Providing a complete real-time operational and research dashboard.

The system should be selective.

It must never generate trades simply to remain active.

It must be able to conclude that no sufficiently attractive opportunity exists and abstain from trading.

The primary objective is not maximizing trade frequency. It is identifying statistically defensible opportunities while controlling downside risk and operational failure.

---

# 3. NON-NEGOTIABLE ENGINEERING RULES

## 3.1 Preserve the existing project

Before modifying anything:

- Inspect the complete repository.
- Identify the canonical Rust workspace and every crate.
- Inspect Cargo.toml and Cargo.lock.
- Inspect database migrations and schemas.
- Inspect the existing Python MT5 integration.
- Inspect API routes and request/response contracts.
- Inspect the React frontend.
- Inspect the existing safety architecture.
- Inspect the existing backtesting and research implementation.
- Inspect the current deployment configuration.
- Inspect all existing tests and release scripts.

Produce a source-grounded inventory of implemented, partial, missing and broken functionality.

Do not replace working modules unnecessarily.

Do not create a parallel implementation of functionality that already exists.

Preserve existing public interfaces where practical. Where a breaking change is necessary, update every dependent module and test.

## 3.2 Preserve the existing safety architecture

The v1.0.1 global autonomy interlock, supervisor-freshness checks, reviewed recovery mechanism, account halts and execution restrictions are foundational.

Do not remove, bypass, weaken or silently change them.

Every new trading pathway must respect the global autonomy interlock.

No strategy, AI agent, research process, API endpoint, background worker or frontend action may bypass deterministic risk and execution controls.

## 3.3 Fail safely

The following conditions must prevent new order submission:

- Global autonomy stop.
- Stale or missing supervisor evidence.
- Missing or invalid market data.
- Incomplete required timeframe alignment.
- Invalid feature values.
- Unresolved broker order state.
- Risk-engine failure.
- Invalid position sizing.
- Excessive spread or execution cost.
- Exceeded exposure or drawdown limits.
- Missing required AI approval where the configured policy requires it.
- Unavailable execution service.
- Database or reconciliation failure affecting trading safety.

The system must never convert an unknown condition into an automatic approval.

Do not force minimum lot sizes when calculated risk-based sizing is invalid.

Do not average down losing positions through uncontrolled position layering.

AI must never have authority to increase risk limits, clear a global stop, modify broker credentials or submit unrestricted broker orders.

## 3.4 Engineering quality

- Use typed Rust interfaces.
- Avoid unnecessary global mutable state.
- Use explicit error types.
- Use structured logging.
- Use transactional database operations where appropriate.
- Use deterministic identifiers and idempotency keys.
- Use versioned configuration and feature definitions.
- Add migrations rather than manually changing production databases.
- Avoid hard-coded secrets.
- Avoid silently swallowing errors.
- Avoid placeholder implementations presented as completed functionality.
- Avoid synthetic data in live operational views.
- Keep simulation data clearly labelled.
- Document architectural decisions.

## 3.5 Work incrementally

Do not attempt a massive rewrite.

Implement one coherent milestone at a time.

For every milestone:

1. Inspect the existing implementation.
2. Define the exact files and interfaces affected.
3. Implement the functionality.
4. Integrate it with the actual system.
5. Add unit tests.
6. Add integration tests.
7. Run formatting, linting and builds.
8. Run regression tests.
9. Inspect the resulting Git diff.
10. Update documentation and implementation status.

Do not stop after writing a plan when actual implementation is possible.

If a dependency, credential, broker terminal or external service is unavailable, complete all work that can be performed locally and clearly identify what remains externally dependent.

Never fabricate test results.

---

# 4. TARGET ARCHITECTURE

Implement and integrate the following logical processing pipeline:

MARKET DATA
→ DATA VALIDATION
→ FEATURE ENGINE
→ MULTI-TIMEFRAME ALIGNMENT
→ MARKET REGIME ENGINE
→ STRATEGY INTELLIGENCE
→ SIGNAL VALIDATION
→ AI REVIEW
→ PORTFOLIO INTELLIGENCE
→ RISK ENGINE
→ EXECUTION INTELLIGENCE
→ EXECUTION ENGINE
→ POSITION MANAGEMENT
→ BROKER RECONCILIATION
→ ANALYTICS
→ MODEL AND STRATEGY EVALUATION
→ CONTROLLED RESEARCH IMPROVEMENT

Every stage must have explicit inputs, outputs, validation rules, timestamps, version identifiers and failure behaviour.

The architecture should remain modular so that additional markets, brokers, strategies, AI providers and research models can be introduced without rewriting the entire system.

---

# 5. MULTI-MARKET DATA INTELLIGENCE

Develop a reliable market-data subsystem supporting multiple configured instruments simultaneously.

Initially preserve the existing MT5 integration.

Design the data contracts so additional providers can be supported later.

## 5.1 Market configuration

Each instrument must have a configuration containing:

- Internal instrument identifier.
- Broker symbol.
- Asset class.
- Base and quote currencies where applicable.
- Tick size.
- Point size.
- Contract size.
- Minimum volume.
- Maximum volume.
- Volume step.
- Trading sessions.
- Timezone and trading calendar.
- Supported order types.
- Commission and fee information where available.
- Broker-specific execution constraints.

Never assume that instruments with similar names have identical contract specifications.

## 5.2 Native timeframe support

Maintain native market data for:

- M1
- M5
- M15
- H1
- H4
- D1

Design the system so additional timeframes can be registered without rewriting feature calculations.

Each candle must include:

- Instrument.
- Timeframe.
- Open timestamp.
- Close timestamp or explicit candle-boundary definition.
- Open.
- High.
- Low.
- Close.
- Tick volume.
- Real volume where available.
- Broker-reported spread.
- Source identifier.
- Ingestion timestamp.
- Data-quality state.

## 5.3 Data integrity

Implement:

- Duplicate detection.
- Out-of-order event handling.
- Missing-candle detection.
- Historical recovery.
- Bounded backfill requests.
- Retry with exponential backoff.
- Conflict detection.
- Source validation.
- Clock and timezone validation.
- Candle-boundary verification.
- Data freshness monitoring.
- Per-market and per-timeframe recovery state.

Distinguish successful batch ingestion from completed historical recovery.

A partially accepted history batch must not be reported as a fully recovered market-data lane.

Recovery cursors must advance only when the corresponding data has been validated and committed.

## 5.4 Market-data storage

Keep immutable trading and audit evidence.

Introduce appropriate archival and retention policies for large historical datasets.

Monitor database growth.

Never delete decision snapshots or trading records merely to reduce storage requirements.

---

# 6. ADVANCED QUANTITATIVE FEATURE ENGINE

Build a versioned feature engine.

Every feature must have:

- Unique name.
- Version.
- Family.
- Units.
- Required inputs.
- Warmup requirement.
- Calculation timestamp.
- Validity state.
- Source snapshot.
- Deterministic implementation.

Do not calculate indicators using incomplete or future candles.

## 6.1 Trend features

Implement:

- EMA 5.
- EMA 15.
- EMA 20.
- EMA 50.
- EMA 100.
- EMA 200.
- EMA slopes.
- EMA separation.
- Trend persistence.
- Directional movement.
- ADX.
- Higher-high and higher-low sequences.
- Lower-high and lower-low sequences.

## 6.2 Momentum features

Implement:

- RSI.
- MACD.
- Rate of change.
- Momentum acceleration.
- Momentum divergence.
- Momentum exhaustion.
- Relative momentum across suitable instruments.

## 6.3 Volatility features

Implement:

- ATR.
- ATR percentage.
- Realized volatility.
- Rolling volatility.
- Volatility percentile.
- Range expansion.
- Volatility contraction.
- Volatility shock detection.
- Gap-risk estimates.

## 6.4 Market structure features

Implement:

- Confirmed swing highs.
- Confirmed swing lows.
- Support and resistance zones.
- Breakout detection.
- False-breakout detection.
- Breakout retests.
- Price rejection.
- Range boundaries.
- Structure breaks.
- Structure continuation.
- Distance from structural levels.

Pivot calculations must not use future bars to claim that a pivot was already known at the time.

Record when a pivot became confirmed.

## 6.5 Volume and microstructure features

Where supported by the underlying data, implement:

- Relative tick-volume anomalies.
- Volume acceleration.
- Tick arrival rate.
- Price velocity.
- Price acceleration.
- Bid/ask spread behaviour.
- Spread percentile.
- Spread expansion.
- Quote instability.
- Order-book imbalance when genuine depth data is available.
- Liquidity deterioration.
- Execution-quality indicators.

Clearly distinguish measured information from inferred proxies.

Do not label tick-volume-derived estimates as actual exchange-traded volume.

## 6.6 Additional features

Where data quality permits:

- VWAP and VWAP distance.
- Session-relative price position.
- Session volatility.
- Candle body-to-range ratio.
- Wick rejection.
- Range efficiency.
- Trend efficiency.
- Correlation and relative-strength features.

Use feature-specific warmup requirements.

An EMA200 must not be considered fully ready simply because a dataset contains 60 candles.

---

# 7. MULTI-TIMEFRAME INTELLIGENCE ENGINE

This is one of the most important missing components.

Create a unified, deterministic aligned market snapshot.

The engine must combine available timeframe evidence for the same instrument at a common decision cutoff.

For example:

- D1: broader market context.
- H4: structural trend.
- H1: intraday directional condition.
- M15: setup formation.
- M5: confirmation.
- M1: execution timing.

For each timeframe, record:

- Latest eligible completed candle.
- Feature snapshot.
- Regime assessment.
- Trend direction.
- Momentum state.
- Structure state.
- Volatility state.
- Data freshness.
- Readiness.
- Missing information.
- Conflicting evidence.

The engine must reject stale or incomplete required timeframes.

A candle from the future relative to the decision cutoff must never be included.

Do not require all timeframes to agree mechanically.

Instead, calculate:

- Directional agreement.
- Directional disagreement.
- Higher-timeframe context.
- Lower-timeframe confirmation.
- Setup quality.
- Evidence completeness.
- Confidence calibration.
- Reasons for abstention.

Create a versioned `AlignedMarketSnapshot` or equivalent typed structure.

Make it reproducible from stored data.

---

# 8. ADVANCED MARKET REGIME ENGINE

Extend the current deterministic classifier.

Required regimes:

- TREND_UP.
- TREND_DOWN.
- RANGE.
- BREAKOUT.
- REVERSAL.
- HIGH_VOLATILITY.
- LOW_VOLATILITY.
- BULL_CLIMAX.
- BEAR_CLIMAX.
- NEWS_RISK.
- TRANSITION.
- UNKNOWN.

Do not use RSI as the sole classification input.

Use multiple feature families:

- Trend.
- Momentum.
- Structure.
- Volatility.
- Volume.
- Execution conditions.
- Session context.
- Cross-timeframe alignment.

Return:

- Primary regime.
- Supporting evidence.
- Contradicting evidence.
- Feature values.
- Classification rule version.
- Confidence or uncertainty estimate.
- Data-quality status.
- Time of classification.

Do not present an uncalibrated score as a statistically meaningful probability.

Support regime transitions and persistence analysis.

---

# 9. INDEPENDENT STRATEGY INTELLIGENCE

Replace reliance on a single baseline trading strategy with a framework for multiple independent strategy families.

Preserve the existing baseline strategy as a reference model.

Implement the following research strategy families:

1. Trend continuation.
2. Trend pullback.
3. Breakout.
4. Breakout retest.
5. Mean reversion.
6. Range trading.
7. Momentum.
8. Volatility expansion.

Each strategy must have:

- Independent implementation.
- Strategy identifier.
- Version.
- Configuration schema.
- Required features.
- Required timeframes.
- Warmup requirements.
- Regime eligibility.
- Entry conditions.
- Invalidation conditions.
- Exit methodology.
- Risk characteristics.
- Signal evidence.
- Research performance history.

Create a strategy registry.

Do not statically hard-code every future strategy into one central evaluator.

The strategy registry should support adding a new strategy through a defined interface.

## 9.1 Strategy eligibility

A strategy can be eligible for evaluation without generating a trade.

For example:

- Strong trend: evaluate trend continuation and pullback.
- Range: evaluate range trading and mean reversion.
- Breakout regime: evaluate breakout and retest.
- High volatility: apply stricter execution and risk filters.
- Unknown or contradictory regime: abstain or restrict strategy evaluation.
- Major news uncertainty: apply configured event-risk restrictions.

## 9.2 Strategy selector

Implement a deterministic strategy-selection service.

It must consider:

- Current market regime.
- Multi-timeframe context.
- Feature completeness.
- Strategy eligibility.
- Historical regime-specific performance.
- Execution cost estimates.
- Portfolio exposure.
- Strategy correlation.
- Statistical uncertainty.

Do not select a strategy merely because it had the highest recent returns.

Record why every candidate was selected, rejected or deferred.

---

# 10. SIGNAL VALIDATION AND OPPORTUNITY RANKING

Every candidate signal must have a structured evidence record.

Include:

- Instrument.
- Strategy.
- Direction.
- Decision timestamp.
- Entry proposal.
- Invalidation level.
- Proposed stop.
- Proposed target.
- Reward-to-risk estimate.
- Expected holding period.
- Market regime.
- Multi-timeframe evidence.
- Feature evidence.
- Expected execution cost.
- Signal score.
- Uncertainty.
- Validation results.

Use a deterministic scoring framework initially.

Potential components:

- Trend agreement.
- Momentum.
- Structure.
- Regime suitability.
- Volatility suitability.
- Execution quality.
- Strategy-specific evidence.

Keep score components separately observable.

Do not allow a high aggregate score to bypass individual mandatory requirements.

Create a rejection-reason taxonomy.

Record rejected opportunities for future counterfactual analysis.

The system must be capable of ranking opportunities across instruments without automatically trading the highest-ranked opportunity.

---

# 11. PORTFOLIO INTELLIGENCE AND CAPITAL ALLOCATION

Build a portfolio-level intelligence engine.

It must understand the combined consequences of simultaneous trading opportunities.

## 11.1 Exposure

Monitor:

- Instrument exposure.
- Asset-class exposure.
- Currency exposure.
- Directional exposure.
- Strategy exposure.
- Correlated exposure.
- Aggregate open risk.
- Gross and net exposure.
- Margin utilization.
- Concentration.

## 11.2 Correlation

Implement rolling correlation estimates and correlation stability monitoring.

Where appropriate, add:

- Correlation matrices.
- Factor exposure.
- Cluster-based exposure analysis.
- Correlation breakdown alerts.

Do not treat historical correlation as permanent.

## 11.3 Capital allocation

Implement configurable portfolio allocation policies.

Evaluate:

- Risk contribution.
- Volatility targeting.
- Strategy quality.
- Strategy correlation.
- Current drawdown.
- Execution costs.
- Liquidity.
- Statistical uncertainty.

Support constrained risk budgeting.

Avoid automatically increasing allocation after short periods of strong returns.

## 11.4 Portfolio stress testing

Implement:

- Historical scenario stress.
- Volatility shocks.
- Correlation shocks.
- Gap scenarios.
- Expected Shortfall.
- Conditional Value at Risk.
- Portfolio Monte Carlo paths.

Every estimate must document its assumptions and limitations.

---

# 12. DETERMINISTIC RISK ENGINE

This engine has final authority over whether an order is permitted.

Implement configurable hard constraints:

- Risk per trade.
- Maximum open risk.
- Maximum daily loss.
- Maximum account drawdown.
- Maximum portfolio drawdown.
- Maximum concurrent positions.
- Maximum exposure per instrument.
- Maximum correlated exposure.
- Maximum margin utilization.
- Maximum leverage.
- Maximum spread.
- Maximum slippage.
- Volatility-based restrictions.
- Minimum available margin.
- Trading-session restrictions.
- Emergency kill switch.

Position sizing must use actual account and instrument specifications.

If a valid position size cannot be calculated, reject the trade.

Never force a minimum volume that exceeds the risk budget.

All risk decisions must produce explicit approval or rejection records.

AI cannot override this engine.

---

# 13. EXECUTION INTELLIGENCE AND MT5 INTEGRATION

Preserve the existing controlled MT5 execution architecture.

Do not introduce uncontrolled direct broker calls from strategies or AI services.

## 13.1 Execution state machine

Implement or complete a persistent order lifecycle:

SIGNAL_CREATED
→ VALIDATING
→ RISK_APPROVED
→ ORDER_INTENT_CREATED
→ ORDER_SUBMITTED
→ ORDER_ACCEPTED
→ PARTIALLY_FILLED
→ POSITION_OPEN
→ POSITION_MANAGED
→ EXIT_REQUESTED
→ POSITION_CLOSED
→ RECONCILED

Include explicit rejection, timeout, unknown outcome, cancellation and recovery states.

## 13.2 Reliability

Handle:

- Duplicate commands.
- Idempotency.
- Partial fills.
- Requotes.
- Rejected orders.
- Broker disconnects.
- Delayed acknowledgements.
- Unknown order-send outcomes.
- Stale quotes.
- Invalid volume.
- Insufficient margin.
- Symbol restrictions.
- Reconciliation mismatches.

Never blindly retry an order whose previous outcome is unknown.

## 13.3 Execution quality

Measure:

- Requested price.
- Actual fill price.
- Spread.
- Slippage.
- Commission.
- Execution latency.
- Rejection rate.
- Partial-fill rate.
- Post-fill price movement.

Estimate execution costs before order submission.

Reject opportunities whose expected edge is insufficient after realistic costs.

## 13.4 Position management

Implement controlled:

- Initial stop placement.
- Take-profit placement.
- Break-even movement.
- Trailing stops.
- Partial profit taking.
- Time-based exits.
- Regime-change exits.
- Momentum deterioration exits.
- Emergency exits.

Layering is permitted only under an explicitly validated favorable-position policy with fresh risk approval.

Do not average down losing positions.

## 13.5 Reconciliation

MT5 must remain the broker execution source of truth.

Regularly reconcile:

- Open positions.
- Pending orders.
- Closed trades.
- Partial fills.
- Realized PnL.
- Fees.
- Account equity.
- Margin.
- Stop and target levels.

Unknown or inconsistent execution state must block new orders until safely resolved.

Funded trading must remain disabled unless separately implemented, tested, authorized and explicitly enabled.

---

# 14. AI INTELLIGENCE ARCHITECTURE

AI is an advisory and research subsystem, not the final trading authority.

Build provider-independent interfaces.

## 14.1 Provider adapters

Implement:

- OpenAI provider.
- Groq provider.
- Cerebras provider.
- Mock provider for deterministic tests.

Use environment-based configuration.

Do not hard-code API keys.

Support:

- Request timeouts.
- Retries where safe.
- Rate limits.
- Token budgets.
- Usage accounting.
- Provider health.
- Model identifiers.
- Structured JSON output.
- Schema validation.
- Audit logging.

Never assume a provider response is correct merely because it is valid JSON.

## 14.2 Specialized agents

Create independent responsibilities:

### Market Analyst

Reviews market context, regime and structure.

### Signal Reviewer

Challenges quantitative strategy candidates.

### Risk Analyst

Identifies risks and contradictory evidence.

It cannot modify or override hard risk controls.

### Adversarial Reviewer

Investigates why a proposed trade could fail.

### Deep Research Analyst

Reviews historical performance and develops research hypotheses.

### Research Supervisor

Validates proposed strategy changes against the research process.

## 14.3 Fast and deep intelligence loops

The fast loop should:

- Receive a validated candidate.
- Retrieve relevant recorded evidence.
- Produce a structured review.
- Return agreement, disagreement or uncertainty.
- Record reasoning summaries and evidence references.

The deep loop should:

- Review accumulated performance.
- Investigate strategy weaknesses.
- Identify potential research improvements.
- Produce versioned candidate proposals.
- Submit candidates for testing.

The deep loop must never directly deploy new trading rules.

## 14.4 AI decision policy

Implement explicit policies.

For example:

- Quantitative BUY + AI SELL = HOLD or reject.
- Quantitative SELL + AI BUY = HOLD or reject.
- Risk rejection = reject regardless of AI opinion.
- AI unavailable = fail closed when AI approval is required.
- Missing market evidence = abstain.

Support a separately configured deterministic-only mode only after its own validation and explicit authorization.

## 14.5 Research memory

Persist:

- Historical market snapshots.
- Features.
- Strategy decisions.
- AI reviews.
- Rejection reasons.
- Actual trade outcomes.
- Research findings.
- Tested modifications.
- Rejected proposals.

Retrieve evidence by similarity and metadata.

Distinguish actual historical facts from model-generated interpretations.

Do not allow fabricated AI memories to become factual market history.

---

# 15. ADVANCED RESEARCH AND BACKTESTING LABORATORY

Build an integrated quantitative research environment.

## 15.1 Backtesting

Support:

- Multiple instruments.
- Multiple timeframes.
- Multiple strategies.
- Portfolio-level simulation.
- Realistic spreads.
- Slippage.
- Commission.
- Swap or financing costs where applicable.
- Execution latency assumptions.
- Partial fills where modelled.
- Position sizing.
- Margin constraints.
- Position management.
- Broker-specific contract specifications.

Avoid look-ahead bias and survivorship bias.

## 15.2 Validation

Implement:

- Chronological train/validation/test separation.
- Walk-forward validation.
- Nested walk-forward validation where appropriate.
- Purged and embargoed time-series validation.
- Parameter sensitivity analysis.
- Multiple-hypothesis testing controls.
- Probability of Backtest Overfitting analysis.
- Deflated Sharpe Ratio.
- Bootstrap confidence intervals.
- Monte Carlo trade-sequence simulations.
- Regime-specific performance evaluation.
- Strategy correlation analysis.

Preserve the existing prefix-invariance causality diagnostic and extend causality validation to every new feature and strategy.

## 15.3 Performance metrics

Calculate:

- Net profit.
- Return.
- Expectancy.
- Win rate.
- Average win.
- Average loss.
- Profit factor.
- Maximum drawdown.
- Sharpe ratio.
- Sortino ratio.
- Calmar ratio.
- Recovery factor.
- MAE.
- MFE.
- Holding duration.
- Trade frequency.
- Cost contribution.
- Regime-specific performance.
- Strategy-specific performance.

Never present simulated results as live trading results.

## 15.4 Counterfactual research

Store rejected opportunities and evaluate their subsequent market outcomes.

Determine whether a rejection filter:

- Prevented a losing trade.
- Excluded a profitable trade.
- Reduced portfolio risk.
- Increased opportunity cost.

Do not use hindsight to alter the original decision record.

---

# 16. CONTROLLED SELF-IMPROVEMENT

Build a governed strategy improvement process.

Implement:

- Research hypothesis creation.
- Candidate configuration generation.
- Experiment tracking.
- Dataset versioning.
- Feature versioning.
- Strategy versioning.
- Prompt versioning.
- Backtest comparison.
- Walk-forward evaluation.
- Paper evaluation.
- Champion/challenger testing.
- Promotion and rollback records.

A candidate strategy must pass defined acceptance criteria before promotion.

No AI agent may silently modify active trading parameters.

No research process may automatically increase risk limits.

Every model promotion must have a reproducible record.

---

# 17. MODEL AND STRATEGY HEALTH

Create a model-health subsystem monitoring:

- Feature distribution drift.
- Market-regime distribution drift.
- Strategy performance degradation.
- Execution-cost deterioration.
- Spread deterioration.
- Slippage changes.
- AI provider reliability.
- Signal-quality changes.
- Data freshness.
- Model calibration.
- Drawdown deterioration.

Trigger configurable alerts and protective restrictions.

Support automatic suspension of new entries when configured thresholds are breached.

Do not automatically close existing positions unless the relevant emergency or position-management policy explicitly requires it.

Record the reason for every suspension.

---

# 18. AUTONOMY SUPERVISOR

Expand the existing global autonomy interlock.

Support explicit operating levels:

LEVEL 0 — Market observation.

LEVEL 1 — Quantitative research and analysis.

LEVEL 2 — Signal generation and advisory operation.

LEVEL 3 — Forward paper trading.

LEVEL 4 — Shadow execution.

LEVEL 5 — Supervised MT5 demo execution.

LEVEL 6 — Bounded autonomous demo operation.

Funded operation must remain a separately authorized future capability.

Each level must have:

- Explicit permissions.
- Entry criteria.
- Exit criteria.
- Required health checks.
- Required validation evidence.
- Audit records.
- Recovery procedure.

The system must fail safely after:

- Process crashes.
- Unexpected restarts.
- Database recovery.
- Supervisor interruption.
- Broker disconnects.
- Unknown order outcomes.
- Clock anomalies.

A restart must never silently restore trading permissions.

---

# 19. DETERMINISTIC REPLAY AND EVENT JOURNAL

Implement an immutable event journal.

Record:

- Market data references.
- Feature snapshots.
- Regime decisions.
- Strategy candidates.
- AI assessments.
- Risk approvals.
- Order intents.
- Broker responses.
- Position changes.
- Reconciliation results.
- Recovery events.
- Operator actions.

Implement deterministic replay.

Given the same input evidence, engine versions and configuration, the system should reproduce the same deterministic outputs.

Record engine fingerprints and configuration hashes.

Ensure later history recovery cannot silently rewrite historical decision evidence.

---

# 20. COMPLETE REACT COMMAND CENTRE

Preserve and improve the existing React frontend.

Do not replace the current design with a generic dashboard template.

The dashboard must display real API-backed information.

Simulation mode must be clearly labelled.

Never display invented PnL or market information as live data.

Build or complete the following sections:

## 20.1 Command overview

- System status.
- Global autonomy state.
- Active markets.
- Market-data health.
- MT5 connectivity.
- AI provider health.
- Execution health.
- Current account balance and equity.
- Portfolio drawdown.
- Open risk.
- Active positions.
- Daily performance.

## 20.2 Market intelligence

- Multi-market watchlist.
- Multi-timeframe alignment matrix.
- Trend and momentum.
- Volatility.
- Structure.
- Market regimes.
- Session context.
- Spread and execution quality.
- Data freshness.

## 20.3 Strategy laboratory

- Strategy registry.
- Eligible strategies.
- Generated candidates.
- Rejected signals.
- Strategy performance.
- Regime-specific results.
- Champion/challenger comparisons.
- Research experiments.

## 20.4 Portfolio and risk

- Exposure.
- Correlation.
- Capital allocation.
- Margin.
- Open risk.
- Drawdown.
- Stress scenarios.
- Risk-limit state.

## 20.5 Execution centre

- Order lifecycle.
- Pending commands.
- Broker acknowledgements.
- Partial fills.
- Slippage.
- Execution latency.
- Reconciliation status.
- Unknown order states.

## 20.6 AI research centre

- Provider health.
- Agent activity.
- Quantitative versus AI decisions.
- Adversarial reviews.
- Research hypotheses.
- Candidate improvements.
- Research memory.
- Provider costs and latency.

## 20.7 System observability

- Service health.
- Worker health.
- Data synchronization.
- Database health.
- Supervisor health.
- Feature readiness.
- Drift alerts.
- Error logs.
- Recovery events.

## 20.8 Operational controls

Implement secured, audited controls for:

- Pause new entries.
- Resume under explicit recovery conditions.
- Trigger global stop.
- Inspect rejected opportunities.
- Inspect unresolved orders.
- Inspect system health.
- Change permitted operating level.

Require explicit confirmation for dangerous actions.

Never expose unrestricted broker command execution through the frontend.

## 20.9 Dashboard engineering

- Typed API contracts.
- Loading states.
- Empty states.
- Error states.
- Stale-data indicators.
- WebSocket or efficient polling updates.
- Responsive layout.
- Accessible controls.
- Proper component separation.
- No synthetic values in live mode.

---

# 21. API AND DATABASE ARCHITECTURE

Keep a consistent typed API contract across Rust, Python and React.

Document every endpoint.

Implement:

- Authentication.
- Role-based authorization.
- Request validation.
- Rate limiting where appropriate.
- Idempotency for operational commands.
- Pagination.
- Filtering.
- Structured errors.
- Audit records.
- Health endpoints.
- Versioned schemas.

Use database migrations.

Keep historical trading and research evidence reproducible.

Avoid unnecessary duplication between market snapshots, features and strategy decisions.

Define transaction boundaries carefully for order state transitions and safety controls.

---

# 22. SECURITY AND OPERATIONS

Implement:

- Environment-based secrets.
- Credential rotation procedures.
- Least-privilege service permissions.
- Secure API authentication.
- TLS configuration.
- Audit logs.
- Database backups.
- Backup restoration tests.
- Health monitoring.
- Resource monitoring.
- Service restart policies.
- Structured logs.
- Operational alerts.

Do not commit API keys, broker passwords or database credentials.

Review Docker configuration and ensure services run with appropriate privileges.

Create VPS deployment documentation.

The architecture must support a controlled deployment without requiring a full rewrite.

Document which components require Windows and an actual MT5 terminal.

Do not assume a Linux VPS can directly run every Windows-specific MT5 component.

Keep the MT5 connectivity boundary explicit.

---

# 23. TESTING REQUIREMENTS

Testing must cover more than successful trading scenarios.

## 23.1 Unit tests

Test:

- Indicators.
- Feature warmup.
- Candle alignment.
- Market regimes.
- Structure detection.
- Strategy rules.
- Strategy eligibility.
- Signal scoring.
- Position sizing.
- Portfolio constraints.
- AI schema validation.
- Execution state transitions.

## 23.2 Integration tests

Test:

- Market ingestion to feature calculation.
- Feature calculation to aligned snapshot.
- Snapshot to strategy evaluation.
- Strategy evaluation to signal validation.
- AI review to decision policy.
- Risk approval to order intent.
- Order intent to simulated execution.
- Execution to reconciliation.
- Research records to dashboard.

## 23.3 Safety tests

Simulate:

- Global stop.
- Stale supervisor.
- Process restart.
- Database failure.
- Missing timeframe.
- Invalid market data.
- Duplicate signal.
- Duplicate order.
- AI timeout.
- Provider outage.
- Broker disconnect.
- Unknown order outcome.
- Partial fill.
- High spread.
- Excessive slippage.
- Insufficient margin.
- Daily drawdown breach.
- Portfolio exposure breach.
- Clock anomaly.

## 23.4 Quantitative tests

Test:

- Look-ahead bias.
- Future candle leakage.
- Incorrect higher-timeframe alignment.
- Warmup contamination.
- Survivorship bias where relevant.
- Unrealistic fills.
- Missing trading costs.
- Overfitting.
- Regime instability.
- Parameter sensitivity.

## 23.5 Recovery tests

Test:

- Restart during data synchronization.
- Restart during order submission.
- Restart during partial fill.
- Restart during position management.
- Restore from database backup.
- Recovery from an unknown broker state.
- Recovery after global stop.

---

# 24. IMPLEMENTATION ROADMAP

Implement the platform in the following sequence.

Do not skip ahead when a milestone's core acceptance criteria remain unsatisfied.

## MILESTONE 0 — Repository audit and baseline

- Inspect the complete existing source.
- Identify all current functionality.
- Verify existing tests.
- Verify build and lint status.
- Identify technical debt and integration problems.
- Preserve the v1.1.0 baseline.
- Fix release-blocking regressions.

Deliverable: verified source inventory and reproducible baseline.

## MILESTONE 1 —  Market intelligence hardening

- Fix partial history synchronization reporting.
- Correct recovery cursor and backoff handling.
- Add feature-specific warmup requirements.
- Expand feature readiness.
- Add missing structural features.
- Add relative tick-volume analysis.
- Improve feature versioning.
- Improve deterministic replay.
- Implement unified aligned multi-timeframe snapshots.
- Add comprehensive multi-timeframe causality tests.

Deliverable: reliable, reproducible multi-timeframe intelligence foundation.

## MILESTONE 2 —  Advanced market understanding

- Expand market regimes.
- Add market structure intelligence.
- Add session context.
- Add microstructure features where supported.
- Add economic-event context interfaces.
- Add cross-market relationship analysis.
- Add uncertainty and abstention handling.

Deliverable: coherent market-state intelligence.

## MILESTONE 3 — Strategy intelligence

- Implement the strategy registry.
- Preserve baseline strategy.
- Implement independent strategy families.
- Add regime eligibility.
- Add strategy selector.
- Add opportunity ranking.
- Add rejection evidence.
- Integrate strategies with research jobs.

Deliverable: independently evaluated, multi-strategy research engine.

## MILESTONE 4 —  Portfolio intelligence

- Correlation analysis.
- Portfolio exposure.
- Risk budgeting.
- Capital allocation.
- Aggregate risk limits.
- Portfolio stress testing.
- Portfolio-level opportunity selection.

Deliverable: portfolio-aware decision architecture.

## MILESTONE 5 —  Execution intelligence

- Complete execution state machine.
- Add execution-cost estimation.
- Improve order reliability.
- Complete position management.
- Strengthen reconciliation.
- Add broker-specific execution analytics.

Deliverable: reliable controlled execution pathway.

## MILESTONE 6 —  AI intelligence

- Implement provider adapters.
- Implement fast reviewer.
- Implement deep researcher.
- Implement adversarial reviewer.
- Add persistent research memory.
- Add structured decision contracts.
- Add usage and cost tracking.
- Integrate AI with existing quantitative decisions.

Deliverable: operational, auditable AI research and review architecture.

## MILESTONE 7 —  Research and adaptation

- Advanced backtesting.
- Nested walk-forward validation.
- Multiple-testing controls.
- Monte Carlo portfolio analysis.
- Strategy drift.
- Feature drift.
- Champion/challenger.
- Controlled candidate promotion.
- Counterfactual research.

Deliverable: governed continuous-improvement system.

## MILESTONE 8 — Autonomous operations

- Autonomy levels.
- Supervisor hardening.
- Event replay.
- Recovery automation.
- Fault injection.
- System observability.
- Disaster recovery.
- Secured operational controls.

Deliverable: resilient supervised autonomous demo platform.

## MILESTONE 9 —  Integrated frontend and deployment

- Complete all dashboard sections.
- Integrate every real API contract.
- Eliminate false live-data presentation.
- Complete Docker configuration.
- Complete VPS deployment configuration.
- Add monitoring and backup procedures.
- Complete system documentation.

Deliverable: integrated operational platform.

## MILESTONE 10 —  System integration and release qualification

- Full end-to-end regression.
- Full data-to-decision replay.
- Multi-market forward paper testing.
- Strategy-specific validation.
- Portfolio risk testing.
- MT5 demo acceptance.
- Extended unattended operation.
- Security review.
- Performance and reliability review.

Deliverable: a fully integrated platform that has passed defined engineering acceptance gates.

Do not claim profitable performance without sufficient forward evidence.

---

# 25. ACCEPTANCE CRITERIA

The platform must not be declared complete merely because it compiles.

The following conditions must be satisfied.

### Market intelligence

- Multiple instruments can be processed concurrently.
- All six supported native timeframes work.
- Historical recovery is reliable.
- Timeframe alignment is deterministic.
- Feature warmup is correct.
- Regime evidence is reproducible.

### Strategy intelligence

- Multiple independent strategies exist.
- Each has independent configuration and versioning.
- Strategy eligibility is regime-aware.
- Candidate opportunities are ranked and explained.
- Abstention works correctly.

### Portfolio intelligence

- Correlated exposure is calculated.
- Capital allocation respects constraints.
- Aggregate risk is enforced.
- Portfolio stress analysis works.

### Risk and execution

- Every order passes deterministic risk validation.
- Global autonomy protection cannot be bypassed.
- Unknown order outcomes block unsafe retries.
- Position management is tested.
- Broker reconciliation is reliable.

### AI

- Provider adapters work independently.
- Structured responses are validated.
- AI failures follow configured fail-safe policies.
- AI cannot override risk controls.
- Research proposals require validation before promotion.

### Research

- Backtesting includes realistic costs.
- Walk-forward testing works.
- Causality tests cover all new components.
- Performance metrics are reproducible.
- Research records are versioned.

### Operations

- Restart recovery works.
- Fault-injection tests pass.
- The autonomy supervisor works.
- Operational controls are secured.
- Logs and audit records are complete.

### Frontend

- All operational panels use actual backend data.
- Live and simulated data are unmistakably distinguished.
- Errors and stale data are visible.
- Controls perform real authorized actions.
- No major dashboard section is merely decorative.

### Deployment

- Builds are reproducible.
- Docker services start correctly.
- Environment configuration is documented.
- Database migration and restoration are tested.
- VPS deployment procedures are documented.

---

# 26. REQUIRED WORKING METHOD FOR CODEX

Use the following rules throughout the implementation.

1. Work in the existing repository.
2. Do not create a separate replacement project.
3. Do not regenerate the project from the specification.
4. Inspect actual source before editing.
5. Preserve working functionality.
6. Preserve the v1.0.1 safety architecture.
7. Do not remove tests to make builds pass.
8. Do not weaken tests to hide failures.
9. Do not use mock data to satisfy live-system acceptance criteria.
10. Do not mark unimplemented interfaces as complete.
11. Do not silently skip integration.
12. Do not leave critical modules as TODO placeholders.
13. Do not introduce unnecessary dependencies.
14. Keep Rust as the primary intelligence and trading-system implementation language.
15. Keep Python responsible for the existing MT5 integration and supporting tasks where appropriate.
16. Keep React responsible for the operational dashboard.
17. Ensure database migrations are backward-conscious and tested.
18. Keep AI provider implementations replaceable.
19. Keep all external credentials outside source control.
20. Keep a clear record of every modified file.

If an existing implementation conflicts with this specification, explain the conflict, identify the safest migration path and implement the correction without destroying valid historical evidence.

If a feature requires an external service or real broker terminal that is unavailable, finish the local implementation and tests, then document the exact external acceptance test still required.

Do not invent a successful external test.

---

# 27. FIRST ACTION — BEGIN IMPLEMENTATION

Start with Milestone 0.

Inspect the repository in full.

Then create or update these engineering documents:

- `docs/IMPLEMENTATION_STATUS.md`
- `docs/ARCHITECTURE.md`
- `docs/ENGINEERING_DECISIONS.md`
- `docs/TESTING_MATRIX.md`
- `docs/RELEASE_STATUS.md`

The implementation status must classify each target capability as:

- IMPLEMENTED AND VERIFIED.
- IMPLEMENTED BUT NOT FULLY VERIFIED.
- PARTIALLY IMPLEMENTED.
- NOT IMPLEMENTED.
- BLOCKED BY EXTERNAL DEPENDENCY.

After the audit, begin Milestone 1 implementation.

Do not stop after presenting the audit.

Work through the actual code changes, tests and integration.

When a milestone is completed, provide:

1. What was implemented.
2. Why the changes were necessary.
3. Files created.
4. Files modified.
5. Database migrations.
6. API changes.
7. Tests added.
8. Commands executed.
9. Actual test results.
10. Known limitations.
11. Remaining work.
12. The next milestone.

Keep the repository buildable throughout the process.

If the work exceeds the current session or context window, preserve progress in the engineering documents and leave the repository in a coherent, testable state so development can resume without repeating completed work.

---

# FINAL OBJECTIVE

Build Snail AI into an autonomous, multi-market quantitative intelligence platform.

It must be able to observe markets, understand market conditions, evaluate independent strategies, select opportunities, manage portfolio-wide risk, execute permitted decisions, monitor its own performance, learn from recorded evidence and improve through controlled research.

It must be selective, reproducible, secure, resilient and explainable.

The goal is not a visually impressive dashboard attached to a basic trading bot.

The goal is a complete quantitative intelligence and execution system in which the market data, mathematical models, strategies, AI agents, portfolio controls, execution services, research laboratory, database, API and dashboard operate as one coherent platform.

**Build the actual system. Preserve the existing foundation. Implement every capability in the correct order. Test every integration. Never confuse planned functionality with working functionality.**

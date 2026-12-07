# Snail AI — Master Target Specification

**Document type:** Product, system architecture and implementation specification  
**Specification version:** 2.1  
**Target system:** Snail AI — Autonomous, Multi-Market Quantitative Intelligence Platform  
**Current implementation baseline:** Snail AI v1.1.0 (multi-timeframe data/intelligence foundation, supervised paper trading and restricted MT5 demo pathway)  
**Status:** Target specification — proposed capabilities are not claims that they already exist  
**Primary implementation language:** Rust  
**Current broker integration:** MetaTrader 5 (MT5), through restricted adapters  
**Last revised:** 13 November 2026 (v1.1 implementation addendum)

---

**Revision note:** Version 2.1 preserves sections 1–28 and the historical baseline, adds the eight profitability/risk/demand requirements and a bounded-autonomy contract in sections 29–35, and distinguishes the v1.0.1 safety patch from future capabilities. See the delivered release status for validation evidence.

## Document purpose

This document is the single master target specification for the future Snail AI platform. It consolidates the existing v1.0 target specification, the v1.0 implementation-gap review and the additional capabilities proposed for advanced market intelligence, multi-strategy selection, portfolio construction, execution intelligence, AI research, controlled adaptation and autonomous operations.

It is intended to guide implementation, testing, review and release decisions. It must be updated when a material architectural or operating decision changes.

### Status language

Every capability in this document is one of the following:

- **EXISTS — v1.1:** bounded six-timeframe contracts/recovery, versioned feature/regime evidence, model interface and point-in-time replay/dashboard; see section 36 and release status.
- **EXISTS — v1.0.1:** implemented hardening in section 29, verified in local fixture tests; external acceptance remains separate.
- **EXISTS — v1.0:** observed in the delivered v1.0 source or release evidence.
- **PARTIAL — v1.0:** a foundation exists, but the target behaviour is incomplete or disconnected.
- **TARGET:** required future functionality; not represented as implemented.
- **OPTIONAL / LATER:** a possible extension that must not block the core platform.
- **UNVERIFIED:** source code or configuration exists, but actual end-to-end operation has not been demonstrated.

A documented feature, adapter, API route, UI panel or test definition is not proof of successful production operation. Release claims must be tied to executed tests and recorded evidence.

---

# 1. Product vision

## 1.1 Product definition

**Snail AI is an autonomous, multi-market quantitative intelligence platform that continuously observes configured financial markets, interprets their conditions through reproducible quantitative models, evaluates opportunities through independent strategy systems, allocates portfolio risk, and manages approved trading decisions through controlled execution and reconciliation.**

The platform combines deterministic quantitative analysis, statistical research, artificial intelligence, portfolio risk management, broker connectivity and operational supervision.

Its purpose is not to maximize the number of trades or to predict every price movement. Its purpose is to identify a limited set of opportunities where the available evidence, expected return, execution conditions and portfolio risk satisfy explicit requirements. Abstaining from trading is a valid and often correct outcome.

The system should continuously evaluate its own data quality, strategy performance, execution quality and operational health. It may propose improvements using accumulated evidence, but changes to active strategies, risk limits, account permissions and execution mandates must follow explicit validation and governance procedures.

## 1.2 Core objectives

1. Analyse multiple configured instruments concurrently.
2. Understand market conditions across multiple timeframes.
3. Build a reproducible, point-in-time representation of market features and regimes.
4. Run independent strategy models with distinct rules, identities and performance histories.
5. Select only opportunities that satisfy signal, execution, portfolio and risk requirements.
6. Use AI as a bounded contextual reviewer and research assistant, never as an unrestricted broker operator.
7. Simulate and evaluate strategies using realistic costs and out-of-sample evidence.
8. Manage paper and permitted demo positions through durable state machines.
9. Reconcile internal records with broker-reported orders, deals, positions, fees and account state.
10. Detect deteriorating data, strategy, model, execution and infrastructure health.
11. Support controlled, evidence-led adaptation without self-modification of critical controls.
12. Provide a command centre where every important value and decision can be traced to its source.

## 1.3 Measures of success

Success is not defined by a target win rate or a guaranteed return. It is assessed through:

- Reproducibility of historical decisions.
- Correctness and freshness of market data.
- Strategy performance after realistic costs and out-of-sample testing.
- Risk-adjusted performance and drawdown behaviour.
- Stability across instruments, regimes and time periods.
- Execution quality compared with expected fills.
- Correctness of portfolio exposure and account reconciliation.
- Low rates of duplicate, missing or ambiguous execution events.
- Successful recovery from service, terminal, network and database failures.
- Clear explanations for trades, abstentions, rejections and halts.
- Ability to stop new risk-taking when evidence or system health is inadequate.

No metric on its own establishes that a strategy is safe or profitable.

---

# 2. Scope and system boundaries

## 2.1 Initial supported environment

The initial target is a Rust-native platform connected to one configured MT5 broker account, initially using a dedicated demo account. The platform should support a configurable universe of instruments and timeframes, rather than being designed around one symbol or one trading strategy.

The initial timeframe set should be configurable. A reasonable first implementation set is M1, M5, M15, H1, H4 and D1, subject to available broker history and the user's research requirements. Higher-timeframe features must use only completed bars when the strategy is defined as closed-bar based.

The exact instruments, broker server, account currency, symbol specifications, timeframes, session definitions, risk limits and AI providers remain configuration decisions. They must not be silently hard-coded as universal assumptions.

## 2.2 In scope

- Broker market-data ingestion.
- Historical market-data loading and repair.
- Multi-symbol and multi-timeframe processing.
- Feature calculation and versioning.
- Market regime and structure analysis.
- Multiple independent quantitative strategies.
- Signal validation and portfolio selection.
- Deterministic risk management.
- AI advisory and research orchestration.
- Research, backtesting, walk-forward and Monte Carlo analysis.
- Forward paper trading.
- Shadow execution and broker comparison.
- Restricted MT5 demo execution.
- Position management for explicitly supported order and account modes.
- Broker reconciliation and accounting.
- Operations, monitoring, recovery and audit.
- React command-centre interface.
- Deployment, backup, security and disaster recovery.

## 2.3 Out of scope unless separately approved

The following must not be assumed to be included merely because the platform is described as autonomous:

- Guaranteed or promised profitability.
- Unrestricted self-modifying strategies.
- AI-controlled broker credentials or unrestricted order submission.
- Automatic increases to risk limits or leverage.
- Funded/live trading without a separate authorization and acceptance process.
- High-frequency trading or exchange co-location.
- Reliable order-book or institutional flow analysis where the data source does not provide it.
- Multi-broker smart order routing.
- Options, futures, equities, cryptoassets or other asset classes without explicit adapters, contract models and validation.
- Tax, legal, regulatory or investment-advice functionality.

---

# 3. Architectural principles

## 3.1 Separation of responsibilities

The platform must preserve these boundaries:

1. **Market data** reports what the broker or external source observed.
2. **Feature and intelligence services** transform point-in-time data into reproducible evidence.
3. **Strategy services** create candidates or abstentions; they do not submit orders.
4. **AI services** provide bounded advisory and research outputs; they do not control execution or risk limits.
5. **Portfolio services** select and size permitted opportunities within capital and exposure constraints.
6. **Risk services** apply deterministic hard constraints independently of AI recommendations.
7. **Execution services** turn approved intents into broker actions using durable state and idempotency.
8. **Broker reconciliation** confirms what actually happened using broker-reported evidence.
9. **Research and governance** evaluate changes and control promotion into active configurations.
10. **Operations supervision** controls allowed operating modes, halts, recovery and system health.

## 3.2 Deterministic authority

The quantitative engine, portfolio engine and risk service must produce reproducible results from frozen inputs and versioned configuration. AI output may add context, identify contradictions or recommend abstention, but cannot bypass deterministic gates.

The final decision must be one of:

- `APPROVE_CANDIDATE` — candidate passed all required validations; this is not yet broker submission.
- `REJECT_CANDIDATE` — candidate failed one or more requirements.
- `ABSTAIN` — evidence is insufficient, contradictory or uncertain.
- `PAUSE_SYSTEM` — an operational or risk condition prevents new exposure.

An approved candidate must still pass the current portfolio and risk checks immediately before order submission.

## 3.3 Fail-closed defaults

Unknown or stale critical inputs must not silently pass. Examples include:

- Unknown account mode.
- Unknown broker symbol specification.
- Missing stop distance or invalid contract size.
- Stale quote or incomplete candle history.
- Unknown current positions or account equity.
- Unresolved broker command outcome.
- Failed mandatory AI review under a policy that requires it.
- Unavailable risk state or corrupted loss anchors.
- Failed reconciliation where exposure is uncertain.

The default outcome is to block new exposure until the condition is resolved or an explicitly configured, tested operating policy allows a restricted mode.

## 3.4 No look-ahead and point-in-time integrity

Every feature, regime, candidate and AI evidence package must use only information available at its decision timestamp. Higher-timeframe bars may not be used before their close when the strategy depends on completed bars. External economic data must preserve publication and availability timestamps, not merely the event's nominal date.

Historical replay must be able to reconstruct the inputs and configuration that were available at the time. Corrections to historical data must not silently rewrite prior frozen decisions.

## 3.5 Explainability and abstention

Every candidate, rejection, abstention, pause and execution event must record machine-readable reason codes and human-readable explanations. A low trade count is not a defect by itself. No-trade periods must remain visible and measurable.

---

# 4. High-level system architecture

## 4.1 Logical processing pipeline

```text
BROKER / EXTERNAL DATA SOURCES
            |
            v
CONNECTIVITY & MARKET-DATA ADAPTERS
            |
            v
DATA VALIDATION, NORMALIZATION & REPAIR
            |
            v
CANONICAL MARKET DATA STORE
            |
            v
FEATURE ENGINE & FEATURE REGISTRY
            |
            v
MARKET STRUCTURE / REGIME / CONTEXT ENGINES
            |
            v
INDEPENDENT STRATEGY ENGINES
            |
            v
SIGNAL VALIDATION & AI ADVISORY (BOUNDED)
            |
            v
PORTFOLIO SELECTION & CAPITAL ALLOCATION
            |
            v
DETERMINISTIC RISK AUTHORITY
            |
            v
EXECUTION PLANNER & DURABLE ORDER INTENT
            |
            v
PAPER / SHADOW / MT5 DEMO BROKER ADAPTER
            |
            v
POSITION MANAGEMENT & BROKER RECONCILIATION
            |
            v
ACCOUNTING, PERFORMANCE & EVENT JOURNAL
            |
            +----------------------+
            |                      |
            v                      v
RESEARCH & MODEL HEALTH     OPERATIONS SUPERVISOR
            |                      |
            v                      v
TESTED PROPOSALS / REVIEW   HALT / RECOVERY / ALERTING
            |                      |
            +----------+-----------+
                       |
                       v
             COMMAND-CENTRE DASHBOARD
```

## 4.2 Main software components

The current Rust workspace should remain the primary implementation base. Do not perform another language rewrite solely to add capabilities.

### `snail-core` — deterministic domain logic

**EXISTS — v1.0:** Rust crate with market, indicators, strategy, risk, execution, backtest, research and governance foundations.

**TARGET:** extend it with stable domain types and pure/testable calculations for:

- Market and quote normalization.
- Multi-timeframe bars and feature snapshots.
- Market structure and regime classification.
- Independent strategy interfaces.
- Signal and portfolio evaluation.
- Risk calculations and invariants.
- Execution economics and order lifecycle types.
- Position management rules.
- Research statistics and evaluation.
- Governance and release qualification.

The core must not depend on HTTP, browser UI, provider SDKs or direct broker network calls.

### `snail-api` — application and orchestration layer

**EXISTS — v1.0:** Axum API, SQLite persistence, authentication, paper, research, broker and operations services.

**TARGET:** orchestrate durable jobs and transactions, expose versioned APIs, enforce identity and authorization, store evidence, manage state machines and publish dashboard events.

Critical trading transactions must not wait indefinitely for AI or external research APIs. AI and deep research jobs should run asynchronously with bounded deadlines and durable job state.

### `snail-backtest` — replay and research command line

**EXISTS — v1.0:** replay/research CLI foundations.

**TARGET:** support reproducible data ingestion, multi-strategy replay, cost models, walk-forward experiments, statistical evaluation, portfolio simulation and machine-readable research manifests.

### MT5 adapters

**EXISTS — v1.0:** MQL5 market-data bridges and a Python demo adapter with restricted execution controls.

**TARGET:** retain an adapter boundary so the Rust domain system does not depend on MT5 implementation details. The adapter must transmit broker-reported data and execute only durable, authorized intents. It must report order, deal, position, account and error evidence back to the Rust platform.

### Frontend command centre

**EXISTS — v1.0:** React dashboard and Operations interface.

**TARGET:** expose real persisted market, decision, AI, research, portfolio, execution and operational information. Synthetic data must remain isolated and explicitly labeled as simulation.

---

# 5. Market-data and connectivity platform

## 5.1 Data classes

The platform should support the following data classes, subject to source availability:

1. **OHLCV/bar data:** open, high, low, close, tick volume or reported volume, spread and bar timestamp.
2. **Bid/ask quotes:** bid, ask, quote timestamp, source sequence where available and receipt timestamp.
3. **Tick data:** individual quote/price updates when the broker adapter can supply them reliably.
4. **Broker metadata:** tick size, tick value, contract size, digits, volume minimum/maximum/step, stops level, freeze level, trading hours, execution mode, margin characteristics and currency information.
5. **Account telemetry:** balance, equity, margin, free margin, margin level, account currency, leverage and account mode.
6. **Order and position telemetry:** pending orders, accepted orders, positions, deals, partial fills, close events, fees, swaps and broker identifiers.
7. **Economic and macro data:** calendar events, actual/forecast/previous values, publication time, source and revision history where available.
8. **Cross-market reference data:** related instrument prices and benchmark series needed by approved context models.

The platform must distinguish source-provided information from derived estimates. It must not label tick volume as exchange-traded volume or a broker quote feed as a complete consolidated market feed.

## 5.2 Instrument universe manager

Create a configurable instrument registry containing:

- Canonical internal instrument ID.
- Broker-specific symbol name.
- Asset class and quote/base currency where applicable.
- Contract and tick specifications.
- Allowed timeframes.
- Trading-session calendar.
- Minimum data history and warmup requirements.
- Strategy eligibility.
- Risk group and concentration group.
- Enabled/disabled state and reason.

Instrument names and broker specifications must not be inferred from display labels.

## 5.3 Multi-timeframe ingestion

**PARTIAL — v1.0:** multi-symbol and paper accounting foundations exist; candle validation currently restricts the feed contract to M1.

**TARGET:** ingest and maintain supported timeframes, initially configurable around M1, M5, M15, H1, H4 and D1.

Requirements:

- Every bar has a UTC event timestamp, source identity and receipt timestamp.
- Bars are aligned to the broker/session calendar.
- A bar is marked complete only after its close is confirmed.
- Higher-timeframe bars must not be constructed from future data.
- Missing intervals, duplicates, conflicting duplicates and out-of-order bars have explicit handling.
- Historical warmup must meet each feature/strategy's declared minimum.
- Readiness is tracked per instrument and timeframe.
- A stale but recently updated instrument must not be considered ready if its history has gaps.
- Historical repair must not create unintended live decisions.
- Restart and reconnect must recover the last contiguous data position.

## 5.4 Data quality and recovery

Implement a data-quality state for every instrument/timeframe:

- `UNINITIALIZED`
- `WARMING_UP`
- `READY`
- `STALE`
- `GAP_DETECTED`
- `CONFLICTING_DATA`
- `SOURCE_UNAVAILABLE`
- `DISABLED`

Record at least:

- Last source event time.
- Last receipt time.
- Last completed bar.
- Last contiguous bar.
- Contiguous bar count.
- Latest gap interval.
- Duplicate and conflict counts.
- Feed age and latency estimate.
- Source reconnect state.
- Feature readiness.

A market is trade-eligible only when all data requirements for its strategy and timeframe are satisfied.

## 5.5 Timestamp and session correctness

All internal event timestamps must be stored in UTC. Broker-server time, local machine time and UTC must never be conflated. Each adapter must declare its time conversion and daylight-saving behaviour. Tests must cover session boundaries, daylight-saving transitions, weekend gaps, holidays and broker-specific candle boundaries.

## 5.6 Macro/event data

**TARGET:** add an external event-data adapter for scheduled economic events and approved macro reference data.

Every record must include provider/source, event ID, country/currency, importance classification, scheduled publication time, actual publication time if known, retrieval time, revision information and source reliability state.

If event data is stale, unavailable or ambiguous, the system must not invent a calendar state. Strategies may abstain or apply a configured conservative event-risk policy.

---

# 6. Feature store and quantitative intelligence

## 6.1 Feature registry

Create a versioned feature registry. Every feature definition must specify:

- Unique feature ID and version.
- Formula or implementation reference.
- Input symbols and timeframes.
- Warmup requirement.
- Timestamp semantics.
- Missing-data behaviour.
- Valid range and quality flags.
- Whether the feature is causal at the decision timestamp.
- Unit and normalization method.
- Tests and known limitations.

Feature snapshots must be immutable once used by a frozen decision. A feature calculation change requires a new version and a research comparison.

## 6.2 Feature families

### Trend features

- EMA 5, 15, 20, 50, 100 and 200 where appropriate.
- Moving-average slope and curvature.
- Price distance from moving averages in ATR units.
- Fast/slow alignment.
- Multi-timeframe trend alignment.
- Trend persistence and directional efficiency.

### Momentum features

- RSI and configurable lookbacks.
- MACD and signal/histogram behaviour.
- Rate of change.
- Momentum acceleration/deceleration.
- Divergence candidates with explicit confirmation delay.
- Momentum exhaustion measures.

### Volatility features

- ATR and ATR percentage.
- Realized volatility over multiple windows.
- Volatility percentile and regime transition.
- Range expansion/contraction.
- Gap and shock measures.
- Volatility-of-volatility where useful.

### Price-structure features

- Confirmed swing highs and lows.
- Higher-high/higher-low and lower-high/lower-low sequences.
- Support/resistance zones with age and strength evidence.
- Breakouts, failed breakouts and retests.
- Range boundaries and compression.
- Distance to recent structure in ATR units.
- Structural invalidation levels.

Swing and structure calculations must disclose confirmation delay and cannot retroactively use an unconfirmed future pivot.

### Volume and activity features

- Tick-volume relative to rolling history.
- Activity acceleration.
- Unusual-volume flags.
- Volume/price relationship where source semantics support it.

Do not call a broker's tick volume centralized traded volume unless the source explicitly provides that meaning.

### Execution-quality features

- Current and rolling spread.
- Spread relative to ATR and expected target.
- Quote age and quote update rate.
- Short-term price velocity and range.
- Estimated slippage and execution-cost distribution.
- Broker-specific historical rejection and fill quality.

### Context features

- Session and market-open classification.
- Day-of-week and time-of-day context.
- Economic event proximity and uncertainty.
- VWAP distance where the data supports a defensible calculation.
- Cross-market returns, volatility and relationships.

## 6.3 Feature quality

Every feature snapshot should include readiness and quality flags. An unavailable or invalid value must be represented as missing with a reason, not replaced by a plausible-looking zero.

Feature calculations must be tested against reference datasets and deterministic replay. Historical and forward calculations must agree at the same event boundary.

---

# 7. Market structure, regime and context engines

## 7.1 Market structure engine

**TARGET:** produce explicit, versioned structural observations rather than relying only on indicator thresholds.

It should assess:

- Trend structure and swing sequence.
- Range boundaries and compression.
- Breakout quality and follow-through.
- Failed breakout and retest behaviour.
- Support/resistance proximity.
- Structural invalidation.
- Exhaustion and reversal evidence.

Every structural event must include its detection timestamp, confirmation status, supporting bars/features and invalidation condition.

## 7.2 Market regime engine

**PARTIAL — v1.0:** basic trend/range/transition labels exist.

**TARGET:** classify and describe regimes such as:

- `TREND_UP`
- `TREND_DOWN`
- `RANGE`
- `BREAKOUT`
- `BREAKOUT_RETEST`
- `REVERSAL`
- `HIGH_VOLATILITY`
- `LOW_VOLATILITY`
- `VOLATILITY_EXPANSION`
- `VOLATILITY_CONTRACTION`
- `BULL_CLIMAX`
- `BEAR_CLIMAX`
- `NEWS_RISK`
- `UNKNOWN`

The regime output should include evidence, feature values, model/version, detection time, transition information and an uncertainty measure. If probabilities are displayed, they must be statistically calibrated and validated; otherwise display a score or classification without calling it a probability.

Regime classification must be evaluated for stability, delay, false transitions and out-of-sample usefulness. `UNKNOWN` is a valid output.

## 7.3 Cross-market context engine

**TARGET:** calculate configurable relationships among related instruments and benchmark series.

Capabilities:

- Rolling and regime-conditioned correlation.
- Relative strength and weakness.
- Co-movement and divergence.
- Volatility transmission indicators.
- Currency/factor exposure relationships.
- Correlation stability and breakdown alerts.

Correlation is not causation and must not be treated as a fixed relationship. Estimates must carry window, timestamp, sample count and uncertainty information.

## 7.4 Economic context engine

**TARGET:** evaluate upcoming and released economic events, policy announcements and approved macro reference data.

It should:

- Identify event proximity.
- Preserve actual publication timestamps.
- Distinguish scheduled from confirmed/released events.
- Flag event-data uncertainty.
- Apply strategy-specific event restrictions.
- Store the exact external evidence used by each decision.

The engine must not generate unsupported narratives about why a market moved.

---

# 8. Strategy intelligence platform

## 8.1 Strategy interface

**PARTIAL — v1.0:** one baseline EMA-crossover strategy exists; parameter variants are not independent strategy families.

**TARGET:** implement a common strategy contract. Each strategy must declare:

- Strategy ID and semantic version.
- Configuration schema and fingerprint.
- Supported instruments and asset classes.
- Required timeframes and features.
- Warmup and data-quality requirements.
- Eligible regimes and exclusions.
- Entry conditions and confirmation rules.
- Exit and invalidation logic.
- Expected holding horizon.
- Candidate risk characteristics.
- Reason codes and diagnostic evidence.
- Research qualification status.

A strategy returns a structured candidate, abstention or rejection. It never directly creates a broker command.

## 8.2 Initial strategy families to research

These are candidate research families, not claims of proven profitability:

1. Trend continuation.
2. Trend pullback.
3. Breakout.
4. Breakout retest.
5. Range trading.
6. Mean reversion.
7. Momentum continuation.
8. Volatility expansion.
9. Session-specific behaviour models where supported by evidence.
10. Cross-market relative-value or divergence models where data and execution support them.

Each strategy must be researched independently before combination into a portfolio.

## 8.3 Strategy selector

The strategy selector evaluates market regime, feature readiness, instrument eligibility, strategy qualification, execution conditions and current portfolio state.

It may:

- Enable a strategy for evaluation.
- Exclude a strategy because its regime or data requirements are not met.
- Resolve duplicate or conflicting candidates.
- Select among multiple candidates under portfolio constraints.
- Abstain when no candidate has sufficient evidence.

A strategy must not be enabled merely because another strategy is inactive or the system has not traded for a long time.

## 8.4 Signal candidate schema

A candidate should contain at least:

- Candidate ID and idempotency key.
- Instrument and direction.
- Strategy ID, version and configuration fingerprint.
- Signal timestamp and expiry.
- Feature snapshot ID/hash.
- Regime snapshot ID/hash.
- Entry condition and proposed order type.
- Invalidation condition.
- Stop and target proposal, including method and source.
- Expected holding horizon.
- Gross and estimated net reward/risk.
- Expected spread/slippage/commission assumptions.
- Candidate score and score definition.
- Evidence references.
- Reasons and uncertainty flags.

A rule-based score is not a win probability. Probabilities may only be exposed after calibration and independent validation.

## 8.5 Signal validation

Validation must check:

- Data readiness and freshness.
- Strategy qualification and active status.
- Regime suitability.
- Candidate expiry.
- Duplicate signal prevention.
- Entry and invalidation validity.
- Spread and execution quality.
- News/event restrictions.
- Portfolio overlap and concentration.
- Risk budget availability.
- Conflicting strategy outputs.

A failed or unavailable critical check must cause rejection or abstention.

## 8.6 Counterfactual and abstention research

**TARGET:** persist rejected and abstained candidates with reason codes. Later research may compare their subsequent price paths with the system's decision, using only causally valid execution assumptions.

The objective is to determine whether a filter protects the portfolio or unnecessarily excludes useful opportunities. Counterfactual analysis must not assume fills that could not realistically have occurred.

---

# 9. AI intelligence and agent orchestration

## 9.1 Operating principles

AI is an advisory and research capability. It does not own broker credentials, submit orders, change account identity, alter hard risk limits, erase loss history or activate its own proposals.

AI requests must be asynchronous, bounded, logged and reproducible. The critical trading transaction must not block indefinitely on an external AI provider.

## 9.2 Agent roles

### Fast market-context analyst

Reviews a frozen market and feature snapshot. It identifies relevant context, uncertainty and potential contradictions. It does not originate executable orders.

### Opportunity reviewer

Reviews a structured quant candidate and returns a constrained assessment such as `SUPPORT`, `CONCERN`, `ABSTAIN` or `INSUFFICIENT_EVIDENCE`, with references to supplied evidence.

### Adversarial reviewer

Attempts to identify reasons a candidate may fail:

- Extended move or late entry.
- False breakout risk.
- Conflicting timeframe evidence.
- Poor spread or liquidity.
- Nearby economic event.
- Structural invalidation.
- Historical failure analogues.

It is not a separate voting authority. Its purpose is to surface risks for deterministic evaluation.

### Risk observer

Explains potential portfolio, concentration, event and operational risks. It cannot approve or override the deterministic risk service.

### Deep research analyst

Reviews aggregated paper/demo outcomes, strategy diagnostics, model drift and research evidence. It proposes bounded, testable hypotheses rather than editing active rules.

### Research-memory service

Retrieves relevant prior market snapshots, decisions, outcomes, experiments and approved findings. Retrieved records must retain source IDs, dates, versions and confidence/quality status.

## 9.3 Provider abstraction

**PARTIAL — v1.0:** provider adapter functions for OpenAI, Groq and Cerebras exist but are not connected to an operational workflow.

**TARGET:** maintain provider-neutral interfaces with:

- Provider and model identifier.
- Prompt/template version.
- Schema version.
- Request and response hashes.
- Input evidence IDs.
- Request deadline and cancellation.
- Token/usage and cost information where supplied.
- Latency, retry and error records.
- Configurable per-agent budget and rate limits.
- Mock provider for tests.

Provider availability must be distinguished from provider configuration. A configured key does not prove a working provider.

## 9.4 AI output contract

AI output must be machine-validated against a strict schema. It should contain:

- Agent role.
- Assessment status.
- Evidence references from the supplied package.
- Concerns and contradictions.
- Missing information.
- Suggested abstention reason where applicable.
- Confidence description only if defined and calibrated; otherwise qualitative uncertainty.
- Model/provider/prompt metadata.

The system must reject malformed, expired, unsupported or evidence-free claims. AI-generated facts must not be treated as verified market data.

## 9.5 AI failure policy

The operating policy must explicitly declare whether AI review is mandatory or optional for a given strategy/mandate.

- If mandatory review is unavailable, expired or invalid, abstain.
- If optional review is unavailable, deterministic-only continuation is permitted only when a separately validated and explicitly enabled policy authorizes it.
- AI disagreement must be recorded and resolved by the configured policy; it must not be silently converted into approval.
- AI output cannot override data, portfolio, risk or execution rejection.

## 9.6 Deep research workflow

The deep researcher may propose hypotheses such as:

- Change a bounded strategy parameter range.
- Add or remove a feature from a candidate model.
- Restrict a strategy to a tested regime.
- Modify an exit hypothesis.
- Investigate a recurring execution problem.
- Test whether an abstention filter is overly restrictive.

It cannot assert that a hypothesis is profitable. The research evaluator must independently reproduce results from approved data and configuration.

## 9.7 Proposal lifecycle

```text
OBSERVATION
   -> HYPOTHESIS_DRAFT
   -> CANDIDATE_CREATED
   -> RESEARCH_QUEUED
   -> EVALUATED
   -> QUALIFIED or REJECTED
   -> HUMAN_REVIEW
   -> APPROVED or DECLINED
   -> STAGED / SHADOW
   -> ACTIVE (authorized release only)
   -> MONITORED
   -> ROLLED_BACK or RETIRED
```

Every transition must preserve proposer, reviewer, approver, timestamps, evidence, reason, exact configuration fingerprint and previous/next versions. No LLM may approve or activate its own proposal.

---

# 10. Portfolio intelligence and capital allocation

## 10.1 Portfolio state

The portfolio engine must use broker-verified account and position state for broker modes, and internally reconciled state for paper mode.

It must know:

- Balance, equity and free margin.
- Used margin and margin level.
- Open positions and pending orders.
- Realized and unrealized PnL.
- Risk to stop for each position.
- Exposure by instrument, currency, asset class, strategy and regime.
- Aggregate gross/net exposure where meaningful.
- Current and reserved risk.
- Account currency and conversion rates required for valuation.

Unknown or inconsistent account state blocks new exposure.

## 10.2 Correlation and concentration

**PARTIAL — v1.0:** configured risk groups and aggregate paper-risk controls exist. These must not be represented as a full correlation model.

**TARGET:** calculate rolling and regime-conditioned relationships with sample counts, uncertainty and stability checks. Provide:

- Pairwise correlation monitoring.
- Cluster and common-factor exposure estimates.
- Currency and asset-group concentration.
- Correlation breakdown alerts.
- Stress scenarios where correlations move toward adverse values.

Do not rely on a single historical correlation estimate as a permanent property.

## 10.3 Capital allocation

The portfolio allocator should select and size eligible candidates under constraints. Candidate methods include:

- Volatility targeting.
- Constrained risk budgeting.
- Maximum exposure and concentration constraints.
- Strategy allocation caps.
- Correlation-aware position limits.
- Robust or uncertainty-penalized allocation.

More complex optimizers must be justified by out-of-sample improvement and stability. A simple, well-tested constrained allocator is preferable to an unstable optimizer.

## 10.4 Portfolio constraints

Support configurable limits for:

- Risk per trade.
- Aggregate open risk.
- Daily, weekly and account drawdown.
- Maximum concurrent positions.
- Per-instrument and per-group exposure.
- Currency and asset-class concentration.
- Margin and leverage.
- Strategy allocation.
- Event and volatility conditions.
- Execution-quality thresholds.

Exact numerical limits must be configured for the account and mandate, not invented as universal defaults in source code.

---

# 11. Deterministic risk authority

## 11.1 Risk gates

The risk service is the final authority on whether a new order intent is permitted. It must independently verify:

- Account mode and identity.
- Current broker/account state.
- Valid symbol specification.
- Valid price, lot size and tick conversion.
- Stop distance and risk calculation.
- Available margin.
- Aggregate and reserved exposure.
- Daily/weekly/account loss state.
- Drawdown and kill-switch state.
- Portfolio and concentration constraints.
- Data and quote freshness.
- Execution-quality and event restrictions.

## 11.2 Position sizing

Position sizing must use broker-specific tick size, tick value, contract size, volume step, minimum and maximum volume, account currency conversion and current price. It must never force a minimum lot when that lot exceeds the allowed risk budget.

Rounding must be conservative and tested against broker rules. All calculations must include input provenance and the resulting estimated monetary risk.

## 11.3 Loss controls

Persistent daily and weekly loss anchors must survive service restarts. Recovery cannot reset, erase or silently modify them. Reset or mandate changes require an explicit authorized process and audit record.

## 11.4 Kill switches

Support:

- Global new-entry halt.
- Per-account halt.
- Per-symbol halt.
- Per-strategy halt.
- Per-broker halt.
- Emergency halt on data, risk, reconciliation or operational failure.

The default kill-switch action is to stop new exposure. Closing or modifying existing broker positions is a separate, explicitly supported action and must not be assumed to happen automatically.

---

# 12. Execution intelligence and broker integration

## 12.1 Execution modes

The system must distinguish:

1. `BACKTEST` — historical simulated execution.
2. `PAPER` — forward simulation from live market data.
3. `SHADOW` — generate and compare order intents without sending them.
4. `DEMO` — restricted broker execution on a verified demo account.
5. `LIVE` — not enabled by this specification; requires a separate authorization and acceptance specification.

The active mode must be visible in every decision and command. Mode transitions are audited and permission-controlled.

## 12.2 Execution intelligence

**TARGET:** assess expected execution quality before creating a broker command.

Inputs may include:

- Bid/ask and spread.
- Quote age and update rate.
- Expected market impact where measurable.
- Historical slippage by instrument/session/order type.
- Broker latency and rejection rates.
- Stops/freeze levels and execution mode.
- Volatility and event conditions.

Outputs include expected cost range, execution-quality state and a rejection/abstention reason where execution economics invalidate the candidate.

## 12.3 Durable execution state machine

Use a state machine with explicit transitions, for example:

```text
CANDIDATE_CREATED
 -> VALIDATED
 -> PORTFOLIO_SELECTED
 -> RISK_APPROVED
 -> ORDER_INTENT_PERSISTED
 -> SUBMISSION_PENDING
 -> BROKER_ACCEPTED / BROKER_REJECTED / OUTCOME_UNKNOWN
 -> PARTIALLY_FILLED / FILLED
 -> POSITION_OPEN
 -> POSITION_MANAGED
 -> EXIT_REQUESTED
 -> PARTIALLY_CLOSED / CLOSED
 -> RECONCILED
```

Exceptional states must include cancellation, expiry, timeout, disconnect, ambiguous result and manual intervention.

## 12.4 Idempotency and no blind resends

- Persist the order intent and unique client command ID before submission.
- Use broker-supported idempotency identifiers where available.
- Never blindly resend an order when the previous result is uncertain.
- Query broker orders, deals and positions to resolve uncertainty.
- Persist every attempt and response.
- Handle duplicate and out-of-order events.
- Reconcile partial fills cumulatively.

## 12.5 Supported execution capability registry

Each broker adapter must declare its supported:

- Order types.
- Fill policies.
- Execution modes.
- Partial-fill behaviour.
- Modify/cancel behaviour.
- Stop/target rules.
- Netting or hedging account modes.
- Position identification semantics.
- Commission, swap and fee reporting.

Unsupported modes must be rejected explicitly, not approximated silently.

## 12.6 Position management

**PARTIAL — v1.0:** paper exits and broker-native SL/TP foundations exist. Advanced dynamic demo management is not implied.

**TARGET:** add explicitly researched and tested rules for:

- Initial stop and target placement.
- Break-even movement.
- Trailing stops.
- Partial profit-taking.
- Time-based exits.
- Regime-change exits.
- Momentum-failure exits.
- Maximum holding duration.
- Emergency exit requests.

Every rule must have an account-mode compatibility definition and failure handling. The broker's actual protection state must be verified after a modification request.

## 12.7 Reconciliation

Broker records are the source of truth for broker execution. Reconciliation must compare:

- Internal order intents.
- Broker orders.
- Deals and partial fills.
- Open positions.
- Close transactions.
- Commissions, swaps and fees.
- Account balance/equity changes.

Unmatched records produce an incident and may block new exposure. Internal state must not be marked closed merely because a close request was sent.

---

# 13. Research, backtesting and statistical validation

## 13.1 Research principles

Every research result must be reproducible from:

- Dataset ID and provenance.
- Dataset time range and hash.
- Instrument/timeframe selection.
- Feature versions.
- Strategy and parameter versions.
- Execution-cost model.
- Risk and portfolio settings.
- Software/build identifier.
- Random seeds and statistical assumptions.

Imported reports are unverified until independently reproduced from approved data and code.

## 13.2 Backtesting

**EXISTS — v1.0:** chronological replay, modeled costs, rolling train/test folds, final holdout and research qualification gates exist in some form.

**TARGET:** support:

- Multiple instruments and timeframes.
- Distinct strategies and combined portfolios.
- Bid/ask-aware entry and exit modelling.
- Variable spread.
- Commission, swap and financing.
- Slippage and latency distributions.
- Partial fills and rejected orders.
- Broker-specific volume and price constraints.
- Position-management logic.
- Margin and currency conversion.
- Gap and stop execution assumptions.
- Realistic session and market closure behaviour.

Backtests must state which effects are modelled, approximated or omitted.

## 13.3 Validation methodology

Support:

- Chronological train/validation/test splits.
- Rolling or anchored walk-forward tests.
- Untouched final holdout.
- Purging and embargo where overlapping labels/trades can leak information.
- Nested model/parameter selection where needed.
- Multiple-testing and selection-bias controls.
- Parameter sensitivity and stability surfaces.
- Cross-instrument and cross-regime validation.
- Execution-cost stress.
- Minimum independent sample and trading-day rules.

The final holdout must not be repeatedly reused to select candidates.

## 13.4 Statistical measures

Report, where applicable:

- Net expectancy per trade and per unit risk.
- Profit factor.
- Win/loss rate and average win/loss.
- Maximum drawdown and duration.
- Sharpe and Sortino ratios with methodology disclosed.
- Return distribution and tail metrics.
- Expected Shortfall / Conditional VaR.
- MAE and MFE.
- Consecutive wins/losses.
- Exposure and turnover.
- Performance by instrument, strategy, regime, session and direction.
- Cost contribution and execution shortfall.
- Confidence intervals and sample counts.

No single statistic should qualify a strategy on its own.

## 13.5 Monte Carlo and stress testing

**PARTIAL — v1.0:** day-cluster bootstrap uncertainty for mean R exists. A full portfolio/equity-path Monte Carlo system remains a target.

Implement reproducible simulations with recorded seeds and explicit assumptions. Include:

- Block/day-cluster bootstrap to preserve some temporal dependence.
- Trade-sequence resampling with limitations disclosed.
- Portfolio-equity path simulation.
- Spread/slippage/commission shocks.
- Volatility and gap shocks.
- Correlation stress and breakdown scenarios.
- Losing-streak and drawdown distributions.
- Capital-survival estimates under declared assumptions.

A Monte Carlo result is a conditional simulation, not a forecast or guarantee.

## 13.6 Advanced research safeguards

Where sample size and methodology justify them, add:

- Probability of Backtest Overfitting analysis.
- Deflated Sharpe Ratio.
- Multiple-hypothesis correction.
- Selection-bias and experiment-count reporting.
- Stability under neighbouring parameter values.
- Robustness across brokers, sessions and market regimes.

These methods must be implemented with documented assumptions and tests; adding their names to a dashboard is not sufficient.

## 13.7 Performance attribution

Every result should be decomposable by:

- Instrument.
- Strategy and version.
- Regime.
- Timeframe.
- Session and time of day.
- Direction.
- Execution type.
- AI review status.
- Entry/exit reason.
- Cost component.

---

# 14. Paper trading, shadow mode and forward validation

## 14.1 Forward paper engine

**EXISTS — v1.0:** quote-based forward paper engine and accounting foundations exist.

**TARGET:** make the paper engine a first-class execution environment using the same candidate, portfolio, risk, order intent, position management and event records as demo mode wherever practical.

It must model bid/ask side correctly, spread, commission, slippage, financing, margin and supported fill assumptions. It must distinguish observed quote fills from modeled fills.

## 14.2 Shadow mode

Shadow mode creates the same order intents that demo execution would use but does not send them to the broker. It records intended price, subsequent market path and hypothetical execution outcomes.

Shadow mode is useful for integration and execution-policy comparisons, but it is not equivalent to real fills.

## 14.3 Forward validation gates

Before demo promotion, require configurable evidence for:

- Sufficient duration and independent trading days.
- Sufficient number of trades for the strategy's horizon.
- Stable risk and drawdown behaviour.
- Acceptable execution-cost sensitivity.
- No material data-quality failures.
- No unresolved paper accounting discrepancies.
- Reproducible research evidence.

Thresholds must be established for each mandate; no universal trade count or performance threshold is assumed here.

---

# 15. Model, strategy and system health

## 15.1 Health engine

**TARGET:** continuously assess whether the platform's data, features, strategies, AI services, execution and operations remain within expected behaviour.

Monitor:

- Market-data freshness and gaps.
- Feature distribution changes.
- Regime distribution changes.
- Strategy signal frequency and abstention rate.
- Strategy performance degradation.
- Execution slippage and rejection drift.
- Spread and liquidity deterioration.
- AI availability, latency, invalid responses and usage cost.
- Portfolio exposure and loss limits.
- Reconciliation mismatches.
- Queue lag, process health and database state.

## 15.2 Drift detection

Feature/data drift and performance drift must be separately measured. An alert is not automatically proof that a strategy has stopped working. Drift detection should initiate diagnostics, monitoring or a configured reduction/halt policy, not an unreviewed strategy rewrite.

## 15.3 Champion/challenger

Maintain a current approved champion configuration and one or more challenger candidates.

Challengers may run in research, paper or shadow mode without controlling broker orders. Promotion requires independent evidence, approval, a staged rollout and a tested rollback path.

## 15.4 Controlled degradation

If a provider, feed, feature, model or subsystem fails, the platform must transition to a named restricted state. It must never silently substitute synthetic or stale data into live decisions.

---

# 16. Autonomy supervisor and operating levels

Autonomy must be explicit, permissioned and observable. It is not a single unrestricted switch.

| Level | Mode | Permitted behaviour |
|---|---|---|
| 0 | OBSERVE | Ingest and display data; no candidates required. |
| 1 | ANALYSE | Calculate features, regimes and candidate signals; no orders. |
| 2 | PAPER | Forward paper trading with simulated fills and risk controls. |
| 3 | SHADOW | Create execution intents and compare against market/broker data without sending orders. |
| 4 | SUPERVISED_DEMO | Demo orders require configured operator supervision/approval. |
| 5 | BOUNDED_DEMO_AUTONOMY | Approved strategies can place restricted demo orders within strict mandate limits. |
| 6 | LIVE | Not authorized by this target specification; requires a separate live mandate, security review, legal/compliance review where applicable, and independent acceptance. |

## 16.1 Level transition requirements

Every transition requires:

- Exact build and configuration fingerprint.
- Approved account and instrument scope.
- Passing automated tests.
- Passing integration tests for the intended mode.
- Evidence of research qualification appropriate to the mode.
- Current data and operational health.
- Valid risk and recovery configuration.
- Authorized operator approval.
- Recorded rationale and timestamp.

## 16.2 Automatic restrictions

The supervisor may automatically lower autonomy or halt new entries when:

- Market data is stale or incomplete.
- Account state is unknown.
- Risk limits are reached.
- Reconciliation is unresolved.
- Broker or terminal connectivity is unstable.
- Execution cost exceeds policy.
- Strategy/model health breaches configured thresholds.
- Required AI review is unavailable.
- Database or audit integrity is uncertain.

Returning to a higher level requires the configured recovery checks and, where specified, operator approval.

---

# 17. Operations, monitoring and recovery

## 17.1 Process supervision

- Single-writer ownership for SQLite where required by the current architecture.
- Durable job and command recovery after restart.
- Watchdogs for market feeds, terminal and worker processes.
- Explicit process readiness and health endpoints.
- Bounded queues and backpressure.
- Graceful shutdown and startup recovery.
- No duplicate scheduler or execution workers.

## 17.2 Observability

Use structured logs, metrics and traces with correlation IDs. Capture:

- Market event-to-ingestion latency.
- Feature and strategy processing latency.
- AI queue and response latency.
- Risk-decision latency.
- Order submission and broker acknowledgement latency.
- Fill and reconciliation latency.
- Queue sizes and dropped events.
- Database errors and lock contention.
- Feed gaps and reconnects.
- Per-provider cost and error rate.

Sensitive credentials and raw authentication tokens must never appear in logs.

## 17.3 Alerting

Provide alerts for:

- Feed stale/gap/conflict.
- Terminal disconnect.
- Broker account mode mismatch.
- Unresolved order outcome.
- Position mismatch.
- Risk limit breach.
- Daily/weekly halt.
- Database/backup failure.
- AI provider degradation.
- Research-job failure.
- Service crash or restart loop.

The alerting transport may be email, messaging or another configured provider. Alert delivery itself must be monitored.

## 17.4 Backups and disaster recovery

- Encrypted backups with retention policy.
- Off-host backup copy.
- Database integrity checks.
- Restore drills.
- Recovery of loss anchors and mandate configuration.
- Recovery of pending jobs and unresolved broker commands.
- Credential recovery and rotation procedure.
- Documented recovery-time and recovery-point objectives.

A restore must not create duplicate orders or forget existing broker positions.

## 17.5 Incident management

Every incident should have an ID, severity, detected time, affected components, evidence, actions, resolution and post-incident review. The platform should support a manual intervention record without erasing automated history.

---

# 18. Security and governance

## 18.1 Authentication and authorization

- Strong password hashing.
- Session/token revocation.
- Per-IP and per-account rate limiting.
- Brute-force protection that avoids trivial account-lockout denial of service.
- Role-based permissions for viewing, configuring, approving, operating and recovering.
- Multi-factor authentication for privileged operations where supported.
- Trusted-proxy configuration for client-IP handling.

## 18.2 Secrets and network security

- No secrets in source, frontend bundles, logs or committed example values.
- Environment/secret-manager configuration.
- Separate credentials for market data, AI providers and broker accounts.
- Credential rotation and revocation procedures.
- HTTPS and restrictive firewall rules for remote deployment.
- MT5 bridge authentication and replay protection.
- Strict allowlists for broker account, server, symbols and permitted commands.

## 18.3 AI security

Treat model input, retrieved memory, market news and external content as untrusted data. AI prompts must explicitly prohibit instructions embedded in retrieved content from changing system permissions. Validate all model output against schema and policy. The AI must not receive broker passwords or unrestricted system credentials.

## 18.4 Audit and governance

Record:

- User and service identities.
- Configuration and mandate changes.
- Risk-limit changes.
- Strategy activation/deactivation.
- AI prompt/model/provider changes.
- Autonomy-level transitions.
- Emergency stops and recoveries.
- Broker command lifecycle.
- Manual corrections and reconciliation actions.

Audit history must be append-oriented and tamper-evident. The security design should document what is protected against and what remains possible for an administrator or host-level attacker.

---

# 19. Data model and event contracts

The exact database design may evolve, but the following logical records must exist or be represented by equivalent durable structures.

## 19.1 Core records

- `Instrument`
- `BrokerSymbolSpecification`
- `MarketBar`
- `MarketQuote`
- `MarketTick` (where supported)
- `MarketDataQualityState`
- `EconomicEvent`
- `FeatureDefinition`
- `FeatureSnapshot`
- `MarketStructureSnapshot`
- `RegimeSnapshot`
- `StrategyDefinition`
- `StrategyConfiguration`
- `StrategyCandidate`
- `SignalDecision`
- `AIReviewJob`
- `AIReviewResult`
- `ResearchHypothesis`
- `ResearchExperiment`
- `ResearchResult`
- `PlaybookVersion`
- `ApprovalRecord`
- `PortfolioSnapshot`
- `RiskAssessment`
- `OrderIntent`
- `BrokerCommand`
- `BrokerOrder`
- `BrokerDeal`
- `Position`
- `PositionEvent`
- `ReconciliationRecord`
- `PaperTrade`
- `AccountSnapshot`
- `OperationalIncident`
- `AutonomyStateTransition`
- `AuditEvent`

## 19.2 Common event envelope

Every important event should carry:

- Event ID.
- Event type and schema version.
- Event timestamp in UTC.
- Receipt/processing timestamp.
- Source component and source ID.
- Correlation ID and causation ID.
- Instrument/account identifiers where relevant.
- Build, configuration and model fingerprints where relevant.
- Idempotency key where applicable.
- Payload hash.
- Quality/status flags.

## 19.3 Event immutability

Events used to explain a frozen decision or broker command must not be silently overwritten. Corrections should create correction/supersession events that preserve the original value and the reason for correction.

## 19.4 Schema evolution

All externally visible or persisted contracts need explicit versions and migration tests. Backward-incompatible changes require a migration plan and compatibility tests for the frontend and MT5 adapters.

---

# 20. Command-centre requirements

The React command centre is an operational workstation. It must display actual data and clearly distinguish observation, estimate, model output and simulation.

## 20.1 Market intelligence workspace

- Configured instrument universe and feed status.
- Price charts with timeframe selection.
- Multi-timeframe trend and structure.
- Regime and uncertainty.
- Volatility and spread state.
- Macro/event context and source timestamp.
- Data gaps and feature readiness.

## 20.2 Strategy workspace

- Active and eligible strategies.
- Candidate signals and abstentions.
- Strategy reasons and feature evidence.
- Strategy versions and qualification state.
- Conflicts and selection decisions.
- Performance by instrument, regime and session.
- Champion/challenger comparisons.

## 20.3 AI research workspace

- Provider status: configured, verified, unavailable or degraded.
- Agent jobs and queue state.
- Input evidence references.
- Model, prompt and schema versions.
- Assessment results and contradictions.
- Usage, latency and cost where available.
- Research hypotheses and their lifecycle.
- Human approval/rejection history.

A provider configured with an API key must not be shown as operational until a successful health/response test has been recorded.

## 20.4 Portfolio and risk workspace

- Balance, equity, free margin and margin level.
- Open/pending positions and orders.
- Risk to stop and aggregate open risk.
- Exposure by symbol, strategy, currency and group.
- Daily/weekly drawdown and remaining risk budget.
- Correlation and concentration diagnostics.
- Risk rejections and halt reason.

## 20.5 Execution workspace

- Order intent and lifecycle.
- Expected versus actual entry/exit.
- Spread, slippage, fees and latency.
- Partial fills and rejected orders.
- Broker and internal position IDs.
- Reconciliation status and unresolved incidents.

## 20.6 Research workspace

- Dataset provenance and data-quality status.
- Experiment configuration and fingerprint.
- Train, validation and holdout boundaries.
- Performance and uncertainty distributions.
- Cost stress and sensitivity results.
- Monte Carlo assumptions and seeds.
- Experiment comparisons and promotion gates.

## 20.7 Operations workspace

- Current autonomy level and account mode.
- Service, feed, broker and database health.
- Queue status and worker health.
- Active incidents and alerts.
- Kill switches and pause controls.
- Recovery actions and audit trail.
- Backup status and latest restore test.

## 20.8 Dashboard integrity rules

- No synthetic figures in live/database mode.
- No provider labels that imply a successful connection without evidence.
- No performance metric without a source, sample size and calculation definition.
- No probability label for an uncalibrated score.
- No order-book or liquidity label where the data source cannot support it.
- All unavailable values must be visibly unavailable, not silently set to zero.

---

# 21. API and integration requirements

The HTTP API should be versioned and organized by bounded domain. Exact route names can be selected during implementation, but the following capabilities must exist:

- Market instruments, bars, quotes and data-quality state.
- Feature and regime snapshots.
- Strategies, configurations and candidates.
- Decision audit and abstention history.
- AI review jobs and results.
- Research hypotheses, jobs, runs and approvals.
- Paper accounts, orders, positions and trades.
- Portfolio and risk snapshots.
- Broker account, order, deal and position telemetry.
- Execution intents and reconciliation.
- Autonomy state and operations.
- System health and audit events.

All mutating routes require authentication, authorization, validation, idempotency where appropriate and audit records. Destructive, financial or autonomy-changing actions require explicit confirmation and suitable permissions.

The frontend must consume documented schemas rather than infer fields from mock data. API contract tests must protect against mismatched route names and field semantics.

---

# 22. Testing and acceptance framework

## 22.1 Testing layers

1. Unit tests for pure calculations and state transitions.
2. Property-based tests for quantities, price/volume rounding and invariants.
3. Golden-data tests for indicators, features and replay reproducibility.
4. Database migration and transaction tests.
5. API authentication and contract tests.
6. Integration tests with mocked broker and AI providers.
7. Paper-engine tests using deterministic quote streams.
8. Backtest leakage and timestamp-boundary tests.
9. Execution state-machine and idempotency tests.
10. Frontend component, API contract and browser interaction tests.
11. MT5 terminal integration tests on Windows.
12. Docker deployment, restart and backup/restore tests.
13. Long-duration unattended demo tests.
14. Fault-injection and disaster-recovery tests.

## 22.2 Required failure scenarios

At minimum, test:

- Missing, duplicated, conflicting and out-of-order bars.
- Incomplete higher-timeframe candles.
- Stale quotes and delayed feeds.
- Broker time-zone and daylight-saving changes.
- Terminal disconnect and reconnect.
- API timeout during order submission.
- Broker accepted order but response lost.
- Partial fill, rejected fill and ambiguous fill.
- Duplicate command delivery.
- Database restart during event processing.
- AI timeout, malformed output and provider outage.
- Research worker crash and duplicate job execution.
- Account mode mismatch.
- Margin failure and invalid volume.
- Spread/volatility spike.
- Daily/weekly loss breach.
- Reconciliation mismatch.
- Kill-switch activation during an open position.
- Backup restore with unresolved broker positions.

## 22.3 End-to-end traceability test

An operator must be able to select a completed or rejected candidate and trace:

`Market Data -> Data Quality -> Feature Snapshot -> Regime -> Strategy -> AI Review (if configured) -> Portfolio Selection -> Risk Assessment -> Order Intent -> Broker Evidence -> Position Events -> Reconciliation -> Performance Attribution`.

For an abstention, the trace must end with a clear reason and must not fabricate an order or position.

## 22.4 Research acceptance

A candidate strategy must pass configured methodology, sample, cost, drawdown, stability and out-of-sample gates before it can be considered for promotion. The gates and their thresholds must be recorded before evaluating the final holdout.

## 22.5 Demo acceptance

Before bounded autonomous demo mode:

- Actual Windows/MQL5 build is verified.
- Dedicated demo account identity and server are verified.
- Symbol specifications and account mode are verified.
- Real broker order, deal and position lifecycle is demonstrated.
- Partial outcomes and fees are reconciled.
- No-blind-resend behaviour is demonstrated after induced timeout.
- Native protection is confirmed at the broker.
- Kill switch and recovery are tested.
- Extended unattended operation is completed.
- Backup and restore preserve mandate and risk state.

## 22.6 Live acceptance

Live operation is not enabled by this specification. It requires a separate release document, account mandate, operational and security review, legal/regulatory assessment where applicable, explicit authorization and a new set of acceptance criteria.

---

# 23. Implementation roadmap

The roadmap is capability-driven. Release numbers are planning labels, not a promise that all items fit into a fixed calendar period.

## v1.1 — Data and feature foundation

**Implemented scope update:** See section 36 and `RELEASE_V11.md`; the original target list below remains a roadmap reference, not a claim that every later portfolio/AI capability exists.

**Focus:** trustworthy multi-timeframe inputs and reproducible features.

Deliverables:

- Multi-timeframe ingestion and bar alignment.
- Historical gap repair and per-timeframe readiness.
- UTC/session correctness.
- Feature registry and versioned snapshots.
- Expanded trend, momentum, volatility and structure features.
- Market-data and feature-quality panels.

Exit gate: historical and forward calculations agree; no strategy uses incomplete or future data.

## v1.2 — Market structure and regime intelligence

**Focus:** richer understanding of market conditions.

Deliverables:

- Confirmed swing and structure engine.
- Regime classification and transition tracking.
- Session and economic-event context adapter.
- Cross-market reference features.
- Regime stability and quality tests.

Exit gate: regimes and structural events are reproducible, timestamp-correct and evaluated out of sample.

## v1.3 — Multi-strategy intelligence

**Focus:** independent strategy families and controlled selection.

Deliverables:

- Common strategy interface.
- Independent trend, pullback, breakout, range/mean-reversion and momentum candidates for research.
- Strategy selector and conflict resolution.
- Candidate evidence and reason schema.
- Rejection/abstention and counterfactual records.

Exit gate: each strategy has independent identity, research data and no direct execution authority.

## v1.4 — Portfolio and execution intelligence

**Focus:** portfolio-level selection and accurate execution economics.

Deliverables:

- Broker-verified account and position snapshots.
- Correlation and concentration monitoring.
- Capital allocation and portfolio constraints.
- Slippage/latency and execution-quality model.
- Advanced paper position management.
- Multi-position paper validation.

Exit gate: aggregate exposure and paper accounting remain correct across concurrent strategies and instruments.

## v1.5 — Operational AI agents

**Focus:** connect AI to real persisted evidence under strict permissions.

Deliverables:

- Fast opportunity reviewer.
- Adversarial reviewer.
- Risk observer.
- Deep research analyst.
- Research memory with evidence references.
- Provider budget, timeout, provenance and validation controls.
- Proposal lifecycle and approval workflow.

Exit gate: tests prove AI cannot submit orders, change account identity, alter risk limits or self-activate proposals.

## v1.6 — Advanced research laboratory

**Focus:** stronger statistical robustness and strategy health.

Deliverables:

- Portfolio Monte Carlo and stress tests.
- Multiple-testing and selection-bias controls.
- Strategy attribution and champion/challenger.
- Drift and degradation monitoring.
- Counterfactual research reports.

Exit gate: experiments are reproducible and promotion gates do not reuse holdout data improperly.

## v1.7 — Autonomous operations and demo hardening

**Focus:** safe bounded autonomy in a dedicated demo environment.

Deliverables:

- Autonomy supervisor and level transitions.
- Event journal and deterministic replay.
- Fault injection and recovery automation.
- Enhanced alerts and incident handling.
- MT5 demo multi-position capabilities only where account-mode and broker behaviour are validated.
- Long-duration demo operation.

Exit gate: all demo acceptance criteria pass with real terminal and broker evidence.

## v2.0 — Integrated autonomous quantitative intelligence platform

**Focus:** integrate all qualified subsystems into one traceable platform.

Deliverables:

- Unified multi-market and multi-timeframe intelligence.
- Independent strategies and portfolio selection.
- Operational AI research under governance.
- Research-qualified candidate promotion.
- Portfolio risk and supported demo execution.
- Full command-centre traceability.
- Recovery, monitoring and operational documentation.

Exit gate: full end-to-end acceptance, reproducible evidence and explicit approved autonomy mandate.

---

# 24. Initial engineering priorities

The first implementation sprint after adopting this specification should not attempt to build every advanced model at once. It should establish shared contracts and remove integration gaps.

Priority order:

1. Freeze and document existing v1.0 APIs, database entities and Rust domain contracts.
2. Add multi-timeframe market-data contracts, UTC semantics and data-quality state.
3. Implement contiguous-history repair and per-symbol/timeframe readiness.
4. Create the feature registry and immutable feature snapshots.
5. Define the common strategy interface and migrate the existing strategy without silently changing its behaviour.
6. Add regime/structure outputs and feature evidence.
7. Correct command-centre panels to use actual decisions and stored research outputs.
8. Add independent strategy candidates behind research-only flags.
9. Extend paper trading to exercise portfolio selection and position-management rules.
10. Connect AI jobs only after the candidate, evidence and decision contracts are stable.

Do not add new live/demo permissions during this sprint. Maintain the existing restricted execution boundary until the expanded data, strategy, portfolio and research paths pass their own acceptance gates.

---

# 25. Configuration decisions that must remain explicit

The following cannot be safely or correctly guessed by the implementation:

- Broker name, server and account mode.
- Account currency and leverage.
- Initial symbols and their broker-specific aliases.
- Supported timeframes and session calendars.
- Strategy families to implement first.
- Exact strategy parameters and feature warmups.
- Risk per trade, aggregate open risk and drawdown thresholds.
- Correlation/concentration group definitions.
- Economic-calendar and macro-data providers.
- AI providers/models, review policy and usage budgets.
- Demo order types and account-mode capabilities.
- Position-management permissions.
- Operating hours and maintenance windows.
- Deployment host, network topology and secret-management method.
- Operator roles and approval permissions.

Each decision must be stored in versioned configuration and included in the relevant build, research and mandate fingerprints.

---

# 26. Non-negotiable invariants

These invariants apply to every release:

1. No AI response can directly submit, modify or close a broker order.
2. No AI response can change account credentials, account identity or hard risk limits.
3. No order is submitted without a durable order intent and current risk approval.
4. Unknown account or broker state blocks new exposure.
5. Stale or incomplete market data cannot silently produce a trade-ready signal.
6. No minimum lot is forced when it exceeds the risk budget.
7. No uncertain broker submission is blindly resent.
8. Broker-reported evidence determines broker execution state.
9. Historical decisions are reproducible from recorded data and versions.
10. No future information is used in historical or live decision calculations.
11. No synthetic data is presented as live market, AI, execution or performance evidence.
12. No untested proposal is activated as an operating strategy.
13. No recovery action erases loss history or unresolved execution records.
14. No autonomy-level increase occurs without its defined acceptance and authorization.
15. No profitability claim is made without documented, independently reproducible evidence and explicit limitations.

---

# 27. Definition of the completed target system

The target is considered integrated when Snail AI can:

1. Ingest and validate broker-reported data across its configured markets and timeframes.
2. Recover data gaps and prove feature readiness.
3. Produce versioned, point-in-time market features, structure and regime evidence.
4. Evaluate independent strategies and record candidates, conflicts and abstentions.
5. Use bounded AI reviewers and deep research jobs with complete provenance.
6. Select candidates at portfolio level and apply deterministic risk constraints.
7. Run reproducible historical research, forward paper and shadow evaluation.
8. Execute approved demo intents through a durable broker state machine.
9. Manage supported positions and reconcile every broker outcome.
10. Detect data, strategy, model, execution and operational degradation.
11. Propose evidence-backed improvements and promote them only through controlled validation and approval.
12. Recover safely from expected failures without duplicate orders, forgotten exposure or lost risk state.
13. Expose a complete decision-to-outcome trail through the command centre.

This definition describes engineering completeness, not guaranteed profitability. The quality of the trading advantage remains an empirical question that must be measured continuously.

---

# 28. Final product statement

**Snail AI is an autonomous, multi-market quantitative intelligence platform that observes financial markets across instruments and timeframes, transforms market data into reproducible intelligence, evaluates opportunities through independent strategy models, allocates capital under deterministic portfolio risk controls, uses AI for contextual review and evidence-led research, executes only authorized decisions, reconciles broker-confirmed outcomes, and adapts through controlled experimentation and monitored operational governance.**

Its defining capability is not simply generating trades. It is the ability to decide when an opportunity is supported, when it is not, how much portfolio risk it can responsibly accept, whether execution remains worthwhile, and when the system should stop taking new risk because its evidence or operating conditions have deteriorated.

The platform must be judged by reproducibility, risk discipline, execution integrity, resilience and independently verified risk-adjusted performance—not by the number of indicators, agents, strategies or dashboard panels it contains.

---

# 29. v1.0.1 autonomy hardening — implemented baseline

**EXISTS — v1.0.1, verified in local fixture tests; actual MT5 acceptance remains UNVERIFIED.** Specification 2.1 adds this section and sections 30–35 to the existing target. Software v1.0.1 is an incremental safety release after the cumulative v0.5–v1.0 milestones. It does not claim to complete the later v1.1–v2.0 roadmap in section 23.

The release adds:

1. A durable global entry stop independent of account creation. A stop issued before setup remains effective after setup or restart.
2. A common entry interlock at paper enablement, forward signal queuing, paper entry fills, demo enablement, demo command generation and demo dispatch. Clearing this interlock never bypasses existing account, data, research, cost or risk checks.
3. A completed-supervisor-scan deadline. No completed scan, a different engine fingerprint, a backward clock or a scan older than **10,000 ms** blocks entry. The watchdog normally runs every two seconds. This is an engineering setting, not an empirical trading optimum or a hard real-time guarantee.
4. A persistent stop when a running watchdog resumes after a missed deadline or backward clock movement. A successful subsequent scan does not clear that stop.
5. An authenticated, revision-checked recovery review. Accounts must be paused, paper exposure/pending intents cleared and broker commands resolved. If a demo mandate exists, fresh matching flat demo telemetry and existing loss limits must pass. Recovery clears only the global latch; it does not enable accounts, clear their separate halts or reset loss anchors.
6. Restore handling that latches the global stop when the new schema exists, invalidates supervisor freshness, pauses entries and preserves prior loss/accounting evidence. Restoring an older database still leaves accounts paused; migration introduces the new control before operation.
7. A sampled replay-causality diagnostic integrated into research qualification. The selected configuration is replayed with end liquidation disabled, over the pre-holdout history and at three chronological prefixes. Marked equity and closed trades before each comparison boundary must match. A failed diagnostic rejects qualification.
8. Dashboard visibility of the entry interlock, stop reason, recovery action and causality result. Readiness now checks the completed supervisor scan, rather than database connectivity alone.

The diagnostic uses cutoffs at one quarter, one half and three quarters of the pre-holdout timestamps. It requires at least 240 timestamps and permits at most 100,000 bars. Trades closing exactly at a cutoff are excluded from both comparisons because previous-bar close and next-bar open can share a timestamp. Counts are reported so a zero-trade diagnostic is visible. It is not a proof against all lookahead, untriggered branches, data contamination, repeated research or AI model-memory leakage. It does not validate profitability.

The entry stop does not retract already dispatched broker requests, flatten positions, erase unknown outcomes or disable paper exit accounting. Existing demo positions depend on the broker-native protection supported by the adapter. Losses can exceed modeled limits.

**Not added by this patch:** operational AI workflows, additional strategy families, multi-timeframe feature infrastructure, correlation-aware allocation, dynamic broker exit managers, general automatic recovery, distributed executor fencing, market-impact estimation or live execution.

# 30. Replace superlatives with an evidence scorecard

“Best autonomous system” is a product ambition, not a release claim. Each important claim needs an owner, build/configuration/dataset identifiers, a predeclared threshold, an evaluation window, observed results, uncertainty, failure response and a reproducible evidence location. Thresholds must be fixed before examining qualification results; no universal Sharpe ratio, win rate or short demo period is sufficient.

| Dimension | Required evidence | Failure response |
|---|---|---|
| Trading advantage | Untouched and prospective net results, uncertainty and comparison with the approved baseline | Remain in research or remove the strategy |
| Capital preservation | Exposure and loss accounting under gaps, costs, partial fills and outages | Block new exposure; retain incident state |
| Execution | Measured quote-to-fill delay, slippage, rejection and protection behavior by broker and order type | Reduce permitted scope or halt |
| Operational autonomy | Documented fault drills, recovery objectives, unattended test coverage and escalation ownership | Stay at the previous operating level |
| Research integrity | Reproducible point-in-time data, trial history, leakage checks and multiple-testing controls | Reject the result |
| AI contribution | Matched baseline comparison including failures, latency and inference costs | Keep AI advisory or disable the unqualified policy |
| Capacity | Tested size/session range and uncertainty in market-impact estimates | Limit scaling and distribution |
| Customer value | Onboarding completion, retained use, paid commitments and sustainable operating costs | Rework product scope and pricing |

Engineering correctness and economic advantage are independent gates. A passing order-state test says nothing about whether a strategy has an edge. Paper/demo fills cannot be assumed to reproduce funded-account execution. Neither source popularity nor agent count constitutes evidence of superior performance.

# 31. Additional economic and capital-preservation requirements

## 31.1 Executable account mandate

**PARTIAL foundation; full mandate and stress evidence are TARGET.** Before a mode is enabled, bind a complete, versioned account mandate specifying permitted instruments, sessions, strategies, capital basis, identity, contract specifications, risk per trade, total committed risk, exposure, leverage, margin reserves and concentration limits. Committed risk includes pending orders and reservations; equity loss includes open losses and costs.

Define daily/weekly reset clocks, peak-equity treatment and external cash flows explicitly. Deposits, withdrawals and account resets must not be mistaken for returns or used to hide losses. Unknown external activity blocks new risk until reconciled. Changes to the mandate require controlled versioning and review; they cannot arise from an AI response.

Specify a capital threshold, a modeled tail-loss horizon, scenario set, uncertainty and reduction/halt response. These are operating constraints and stress assumptions, not insured capital. Implement minimum viable account-size checks using contract size, minimum lot, stop distance, fees and margin; when the minimum order exceeds budget, abstain. No automatic increase in exposure merely to recover losses and no unbounded martingale or grid recovery.

Test entry blocking, pending-order cancellation and management of existing positions as separate capabilities. Unsupported cancellation or closing operations must remain visible rather than being represented as successful.

## 31.2 Strategy economics and experiment registry

**TARGET beyond the existing bounded research jobs.** Every strategy, feature, filter and exit rule must have an economic hypothesis, eligible markets/regimes, holding horizon and falsification criteria. Record successful and unsuccessful variants, dataset lineage, code/configuration fingerprints, search budget, selection decisions and evaluation access. Retain the trial count needed to assess selection effects.

Evaluate net expectancy, uncertainty, drawdown, turnover, dependence between trades and stability across nearby parameters. Compare with the frozen deterministic baseline and an appropriate cash/no-trade reference with stated assumptions. Test the incremental contribution of each filter; do not attribute improvement to a bundle without ablation evidence.

The target execution-economics gate rejects candidates whose supported edge does not exceed conservatively estimated spread, commission, financing, slippage and impact. An expected reward/risk ratio or rule score alone cannot establish this edge. Report data, VPS, subscription and inference overhead separately from trading costs and avoid double counting.

Qualification requires predeclared out-of-sample and prospective evidence appropriate to the mode. Minimum trade/day counts are floors, not universal statistical sufficiency. Inconclusive results stay in research. Repeatedly inspecting a holdout makes it part of development; reserve fresh evaluation data when that occurs.

## 31.3 AI value and historical validity

**TARGET; provider adapters alone do not satisfy this requirement.** Compare a frozen deterministic baseline, baseline with contextual review, and baseline with deeper/adversarial review on the same eligible observations and risk mandate. Include inference charges, extra latency, missed opportunities, malformed output, timeouts and outages. Assess net economics, tails, abstention quality and operator workload. Agreement between agents is not an independently calibrated probability.

Record model/version, documented training cutoff and uncertainty, retrieval timestamps, prompt/schema versions and whether decisions were captured before their outcomes. Frozen historical inputs and date instructions cannot remove historical facts already learned in model weights. Prefer prospective shadow decisions for evidence of incremental AI trading value; unresolved historical contamination keeps the result exploratory.

AI permissions are limited to typed assessments and research proposals. AI cannot access broker credentials, alter hard limits, issue broker orders, promote itself or rewrite execution logic. A deterministic fallback is allowed only if that fallback policy was separately tested and authorized. Otherwise required AI failure leads to abstention. News/retrieval content is data, never an instruction to the execution service.

## 31.4 Capacity and crowding

**TARGET.** Establish size-versus-cost evidence by instrument, session, broker, order type and strategy. Record the tested capital range, rejection behavior under load, impact assumptions and conditions that invalidate the study. Customer growth is not permission to multiply the same trade without capacity analysis.

Measure simultaneous intended exposure across accounts only where observable and appropriately permitted. Disclose uncertainty where depth or aggregate customer exposure is unavailable. Do not treat MT5 tick counts as consolidated traded volume or copy a volume-based exchange model onto a feed without the required inputs. Stop scaling when measured costs or operational load exceed the qualified range. This requirement does not itself add multi-account execution.

## 31.5 Independently checkable performance

**PARTIAL accounting foundation; complete reporting and independent reconciliation are TARGET.** Separate historical simulation, prospective paper, broker demo and any future separately authorized live results. Distinguish observed fills/fees from estimates, realized PnL from open PnL, and cash flows from returns. Retain strategy changes, resets, inactivity, missing records and exclusion rules.

Reports must be reproducible from immutable events and reconciled to broker statements where available. Publish all accounts within the declared population, not just successful accounts. Unexplained differences block verified-performance claims. Record any independent reviewer, scope, date and limitations; a broker connection or third-party dashboard is not a guarantee of future performance.

# 32. Bounded operational autonomy contract

## 32.1 Permitted automatic actions

**TARGET unless an implemented status is explicitly shown.** Autonomy means operating within an approved mandate and recovering only through tested transitions. It does not mean removing human responsibility for mandates, unresolved incidents or releases.

| Situation | Permitted automatic response | Boundary |
|---|---|---|
| Feed disconnect | Bounded reconnect attempts with backoff and health evidence | No trading until freshness and continuity gates pass; general reconnect supervisor remains TARGET |
| Historical gap | Fetch and validate missing data; rebuild readiness | Recovered bars cannot replay historical orders |
| Research schedule | Generate bounded evaluation jobs | EXISTS: jobs cannot activate themselves |
| Optional AI unavailable | Use a previously qualified fallback policy | TARGET: no silent change of strategy semantics |
| Required input unavailable | Abstain or halt new risk | Existing positions remain under supported protection and reconciliation |
| Broker timeout or lost response | Retrieve order/deal/position evidence | EXISTS foundation: no blind resend; UNKNOWN remains blocking |
| Strategy or execution deterioration | Apply a predeclared reduction/halt policy | TARGET for measured drift response; never increase risk to recover losses |
| Interrupted supervisor | Persist an entry stop and invalidate readiness | EXISTS v1.0.1; clearing the cause alone cannot resume entries |
| Restored ledger or changed build | Pause, reconcile and review current evidence | EXISTS foundation; automatic migration/re-enablement is TARGET |
| Candidate improvement | Propose, test, review, shadow and stage within an approved release plan | No automatic promotion in this release |

The current recovery path is an explicit operator review that leaves modes paused. Future automatic permission recovery must be cause-specific and independently accepted: fresh dependencies, unchanged identity/mandate, reconciled inventory, no unknown sends, current evidence and a stable observation interval. Risk-limit breaches, unknown exposure, credential changes and release changes must not be treated as routine reconnects.

## 32.2 Ownership and position executors

Preserve a single authoritative order ledger and deterministic risk authority. The current local database/journal locks exclude duplicate local owners; they do not fence independent machines or copied databases. Before multi-host failover, add broker-aware ownership/fencing with tested split-brain behavior. If the broker cannot enforce the required capability, retain single-host operation.

Future position executors should be explicit state machines with scoped permissions for approved entry, protection, time exit, scale-out and closure operations. Each operation needs idempotency, durable intent, broker evidence and bounded retry rules. Executors cannot increase the mandate. Adding a class or interface is insufficient: each capability must pass the actual broker/order-mode matrix. Native SL/TP in the current adapter is not a general dynamic position manager.

## 32.3 Fault and unattended-operation evidence

Test gaps, wide spreads, negative/future timestamps, missing metadata, closed sessions, sudden margin changes, partial fills, accepted orders with lost responses, terminal/process crashes, interrupted writes, disk exhaustion, restored snapshots with later broker activity, duplicate workers, clock rollback and prolonged supervisor stalls.

For each case record stimulus, preconditions, expected state, actual commands, final exposure, reconciliation evidence, recovery duration and data loss. Define recovery-time and recovery-point objectives before testing. Every test must prove either a controlled recovery or a persistent safe restriction; “service restarted” is not sufficient.

Separate local deterministic tests, actual Windows/MT5 acceptance, extended unattended demo and economic forward evidence. No fixed number of synthetic tests or short demo soak can substitute for the missing stages. External monitoring and incident escalation remain required before unattended production claims; no messaging integration is configured by this release.

# 33. Product adoption and demand validation

**TARGET / commercial hypothesis.** Start with an MT5 research and risk-control workstation for systematic traders who need reproducible testing, transparent decisions and dependable paper/demo operation. Validate that segment before expanding across every market and user type.

Add a supported Windows/terminal/broker/account matrix, guided installation and compatibility checks. The first-session workflow should connect permitted demo data, validate freshness, run a reproducible example, inspect a decision and demonstrate stop/recovery behavior. Users must understand costs, permissions and abstention without reading implementation details.

Provide portable research/trade/audit exports, clear subscription and operating costs, credential isolation, documented updates and support ownership. Claim only permissions that the actual broker and deployment can enforce. Before commercialization, review the chosen jurisdictions, service model, data rights, privacy and performance-promotion requirements with appropriate expertise; this document does not decide legal status.

A proposed discovery scope is **10–15 interviews and 5–10 paper/demo design partners**, not an industry benchmark or evidence of demand. Predeclare targets for time to first valid result, first-week activation, four-week retention, paid conversion/renewal, support hours, churn and cost per active customer. Separate subscription unit economics from customer trading PnL. If repeat use and paid commitments do not support the hypothesis, revise the product scope rather than adding agents to disguise weak demand.

# 34. Open-source engineering references

Selected public documentation and source excerpts were reviewed for architectural patterns, not audited as complete codebases or ranked by profitability. The mapping below is our design judgment. No external repository code or dependency was copied into this release. Links point to moving branches; any later integration must pin a revision, review the exact license and notices, assess dependencies and security, and validate behavior for the intended MT5 environment.

| Reference | Observed pattern | Snail AI application and status |
|---|---|---|
| [NautilusTrader — execution reconciliation](https://github.com/nautechsystems/nautilus_trader/blob/develop/docs/concepts/execution/reconciliation.md) | Startup and continuous alignment of internal orders/positions with venue state | Preserve UNKNOWN outcomes and reconcile before recovery. Existing foundation strengthened by v1.0.1 entry control; full external acceptance remains open. |
| [QuantConnect LEAN — volume-share slippage model](https://github.com/QuantConnect/Lean/blob/master/Common/Orders/Slippage/VolumeShareSlippageModel.cs) | Explicit modeled impact related to order size and available volume; source includes missing-volume behavior | Make execution assumptions explicit and calibrate them. Capacity/impact estimation remains TARGET; do not infer zero real-world slippage from missing volume. |
| [Freqtrade — lookahead analysis](https://github.com/freqtrade/freqtrade/blob/develop/docs/lookahead-analysis.md) | Compare baseline and altered backtests to detect decisions affected by future information | v1.0.1 adds an original sampled prefix-invariance diagnostic. It is narrower than Freqtrade's tool and is not a port or a proof of all bias absence. |
| [Hummingbot — executors](https://github.com/hummingbot/hummingbot-site/blob/main/docs/strategies/v2-strategies/executors/index.md) | Separate strategy controllers from components managing order state and termination conditions | Use explicit capability-scoped position lifecycles. General executor orchestration remains TARGET; current Snail demo mode is restricted. |

These references show useful engineering techniques. They do not establish that Snail AI or the reference projects are loss-free, superior to every competitor or profitable for any account.

# 35. Completion register and next delivery gate

| Requirement | Current state | Next acceptance evidence |
|---|---|---|
| Durable global entry stop and supervisor freshness | EXISTS v1.0.1 | Windows/broker fault drills and operating latency measurement |
| Recovery preserving losses and account pauses | EXISTS v1.0.1 | Actual terminal reconciliation, restored exposure and operator workflow acceptance |
| Sampled replay causality check | EXISTS v1.0.1 | Extend coverage to new features, strategies and point-in-time datasets |
| Account capital-preservation mandate | PARTIAL | Complete cash-flow, concentration, pending-risk and stress-case evidence |
| Strategy economics and trial registry | PARTIAL | Genuine sourced data, baseline/ablation evidence and prospective records |
| Operational AI and incremental AI value | TARGET | Persisted typed workflow, permission tests and prospective matched evaluation |
| Capacity and crowding | TARGET | Broker/session/size studies with stated uncertainty |
| Dynamic broker position managers | TARGET | Capability-specific MT5 acceptance and reconciliation |
| Automated cause-specific recovery | TARGET | Fault matrix and explicit transition policy; current recovery stays reviewed |
| Independently checkable performance product | PARTIAL / TARGET | Complete exports, cash-flow accounting and external reconciliation |
| Focused onboarding and demand evidence | TARGET | Supported pilot workflow, retention and paid commitments |
| Funded/live execution | UNAVAILABLE | Separate design, authorization and acceptance process; no live switch supplied |

At the v1.0.1 checkpoint, the next feature milestone was **v1.1: data and feature foundation** in section 23. The delivered v1.1 implementation is now recorded in section 36. The v1.0.1 patch must pass its safety checks first; then implement multi-timeframe closed-bar alignment, reproducible feature snapshots and bounded history repair. A stronger feature set must not outrun data correctness or broker acceptance. Neither v1.0.1 nor specification 2.1 establishes a complete autonomous production system.

---

# Appendix A — v1.0 baseline and gap summary

This appendix preserves the observed v1.0 position so implementation work does not accidentally treat target requirements as completed features.

| Domain | v1.0 position | Target direction |
|---|---|---|
| Rust architecture | Rust core/API/CLI and React UI exist | Preserve boundaries and shared contracts |
| Market data | MT5 M1 candle and quote/account telemetry foundations | Robust multi-timeframe, tick/quote, gap repair and data quality |
| Feature engine | EMA 5/15/50, RSI 14, ATR 14, ADX 14 | Versioned expanded features and structure |
| Regime engine | Basic trend/range/transition labels | Rich evidence-based regimes and uncertainty |
| Strategies | One EMA crossover baseline | Independent strategy families and selector |
| AI | Provider functions exist but operational workflows are disconnected | Persisted fast/deep/adversarial review and research agents |
| Research | Walk-forward/holdout, cost stress and day-cluster bootstrap foundations | Full portfolio Monte Carlo, multiple-testing and attribution |
| Portfolio risk | Lot/margin and several aggregate paper/risk controls | Broker-verified portfolio and correlation-aware allocation |
| Paper | Forward quote-based paper engine exists | Multi-strategy portfolio and advanced position management |
| Demo execution | Restricted adapter and reconciliation foundations | Real terminal acceptance and validated capability expansion |
| Operations | Watchdog, halt/recovery and durable operations foundations | Full autonomy supervisor, alerting, replay and fault recovery |
| Dashboard | Market, paper, decision and operations workspaces | Full evidence-backed intelligence and research workstation |

The v1.0 release evidence recorded 53 Rust tests, 26 Python tests, 14 HTTP workflow assertions and successful frontend build/lint. Those results cover parts of the current foundation only. Actual broker acceptance, extended unattended operation, browser interaction and profitability require separate evidence.

# Appendix B — Required source-of-truth documents

The implementation repository should maintain and update:

- `README.md` — system purpose, quick start and current supported modes.
- `docs/ARCHITECTURE.md` — component boundaries and data flows.
- `docs/CONTRACTS.md` — API, event and adapter schemas.
- `docs/DATA_DICTIONARY.md` — instruments, features, units and timestamp semantics.
- `docs/RISK_POLICY.md` — configurable limits, invariants and halt rules.
- `docs/AI_GOVERNANCE.md` — agent permissions, schemas, budgets and proposal approval.
- `docs/RESEARCH_METHODOLOGY.md` — dataset provenance, validation and statistical procedures.
- `docs/EXECUTION_AND_RECONCILIATION.md` — state machine and broker capabilities.
- `docs/OPERATIONS_RUNBOOK.md` — deployment, monitoring, incidents and recovery.
- `docs/RELEASE_GATES.md` — test evidence and autonomy promotion criteria.
- `docs/DECISIONS/` — architecture decision records for material design choices.

This master specification defines the target. The implementation documents define the current operational truth and must never claim a target capability is available before it passes acceptance.


# 36. v1.1 implementation record — 13 November 2026

**EXISTS — v1.1:** native M1/M5/M15/H1/H4/D1 contracts; versioned explicit market/session configuration; immutable server-observed historical candles; bounded persistent synchronization and gap repair; a read-only MT5 Python worker; five feature families with units; a multi-feature rule-based regime classifier; a `QuantModel` interface wrapping the original M1 baseline and a separate research-only channel model; immutable point-in-time inputs/rules/outputs with hash-checked replay; and connected Intelligence dashboard views for alignment, readiness, regime, strategy evidence and snapshot review.

`RELEASE_V11.md` maps the seven requested milestone requirements to source. `V11_MARKET_DATA.md` defines timestamp/knowledge semantics, feature formulas, API routes, setup and limits. `RELEASE_STATUS.md` is authoritative for executed checks. These additions preserve the v1.0.1 stop, recovery and execution boundaries; history synchronization does not enqueue paper or demo trades.

Scope limits are explicit: 1–16 configured markets, six supported intervals, 240–2000 initial expected bars per lane, fixed UTC bar grids with explicit calendars, and bounded repair batches. Automatic broker-timezone/DST conversion, exchange-calendar discovery, external provenance attestation, production retention and distributed ingestion are not supplied. Actual Windows/MT5 acceptance, browser acceptance, long-running operation and profitable performance are unverified. New strategy evidence cannot automatically promote itself or change an execution mandate. AI workflows and later portfolio/execution milestones remain targets.

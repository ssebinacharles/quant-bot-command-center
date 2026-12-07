# Snail AI — Profitability, Capital Preservation and Product Demand Review

**Reviewed:** 12 November 2026  
**Source:** Snail_AI_Master_Target_Specification_v2.md, specification version 2.0  
**Status:** Proposed requirements and acceptance evidence. This review does not establish that the features are implemented, that any strategy is profitable, or that live trading is authorized. Specification numbering is separate from software release numbering.

## Decision

Do not pursue or advertise a “loss-free” trading system. Pursue a system that admits uncertainty, refuses unsuitable trades, constrains planned exposure, detects failures, and earns deployment through reproducible evidence.

The existing specification is already broad. Its largest practical gap is the distance between a requirement marked TARGET and demonstrated operation. Most additional indicators, agents, and dashboards would increase complexity before proving an economic benefit.

A commercially useful Snail AI needs two separate forms of evidence:

1. **Trading evidence:** an after-cost advantage under declared conditions, with tolerable drawdowns and reliable execution.
2. **Product evidence:** a defined customer repeatedly uses the product and pays enough to support its data, infrastructure, AI, and support costs.

Neither outcome is guaranteed. Even a well-designed stop order can execute away from its trigger price. A planned loss limit is not a guaranteed maximum realized loss. [1, 4]

## Public engineering benchmarks

These are documented practices worth adopting, not a ranking of the world's most profitable trading systems. Public platform documentation cannot verify private trading performance.

| Reference | Documented practice | Implication for Snail AI |
|---|---|---|
| QuantConnect / LEAN | Models for brokerage behavior, fills, slippage, fees and capacity; default assumptions can be unsuitable for illiquid assets or large orders. [2] | Validate execution assumptions for the actual broker, instruments, size and trading horizon. |
| QuantConnect capacity documentation | Capacity concerns the amount of capital a strategy can trade before market impact degrades performance. [3] | Define a tested capital range and scaling limits; more customers can change strategy economics. |
| NautilusTrader | Startup and ongoing reconciliation align internal state with venue reports; missing position reports are not evidence of being flat. [5] | Prove restart, timeout and uncertain-position behavior against the actual adapter. |
| Alpaca paper-trading documentation | Its simulator omits effects including market impact, latency slippage and queue position. [6] | Record the limitations of Snail AI's own simulator. Paper or demo success is not proof of live execution economics. |
| Research on point-in-time language models | Historical evaluations can be contaminated by future information learned during model training. [7] | A frozen historical prompt alone does not prove an AI evaluation is free of hindsight. |

## What the current specification already covers

Do not add the following as though they are missing:

| Existing coverage | Relevant sections |
|---|---|
| Multi-timeframe data quality, point-in-time inputs and feature provenance | 3, 5–7 |
| Strategy qualification, abstention and candidate validation | 8 |
| Bounded AI roles, adversarial review and controlled research proposals | 9 |
| Portfolio constraints, correlation stress, sizing, loss anchors and kill switches | 10–11 |
| Durable execution, no blind resends, position protection and reconciliation | 12 |
| Walk-forward tests, untouched holdout, purging/embargo, multiple testing, Deflated Sharpe Ratio, PBO and Monte Carlo | 13 |
| Paper/shadow validation, drift detection and champion/challenger promotion | 14–16 |
| Operations, backups, security, audit and failure testing | 17–18, 22 |

The additions below either strengthen those requirements with executable evidence or address product and evaluation gaps.

## 1. Turn the risk policy into a tested capital-preservation mandate

**Priority: first. Extends sections 10, 11, 13.5 and 22.**

The specification already requires configurable limits. The next deliverable should be an actual versioned mandate for each permitted account and operating mode, with all mandatory fields populated and tested.

Include:

- Planned risk per trade and total committed risk, including pending orders and reservations.
- Equity-based daily, weekly and account drawdown definitions that include open losses and costs, with explicit treatment of deposits, withdrawals and reset times.
- Exposure, leverage, margin, currency and strategy concentration limits.
- Maximum tolerable modeled tail loss and probability of crossing a defined capital threshold, with horizon, confidence interval, scenario assumptions and limitations.
- Rules for reducing permitted risk as drawdown or execution stress increases.
- Separate responses for blocking entries, canceling pending orders and managing existing positions. Each action must be supported, authorized and reconciled.
- A prohibition on automatically increasing exposure merely to recover prior losses; no unbounded martingale or grid-recovery behavior.
- A minimum viable account-size check based on contract size, minimum lot, stop distance, margin and the selected risk mandate.

**Pass evidence:** replay and injected-failure tests show that every entry path obeys the mandate and restarts preserve loss state. If the minimum broker order is too large for the risk budget, the result is no trade.

**Limit:** gap risk, failed exits and broker failures can exceed planned loss. A capital threshold is an operating boundary and stress-test target, not insured capital.

## 2. Require a demonstrated economic advantage for every strategy and filter

**Priority: first. Extends sections 8, 12.2, 13 and 22.4.**

For each strategy, maintain an evidence record containing:

- The economic hypothesis explaining why the opportunity might exist.
- Eligible instruments, regimes and holding horizons.
- Full experiment history, including unsuccessful variants.
- Dataset, code, configuration and cost-model fingerprints.
- Out-of-sample net expectancy, uncertainty, drawdown, turnover and sample dependence.
- Comparison with the existing deterministic baseline under comparable data, costs and risk constraints.
- An appropriate no-trade or cash reference where relevant, with its assumptions disclosed.
- Contribution of each new filter, feature and exit rule when tested separately.

Add an execution-economics gate: do not admit a candidate when conservatively estimated costs consume its supported expected edge. An expected reward/risk ratio or an uncalibrated confidence score is not sufficient evidence of profitability.

Assess both trading costs—spread, commission, slippage, financing and measurable impact—and product overhead such as subscription, data, VPS and AI charges. Avoid counting the same cost twice.

**Pass evidence:** predeclared qualification gates pass on untouched evaluation data and prospective evidence appropriate to the mode. Results remain acceptable under plausible cost stress and nearby parameter choices. Inconclusive evidence stays in research.

## 3. Test whether AI adds value, and address model-memory leakage

**Priority: before activating AI-dependent strategies. Extends sections 3.5, 9 and 13.**

Run matched comparisons of:

1. Deterministic baseline.
2. Baseline plus contextual AI review.
3. Baseline plus the proposed adversarial or deeper review.

Use the same eligible observations, frozen inputs, risk constraints and realistic execution assumptions. Count inference cost, added latency, missed opportunities, invalid output and service outages.

Compare after-cost performance, tail losses, abstention quality and operator workload. More agents agreeing is not statistical evidence of a better trade.

Add a separate historical-AI validity record:

- Model/version and documented training-data cutoff, including uncertainty about that cutoff.
- Whether the evaluation period may overlap the model's learned historical outcomes.
- Provenance of retrieved news, memory and research.
- Whether decisions were actually recorded before outcomes occurred.

Prefer prospective shadow records for evaluating AI's incremental trading value. Historical-date instructions and frozen market snapshots alone cannot remove facts already embedded in model weights. Historical AI tests with unresolved contamination remain exploratory. [7]

**Pass evidence:** the proposed AI policy shows a reproducible benefit for its declared objective after costs and failure effects. If it does not, retain AI for explanation or research where useful; any deterministic-only execution policy still requires its own validation and approval under the existing specification.

## 4. Add strategy capacity and customer crowding limits

**Priority: before increasing capital or distributing a shared strategy. New emphasis; extends sections 10 and 12.**

A strategy's economics may change as order size or the number of users following it increases. Capacity is therefore relevant to both profitability and product demand. [3]

Add:

- A size-versus-execution-cost study for each instrument, session and strategy.
- A tested capital range and conditions that invalidate it.
- Concentration of simultaneous intended orders across users, where observable and lawfully collected.
- Broker throughput and rejection behavior under load.
- Explicit uncertainty where market depth or aggregate customer exposure is unavailable.
- Scaling restrictions when measured costs exceed the qualified range.

Do not treat MT5 tick volume as consolidated traded volume or copy an exchange-volume capacity formula onto a feed that lacks the required data.

**Pass evidence:** incremental size stays within declared cost and risk tolerances. Unknown capacity prevents claims of unlimited scalability. No multi-account execution capability is implied by this requirement.

## 5. Make execution quality and unattended recovery measurable

**Priority: before bounded autonomous demo. Extends sections 12, 14–17 and 22.**

The specification already names these controls. Add a release evidence matrix tying each one to a numeric tolerance, observed result and response.

| Measurement | Required policy |
|---|---|
| Quote age and processing delay | Maximum permitted age by instrument and trading horizon |
| Fill price versus decision benchmark | Cost distribution and permitted deterioration |
| Partial fills, rejections and missed fills | Correct remaining exposure and escalation rules |
| Order outcome uncertainty | No blind resend; explicit reconciliation and incident state |
| Broker/internal position disagreement | New exposure blocked until resolved |
| Recovery duration and data loss | Tested recovery-time and recovery-point objectives |
| Duplicate execution workers | Ownership and fencing prevent concurrent command submission |
| Protection changes | Actual broker protection confirmed; failures remain visible |
| Software upgrades | Authenticated release artifacts, dependency checks and tested rollback |

Build a scenario suite covering gaps, wide spreads, closed markets, margin changes, terminal loss, accepted orders with lost responses, interrupted database writes and restores with open positions.

Use separate engineering and economic gates: a demo account can establish adapter behavior without establishing how a funded account would fill. [6]

**Pass evidence:** actual Windows/MT5 integration and unattended demo runs produce the required records; failure scenarios recover or remain safely restricted. Automated unit-test success alone does not satisfy this gate.

## 6. Add independently checkable performance reporting

**Priority: before public performance claims or paid execution features. Extends sections 13.7, 18.4 and 20.**

Create a performance record that distinguishes:

- Historical simulation, prospective paper, broker demo and any separately authorized live results.
- Actual fees and fills from estimates.
- Realized PnL, unrealized PnL and equity drawdown.
- Deposits and withdrawals from trading returns.
- Strategy changes, account resets and periods of inactivity.
- All included accounts and exclusion rules, preventing selection of only successful accounts.
- Statistical uncertainty and missing or disputed records.

Support export of reproducible reports and reconciliation against broker statements. Record the scope and date of any independent review; a third-party dashboard or broker connection alone does not certify future profitability.

**Pass evidence:** a reviewer can reproduce the published calculations from retained source records. Unexplained discrepancies block publication of verified-performance claims.

## 7. Define a focused product that customers can adopt

**Priority: begin discovery now; build onboarding after the core workflow works. Largely new commercial scope.**

My recommended starting hypothesis is an MT5 research and risk-control workstation for systematic traders who need reproducible testing, clear decisions and dependable paper/demo operation.

Test that hypothesis before expanding to every asset class or customer segment.

Add:

- A clear initial customer profile and supported broker/account matrix.
- Guided Windows/MT5 installation and compatibility checks.
- A first-session workflow: connect approved demo data, validate the feed, run a reproducible example, inspect decisions and confirm the halt control.
- Plain explanations of trades, abstentions, costs and risk restrictions.
- Portable research, trades and audit exports.
- Transparent subscription and operating costs.
- Credential isolation and least privilege; do not claim a permission restriction that the actual broker cannot enforce.
- Support ownership, incident communication and a documented update policy.
- A commercialization review for the chosen jurisdictions and product model, including applicable financial-service, data-redistribution, privacy and promotional requirements.

Customer value should remain visible when the system correctly chooses not to trade.

**Pass evidence:** representative users complete the supported workflow without developer intervention and can explain what the system is permitted to do. Required completion time and support burden are set before the pilot.

## 8. Measure demand and unit economics

**Priority: now, alongside engineering. New commercial scope.**

A feature list cannot establish high demand. Use a small, explicit discovery plan.

Suggested initial discovery scope—not industry benchmarks or evidence of demand:

- Interview 10–15 people within one target customer segment.
- Recruit 5–10 design partners for a paper/demo pilot.
- Identify their most expensive recurring research or operational problem.
- Agree in advance what usage, retention and willingness-to-pay evidence would justify expansion.

Track:

| Metric | What it tests |
|---|---|
| Time to first valid research or paper result | Onboarding friction |
| First-week activation | Whether users reach the intended workflow |
| Four-week retained use | Whether the product stays useful |
| Paid conversion and renewal | Actual willingness to pay |
| Support hours per active account | Operational cost |
| AI, data, hosting and support cost per customer | Sustainable pricing |
| Export and explanation usage | Value outside trade execution |
| Churn reasons | Why users stop |

Keep customer subscription economics separate from the customer's trading PnL. High adoption also requires the capacity restrictions in requirement 4 if customers share execution strategies.

**Pass evidence:** observed repeat use and paid commitments support the commercial hypothesis. If not, change the product scope or pricing instead of adding more AI agents.

## Recommended delivery order

Keep the existing software roadmap. Add these as evidence gates rather than declaring another release complete.

| Order | Concrete deliverable | Exit condition |
|---|---|---|
| 1 | Tested data pipeline, completed account mandate and one strategy evidence record | Reproducible inputs, enforced constraints and qualified after-cost results for the intended mode |
| 2 | Matched AI evaluation and execution-cost/capacity studies | Measured contribution and documented limits |
| 3 | Actual MT5 demo acceptance pack and recovery drill records | Broker lifecycle, protection, reconciliation and failure responses demonstrated |
| 4 | Onboarding pilot, transparent reporting and pricing experiment | Users complete the workflow and show repeat use and willingness to pay |
| Separate future decision | Live deployment mandate and release acceptance | Existing section 22.6 requirements met; explicit authorization and new evidence |

Customer interviews can start immediately. They do not need to wait for all engineering stages.

## Suggested product objective

“Snail AI helps systematic traders research, validate and operate strategies within explicit risk and execution constraints, with reproducible evidence and transparent decisions.”

Measure progress through after-cost results, drawdown behavior, execution reliability, reproducibility and retained paid use. Never substitute a promised win rate, uninterrupted trading activity or a “loss-free” label for these outcomes.

## Sources

Reviewed 12 November 2026. These sources support the factual benchmark and risk statements. The proposed Snail AI requirements, priorities and pilot sizes are recommendations from this review.

1. CFTC — [Customer Advisory: AI Won't Turn Trading Bots into Money Machines](https://www.cftc.gov/LearnAndProtect/AdvisoriesAndArticles/AITradingBots.html).
2. QuantConnect — [Reality Modeling: Key Concepts](https://www.quantconnect.com/docs/v2/writing-algorithms/reality-modeling/key-concepts).
3. QuantConnect — [Statistics: Capacity](https://www.quantconnect.com/docs/v2/lean-engine/statistics/capacity).
4. Interactive Brokers — [Stop Order](https://www.interactivebrokers.com/campus/glossary-terms/stop-order/).
5. NautilusTrader — [Execution Reconciliation](https://nautilustrader.io/docs/latest/concepts/execution/reconciliation/).
6. Alpaca — [Paper Trading](https://docs.alpaca.markets/us/docs/paper-trading). The documented omissions apply to Alpaca's simulator; Snail AI must disclose and test its own.
7. Kelly, Malamud, Schwab and Xu — [Scaling Point-in-Time Language Models](https://www.nber.org/papers/w35247), NBER Working Paper 35247, May 2026. The abstract was available through search indexing; the full paper was not reviewed.


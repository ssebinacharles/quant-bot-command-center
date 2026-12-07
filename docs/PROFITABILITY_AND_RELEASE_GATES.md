# Profitability evidence and release gates

The engineering upgrades improve measurement, reject weak or unknown evidence and constrain execution risk. They do not demonstrate a profitable strategy. No real historical trading dataset, funded performance or independently reconciled broker record was supplied for this build.

## What advances profitability analysis

| Improvement | Implemented behavior | What still needs real evidence |
|---|---|---|
| Net execution economics | One shared stop/target/fee/slippage policy across replay and forward paper; broker-side repricing before demo send | Measured spread distribution, commission, slippage, financing and fill rejection by symbol/session |
| Causal evaluation | Chronological portfolio replay; training selection, test folds and separate final holdout | Sufficient genuine market history across regimes; untouched datasets after any parameter revision |
| Uncertainty | Day-cluster bootstrap, minimum trade/day counts, stressed costs and drawdown rejection | Serial dependence beyond days, broker-specific stress, multiple-testing correction and forward validation |
| Capital discipline | Marked equity including floating losses and entry costs; lot/margin/group limits; daily/weekly/DD stops | Actual broker calculations and gap/outage behavior; limits cannot cap every realized loss |
| Execution quality | Durable intent/command trail, no blind resends, cumulative deal/fee reconciliation | Real terminal tests, delayed fills, disconnects, partial closes, costs and independent statement matching |
| Governance | Build/data fingerprints, qualified local reports, reviewed activation, scheduled evaluation without automatic promotion | Human review, paper/demo forward performance, monitoring and change control |

## Implemented research qualification

The report requires a broker-reported label (not synthetic), at least the configured trade and exit-day counts (hard minimums 20 each), positive holdout PNL, positive stressed holdout PNL, a positive 95% day-cluster bootstrap lower mean-R bound, positive walk-forward test PNL and drawdowns within the plan. Default examples request 100 trades. Small datasets, warmup gaps or invalid metadata can fail the job instead of producing a qualifying report.

These thresholds are engineering gates, not statistically universal proof. Repeatedly rerunning or selecting among holdouts can overfit them. The bootstrap does not correct all serial dependence or repeated experiments. Data origin remains operator-reported. Persist every candidate and rejected experiment; obtain a new holdout after research changes.

## Before considering any future real-money adapter

1. Demonstrate positive net expectancy on genuine, untouched history and subsequent forward-paper/demo data using measured costs; reconcile executions to broker statements.
2. Validate actual Windows builds and broker contract/timestamp behavior, all native stops, account-mode restrictions, duplicate prevention and recovery after terminal/API/network/process failure.
3. Run an extended unattended demo soak across market sessions and closures. Measure latency, missing data, rejected trades, drawdown and costs. Establish external monitoring, paging, backups and recovery drills.
4. Add and independently review any currently unsupported execution model (market/exchange fills, timed exits, reversals, dynamic specs or mandate migration) before using it.
5. Design a separately reviewed live mandate, venue/account authorization and staged deployment. This release provides no switch that activates real-money sending.

The highest-value next input is the user's actual broker demo configuration and an accurate historical/forward dataset. More indicators or a larger language model alone do not supply an edge. Source completeness is different from strategy or broker acceptance.

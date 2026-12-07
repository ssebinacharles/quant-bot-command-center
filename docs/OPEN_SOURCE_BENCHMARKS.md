# Open-source engineering review

Scope: selected official documentation and source excerpts, reviewed for Snail AI v1.0.1/specification 2.1. This is not a full repository audit, benchmark tournament, license audit or profitability comparison. No upstream code was vendored and no upstream trading framework dependency was added. Recommendations are our architectural inference from these examples.

| Project and primary reference | Observed pattern | Application to Snail AI |
|---|---|---|
| [NautilusTrader reconciliation](https://github.com/nautechsystems/nautilus_trader/blob/develop/docs/concepts/execution/reconciliation.md) | Align venue orders/positions with internal event state at startup and during operation | Retain ambiguous outcomes and require reconciliation before recovery. Global entry interlock added; real broker acceptance remains open. |
| [LEAN volume-share slippage](https://github.com/QuantConnect/Lean/blob/master/Common/Orders/Slippage/VolumeShareSlippageModel.cs) | Explicit assumptions about size, available volume and price impact | Calibrate cost assumptions to the broker/feed. Capacity/market-impact modeling remains planned. Missing market volume does not imply zero real-world impact. |
| [Freqtrade lookahead analysis](https://github.com/freqtrade/freqtrade/blob/develop/docs/lookahead-analysis.md) | Compare backtest variants to reveal decisions that depend on future information | Added an original sampled prefix comparison for pre-holdout equity/trades. It is narrower than the upstream tool and cannot certify all features or AI training chronology. |
| [Hummingbot executors](https://github.com/hummingbot/hummingbot-site/blob/main/docs/strategies/v2-strategies/executors/index.md) | Strategy controllers delegate bounded order-state management to executors | Plan explicit position lifecycles, scoped capabilities and durable termination/reconciliation. General orchestration is not implemented in this patch. |

Future reuse must pin a specific revision, review the exact license and required notices, inspect dependencies/security and test the actual broker semantics. Moving-branch links are references, not reproducible dependency pins. Do not label these projects or Snail AI as the world's best based on this limited review.

The most valuable next investment is reliable multi-timeframe data plus actual Windows/MT5 fault acceptance. More indicators or AI agents alone do not establish economic advantage. The specification adds a trial registry, baseline/ablation comparisons, prospective AI evaluation, capacity constraints, independently checkable reporting and demand validation.

# Snail AI — system flow and autonomy boundaries

Software v1.2.0 · engineering checkpoint through master-directive Milestones 0–1.

The v1.2 market-intelligence pathway below is implemented and locally verified using synthetic fixtures. It does not connect new strategies to the execution pathway shown afterward.

```mermaid
flowchart TD
    H["Read-only MT5 history worker"] --> I["Bounded validated native-bar transaction"]
    I --> C{"Requested expected bars committed?"}
    C -->|Partial| E["Persist missing range, cursor and recovery retry"]
    E --> T["Continue independent latest-bar collection"]
    T --> H
    C -->|Covered| N["Advance committed contiguous recovery cursor"]
    N --> F["Versioned per-feature readiness and confirmed evidence"]
    F --> A["One cutoff and observation ceiling across native timeframes"]
    A --> R{"Required frames and features ready?"}
    R -->|No| B["Store blocked snapshot and abstention evidence"]
    R -->|Yes| S["Store aligned context, contradictions and readiness"]
    B --> P["Immutable frozen input/result hashes"]
    S --> P
    P --> V["Authenticated dashboard capture, history and exact replay"]
```

The first chart describes the implemented source workflow. Local tests use synthetic data and mocks. Windows/MT5 operation and profitable performance remain unverified. Configuration, evidence activation and incident recovery require review. Real-money execution is unavailable.

```mermaid
flowchart TD
    D["MT5 bars, quotes and account snapshots"] --> Q{"Data valid and fresh?"}
    Q -->|No| A["Abstain or halt entries"]
    Q -->|Yes| S["Deterministic M1 strategy"]
    S --> G{"Signal and entry gates pass?"}
    G -->|No| A
    G -->|Paper enabled| P["Forward paper fills and exits"]
    G -->|Demo mandate enabled| B["Guarded demo command"]
    B --> R["Broker deals and position reconciliation"]
    R -->|Unknown outcome| A
    R --> L["Audit and performance records"]
    P --> L
    L --> V["Operations dashboard"]
```

The entry gates combine the global stop, supervisor freshness and the relevant data, account, session, exposure and cost checks. Demo additionally requires current qualifying research and the restricted broker mandate. Passing the common interlock alone never authorizes a trade.

**What happens after a fault:**

```mermaid
flowchart TD
    F["Operator stop or interrupted supervisor"] --> H["Persist global entry stop"]
    H --> E["Continue supported exits and reconciliation"]
    E --> C{"Paused, reconciled and supervisor healthy?"}
    C -->|No| H
    C -->|Yes| O["Operator reviews current stop revision"]
    O --> U["Clear global stop; accounts stay paused"]
    U --> M{"Account recovery and enable gates pass?"}
    M -->|No| E
    M -->|Yes| N["Permit new entries within mandate"]
```

An already dispatched request cannot be recalled by the entry stop. Broker-native stops may execute at worse prices during gaps. The system does not send an emergency flatten command.

**How research changes the trading configuration:**

```mermaid
flowchart TD
    D["Labeled historical candles"] --> T["Train and walk-forward evaluation"]
    T --> C["Sampled causality and cost stress checks"]
    C --> H["Untouched holdout assessment"]
    H --> G{"Qualification gates pass?"}
    G -->|No| R["Reject candidate; retain evidence"]
    G -->|Yes| O["Operator reviews candidate"]
    O --> P["Activate paper policy while paused and flat"]
    A["AI research proposals — planned"] -.-> T
    P --> F["Prospective paper observation"]
    F -.-> T
```

The chart summarizes evidence dependencies, not the precise scheduling of every function. Jobs can run on a configured schedule but cannot promote themselves. The causality diagnostic uses only pre-holdout history. Dotted arrows denote proposed AI workflow and future research feedback, not automatic strategy changes.

| Capability | v1.1.0 state | Why it matters |
|---|---|---|
| Market ingestion and baseline M1 assessment | Implemented; external feed acceptance unverified | Supplies timestamped, auditable decisions |
| Forward paper accounting and risk checks | Implemented and locally tested | Exercises the workflow with simulated funds |
| Restricted MT5 demo path | Implemented and mock-tested; actual broker unverified | Separates command reservation from deal evidence |
| Global stop and supervisor interlock | Added and locally tested | Blocks new exposure during unsafe operation |
| Reviewed recovery preserving loss history | Added and locally tested | Prevents a restart from erasing the incident or losses |
| Research and sampled causality diagnostic | Implemented and locally tested | Helps reject weak or causally inconsistent evidence |
| Multi-timeframe data/features, regimes and model interface | Implemented and locally tested; Windows/MT5 acceptance pending | Reproducible research evidence across six intervals |
| Operational fast/deep AI workflow | Planned | Typed analysis and proposals with no execution authority |
| Adaptive portfolio allocation and capacity limits | Planned | Constrains aggregate exposure and scaling |
| Automatic cause-specific recovery | Planned | Requires accepted fault scenarios and no unresolved exposure |
| Verified profitability or loss-free operation | Not established; no loss-free guarantee | Requires real evidence, not a feature claim |

Recommended next implementation milestone: v1.1 data and feature foundation. See the master specification for the full ordered roadmap.


## v1.1 intelligence and recovery workflow

```mermaid
flowchart TD
    C["Versioned market contracts"] --> P["Per-market and timeframe sync plans"]
    P --> W["Read-only MT5 history worker"]
    W --> V{"Closed bars and contract valid?"}
    V -->|No| E["Record error; retry with backoff"]
    E --> P
    V -->|Yes| H["Immutable observations and gap cursor"]
    H --> G{"Expected history complete?"}
    G -->|No| P
    H --> F["Point-in-time features and regime evidence"]
    F --> S["Baseline reference and research model"]
    S --> A["Frozen snapshot and replay verification"]
    A --> D["Intelligence dashboard"]
    G -->|Yes| D
```

There is no arrow from this research evidence to broker execution. Features require a complete current window; the cursor separately records older historical gaps. An earlier snapshot retains its original knowledge even after a gap repair. Fixed UTC grids require source-compatible boundaries and an explicit calendar; automatic DST/holiday discovery is outside this milestone.

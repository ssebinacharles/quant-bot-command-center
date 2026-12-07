# Windows quickstart — source build

Use the `current` folder from the cumulative ZIP. This guide starts a local development service; it does not enable real-money trading. Keep the original ZIP and a separate backup of any existing ledger.

## 1. Install build tools

Install Rust through [rustup](https://rustup.rs/), including the requested Visual Studio C++ build tools on Windows. The project selects Rust 1.99.1. Install [Node.js](https://nodejs.org/en/download) satisfying the frontend's `engines` requirement, and Python 3.10 or newer. Close and reopen PowerShell after installation. Windows/MT5 compilation has not been tested by this release's authoring environment.

In a PowerShell window opened in `current`:

```powershell
cd rust-backend
cargo build --locked --workspace
cargo test --locked --workspace
Copy-Item .env.example .env
cargo run --locked -p snail-api --bin snail-hash-password
```

Type a password of at least 12 characters; it is hidden. Copy only the generated hash into `.env`, inside single quotes:

```dotenv
SNAIL_ADMIN_USER=admin
SNAIL_ADMIN_PASSWORD_HASH='$argon2id$REPLACE_WITH_YOUR_COMPLETE_GENERATED_HASH'
SNAIL_LISTEN=127.0.0.1:3000
DATABASE_URL=sqlite://./snail.db
```

Generate a separate bridge token:

```powershell
node -e "console.log(require('crypto').randomBytes(32).toString('hex'))"
```

Place that value in `SNAIL_BRIDGE_TOKEN` in `.env`. Keep both values private. They are not broker login credentials. Start the API from the `rust-backend` folder so it loads that `.env`:

```powershell
cargo run --locked -p snail-api --bin snail-api
```

The API creates and migrates `snail.db`, obtains its process lock and starts with entries paused. Do not delete the database to bypass a halt.

## 2. Open the dashboard

In a second PowerShell window, from `current`:

```powershell
cd frontend
npm ci --ignore-scripts --no-audit --no-fund
npm run lint
npm run build
npm run dev -- --host 127.0.0.1
```

Open the local URL printed by Vite (normally `http://127.0.0.1:5173`). Click **SIGN IN** and use your administrator credentials. Open **OPERATIONS**. Synthetic visualization mode is separate and disables these controls. Signing in does not enable paper or broker execution.

## 3. Collect data and configure paper

Choose one feed setup per database/account:

- The historical read-only MQL5 EA(s): follow `V05_FORWARD_QUOTES_AND_BROKER_TELEMETRY.md`; verify the broker UTC offset and allow the loopback URL. The EAs cannot trade.
- The optional Python sidecar described below: it publishes account metadata, closed bars and quotes itself. **Do not run the EAs alongside it**.

In Operations, create a paused paper account using intended starting capital. Enter measured round-trip commission, adverse slippage assumptions and, when relevant, financing/holding costs; zero costs are only placeholders. Match symbol names exactly, including any broker suffix.

Load fresh broker symbol specifications into the paper configuration. Set actual trading sessions, UTC holidays/closures and risk groups. The editable example is not a broker calendar. Weekly minute 0 is Monday 00:00 UTC, not Uganda local time. Kampala is UTC+3; account for the broker's own session/DST changes explicitly.

Once quotes, closed bars and telemetry are healthy, enable paper. Baseline rule-based paper collection can run without qualified research. Entries are conditional signals, not forced trades; a long HOLD streak can be correct. Inspect data freshness and the decision reason before changing thresholds.

## 4. Evaluate evidence

Upload accurate M1 history (`.ndjson`, one JSON object per line, or a JSON array) and a reviewed research plan. The plan contains candidate rules, costs, specifications, capital and risk; do not label synthetic prices as broker evidence.

Inspect holdout trades, days, drawdown, net PNL, stressed net PNL, clustered confidence bound and rejection reasons. A qualified candidate still needs operator review. Pause and resolve paper/demo exposure before activation, enter the review note and activate. The new policy remains paused. Daily scheduled evaluation records reports but does not activate them.

## 5. Optional MT5 demo adapter

Use a **dedicated DEMO account** in a local Windows MT5 terminal. The adapter refuses REAL and CONTEST accounts. Install the official `MetaTrader5` Python package into your own virtual environment and record the installed package and terminal build for acceptance testing. This integration has not been exercised against an actual terminal here.

Copy `broker-adapter/config.example.json` to `broker-adapter/config.json`. Set terminal path, demo login/server/currency, executor ID, exact symbols and the build fingerprint shown in Operations. Leave `execute_demo` false while collecting data. The terminal must be connected and permit algorithmic/Python trading for the sidecar's health checks.

From the project root, set the same private bridge token in this PowerShell session:

```powershell
$env:SNAIL_BRIDGE_TOKEN = 'YOUR_PRIVATE_BRIDGE_TOKEN'
python broker-adapter/mt5_demo.py broker-adapter/config.json
```

Use an absolute `journal_path` if launching from different directories; keep and back up that file. Changing or deleting it is not recovery. Run exactly one sidecar for the dedicated account.

Demo setup in Operations requires qualified current-build research, matching evaluated capital/specifications, zero positions/pending orders and an explicit demo acknowledgement. Bind the account while paused. Only after reviewing those conditions, set local `execute_demo` true, restart the sidecar and enable demo entries in Operations. Either switch alone is insufficient.

The adapter supports **request/instant execution, FOK and native SL/TP only**. It rejects market/exchange symbols and strategies requiring timed exits. Broker changes to tick value or margin metadata may also block execution; exact research/specification binding is intentionally conservative. Do not loosen checks merely to make a trade occur.

## If something stops

Read the displayed halt reason and `OPERATIONS_RUNBOOK.md`. Keep the sidecar reconciling, inspect the terminal directly and preserve the database/journal. Recovery requires a flat account, fresh evidence and intact loss guards. Restarting never grants permission to replay an old order.


## Added in v1.1: six-timeframe market intelligence

After starting the API/frontend and signing in, open **Intelligence**. Follow `V11_MARKET_DATA.md` to save your verified market contract and run the read-only MT5 history worker. The existing M1 candle/quote/telemetry bridge remains necessary for the prior paper/demo workflow. The history worker has no order permission and does not enable an account.

Use **Capture current snapshot**, **Saved snapshots**, and **Replay latest** to inspect point-in-time evidence. Confirm native UTC bar alignment, sessions and actual point sizes for all configured markets before treating a green feature cell as usable research input. Broker acceptance and performance evaluation remain separate.

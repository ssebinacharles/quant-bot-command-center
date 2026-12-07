# Snail AI React command center (Rust backend)

This is the preserved dense dark dashboard layout with the API adapter switched
from Django sessions to the Rust service's authenticated bearer token.

**Local run**: `npm ci`, `npm run dev` (Vite proxies `/api` and `/health` to
`SNAIL_RUST_ORIGIN`, default `http://127.0.0.1:3000`).

**Login:** Use the admin user and Argon2 password hash configured in
`rust-backend/.env`. Token is only kept in JS memory; refreshing logs out.

**Live panels:** read Rust database candles, decisions, and **paper** records.
Missing macro, depth, execution and model health data must show unavailable.
SIM is synthetic and separately labelled.

The UI isn't proof of broker execution or API provider connectivity. No order
submission to MT5 exists in this migration foundation.

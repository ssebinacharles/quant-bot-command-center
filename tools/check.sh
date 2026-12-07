#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
python3 -m unittest discover -s tests -v
cd rust-backend
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --workspace
cd ..
python3 tools/http_smoke.py
cd frontend
npm ci --ignore-scripts --no-audit --no-fund
npm run lint
npm run build

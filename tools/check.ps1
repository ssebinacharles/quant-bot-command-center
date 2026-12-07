$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
function Check-Code { if ($LASTEXITCODE -ne 0) { throw "Check failed: $LASTEXITCODE" } }
python -m unittest discover -s tests -v; Check-Code
Set-Location rust-backend
cargo fmt --all -- --check; Check-Code
cargo test --locked --workspace; Check-Code
cargo clippy --locked --workspace --all-targets -- -D warnings; Check-Code
cargo build --locked --workspace; Check-Code
Set-Location ..
python tools/http_smoke.py; Check-Code
Set-Location frontend
npm ci --ignore-scripts --no-audit --no-fund; Check-Code
npm run lint; Check-Code
npm run build; Check-Code

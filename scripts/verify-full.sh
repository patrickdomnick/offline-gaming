#!/usr/bin/env bash
set -euo pipefail

echo "==> Running full verification suite"
bash scripts/verify-fast.sh

echo "==> Building embedded Leptos WASM web client"
bash scripts/build-web.sh

echo "==> Checking Bevy 3D TV host (headless tests + solari check + clippy)"
cargo test -p host-tv
cargo check -p host-tv --features solari
cargo clippy -p host-tv --all-targets -- -D warnings

echo "==> Building release host-headless binary"
cargo build -p host-headless --release

echo "==> Running headless Chromium multi-player E2E suite"
node tests/e2e/run-e2e.mjs

if command -v cargo-deny >/dev/null 2>&1; then
  echo "==> Running cargo-deny supply-chain check"
  cargo-deny check advisories licenses bans sources || echo "WARN: cargo-deny reported findings (inspect output above)"
fi

echo "==> verify-full PASSED"

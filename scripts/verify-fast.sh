#!/usr/bin/env bash
set -euo pipefail

echo "==> Running fast single-developer verification (<10s warm)"
node scripts/check-contracts.mjs
node scripts/classify-dependabot-pr.mjs --self-test
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
echo "==> verify-fast PASSED"

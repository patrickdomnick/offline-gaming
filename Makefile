.PHONY: help setup build-web dev run-headless run-tv run-tv-solari \
        verify-fast verify-full e2e audit contracts clean

SHELL := /usr/bin/env bash
.DEFAULT_GOAL := help

TV_FEATURES ?= desktop-audio,gamepad

help: ## Show available targets
	@grep -E '^[a-zA-Z0-9_-]+:.*?## .*$$' $(MAKEFILE_LIST) \
		| awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}'

setup: ## Install wasm32 target, wasm-bindgen-cli, cargo-deny, and playwright-core
	bash scripts/setup-tools.sh

build-web: ## Build Leptos WASM web client into crates/server/web-dist
	bash scripts/build-web.sh

dev: build-web ## Build web client and run headless LAN server in debug mode
	cargo run -p host-headless

run-headless: build-web ## Build web client and run release headless LAN server
	cargo run --release -p host-headless

run-tv: build-web ## Build web client and launch Bevy 3D TV host (audio + gamepad)
	cargo run --release -p host-tv --features "$(TV_FEATURES)"

run-tv-solari: build-web ## Launch Bevy 3D TV host with experimental Solari raytracing
	cargo run --release -p host-tv --features "desktop-audio,gamepad,solari"

contracts: ## Run fast offline, SHA-pinning, release manifest, and wiki link guards
	node scripts/check-contracts.mjs

verify-fast: contracts ## Fast single-dev loop (contracts + fmt + default-member clippy & tests)
	cargo fmt --all -- --check
	cargo clippy --all-targets -- -D warnings
	cargo test

e2e: build-web ## Build headless host and run Playwright Chromium E2E playtests
	cargo build -p host-headless --release
	node tests/e2e/run-e2e.mjs

audit: ## Run cargo-deny and cargo-audit supply-chain checks
	cargo deny check
	@if command -v cargo-audit >/dev/null 2>&1; then \
		cargo audit; \
	else \
		echo "note: cargo-audit not installed locally (enforced in CI security.yml)"; \
	fi

verify-full: contracts audit ## Full verification (workspace clippy, tests, WASM, E2E, host-tv features)
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test
	$(MAKE) e2e
	cargo test -p host-tv
	cargo check -p host-tv --features "desktop-audio,gamepad,solari"

clean: ## Remove Rust build artifacts, built web bundle, and test outputs
	cargo clean
	rm -rf crates/server/web-dist/pkg crates/server/web-dist/*.wasm crates/server/web-dist/*.js crates/server/web-dist/*.css
	rm -rf test-results playwright-report

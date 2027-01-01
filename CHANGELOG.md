# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Releases and changelog entries are automated with [Release Please](https://github.com/googleapis/release-please-action).

## [0.1.0] - 2027-01-01

### Added

- Initial Rust workspace scaffolding (`platform-core`, `game-cabo`, `offline-gaming-server`, `host-headless`, `client-web`, `host-tv`).
- Shared `GameModule` trait, schema-driven rule engine (`RuleFieldSchema`, `RulePreset`, `validate_rules_against_schema`), PlayLink avatar catalog, and WebSocket/TV snapshot protocol.
- GitHub Actions CI, CodeQL, Dependabot auto-merge, `cargo-deny` / `cargo-audit` security checks, Release Please automation, and cross-platform release binary workflows.
- Architecture Decision Records (ADRs), living specifications, repository map, and GitHub Wiki documentation under `docs/`.

# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Releases and changelog entries are automated with [Release Please](https://github.com/googleapis/release-please-action).

## [0.2.0](https://github.com/patrickdomnick/offline-gaming/compare/v0.1.0...v0.2.0) (2027-01-02)


### Features

* add visual packs, table scene spec, and 8-seat room support ([a00b16e](https://github.com/patrickdomnick/offline-gaming/commit/a00b16e7bcd3e1c5c5390e4a60cc566da954e72d))
* **games:** implement uno, flip7, flip7-vengeance, nope, skyjo, exploding-kittens, and wizard ([05dceb0](https://github.com/patrickdomnick/offline-gaming/commit/05dceb0304adeb3bc65bba606335dbe014c4c40c))
* implement game-cabo 2nd edition engine and docs/ci ([9ae8f99](https://github.com/patrickdomnick/offline-gaming/commit/9ae8f993042d43c38cb4ca0beb11590b67ed2b07))
* implement server, leptos wasm client, and bevy 3d tv host ([09243d6](https://github.com/patrickdomnick/offline-gaming/commit/09243d6b9482379e7d248e714e5361322287d490))
* **ui,tv:** add modded 8-game leptos client and data-driven bevy 3d table ([6ab5ea6](https://github.com/patrickdomnick/offline-gaming/commit/6ab5ea6b60cdabb868b47a3aded612b3ee1bde2a))


### Bug Fixes

* **ci:** fix release-please workspace versioning and cargo-audit permissions ([e8d5f71](https://github.com/patrickdomnick/offline-gaming/commit/e8d5f713b4d8d21d40ad74cb646b08ec51df4627))

## [0.1.0] - 2027-01-01

### Added

- Initial Rust workspace scaffolding (`platform-core`, `game-cabo`, `offline-gaming-server`, `host-headless`, `client-web`, `host-tv`).
- Shared `GameModule` trait, schema-driven rule engine (`RuleFieldSchema`, `RulePreset`, `validate_rules_against_schema`), PlayLink avatar catalog, and WebSocket/TV snapshot protocol.
- GitHub Actions CI, CodeQL, Dependabot auto-merge, `cargo-deny` / `cargo-audit` security checks, Release Please automation, and cross-platform release binary workflows.
- Architecture Decision Records (ADRs), living specifications, repository map, and GitHub Wiki documentation under `docs/`.

# Changelog

All notable changes to `pokerhindsight/parsers` (`pokerhindsight-hh`, `pokerhindsight-hh-cli`, and `bindings/python/`) will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-22

Initial open-core MIT release of the 100% offline poker hand history parser, exact-integer chip-conservation validator, and OHH/PHH codec suite.

### Added

- **Core Library (`pokerhindsight-hh`):**
  - Exact-integer minor-unit representation [`AmountUnits(i64)`](crates/pokerhindsight-hh/src/model.rs) with checked arithmetic, `scale_decimal_places`, strict decimal parsing (rejects silent rounding), and display-only `to_bb`.
  - Canonical `Hand`, `Player`, `Action`, `BoardRuns`, `PotAward`, `Straddle`, `Cashout`, `Bounty`, and `TournamentSummary` data model with deterministic `BLAKE3-128` `hand_fingerprint` digests (`"{room}:{room_hand_id}"`).
  - `HandValidator` verifying seat uniqueness, blind/ante sanity, action ordering, theoretical side-pot slices (`HandValidator::compute_side_pots`), and exact-integer chip conservation across antes/BBA, blinds, straddles, dead blinds, calls/bets/raises/all-ins, uncalled returns, rake, jackpot, bounties, and EV cashouts.
  - Five built-in offline room parsers implementing `HandParser` and registered in `ParserRegistry::with_defaults()`:
    - **PokerStars** (`pokerstars`): Cash, Zoom, MTT Freezeout/PKO/BBA, RIT/3x, EV Cashout, walks, uncalled returns, split pots, and multi-bullet tournament summaries.
    - **GGPoker PokerCraft** (`ggpoker`): Cash, Rush & Cash, MTT Freezeout/PKO/Mystery Bounty/BBA, straddles, RIT/3x, EV Cashout, anonymous room flag (`is_anonymous_room = true`), and `.txt`/`.zip` tournament summaries.
    - **Winamax** (`winamax`): Cash (EUR), GoFast, MTT KO / Expresso.
    - **WPN / ACR** (`wpn_acr`): Cash, Blitz, MTT PKO/BBA, and side pots.
    - **CoinPoker** (`coinpoker`): Cash and MTT (USDT / CHP), straddles, uncalled returns, and RIT.
  - Streaming `.zip`, BOM-stripping, and CRLF-normalizing reader (`archive`) with configurable `ArchiveLimits` (entry count, single/total uncompressed byte caps, and path-traversal rejection).
  - Source-anchored `ParseDiagnostic` entries (1-based `line`/`column` spans, severity, code, and truncated `raw_snippet`) preserving subsequent valid hands on non-fatal anomalies.
  - Lossless **Open Hand History (OHH v1.4.6 JSON/JSONL)** codec (`ohh`) and **UofT Poker Hand History (PHH TOML)** codec (`phh`), including bare external PHH import support.
  - Zero `unsafe` code (`unsafe_code = "forbid"` via workspace lints) and strictly permissive dependencies (MIT / Apache-2.0 / Zlib / CC0-1.0 / Unlicense).
  - Runnable examples: `parse_and_validate` and `convert_ohh_phh`.
- **Standalone CLI (`pokerhindsight-hh-cli` / `pokerhindsight-hh`):**
  - `parse`, `validate` (with `--strict` and `--json`), `convert` (`--to ohh` / `--to phh`), and `debug` (side-pot slices, board runs, player ledger, and 1-based diagnostics).
- **Optional Python Bindings (`bindings/python/`):**
  - Standalone PyO3/maturin package (`pokerhindsight-hh-py`, abi3 Python 3.9+) kept outside the root Cargo workspace, exposing `parse_str`, `parse_zip_bytes`, `to_ohh_json`, and `to_phh_toml`.
- **Community, Docs & CI:**
  - Custom banner (`assets/banner.svg`), comprehensive `README.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, GitHub issue templates (`new-poker-room.yml`, `parser-bug.yml`, `config.yml`), and `PULL_REQUEST_TEMPLATE.md`.
  - GitHub Actions CI covering `rustfmt`, `clippy --all-targets -- -D warnings`, workspace tests, `rustdoc -D warnings`, `cargo package --list` + `cargo publish --dry-run`, runnable examples, copyleft license checks, and Python binding checks.

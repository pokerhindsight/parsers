<p align="center">
  <img src="assets/banner.svg" alt="pokerhindsight/parsers — offline exact-integer poker hand history parser, chip-conservation validator, and OHH/PHH codec" width="100%" />
</p>

<p align="center">
  <strong>Offline, exact-integer poker hand history parsing, chip-conservation validation, and lossless OHH v1.4 / PHH TOML codecs in pure Rust (with Python bindings).</strong>
</p>

<p align="center">
  <a href="https://github.com/pokerhindsight/parsers/actions/workflows/ci.yml"><img src="https://github.com/pokerhindsight/parsers/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT-10B981?style=flat-square" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/rust-1.89%2B-F74C00?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.89+" />
  <img src="https://img.shields.io/badge/OHH-v1.4.6%20JSON-0EA5E9?style=flat-square" alt="OHH v1.4.6 JSON" />
  <img src="https://img.shields.io/badge/PHH-TOML-6366F1?style=flat-square" alt="PHH TOML" />
  <img src="https://img.shields.io/badge/deps-zero%20GPL-059669?style=flat-square" alt="Zero GPL dependencies" />
  <img src="https://img.shields.io/badge/mode-100%25%20offline-0F172A?style=flat-square" alt="100% Offline" />
</p>

<p align="center">
  <a href="#why-pokerhindsight-hh">Why pokerhindsight-hh</a> ·
  <a href="#supported-rooms">Supported Rooms</a> ·
  <a href="#cli-quickstart">CLI</a> ·
  <a href="#rust-library">Rust</a> ·
  <a href="#python-bindings">Python</a> ·
  <a href="#add-your-poker-room">Contribute</a>
</p>

---

> **Compliance Guardrail:** `pokerhindsight-hh` is strictly for **100% offline post-session ingestion** of explicit `.txt`, `.hh`, `.log`, `.zip` exports or user-selected folders. It intentionally contains **zero** live HUD, table scraping, screen capture, memory reading, process hooking, OS process scanning, or background file-tailing/watching code.

## Why `pokerhindsight-hh`?

- **Exact-integer chip conservation (`AmountUnits(i64)`):** Stacks, blinds, antes/BBA, straddles, bets, side pots, uncalled returns, rake, jackpot, bounties, and EV cashouts use exact `i64` minor units with checked arithmetic and strict decimal parsing (rejects silent rounding). Zero floating-point drift.
- **Built-in legality & pot validator (`HandValidator`):** Recomputes every player's `committed`, `uncalled_returned`, `collected`, `cashout`, `invested`, and `net_won_units`, derives missing positions, slices theoretical side pots, and flags exact discrepancies with source-anchored 1-based `line:column` `ParseDiagnostic` spans.
- **Hardened streaming ingestion:** BOM-stripping, CRLF-normalizing `.txt`/`.hh`/`.log`/`.zip` reader with configurable `ArchiveLimits` (entry count, single/total uncompressed byte caps, and zip-slip path-traversal rejection).
- **Five major rooms + lossless open standards:** First-class PokerStars, GGPoker PokerCraft, Winamax, WPN/ACR, and CoinPoker parsers outputting canonical Rust structs, **OHH v1.4.6 JSON/JSONL**, and **UofT PHH TOML** (plus bare external PHH import).
- **Deterministic deduplication:** Every hand carries a 16-byte `BLAKE3-128` `hand_fingerprint` digest of `"{room}:{room_hand_id}"`.
- **Fast & memory-safe:** `#![forbid(unsafe_code)]` across the entire workspace. Measured **~17,883 hands/sec (20.5 MB/s)** single-threaded in `--release` mode across all 8 plain-text fixtures in this repo (13 hands × 2,000 iterations = 26,000 hands in 1.454s, including auto-detection, BOM/CRLF normalization, `BLAKE3-128` fingerprinting, and full `HandValidator` verification).
- **Optional Python bindings:** Standalone PyO3/`maturin` package in [`bindings/python/`](bindings/python/) (abi3 Python 3.9+) kept outside the root Cargo workspace so Rust builds stay zero-friction.
- **Permissive-only dependency tree:** Strictly MIT / Apache-2.0 / Zlib / CC0-1.0 / Unlicense — zero GPL/AGPL dependencies, enforced in CI.

## Architecture Pipeline

```mermaid
flowchart LR
    A["Raw HH (.txt / .hh / .log / .zip)"] --> B["Streaming Reader (BOM / CRLF / ArchiveLimits)"]
    B --> C["Room Parser (auto-detect or forced RoomId)"]
    C --> D["Canonical Hand (AmountUnits i64 + BLAKE3-128)"]
    D --> E["HandValidator (Conservation + Side Pots + Diagnostics)"]
    E --> F["OHH v1.4.6 JSON / JSONL"]
    E --> G["UofT PHH TOML"]
    E --> H["pokerhindsight-hh CLI"]
    E --> I["Python (PyO3 / maturin)"]
```

## Workspace Crates

| Path | Role |
|---|---|
| [`crates/pokerhindsight-hh`](crates/pokerhindsight-hh) | Core MIT library: 5 room parsers, `AmountUnits`, `HandValidator`, `archive`, `ohh`, `phh`, and runnable `examples/`. |
| [`crates/pokerhindsight-hh-cli`](crates/pokerhindsight-hh-cli) | Standalone offline CLI binary (`pokerhindsight-hh`: `parse`, `validate`, `convert`, `debug`). |
| [`bindings/python`](bindings/python) | Optional standalone PyO3 / `maturin` bindings (`pokerhindsight-hh-py`, excluded from root Cargo workspace). |

## Supported Rooms

| Room | `RoomId` | Cash | MTT / PKO / Mystery | Fast-Fold | Straddles / RIT / Cashout | Summaries | Anonymous |
|---|---|---|---|---|---|---|---|
| **PokerStars** | `pokerstars` | Yes | Freezeout, PKO, Mystery, BBA | Zoom | Straddles, RIT/3x, EV Cashout | Yes (multi-bullet) | `false` |
| **GGPoker PokerCraft** | `ggpoker` | Yes | Freezeout, PKO, Mystery, BBA | Rush & Cash | Straddles, RIT/3x, EV Cashout | Yes (`.txt` / `.zip`) | `true` |
| **Winamax** | `winamax` | Yes (EUR) | KO / Expresso | GoFast | — | Planned | `false` |
| **WPN / ACR** | `wpn_acr` | Yes | PKO, BBA | Blitz | — | Planned | `false` |
| **CoinPoker** | `coinpoker` | Yes (USDT/CHP) | MTT | — | Straddles, RIT/3x | Planned | `false` |

### Edge-Case Coverage

| Edge Case | Handled | Notes |
|---|---|---|
| Big Blind Ante (BBA) & classic antes | Yes | Pooled into main pot during side-pot slicing |
| Walks & uncalled bet returns | Yes | Exact return accounting (`is_walk()`, `uncalled_returned_units`) |
| Multi-way side pots & split pots | Yes | `HandValidator::compute_side_pots` verifies eligible seats & amounts |
| Run-It-Twice / 3x (`BoardRuns`) | Yes | Separate run indexing (`run_index`) on boards, actions, and pot awards |
| All-in EV Cashout & insurance fees | Yes | Tracks `cashout_units`, `fee_units`, and logs `ev_cashout_variance_delta` |
| Anonymous villain pools | Yes | Sets `is_anonymous_room = true` (e.g., GGPoker PokerCraft) |
| UTF-8 BOM, CRLF & lossy UTF-8 | Yes | Normalized cleanly; lossy bytes emit a `lossy_utf8` warning |
| Zip bombs & path traversal | Yes | Enforced by `ArchiveLimits` and `unsafe zip entry path` rejection |
| Partial/malformed hands | Yes | Source-anchored 1-based `line:column` `ParseDiagnostic`; preserves later hands |

## CLI Quickstart

Install or run directly from the workspace:

```bash
cargo run -p pokerhindsight-hh-cli -- parse fixtures/ggpoker/pokercraft_export_bundle.zip
```

Actual output:

```text
files=3 hands=3 (valid=3, warnings=0, invalid=0) summaries=1 diagnostics=1
  [ggpoker] cash #RC991002345 (Nlhe, anon=true, pot=6350, rake=150, runs=1, status=Valid)
  [ggpoker] cash #HD882001234 (Nlhe, anon=true, pot=40000, rake=800, runs=2, status=Valid)
  [ggpoker] mtt #TM774512001 (Nlhe, anon=true, pot=39000, rake=0, runs=1, status=Valid)
  [ggpoker] summary #184220911 'Mystery Bounty Main Event, Hold'em No Limit' variant=mystery_bounty bullets=2 invested=42000 payout=68500 bounty=125000 net=151500
```

Validate chip conservation strictly (warnings fail the exit code):

```bash
cargo run -p pokerhindsight-hh-cli -- validate fixtures/pokerstars/mtt_pko_bba_sidepot.txt --strict
# validate: valid=1 warnings=0 invalid=0 diagnostics=0
```

Inspect per-hand accounting, side-pot slices, board runs, and diagnostics:

```bash
cargo run -p pokerhindsight-hh-cli -- debug fixtures/pokerstars/mtt_pko_bba_sidepot.txt
```

Actual output:

```text
=== [VALID] PokerStars Hand #254002001001 (fp=1b7deb4521b1d99308205b7a57e580ce) ===
  source=fixtures/pokerstars/mtt_pko_bba_sidepot.txt:1..39 format=mtt type=nlhe fast_fold=false anon=false currency=CHP scale=1 blinds=500/1000 ante=1000(bba)
  pot=61000 rake=0 jackpot=0 walk=false cashouts=0 bounties=1 board_runs=1
  board[0]: As 8c 3d Kh 2s
  side_pot[0]: amount=31000 eligible_seats=[1, 2, 3]
  side_pot[1]: amount=30000 eligible_seats=[2, 3]
  seat | pos | name | start | committed | uncalled | collected | cashout | net | bounty_won
     1 | BTN | Shorty | 10000 | 10000 | 0 | 31000 | 0 | 21000 | 0
     2 |  SB | MidStack | 25000 | 25000 | 0 | 0 | 0 | -25000 | 0
     3 |  BB | Hero | 40000 | 26000 | 0 | 30000 | 0 | 4000 | 1125
     4 | UTG | Fold1 | 30000 | 0 | 0 | 0 | 0 | 0 | 0
     5 |  MP | Fold2 | 30000 | 0 | 0 | 0 | 0 | 0 | 0
     6 |  CO | Fold3 | 30000 | 0 | 0 | 0 | 0 | 0 | 0
```

Convert to Open Hand History (OHH v1.4.6 JSON/JSONL) or UofT PHH (TOML):

```bash
cargo run -p pokerhindsight-hh-cli -- convert fixtures/pokerstars/cash_6max_nl100_rit_cashout.txt --to ohh
cargo run -p pokerhindsight-hh-cli -- convert fixtures/pokerstars/mtt_pko_bba_sidepot.txt --to phh
```

## Rust Library

```rust
use std::path::Path;
use pokerhindsight_hh::{ohh, phh, HandValidator, ParserRegistry};

let registry = ParserRegistry::with_defaults();
let report = registry.parse_path(Path::new("fixtures/ggpoker/pokercraft_export_bundle.zip"))?;

for hand in &report.hands {
    let side_pots = HandValidator::compute_side_pots(hand);
    println!(
        "{} #{} fp={} net={:?} pots={} status={:?}",
        hand.room.display_name(),
        hand.room_hand_id,
        hand.hand_fingerprint_hex(),
        hand.hero_net_won_units(),
        side_pots.len(),
        hand.validation_status,
    );
    let _ohh_json = ohh::to_ohh_json(hand)?;
    let _phh_toml = phh::to_phh_toml(hand)?;
}
```

### Runnable Examples

```bash
cargo run -p pokerhindsight-hh --example parse_and_validate
cargo run -p pokerhindsight-hh --example convert_ohh_phh
```

You can also pass any custom file, `.zip` archive, or directory path after `--`:

```bash
cargo run -p pokerhindsight-hh --example parse_and_validate -- fixtures/ggpoker/pokercraft_export_bundle.zip
```

## Python Bindings

The optional PyO3/`maturin` bindings in [`bindings/python/`](bindings/python/) pass UTF-8 JSON/TOML across the FFI boundary so 64-bit integer `AmountUnits` and diagnostics stay exact:

```bash
cd bindings/python
pip install maturin
maturin develop --release
```

```python
import json
from pathlib import Path
import pokerhindsight_hh

raw = Path("fixtures/pokerstars/mtt_pko_bba_sidepot.txt").read_text(encoding="utf-8")
report = json.loads(pokerhindsight_hh.parse_str(raw))
print(f"valid={report['hands_valid']} warnings={report['hands_with_warnings']}")

zip_bytes = Path("fixtures/ggpoker/pokercraft_export_bundle.zip").read_bytes()
zip_report = json.loads(pokerhindsight_hh.parse_zip_bytes(zip_bytes))

hand_json = json.dumps(report["hands"][0])
ohh_json = pokerhindsight_hh.to_ohh_json(hand_json)
phh_toml = pokerhindsight_hh.to_phh_toml(hand_json)
```

## Add Your Poker Room

Play on a room that isn't supported yet — or spotted a subtle rake, bounty, or localization quirk? We built `pokerhindsight-hh` specifically so adding a new room takes one focused file implementing [`HandParser`](crates/pokerhindsight-hh/src/traits.rs), one sanitized fixture, and zero boilerplate.

- **Read the 5-step guide:** [`CONTRIBUTING.md`](CONTRIBUTING.md)
- **Request a room (with anonymized sample):** [New Poker Room template](.github/ISSUE_TEMPLATE/new-poker-room.yml)
- **Report a conservation mismatch or bug:** [Parser Bug template](.github/ISSUE_TEMPLATE/parser-bug.yml)

### Open Roadmap

| Item | Type | Status | How to Help |
|---|---|---|---|
| **iPoker Network** | New room | Open | Submit sanitized cash/MTT samples or a `HandParser` PR |
| **888poker** | New room | Open | Submit sanitized Snap/MTT samples |
| **PartyPoker** | New room | Open | Submit sanitized FastForward/PKO samples |
| **Ignition / Bovada** | New room | Open | Submit anonymous zone/MTT samples (`is_anonymous_room = true`) |
| **PLO / PLO5** | Game variant | Open | Expand 4/5-card hole-card parsing & validation |
| **ClubGG** | New room | Open | Submit sanitized club export samples |
| **Winamax / WPN / CoinPoker Summaries** | Summaries | Open | Implement `TournamentSummary` parsing (`supports_summaries() = true`) |

If `pokerhindsight-hh` saves you from debugging floating-point pot drift or writing another fragile regex parser, consider starring the repo so other poker devs can find it!

## Documentation & Policies

- [Contributing Guide](CONTRIBUTING.md) — room parser recipe, fixture sanitization, and verification checklist
- [Changelog](CHANGELOG.md) — release history (`v0.1.0`)
- [Security & Offline Compliance Policy](SECURITY.md) — private reporting, archive limits, and zero-HUD guardrail
- [Code of Conduct](CODE_OF_CONDUCT.md) — Contributor Covenant v2.1
- [crates.io Release Checklist](docs/CRATES_IO_RELEASE.md) — metadata, packaging, and publish steps

## License

Licensed under the [MIT License](LICENSE-MIT).

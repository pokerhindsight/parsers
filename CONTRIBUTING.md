# Contributing to `pokerhindsight/parsers`

Thank you for helping keep open-core poker hand history parsing fast, exact, and up to date! This repository produces the MIT-licensed [`pokerhindsight-hh`](crates/pokerhindsight-hh) crate, the [`pokerhindsight-hh-cli`](crates/pokerhindsight-hh-cli) binary, and optional [`bindings/python/`](bindings/python/) bindings.

Whether you are adding a brand-new poker room, tightening an edge case (straddles, Run-It-Twice/3x, Mystery Bounty, BBA, EV Cashout), or submitting a sanitized fixture, you are very welcome here.

---

## Non-Negotiable Repository Rules

Before opening a PR, make sure your change satisfies every rule below:

1. **100% Offline Post-Session Only:**
   - **Never** add live HUDs, table scraping, screen capture, memory reading, process hooking, OS process scanning, or background file-tailing/watching.
   - Parsers strictly consume already-exported `.txt`/`.hh`/`.log`/`.zip` text or bytes passed in explicitly.
2. **MIT License & Permissive Dependencies Only:**
   - All contributions are licensed under the [MIT License](LICENSE-MIT).
   - Keep Cargo dependencies minimal and strictly permissive (**MIT / Apache-2.0 / BSD-3-Clause / ISC / Zlib / CC0-1.0 / Unlicense**). Zero GPL/AGPL code, zero copyleft test fixtures, and zero SaaS/auth/billing/telemetry dependencies.
3. **Exact Integer Arithmetic (`AmountUnits(i64)`):**
   - Never use `f64` or `f32` for stacks, blinds, bets, pots, rake, jackpot, cashout fees, bounties, or chip-conservation checks.
4. **Zero Personal Data in Fixtures:**
   - Always sanitize real screen names, account IDs, emails, and private table identifiers before committing fixtures or opening issues.

---

## Quick Paths to Contribute

- **Request a new poker room:** Open a [New Poker Room issue](.github/ISSUE_TEMPLATE/new-poker-room.yml) with 1–3 anonymized sample hands.
- **Report a parse bug or conservation mismatch:** Open a [Parser Bug issue](.github/ISSUE_TEMPLATE/parser-bug.yml) with a minimal redacted reproduction and `pokerhindsight-hh debug` output.
- **Ship a new room parser:** Follow the 5-step recipe below!

---

## Recipe: Adding a New Poker Room Parser

### Step 1 — Define or Reuse `RoomId`

In [`crates/pokerhindsight-hh/src/model.rs`](crates/pokerhindsight-hh/src/model.rs), check whether the room already exists in `RoomId`. If adding a new room, update:
- enum variant (use `#[serde(rename = "...")]` if snake_case differs from the identifier you want on the wire)
- `RoomId::as_str()`
- `RoomId::display_name()`
- `RoomId::is_anonymous_room()` (return `true` only when the room exports masked villain identities, like GGPoker PokerCraft)
- `FromStr` implementation

Update the matching CLI `RoomArg` enum in [`crates/pokerhindsight-hh-cli/src/main.rs`](crates/pokerhindsight-hh-cli/src/main.rs) so `--room <name>` works cleanly too.

### Step 2 — Implement `HandParser`

Create `crates/pokerhindsight-hh/src/rooms/<room>.rs`, export the module in [`crates/pokerhindsight-hh/src/rooms/mod.rs`](crates/pokerhindsight-hh/src/rooms/mod.rs), and implement [`HandParser`](crates/pokerhindsight-hh/src/traits.rs):

```rust
use crate::model::RoomId;
use crate::traits::{HandParser, ParseReport};

pub struct ExampleRoomParser;

impl HandParser for ExampleRoomParser {
    fn room_id(&self) -> RoomId {
        RoomId::Generic // replace with your RoomId variant
    }

    fn detect(&self, text: &str) -> bool {
        // Fast, unambiguous header check (avoid colliding with existing rooms).
        text.contains("ExamplePoker Hand #")
    }

    fn parse_str(&self, input: &str, source_name: Option<&str>) -> ParseReport {
        // `input` is already BOM-stripped and LF-normalized by ParserRegistry.
        // 1. Split into hand/summary blocks using `crate::rooms::split_blocks`.
        // 2. Parse exact integer amounts using `AmountUnits::from_decimal_str` / `parse_amount`.
        // 3. Emit non-fatal anomalies as `ParseDiagnostic` with 1-based line/column spans.
        // 4. `ParserRegistry` automatically runs `HandValidator::validate_and_finalize`.
        todo!()
    }

    fn supports_summaries(&self) -> bool {
        false
    }
}
```

Reuse the shared helpers in [`crates/pokerhindsight-hh/src/rooms/mod.rs`](crates/pokerhindsight-hh/src/rooms/mod.rs):
- `split_blocks` — splits normalized input into `(start_line_1based, end_line_1based, chunk)`
- `detect_currency_and_symbol`, `parse_amount`, `parse_money_with_currency`
- `parse_seat_line`, `parse_summary_pot_line`, `match_player_prefix`, `strip_all_in_suffix`, `parse_raise_to`
- `parse_cards_list`, `extract_bracketed_groups`, `parse_datetime_utc`
- `diag_warning` — builds source-anchored `ParseDiagnostic` warnings

Register the parser inside `ParserRegistry::with_defaults()` in [`crates/pokerhindsight-hh/src/traits.rs`](crates/pokerhindsight-hh/src/traits.rs).

### Step 3 — Sanitize & Add Golden Fixtures

Place anonymized fixtures under `fixtures/<room>/`.

#### Fixture Sanitization Guide
Before committing any file to `fixtures/`:
- Replace all real screen names consistently across seat headers, actions, uncalled returns, collections, and summary lines (e.g., `Hero`, `Alice`, `Bob`, `Villain1`, or synthetic hex tokens for anonymous rooms).
- Scrub emails, account numbers, IP addresses, and real private/home-game table names.
- Replace real hand/tournament IDs with sequential synthetic IDs (e.g., `100001001`, `99001122`).
- Double-check your diff with `git diff fixtures/` before opening the PR.

Try to cover the real edge cases your room exports:
- Cash games (including fast-fold, straddles, Run-It-Twice/3x, and EV Cashout if supported)
- MTT Freezeout and PKO / Mystery Bounty with **Big Blind Ante (BBA)** and classic ante
- Walk, uncalled bet return, side pots, and split pots (odd-chip awards)
- Multi-bullet tournament summary (if `supports_summaries() == true`)
- Partial/malformed line resilience (emits `ParseDiagnostic` while preserving subsequent valid hands)

### Step 4 — Satisfy `HandValidator` Invariants

Every parsed [`Hand`](crates/pokerhindsight-hh/src/model.rs) must pass `HandValidator::validate_and_finalize(&mut hand)` with `ValidationStatus::Valid` on clean fixtures (and `ValidWithWarnings` on intentionally degraded inputs):

- Unique seats, valid `button_seat`, non-negative `sb_units` / `bb_units`, deterministic `hand_fingerprint` (`BLAKE3-128("{room}:{room_hand_id}")`).
- Exact integer chip conservation across all players:
  - Total contributed (antes/BBA, blinds, straddles, dead blinds, calls, bets, raises, all-ins) minus uncalled returns equals pot total (awards + rake + jackpot).
  - Player `net_won_units` sums cleanly to `-(rake_units + jackpot_units)` (accounting for EV cashout payouts/fees if present).
- Accurate multi-run board indexing (`BoardRuns`, `run_index`) for Run-It-Twice/3x.
- Proper `is_anonymous_room` propagation when villain identities are masked.
- Non-fatal parser anomalies emit source-anchored `ParseDiagnostic` entries (1-based `line`, `column`, `code`, `message`, `raw_snippet`) without panicking or dropping later hands in the file.

### Step 5 — Verify Golden Tests & OHH / PHH Round-Trips

Add integration tests under `crates/pokerhindsight-hh/tests/` asserting:
1. Exact room metadata, stakes, blinds/antes, pots, rake, bounties, cashouts, and `hero_net_won_units()`.
2. `ValidationStatus::Valid` (zero warnings, zero errors) on clean fixtures.
3. Lossless round-trip compatibility through both canonical codecs:
   - **Open Hand History (OHH v1.4 JSON):** `pokerhindsight_hh::ohh::to_ohh_json(&hand)` → `ohh::from_ohh_json(&json)`
   - **Poker Hand History (PHH TOML):** `pokerhindsight_hh::phh::to_phh_toml(&hand)` → `phh::from_phh_toml(&toml)`

Inspect your fixture interactively using the CLI and runnable examples:

```bash
cargo run -p pokerhindsight-hh-cli -- validate fixtures/<room>/<file>.txt --strict
cargo run -p pokerhindsight-hh-cli -- convert fixtures/<room>/<file>.txt --to ohh
cargo run -p pokerhindsight-hh-cli -- convert fixtures/<room>/<file>.txt --to phh
cargo run -p pokerhindsight-hh-cli -- debug fixtures/<room>/<file>.txt

cargo run -p pokerhindsight-hh --example parse_and_validate -- fixtures/<room>/<file>.txt
cargo run -p pokerhindsight-hh --example convert_ohh_phh -- fixtures/<room>/<file>.txt
```

---

## Local Verification Checklist

Run the exact CI checks from [`.github/workflows/ci.yml`](.github/workflows/ci.yml) before opening a PR:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc -p pokerhindsight-hh --no-deps
cargo package -p pokerhindsight-hh --allow-dirty --list
```

## Optional Language Bindings

The standalone Python PyO3 package in [`bindings/python/`](bindings/python/) is intentionally **excluded** from the root Cargo workspace so core Rust contributors and CI do not require Python headers or `maturin`. Update it only if top-level convenience functions in `pokerhindsight-hh` change.

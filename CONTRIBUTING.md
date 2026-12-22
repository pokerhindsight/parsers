# Contributing to `rivermark-parsers`

Thank you for helping keep open-core poker hand history parsing accurate and up to date! This repository produces the MIT-licensed [`rivermark-hh`](crates/rivermark-hh) crate and [`rivermark-hh-cli`](crates/rivermark-hh-cli).

## Non-Negotiable Repository Rules

Before opening a PR, make sure your change satisfies every rule below:

1. **100% Offline Post-Session Only:**
   - **Never** add live HUDs, table scraping, screen capture, memory reading, process hooking, OS process scanning, or background file-tailing/watching.
   - Parsers strictly consume already-exported `.txt`/`.hh`/`.log`/`.zip` text or bytes passed in explicitly.
2. **MIT License & Permissive Dependencies Only:**
   - All contributions are licensed under the [MIT License](LICENSE-MIT).
   - Keep Cargo dependencies minimal and strictly permissive (**MIT / Apache-2.0 / BSD-3-Clause / ISC / Zlib / CC0-1.0**). Zero GPL/AGPL code, test fixtures copied from copyleft repos, or SaaS/auth/billing dependencies.
3. **Exact Integer Arithmetic (`AmountUnits(i64)`):**
   - Never use `f64` or `f32` for stacks, blinds, bets, pots, rake, jackpot, cashout fees, bounties, or chip-conservation checks.
4. **No Personal Data in Fixtures:**
   - Scrub real screen names (replace with synthetic player handles), emails, and account identifiers before committing fixtures.

---

## Adding or Updating a Poker Room Parser

### 1. Define or Reuse `RoomId`

In [`crates/rivermark-hh/src/model.rs`](crates/rivermark-hh/src/model.rs), check whether the room already exists in [`RoomId`](crates/rivermark-hh/src/model.rs). If adding a new room, update:
- enum variant (with `#[serde(rename = "...")]` if needed)
- `RoomId::as_str()`
- `RoomId::display_name()`
- `RoomId::is_anonymous_room()` (return `true` only if the room exports anonymized villain names, like GGPoker PokerCraft)
- `FromStr` implementation

### 2. Implement `HandParser`

Create `crates/rivermark-hh/src/rooms/<room>.rs`, export the module in `crates/rivermark-hh/src/rooms/mod.rs`, and implement [`HandParser`](crates/rivermark-hh/src/traits.rs):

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
        // 3. Always call `HandValidator::validate_and_finalize(&mut hand)`.
        // 4. Collect any non-fatal anomalies as `ParseDiagnostic` with 1-based line/column spans.
        todo!()
    }

    fn supports_summaries(&self) -> bool {
        false
    }
}
```

Reuse existing shared helpers in [`crates/rivermark-hh/src/rooms/mod.rs`](crates/rivermark-hh/src/rooms/mod.rs):
- `split_blocks` — splits input into `(start_line_1based, end_line_1based, chunk)`
- `detect_currency_and_symbol`, `parse_amount`, `parse_money_with_currency`
- `parse_seat_line`, `parse_summary_pot_line`, `match_player_prefix`, `strip_all_in_suffix`, `parse_raise_to`
- `parse_cards_list`, `extract_bracketed_groups`, `parse_datetime_utc`
- `diag_warning` — builds source-anchored `ParseDiagnostic` warnings

Register the parser inside `ParserRegistry::with_defaults()` in [`crates/rivermark-hh/src/traits.rs`](crates/rivermark-hh/src/traits.rs).

### 3. Add Golden Fixtures

Place sanitized regression fixtures under `fixtures/<room>/`. Cover as many real edge cases as the room exports:
- Cash game (including fast-fold, straddles, Run-It-Twice/3x, and EV Cashout if supported)
- MTT Freezeout and PKO / Mystery Bounty with **Big Blind Ante (BBA)** and classic ante
- Walk, uncalled bet return, side pots, split pots (odd-chip awards)
- Multi-bullet tournament summary (if `supports_summaries() == true`)
- Malformed/partial line test verifying warning resilience (emits `ParseDiagnostic` while preserving subsequent valid hands)

### 4. Satisfy `HandValidator` Invariants

Every parsed [`Hand`](crates/rivermark-hh/src/model.rs) must pass `HandValidator::validate_and_finalize(&mut hand)` with `ValidationStatus::Valid` on clean fixtures (and `ValidWithWarnings` on intentionally degraded test inputs):

- Unique seats, valid `button_seat`, non-negative `sb_units` / `bb_units`, deterministic `hand_fingerprint` (`BLAKE3-128("{room}:{room_hand_id}")`).
- Exact integer chip conservation across all players:
  - Total chips contributed (antes/BBA, blinds, straddles, dead blinds, calls, bets, raises, all-ins) minus uncalled returns equals pot total (awards + rake + jackpot).
  - Player `net_won_units` sums cleanly to `-(rake_units + jackpot_units)` (accounting for EV cashout payouts/fees if present).
- Accurate multi-run board indexing (`BoardRuns`, `run_index`) for Run-It-Twice/3x.
- Proper `is_anonymous_room` propagation when villain identities are masked.
- Non-fatal parser anomalies emit source-anchored `ParseDiagnostic` entries (1-based `line`, `column`, `code`, `message`, `raw_snippet`) without panicking or dropping later hands in the file.

### 5. Verify OHH v1.4 & PHH TOML Round-Trips

For every new fixture, add tests asserting round-trip compatibility through both canonical codecs:
- **Open Hand History (OHH v1.4 JSON):** `rivermark_hh::ohh::to_ohh_json(&hand)` → `from_ohh_json(&json)`
- **Poker Hand History (PHH TOML):** `rivermark_hh::phh::to_phh_toml(&hand)` → `from_phh_toml(&toml)`

Confirm amounts, streets, board runs, cards, and hero/villain actions survive cleanly with zero panics or floating-point drift.

---

## Local Verification Checklist

Run the exact CI checks from [`.github/workflows/ci.yml`](.github/workflows/ci.yml) before pushing:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

You can also sanity-check your fixture with the CLI:

```bash
cargo run -p rivermark-hh-cli -- validate fixtures/<room>/<file>.txt --strict
cargo run -p rivermark-hh-cli -- convert fixtures/<room>/<file>.txt --to ohh
cargo run -p rivermark-hh-cli -- convert fixtures/<room>/<file>.txt --to phh
cargo run -p rivermark-hh-cli -- debug fixtures/<room>/<file>.txt
```

## Optional Language Bindings

The standalone Python PyO3 package in [`bindings/python/`](bindings/python/) is intentionally **excluded** from the root Cargo workspace so core Rust contributors and CI do not require Python headers or `maturin`. Update it only if public functions in `rivermark-hh` change.

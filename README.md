# rivermark-parsers

Open-core (**MIT**) offline poker hand history parser, exact-integer chip-conservation validator, and **OHH v1.4** / **PHH TOML** codec.

> **Compliance Guardrail:** `rivermark-hh` is strictly for **100% offline post-session ingestion** (explicit `.txt` / `.zip` files or user-selected export folders). It intentionally contains **zero** live HUD, table scraping, screen capture, memory reading, process hooking, or background file-tailing functionality.

## Workspace Crates

- [`crates/rivermark-hh`](crates/rivermark-hh): Core library crate (PokerStars, GGPoker PokerCraft, Winamax, WPN/ACR, CoinPoker, `AmountUnits`, `HandValidator`, OHH v1.4 JSON & PHH TOML codecs, BOM/CRLF-safe streaming `.zip`/`.txt` reader).
- [`crates/rivermark-hh-cli`](crates/rivermark-hh-cli): Standalone CLI binary (`rivermark-hh`).

## Supported Formats

| Room | `RoomId` | Cash | MTT / PKO / Mystery | Fast-Fold | Straddles / RIT / EV Cashout | Summaries | Anonymous Flag |
|---|---|---|---|---|---|---|---|
| **PokerStars** | `pokerstars` | Yes | Yes (Freezeout, PKO, BBA) | Zoom | RIT/3x, EV Cashout | Multi-bullet | `false` |
| **GGPoker PokerCraft** | `ggpoker` | Yes | Yes (Freezeout, PKO, Mystery, BBA) | Rush & Cash | Straddles, RIT/3x, EV Cashout | Yes (`.txt`/`.zip`) | `true` |
| **Winamax** | `winamax` | Yes | Yes (KO / Expresso) | GoFast | — | Optional | `false` |
| **WPN / ACR** | `wpn_acr` | Yes | Yes (PKO, BBA) | Blitz | — | Yes | `false` |
| **CoinPoker** | `coinpoker` | Yes | Yes (USDT / CHP) | — | Straddles, RIT | — | `false` |

## Design Guarantees

- **Exact Integer Minor Units (`AmountUnits(i64)`):** All chip-conservation equations, side-pot slices, uncalled bet returns, rake, jackpot, and bounty totals use exact integer arithmetic — never floating-point rounding.
- **Deterministic Dedup Fingerprints:** `hand_fingerprint` is the 16-byte `BLAKE3-128` digest of `"{room}:{room_hand_id}"`.
- **Source-Anchored Diagnostics:** Non-fatal anomalies emit `ParseDiagnostic` entries with 1-based `line`/`column` spans and raw snippets while preserving subsequent hands (`ValidationStatus::ValidWithWarnings`).
- **Permissive Dependencies Only:** MIT / Apache-2.0 / Zlib / CC0-1.0 only (zero GPL/AGPL dependencies).

## CLI Usage

```bash
# Parse a hand history file, .zip bundle, or export directory
rivermark-hh parse fixtures/ggpoker/pokercraft_export_bundle.zip

# Validate chip conservation strictly (warnings fail exit code)
rivermark-hh validate fixtures/pokerstars/mtt_pko_bba_sidepot.txt --strict

# Convert to Open Hand History (OHH v1.4 JSON/JSONL) or UofT PHH (TOML)
rivermark-hh convert fixtures/pokerstars/cash_6max_nl100_rit_cashout.txt --to ohh
rivermark-hh convert fixtures/pokerstars/mtt_pko_bba_sidepot.txt --to phh

# Inspect player accounting ledger, side-pot slices, board runs, and diagnostics
rivermark-hh debug fixtures/pokerstars/mtt_pko_bba_sidepot.txt
```

## Library Quick Start

```rust
use std::path::Path;
use rivermark_hh::{ohh, phh, ParserRegistry};

let registry = ParserRegistry::with_defaults();
let report = registry.parse_path(Path::new("fixtures/ggpoker/pokercraft_export_bundle.zip"))?;

for hand in &report.hands {
    println!(
        "{} #{} fp={} net={:?} status={:?}",
        hand.room,
        hand.room_hand_id,
        hand.hand_fingerprint_hex(),
        hand.hero_net_won_units(),
        hand.validation_status
    );
    let _ohh_json = ohh::to_ohh_json(hand)?;
    let _phh_toml = phh::to_phh_toml(hand)?;
}
```

## License

Licensed under the [MIT License](LICENSE-MIT).

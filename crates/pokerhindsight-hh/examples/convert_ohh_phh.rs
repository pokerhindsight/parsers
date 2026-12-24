//! Demonstrates lossless conversion and round-trip verification between canonical
//! `pokerhindsight-hh` hands, Open Hand History (OHH v1.4 JSON), and UofT PHH (TOML).
//!
//! Run with:
//! ```sh
//! cargo run -p pokerhindsight-hh --example convert_ohh_phh
//! cargo run -p pokerhindsight-hh --example convert_ohh_phh -- fixtures/coinpoker/cash_and_mtt_usdt.txt
//! ```

use std::env;
use std::path::PathBuf;

use pokerhindsight_hh::{ohh, phh, ParserRegistry};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let default_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/pokerstars/cash_6max_nl100_rit_cashout.txt");
    let path = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or(default_path);

    let registry = ParserRegistry::with_defaults();
    let report = registry.parse_path(&path)?;
    let hand = report.hands.first().ok_or("no hands found in input file")?;

    // 1. Convert to Open Hand History (OHH v1.4 JSON) and verify lossless round-trip.
    let ohh_json = ohh::to_ohh_json_pretty(hand)?;
    let from_ohh = ohh::from_ohh_json(&ohh_json)?;
    assert_eq!(from_ohh.hand_fingerprint, hand.hand_fingerprint);
    assert_eq!(from_ohh.total_pot_units, hand.total_pot_units);
    assert_eq!(from_ohh.hero_net_won_units(), hand.hero_net_won_units());
    assert_eq!(from_ohh.board.run_count(), hand.board.run_count());

    // 2. Convert to UofT Poker Hand History (PHH TOML) and verify lossless round-trip.
    let phh_toml = phh::to_phh_toml(hand)?;
    let from_phh = phh::from_phh_toml(&phh_toml)?;
    assert_eq!(from_phh.hand_fingerprint, hand.hand_fingerprint);
    assert_eq!(from_phh.total_pot_units, hand.total_pot_units);
    assert_eq!(from_phh.hero_net_won_units(), hand.hero_net_won_units());
    assert_eq!(from_phh.board.run_count(), hand.board.run_count());

    println!(
        "Round-tripped {} Hand #{} (fp={}, pot={} units, board_runs={})",
        hand.room.display_name(),
        hand.room_hand_id,
        hand.hand_fingerprint_hex(),
        hand.total_pot_units,
        hand.board.run_count(),
    );
    println!("\n--- OHH v1.4 JSON (first 24 lines) ---");
    for line in ohh_json.lines().take(24) {
        println!("{line}");
    }
    println!("\n--- PHH TOML (first 24 lines) ---");
    for line in phh_toml.lines().take(24) {
        println!("{line}");
    }

    Ok(())
}

//! Parses a hand history file or `.zip` bundle, prints exact-integer accounting,
//! computes theoretical side-pot slices, and reports validation status.
//!
//! Run with:
//! ```sh
//! cargo run -p pokerhindsight-hh --example parse_and_validate
//! cargo run -p pokerhindsight-hh --example parse_and_validate -- fixtures/ggpoker/pokercraft_export_bundle.zip
//! ```

use std::env;
use std::path::PathBuf;

use pokerhindsight_hh::{HandValidator, ParserRegistry};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let default_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/pokerstars/mtt_pko_bba_sidepot.txt");
    let path = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or(default_path);

    let registry = ParserRegistry::with_defaults();
    let report = registry.parse_path(&path)?;

    println!(
        "Parsed {} file(s): {} hand(s) [valid={}, warnings={}, invalid={}], {} summary(ies), {} diagnostic(s)",
        report.files_processed,
        report.hands.len(),
        report.hands_valid,
        report.hands_with_warnings,
        report.hands_invalid,
        report.tournament_summaries.len(),
        report.diagnostics.len(),
    );

    for hand in &report.hands {
        println!(
            "\n{} Hand #{} (fp={}, status={:?})",
            hand.room.display_name(),
            hand.room_hand_id,
            hand.hand_fingerprint_hex(),
            hand.validation_status,
        );
        println!(
            "  stakes={}/{} ante={}({}) currency={} scale={} anon={} pot={} rake={}",
            hand.sb_units,
            hand.bb_units,
            hand.ante_units,
            hand.ante_type.as_str(),
            hand.currency,
            hand.unit_scale,
            hand.is_anonymous_room,
            hand.total_pot_units,
            hand.rake_units,
        );
        if let Some(hero_net) = hand.hero_net_won_units() {
            println!(
                "  hero_net={} units ({:.2} bb)",
                hero_net,
                hero_net.to_bb(hand.bb_units),
            );
        }
        for pot in HandValidator::compute_side_pots(hand) {
            println!(
                "  side_pot[{}]: {} units (eligible seats: {:?})",
                pot.pot_index, pot.amount_units, pot.eligible_seats,
            );
        }
    }

    for diag in &report.diagnostics {
        println!(
            "\n[{:?}] {}:{} [{}] {}",
            diag.severity, diag.line, diag.column, diag.code, diag.message,
        );
    }

    Ok(())
}

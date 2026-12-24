use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use pokerhindsight_hh::{
    ohh, phh, DiagnosticSeverity, HandValidator, ParserRegistry, RoomId, ValidationStatus,
};

#[derive(Parser)]
#[command(
    name = "pokerhindsight-hh",
    version,
    about = "Offline exact-integer poker hand history parser, validator, and OHH/PHH converter."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Parse a hand-history file (.txt/.hh/.log), .zip archive, or export folder.
    Parse {
        /// Path to a hand-history file, .zip archive, or directory.
        path: PathBuf,
        /// Force a specific room parser instead of auto-detection.
        #[arg(long, value_enum)]
        room: Option<RoomArg>,
        /// Emit the full ParseReport as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Validate exact-integer chip conservation and legality invariants.
    Validate {
        path: PathBuf,
        #[arg(long, value_enum)]
        room: Option<RoomArg>,
        /// Treat warnings as validation failures.
        #[arg(long)]
        strict: bool,
        #[arg(long)]
        json: bool,
    },
    /// Convert parsed hands to Open Hand History (OHH v1.4 JSON) or PHH (TOML).
    Convert {
        path: PathBuf,
        #[arg(long, value_enum)]
        to: FormatArg,
        #[arg(long, value_enum)]
        room: Option<RoomArg>,
        /// Optional output file path (prints to stdout when omitted).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Inspect per-hand accounting, side-pot slices, board runs, and 1-based line diagnostics.
    Debug {
        path: PathBuf,
        #[arg(long, value_enum)]
        room: Option<RoomArg>,
        /// Filter to a specific room hand ID.
        #[arg(long)]
        hand: Option<String>,
    },
}

#[derive(Copy, Clone, ValueEnum)]
enum RoomArg {
    Pokerstars,
    Ggpoker,
    Winamax,
    WpnAcr,
    Coinpoker,
}

impl From<RoomArg> for RoomId {
    fn from(value: RoomArg) -> Self {
        match value {
            RoomArg::Pokerstars => RoomId::PokerStars,
            RoomArg::Ggpoker => RoomId::GgPoker,
            RoomArg::Winamax => RoomId::Winamax,
            RoomArg::WpnAcr => RoomId::WpnAcr,
            RoomArg::Coinpoker => RoomId::CoinPoker,
        }
    }
}

#[derive(Copy, Clone, ValueEnum)]
enum FormatArg {
    Ohh,
    Phh,
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode> {
    let cli = Cli::parse();
    let registry = ParserRegistry::with_defaults();

    match cli.command {
        Commands::Parse { path, room, json } => {
            let report = registry
                .parse_path_with_room(&path, room.map(Into::into))
                .with_context(|| format!("failed to parse {}", path.display()))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "files={} hands={} (valid={}, warnings={}, invalid={}) summaries={} diagnostics={}",
                    report.files_processed,
                    report.hands.len(),
                    report.hands_valid,
                    report.hands_with_warnings,
                    report.hands_invalid,
                    report.tournament_summaries.len(),
                    report.diagnostics.len()
                );
                for h in &report.hands {
                    println!(
                        "  [{}] {} #{} ({:?}, anon={}, pot={}, rake={}, runs={}, status={:?})",
                        h.room.as_str(),
                        h.format.as_str(),
                        h.room_hand_id,
                        h.game_type,
                        h.is_anonymous_room,
                        h.total_pot_units,
                        h.rake_units,
                        h.board.run_count(),
                        h.validation_status
                    );
                }
                for s in &report.tournament_summaries {
                    println!(
                        "  [{}] summary #{} '{}' variant={} bullets={} invested={} payout={} bounty={} net={}",
                        s.room.as_str(),
                        s.room_tournament_id,
                        s.name,
                        s.variant.as_str(),
                        s.bullet_count(),
                        s.total_invested_units(),
                        s.total_payout_units(),
                        s.total_bounty_won_units(),
                        s.net_profit_units()
                    );
                }
            }
            Ok(if report.hands_invalid > 0 {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
        Commands::Validate {
            path,
            room,
            strict,
            json,
        } => {
            let report = registry
                .parse_path_with_room(&path, room.map(Into::into))
                .with_context(|| format!("failed to validate {}", path.display()))?;
            let failed = report.hands_invalid > 0 || (strict && report.has_warnings());
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "validate: valid={} warnings={} invalid={} diagnostics={}",
                    report.hands_valid,
                    report.hands_with_warnings,
                    report.hands_invalid,
                    report.diagnostics.len()
                );
                for d in &report.diagnostics {
                    let sev = match d.severity {
                        DiagnosticSeverity::Info => "INFO",
                        DiagnosticSeverity::Warning => "WARN",
                        DiagnosticSeverity::Error => "ERR",
                    };
                    let src = d.source_file.as_deref().unwrap_or("-");
                    println!(
                        "  [{sev}] {src}:{}:{} [{}] {}",
                        d.line, d.column, d.code, d.message
                    );
                }
            }
            Ok(if failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
        Commands::Convert {
            path,
            to,
            room,
            out,
        } => {
            let report = registry
                .parse_path_with_room(&path, room.map(Into::into))
                .with_context(|| format!("failed to parse {}", path.display()))?;

            let rendered = match to {
                FormatArg::Ohh => {
                    if report.hands.len() == 1 {
                        ohh::to_ohh_json_pretty(&report.hands[0])?
                    } else {
                        ohh::to_ohh_jsonl(&report.hands)?
                    }
                }
                FormatArg::Phh => {
                    let mut buf = String::new();
                    for (idx, h) in report.hands.iter().enumerate() {
                        if idx > 0 {
                            buf.push_str("\n# --- next hand ---\n\n");
                        }
                        buf.push_str(&phh::to_phh_toml(h)?);
                    }
                    buf
                }
            };

            if let Some(out_path) = out {
                fs::write(&out_path, rendered)
                    .with_context(|| format!("failed to write {}", out_path.display()))?;
            } else {
                print!("{rendered}");
                if !rendered.ends_with('\n') {
                    println!();
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Debug { path, room, hand } => {
            let report = registry
                .parse_path_with_room(&path, room.map(Into::into))
                .with_context(|| format!("failed to inspect {}", path.display()))?;

            for h in &report.hands {
                if let Some(ref target) = hand {
                    if &h.room_hand_id != target {
                        continue;
                    }
                }
                let status_tag = match h.validation_status {
                    ValidationStatus::Valid => "VALID",
                    ValidationStatus::ValidWithWarnings => "WARN",
                    ValidationStatus::Invalid => "INVALID",
                };
                println!(
                    "=== [{status_tag}] {} Hand #{} (fp={}) ===",
                    h.room.display_name(),
                    h.room_hand_id,
                    h.hand_fingerprint_hex()
                );
                println!(
                    "  source={}:{}..{} format={} type={} fast_fold={} anon={} currency={} scale={} blinds={}/{} ante={}({})",
                    h.source_file.as_deref().unwrap_or("-"),
                    h.start_line,
                    h.end_line,
                    h.format.as_str(),
                    h.game_type.as_str(),
                    h.is_fast_fold,
                    h.is_anonymous_room,
                    h.currency,
                    h.unit_scale,
                    h.sb_units,
                    h.bb_units,
                    h.ante_units,
                    h.ante_type.as_str()
                );
                println!(
                    "  pot={} rake={} jackpot={} walk={} cashouts={} bounties={} board_runs={}",
                    h.total_pot_units,
                    h.rake_units,
                    h.jackpot_units,
                    h.is_walk(),
                    h.cashouts.len(),
                    h.bounties.len(),
                    h.board.run_count()
                );
                for (ri, run) in h.board.runs.iter().enumerate() {
                    let cards: Vec<String> = run.iter().map(|c| c.as_code()).collect();
                    println!("  board[{ri}]: {}", cards.join(" "));
                }
                let computed_pots = HandValidator::compute_side_pots(h);
                for cp in computed_pots {
                    println!(
                        "  side_pot[{}]: amount={} eligible_seats={:?}",
                        cp.pot_index, cp.amount_units, cp.eligible_seats
                    );
                }
                println!("  seat | pos | name | start | committed | uncalled | collected | cashout | net | bounty_won");
                for p in &h.players {
                    println!(
                        "  {:>4} | {:>3} | {} | {} | {} | {} | {} | {} | {} | {}",
                        p.seat,
                        p.position.as_deref().unwrap_or("-"),
                        p.name,
                        p.starting_stack,
                        p.committed_units,
                        p.uncalled_returned_units,
                        p.collected_units,
                        p.cashout_units,
                        p.net_won_units,
                        p.bounty_won_units
                    );
                }
                for issue in &h.validation_issues {
                    println!(
                        "  issue [{:?}] {}: {}",
                        issue.severity, issue.code, issue.message
                    );
                }
            }

            if !report.diagnostics.is_empty() {
                println!("=== Diagnostics ({}) ===", report.diagnostics.len());
                for d in &report.diagnostics {
                    println!(
                        "  [{:?}] {}:{}:{} [{}] {}",
                        d.severity,
                        d.source_file.as_deref().unwrap_or("-"),
                        d.line,
                        d.column,
                        d.code,
                        d.message
                    );
                    if let Some(ref snip) = d.raw_snippet {
                        println!("    | {snip}");
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

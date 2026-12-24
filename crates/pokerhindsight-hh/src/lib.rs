//! # pokerhindsight-hh
//!
//! Open-core (MIT), offline, exact-integer poker hand history parser, chip-conservation
//! legality validator, and OHH v1.4 / PHH TOML codec.
//!
//! This crate intentionally performs **100% offline post-session ingestion only** (never any
//! live HUD, table scraping, memory reading, or background file tailing).

pub mod archive;
pub mod model;
pub mod ohh;
pub mod phh;
pub mod rooms;
pub mod traits;
pub mod validator;

use std::path::Path;

pub use archive::{
    normalize_str, normalize_text, read_file_text, read_zip_bytes, stream_zip_reader, ArchiveError,
    ArchiveLimits, ExtractedFile,
};
pub use model::{
    compute_hand_fingerprint, fingerprint_from_hex, fingerprint_to_hex, scale_decimal_places,
    Action, ActionType, AllInKind, AmountUnits, AnteType, BoardRuns, Bounty, BountyKind, Card,
    Cashout, DiagnosticSeverity, GameFormat, GameType, Hand, Player, PotAward, Rank, RoomId,
    Straddle, Street, Suit, TournamentEntry, TournamentSummary, TournamentVariant, ValidationIssue,
    ValidationStatus,
};
pub use traits::{HandParser, ParseDiagnostic, ParseReport, ParserRegistry};
pub use validator::{ComputedPot, HandValidator};

/// Convenience helper: auto-detects the poker room and parses a UTF-8 hand-history string.
pub fn parse_str(input: &str) -> ParseReport {
    ParserRegistry::with_defaults().parse_str(input, None)
}

/// Convenience helper: strips BOM, normalizes line endings, auto-detects room, and parses bytes.
pub fn parse_bytes(bytes: &[u8]) -> ParseReport {
    ParserRegistry::with_defaults().parse_bytes(bytes, None)
}

/// Convenience helper: streams a `.zip` byte slice in memory and parses all contained hand files.
pub fn parse_zip_bytes(bytes: &[u8]) -> Result<ParseReport, ArchiveError> {
    ParserRegistry::with_defaults().parse_zip_bytes(bytes, None)
}

/// Convenience helper: parses a `.txt`/`.hh`/`.log`/`.zip` file or directory on disk (one-shot).
pub fn parse_path(path: &Path) -> Result<ParseReport, ArchiveError> {
    ParserRegistry::with_defaults().parse_path(path)
}

use std::fs;
use std::io::{Read, Seek};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::archive::{
    normalize_str, read_file_text, stream_zip_reader, ArchiveError, ArchiveLimits,
};
use crate::model::{DiagnosticSeverity, Hand, RoomId, TournamentSummary, ValidationStatus};
use crate::validator::HandValidator;

/// Source-anchored diagnostic with 1-based line and column spans.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ParseDiagnostic {
    pub severity: DiagnosticSeverity,
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    /// 1-based line number.
    pub line: usize,
    /// 1-based column number (UTF-8 char offset within the line).
    pub column: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_line: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_column: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<RoomId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_snippet: Option<String>,
}

impl ParseDiagnostic {
    pub fn new(
        severity: DiagnosticSeverity,
        code: impl Into<String>,
        message: impl Into<String>,
        line: usize,
        column: usize,
    ) -> Self {
        Self {
            severity,
            code: code.into(),
            message: message.into(),
            source_file: None,
            line: line.max(1),
            column: column.max(1),
            end_line: None,
            end_column: None,
            room: None,
            hand_id: None,
            raw_snippet: None,
        }
    }

    pub fn with_source(mut self, source_file: Option<&str>) -> Self {
        self.source_file = source_file.map(ToOwned::to_owned);
        self
    }

    pub fn with_room(mut self, room: RoomId) -> Self {
        self.room = Some(room);
        self
    }

    pub fn with_hand_id(mut self, hand_id: impl Into<String>) -> Self {
        self.hand_id = Some(hand_id.into());
        self
    }

    pub fn with_snippet(mut self, snippet: impl Into<String>) -> Self {
        let s = snippet.into();
        let truncated = if s.len() > 240 {
            let mut end = 240;
            while !s.is_char_boundary(end) && end > 0 {
                end -= 1;
            }
            format!("{}...", &s[..end])
        } else {
            s
        };
        self.raw_snippet = Some(truncated);
        self
    }

    pub fn with_span(mut self, end_line: usize, end_column: usize) -> Self {
        self.end_line = Some(end_line.max(self.line));
        self.end_column = Some(end_column.max(1));
        self
    }
}

/// Aggregated result of parsing one or more hand history / tournament summary sources.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParseReport {
    pub hands: Vec<Hand>,
    pub tournament_summaries: Vec<TournamentSummary>,
    pub diagnostics: Vec<ParseDiagnostic>,
    pub files_processed: usize,
    pub hands_valid: usize,
    pub hands_with_warnings: usize,
    pub hands_invalid: usize,
}

impl ParseReport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn recount(&mut self) {
        self.hands_valid = 0;
        self.hands_with_warnings = 0;
        self.hands_invalid = 0;
        for hand in &self.hands {
            match hand.validation_status {
                ValidationStatus::Valid => self.hands_valid += 1,
                ValidationStatus::ValidWithWarnings => self.hands_with_warnings += 1,
                ValidationStatus::Invalid => self.hands_invalid += 1,
            }
        }
    }

    pub fn merge(&mut self, other: Self) {
        self.hands.extend(other.hands);
        self.tournament_summaries.extend(other.tournament_summaries);
        self.diagnostics.extend(other.diagnostics);
        self.files_processed += other.files_processed;
        self.hands_valid += other.hands_valid;
        self.hands_with_warnings += other.hands_with_warnings;
        self.hands_invalid += other.hands_invalid;
    }

    pub fn has_errors(&self) -> bool {
        self.hands_invalid > 0
            || self
                .diagnostics
                .iter()
                .any(|d| d.severity == DiagnosticSeverity::Error)
    }

    pub fn has_warnings(&self) -> bool {
        self.hands_with_warnings > 0
            || self
                .diagnostics
                .iter()
                .any(|d| d.severity == DiagnosticSeverity::Warning)
    }
}

/// Trait implemented by each offline poker room hand-history parser.
pub trait HandParser: Send + Sync {
    fn room_id(&self) -> RoomId;

    /// Returns `true` if `text` appears to contain hand histories or summaries from this room.
    fn detect(&self, text: &str) -> bool;

    /// Parses normalized UTF-8 text (LF line endings, no BOM) into canonical hands, summaries,
    /// and 1-based line/column diagnostics.
    fn parse_str(&self, input: &str, source_name: Option<&str>) -> ParseReport;

    /// Indicates whether this parser also handles tournament summary exports.
    fn supports_summaries(&self) -> bool {
        false
    }
}

/// Registry dispatching hand-history texts, files, directories, and `.zip` archives to room parsers.
pub struct ParserRegistry {
    parsers: Vec<Box<dyn HandParser>>,
    zip_limits: ArchiveLimits,
}

impl Default for ParserRegistry {
    fn default() -> Self {
        Self::with_defaults()
    }
}

impl ParserRegistry {
    pub fn new() -> Self {
        Self {
            parsers: Vec::new(),
            zip_limits: ArchiveLimits::default(),
        }
    }

    /// Creates a registry loaded with all built-in PokerHindsight room parsers.
    pub fn with_defaults() -> Self {
        let mut reg = Self::new();
        reg.register(Box::new(crate::rooms::pokerstars::PokerStarsParser));
        reg.register(Box::new(crate::rooms::ggpoker::GgPokerParser));
        reg.register(Box::new(crate::rooms::winamax::WinamaxParser));
        reg.register(Box::new(crate::rooms::wpn_acr::WpnAcrParser));
        reg.register(Box::new(crate::rooms::coinpoker::CoinPokerParser));
        reg
    }

    pub fn register(&mut self, parser: Box<dyn HandParser>) {
        self.parsers.push(parser);
    }

    pub fn with_zip_limits(mut self, limits: ArchiveLimits) -> Self {
        self.zip_limits = limits;
        self
    }

    pub fn parsers(&self) -> &[Box<dyn HandParser>] {
        &self.parsers
    }

    pub fn detect_room(&self, text: &str) -> Option<RoomId> {
        let normalized = normalize_str(text);
        self.parsers
            .iter()
            .find(|p| p.detect(&normalized))
            .map(|p| p.room_id())
    }

    pub fn parse_str(&self, input: &str, source_name: Option<&str>) -> ParseReport {
        let normalized = normalize_str(input);
        if normalized.trim().is_empty() {
            return ParseReport {
                files_processed: 1,
                ..ParseReport::default()
            };
        }

        if let Some(parser) = self.parsers.iter().find(|p| p.detect(&normalized)) {
            let mut report = parser.parse_str(&normalized, source_name);
            report.files_processed = report.files_processed.max(1);
            finalize_report(&mut report);
            return report;
        }

        let mut report = ParseReport {
            files_processed: 1,
            ..ParseReport::default()
        };
        let first_line = normalized.lines().next().unwrap_or_default().to_string();
        report.diagnostics.push(
            ParseDiagnostic::new(
                DiagnosticSeverity::Error,
                "unknown_room_format",
                "Could not detect a supported poker room format in input.",
                1,
                1,
            )
            .with_source(source_name)
            .with_snippet(first_line),
        );
        report
    }

    pub fn parse_str_with_room(
        &self,
        room: RoomId,
        input: &str,
        source_name: Option<&str>,
    ) -> ParseReport {
        let normalized = normalize_str(input);
        if let Some(parser) = self.parsers.iter().find(|p| p.room_id() == room) {
            let mut report = parser.parse_str(&normalized, source_name);
            report.files_processed = report.files_processed.max(1);
            finalize_report(&mut report);
            return report;
        }

        let mut report = ParseReport {
            files_processed: 1,
            ..ParseReport::default()
        };
        report.diagnostics.push(
            ParseDiagnostic::new(
                DiagnosticSeverity::Error,
                "parser_not_registered",
                format!("No parser registered for room '{}'.", room.as_str()),
                1,
                1,
            )
            .with_source(source_name)
            .with_room(room),
        );
        report
    }

    pub fn parse_bytes(&self, bytes: &[u8], source_name: Option<&str>) -> ParseReport {
        let (text, had_lossy) = crate::archive::normalize_text(bytes);
        let mut report = self.parse_str(&text, source_name);
        if had_lossy {
            report.diagnostics.push(
                ParseDiagnostic::new(
                    DiagnosticSeverity::Warning,
                    "lossy_utf8",
                    "Input contained invalid UTF-8 byte sequences; replaced with U+FFFD.",
                    1,
                    1,
                )
                .with_source(source_name),
            );
        }
        report
    }

    pub fn parse_zip_bytes(
        &self,
        bytes: &[u8],
        archive_name: Option<&str>,
    ) -> Result<ParseReport, ArchiveError> {
        let cursor = std::io::Cursor::new(bytes);
        self.parse_zip_reader(cursor, archive_name)
    }

    pub fn parse_zip_reader<R: Read + Seek>(
        &self,
        reader: R,
        archive_name: Option<&str>,
    ) -> Result<ParseReport, ArchiveError> {
        let mut total = ParseReport::new();
        stream_zip_reader(reader, archive_name, self.zip_limits, |file| {
            let mut report = self.parse_str(&file.content, Some(&file.name));
            if file.had_lossy_utf8 {
                report.diagnostics.push(
                    ParseDiagnostic::new(
                        DiagnosticSeverity::Warning,
                        "lossy_utf8",
                        "Archive entry contained invalid UTF-8 bytes; replaced with U+FFFD.",
                        1,
                        1,
                    )
                    .with_source(Some(&file.name)),
                );
            }
            total.merge(report);
        })?;
        total.recount();
        Ok(total)
    }

    /// Explicitly parses a single `.txt`/`.hh`/`.log`/`.zip` file or walks a user-selected directory.
    ///
    /// Strictly post-session and one-shot: never watches or tails files in the background.
    pub fn parse_path(&self, path: &Path) -> Result<ParseReport, ArchiveError> {
        self.parse_path_inner(path, None)
    }

    /// Same as [`Self::parse_path`], forcing a specific room parser when provided.
    pub fn parse_path_with_room(
        &self,
        path: &Path,
        room: Option<RoomId>,
    ) -> Result<ParseReport, ArchiveError> {
        self.parse_path_inner(path, room)
    }

    fn parse_path_inner(
        &self,
        path: &Path,
        room: Option<RoomId>,
    ) -> Result<ParseReport, ArchiveError> {
        if path.is_dir() {
            let mut report = ParseReport::new();
            let mut entries: Vec<_> = fs::read_dir(path)
                .map_err(|source| ArchiveError::Io {
                    path: path.display().to_string(),
                    source,
                })?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .collect();
            entries.sort();
            for entry in entries {
                if entry.is_dir() || is_supported_extension(&entry) {
                    report.merge(self.parse_path_inner(&entry, room)?);
                }
            }
            report.recount();
            return Ok(report);
        }

        let name = path.display().to_string();
        if is_zip_path(path) {
            let file = fs::File::open(path).map_err(|source| ArchiveError::Io {
                path: name.clone(),
                source,
            })?;
            return if let Some(forced_room) = room {
                let mut total = ParseReport::new();
                stream_zip_reader(file, Some(&name), self.zip_limits, |entry| {
                    let mut r =
                        self.parse_str_with_room(forced_room, &entry.content, Some(&entry.name));
                    if entry.had_lossy_utf8 {
                        r.diagnostics.push(
                            ParseDiagnostic::new(
                                DiagnosticSeverity::Warning,
                                "lossy_utf8",
                                "Archive entry contained invalid UTF-8 bytes; replaced with U+FFFD.",
                                1,
                                1,
                            )
                            .with_source(Some(&entry.name)),
                        );
                    }
                    total.merge(r);
                })?;
                total.recount();
                Ok(total)
            } else {
                self.parse_zip_reader(file, Some(&name))
            };
        }

        let (text, had_lossy) = read_file_text(path)?;
        let mut report = match room {
            Some(r) => self.parse_str_with_room(r, &text, Some(&name)),
            None => self.parse_str(&text, Some(&name)),
        };
        if had_lossy {
            report.diagnostics.push(
                ParseDiagnostic::new(
                    DiagnosticSeverity::Warning,
                    "lossy_utf8",
                    "File contained invalid UTF-8 bytes; replaced with U+FFFD.",
                    1,
                    1,
                )
                .with_source(Some(&name)),
            );
        }
        Ok(report)
    }
}

fn is_zip_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("zip"))
        .unwrap_or(false)
}

fn is_supported_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "txt" | "hh" | "log" | "zip"
            )
        })
        .unwrap_or(false)
}

fn finalize_report(report: &mut ParseReport) {
    let existing_warnings_by_hand: Vec<(Option<String>, DiagnosticSeverity)> = report
        .diagnostics
        .iter()
        .filter(|d| d.hand_id.is_some())
        .map(|d| (d.hand_id.clone(), d.severity))
        .collect();

    for hand in &mut report.hands {
        let mut diags = HandValidator::validate_and_finalize(hand);
        // Promote hand status if the parser itself emitted a warning/error diagnostic for this hand.
        for (hid, sev) in &existing_warnings_by_hand {
            if hid.as_deref() == Some(hand.room_hand_id.as_str()) {
                match sev {
                    DiagnosticSeverity::Error => hand.validation_status = ValidationStatus::Invalid,
                    DiagnosticSeverity::Warning
                        if hand.validation_status == ValidationStatus::Valid =>
                    {
                        hand.validation_status = ValidationStatus::ValidWithWarnings;
                    }
                    _ => {}
                }
            }
        }
        report.diagnostics.append(&mut diags);
    }
    report.recount();
}

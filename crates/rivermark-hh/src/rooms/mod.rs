pub mod coinpoker;
pub mod ggpoker;
pub mod pokerstars;
pub mod winamax;
pub mod wpn_acr;

use chrono::{DateTime, NaiveDateTime, Utc};

use crate::model::{AmountUnits, Card, DiagnosticSeverity, RoomId};
use crate::traits::ParseDiagnostic;

/// Detects currency code and default `unit_scale` from a monetary token (e.g. `"$1.50"`, `"€2"`, `"₮0.50"`, `"1,200"`).
pub(crate) fn detect_currency_and_symbol(token: &str) -> (Option<&'static str>, &str) {
    let t = token.trim();
    if let Some(rest) = t.strip_prefix('$') {
        (Some("USD"), rest)
    } else if let Some(rest) = t.strip_prefix('€') {
        (Some("EUR"), rest)
    } else if let Some(rest) = t.strip_prefix('£') {
        (Some("GBP"), rest)
    } else if let Some(rest) = t.strip_prefix('₮') {
        (Some("USDT"), rest)
    } else if let Some(rest) = t.strip_prefix("USD") {
        (Some("USD"), rest.trim_start())
    } else if let Some(rest) = t.strip_prefix("EUR") {
        (Some("EUR"), rest.trim_start())
    } else if let Some(rest) = t.strip_prefix("GBP") {
        (Some("GBP"), rest.trim_start())
    } else if let Some(rest) = t.strip_prefix("USDT") {
        (Some("USDT"), rest.trim_start())
    } else if let Some(rest) = t.strip_prefix("CHP") {
        (Some("CHP"), rest.trim_start())
    } else if let Some(rest) = t.strip_suffix('€') {
        (Some("EUR"), rest.trim_end())
    } else if let Some(rest) = t.strip_suffix("USDT") {
        (Some("USDT"), rest.trim_end())
    } else if let Some(rest) = t.strip_suffix("CHP") {
        (Some("CHP"), rest.trim_end())
    } else if let Some(rest) = t.strip_suffix("USD") {
        (Some("USD"), rest.trim_end())
    } else if let Some(rest) = t.strip_suffix("EUR") {
        (Some("EUR"), rest.trim_end())
    } else {
        (None, t)
    }
}

/// Parses a monetary or chip amount token into exact `AmountUnits` using `unit_scale`.
pub(crate) fn parse_amount(token: &str, unit_scale: u32) -> Option<AmountUnits> {
    let (_, stripped) = detect_currency_and_symbol(token);
    let trimmed = stripped
        .trim()
        .trim_end_matches([',', '.', ')', ']', '|', ';', ':']);
    let cleaned = if let Some(idx) = trimmed.find(' ') {
        &trimmed[..idx]
    } else {
        trimmed
    };
    AmountUnits::from_decimal_str(cleaned, unit_scale)
}

/// Parses a monetary amount token and also returns its detected currency code if present.
pub(crate) fn parse_money_with_currency(
    token: &str,
    default_currency: &str,
) -> Option<(AmountUnits, String, u32)> {
    let (detected, rest) = detect_currency_and_symbol(token);
    let cleaned = rest.trim().trim_end_matches([',', ')', ']', '|', ';', ':']);
    let unit_scale = infer_scale_from_token(cleaned, detected.is_some());
    let units = AmountUnits::from_decimal_str(cleaned, unit_scale)?;
    let currency = detected.unwrap_or(default_currency).to_string();
    Some((units, currency, unit_scale))
}

pub(crate) fn infer_scale_from_token(num: &str, has_currency_symbol: bool) -> u32 {
    if let Some((_, frac)) = num.split_once('.') {
        let len = frac.trim_end_matches('0').len();
        return match len {
            0 if has_currency_symbol => 100,
            0 => 1,
            1..=2 => 100,
            3 => 1_000,
            _ => 10_000,
        };
    }
    if has_currency_symbol {
        100
    } else {
        1
    }
}

/// Parses whitespace-separated playing cards (e.g. `"As Kh"` or `"Ah Kd 2c"`).
pub(crate) fn parse_cards_list(s: &str) -> Vec<Card> {
    s.split_whitespace()
        .filter_map(|tok| tok.trim_matches(['[', ']', ',', ' ']).parse::<Card>().ok())
        .collect()
}

/// Extracts bracketed substring contents (`[...]`) from `s` in order.
pub(crate) fn extract_bracketed_groups(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        if let Some(close) = after.find(']') {
            out.push(&after[..close]);
            rest = &after[close + 1..];
        } else {
            break;
        }
    }
    out
}

/// Attempts to parse common poker room timestamps into UTC `DateTime`.
pub(crate) fn parse_datetime_utc(raw: &str) -> Option<DateTime<Utc>> {
    let cleaned = raw
        .trim()
        .replace(" ET", "")
        .replace(" UTC", "")
        .replace(" CET", "")
        .replace(" CEST", "")
        .replace(" GMT", "")
        .replace(" EST", "")
        .replace(" EDT", "")
        .trim()
        .to_string();

    for fmt in [
        "%Y/%m/%d %H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y/%m/%d %k:%M:%S",
        "%Y-%m-%d %k:%M:%S",
        "%Y/%m/%d %H:%M",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(&cleaned, fmt) {
            return Some(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc));
        }
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw.trim()) {
        return Some(dt.with_timezone(&Utc));
    }
    None
}

/// Splits a normalized LF text into non-empty chunks separated by header lines matching `is_header`.
/// Returns `(start_line_1based, end_line_1based, chunk_text)` tuples.
pub(crate) fn split_blocks<F>(input: &str, is_header: F) -> Vec<(usize, usize, &str)>
where
    F: Fn(&str) -> bool,
{
    let mut blocks = Vec::new();
    let mut line_starts: Vec<(usize, usize, &str)> = Vec::new();
    let mut offset = 0usize;
    for (idx, line) in input.split('\n').enumerate() {
        line_starts.push((idx + 1, offset, line));
        offset += line.len() + 1;
    }

    let mut current_start_idx: Option<usize> = None;
    for (i, &(_, _, line)) in line_starts.iter().enumerate() {
        if is_header(line.trim_start()) {
            if let Some(start_i) = current_start_idx {
                let end_i = trim_trailing_blank(&line_starts, start_i, i);
                if end_i > start_i {
                    let byte_start = line_starts[start_i].1;
                    let last = line_starts[end_i - 1];
                    let byte_end = last.1 + last.2.len();
                    blocks.push((line_starts[start_i].0, last.0, &input[byte_start..byte_end]));
                }
            }
            current_start_idx = Some(i);
        }
    }
    if let Some(start_i) = current_start_idx {
        let end_i = trim_trailing_blank(&line_starts, start_i, line_starts.len());
        if end_i > start_i {
            let byte_start = line_starts[start_i].1;
            let last = line_starts[end_i - 1];
            let byte_end = last.1 + last.2.len();
            blocks.push((line_starts[start_i].0, last.0, &input[byte_start..byte_end]));
        }
    }

    blocks
}

fn trim_trailing_blank(lines: &[(usize, usize, &str)], start: usize, mut end: usize) -> usize {
    while end > start && lines[end - 1].2.trim().is_empty() {
        end -= 1;
    }
    end
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn diag_warning(
    room: RoomId,
    source_file: Option<&str>,
    hand_id: Option<&str>,
    code: &str,
    message: impl Into<String>,
    line: usize,
    column: usize,
    snippet: &str,
) -> ParseDiagnostic {
    let mut d = ParseDiagnostic::new(DiagnosticSeverity::Warning, code, message, line, column)
        .with_source(source_file)
        .with_room(room)
        .with_snippet(snippet);
    if let Some(hid) = hand_id {
        d = d.with_hand_id(hid);
    }
    d
}

/// Parses a rake / jackpot clause such as `"Total pot $10.00 | Rake $0.50 | Jackpot $0.10"`.
pub(crate) fn parse_summary_pot_line(
    line: &str,
    unit_scale: u32,
) -> (
    Option<AmountUnits>,
    Option<AmountUnits>,
    Option<AmountUnits>,
) {
    let mut total = None;
    let mut rake = None;
    let mut jackpot = None;
    for part in line.split('|') {
        let p = part.trim();
        let lower = p.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("total pot") {
            let orig = &p[p.len() - rest.len()..];
            let tok = orig.split_whitespace().next().unwrap_or("");
            total = parse_amount(tok, unit_scale);
        } else if let Some(rest) = lower.strip_prefix("rake") {
            let orig = &p[p.len() - rest.len()..];
            let tok = orig.split_whitespace().next().unwrap_or("");
            rake = parse_amount(tok, unit_scale);
        } else if let Some(rest) = lower.strip_prefix("jackpot") {
            let orig = &p[p.len() - rest.len()..];
            let tok = orig.split_whitespace().next().unwrap_or("");
            jackpot = parse_amount(tok, unit_scale);
        } else if let Some(rest) = lower.strip_prefix("bingo") {
            let orig = &p[p.len() - rest.len()..];
            let tok = orig.split_whitespace().next().unwrap_or("");
            if let Some(j) = parse_amount(tok, unit_scale) {
                jackpot = Some(jackpot.unwrap_or(AmountUnits::ZERO) + j);
            }
        }
    }
    (total, rake, jackpot)
}

pub(crate) type ParsedBounty = (AmountUnits, String, u32);
pub(crate) type ParsedSeatLine = (u8, String, AmountUnits, Option<ParsedBounty>, bool);

/// Parses `"Seat X: Name ($100.00 in chips)"` or `"Seat X: Name (10000 in chips, $5 bounty)"`.
pub(crate) fn parse_seat_line(
    line: &str,
    unit_scale: u32,
    default_currency: &str,
) -> Option<ParsedSeatLine> {
    let rest = line.strip_prefix("Seat ")?;
    let (seat_str, after_colon) = rest.split_once(':')?;
    let seat: u8 = seat_str.trim().parse().ok()?;
    let after = after_colon.trim();
    let is_sitting_out = after.to_ascii_lowercase().contains("is sitting out");

    // Find the last '(' matching "in chips" so player names containing parentheses work!
    let open = after.rfind('(')?;
    let close = after[open..].find(')')? + open;
    let name = after[..open].trim().to_string();
    let inside = &after[open + 1..close];
    if !inside.to_ascii_lowercase().contains("in chips") {
        return None;
    }

    let first_part = inside.split(',').next()?.trim();
    let stack_tok = first_part.split_whitespace().next()?;
    let stack = parse_amount(stack_tok, unit_scale)?;

    let mut bounty = None;
    for part in inside.split(',').skip(1) {
        let lower = part.to_ascii_lowercase();
        if lower.contains("bounty") {
            let btok = part.split_whitespace().next().unwrap_or("");
            bounty = parse_money_with_currency(btok, default_currency);
        }
    }

    Some((seat, name, stack, bounty, is_sitting_out))
}

/// Strips optional trailing `"and is all-in"` and returns `(trimmed_rest, is_all_in)`.
pub(crate) fn strip_all_in_suffix(s: &str) -> (&str, bool) {
    let t = s.trim();
    for suffix in ["and is all-in", "and is all in", "is all-in", "(all-in)"] {
        if t.len() >= suffix.len() {
            let start = t.len() - suffix.len();
            if t.is_char_boundary(start) && t[start..].eq_ignore_ascii_case(suffix) {
                return (t[..start].trim_end(), true);
            }
        }
    }
    (t, false)
}

/// Extracts `"raises $X to $Y"` -> `(raise_by, raise_to)` cleanly.
pub(crate) fn parse_raise_to(rest: &str, unit_scale: u32) -> Option<AmountUnits> {
    let lower = rest.to_ascii_lowercase();
    if let Some(idx) = lower.rfind(" to ") {
        let target = rest[idx + 4..].split_whitespace().next()?;
        parse_amount(target, unit_scale)
    } else {
        let tok = rest.split_whitespace().next()?;
        parse_amount(tok, unit_scale)
    }
}

/// Parses PokerStars/GGPoker/ACR style action lines after matching player prefix `"{name}: ..."`.
pub(crate) fn match_player_prefix<'a>(
    line: &'a str,
    players: &[crate::model::Player],
) -> Option<(u8, &'a str)> {
    // Sort by longest matching name so a player named "Bob" never steals "Bob2: calls 100".
    let mut best: Option<(u8, usize)> = None;
    for p in players {
        let candidate = p.name.as_str();
        if let Some(after) = line.strip_prefix(candidate) {
            if (after.starts_with(": ") || after == ":")
                && best.map(|(_, len)| candidate.len() > len).unwrap_or(true)
            {
                best = Some((p.seat, candidate.len()));
            }
        }
    }
    best.map(|(seat, len)| (seat, line[len + 1..].trim_start()))
}

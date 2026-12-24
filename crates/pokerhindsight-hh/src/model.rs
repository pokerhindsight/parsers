use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Exact integer minor units for chips or currency (e.g. cents when `unit_scale == 100`,
/// raw tournament chips when `unit_scale == 1`).
///
/// All chip-conservation checks and monetary accounting MUST use `AmountUnits` rather than
/// floating-point numbers.
#[derive(
    Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
#[repr(transparent)]
#[serde(transparent)]
pub struct AmountUnits(pub i64);

impl AmountUnits {
    pub const ZERO: Self = Self(0);

    #[inline]
    pub const fn new(units: i64) -> Self {
        Self(units)
    }

    #[inline]
    pub const fn as_i64(self) -> i64 {
        self.0
    }

    #[inline]
    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub const fn is_positive(self) -> bool {
        self.0 > 0
    }

    #[inline]
    pub const fn is_negative(self) -> bool {
        self.0 < 0
    }

    #[inline]
    pub const fn abs(self) -> Self {
        Self(self.0.abs())
    }

    #[inline]
    pub const fn checked_add(self, rhs: Self) -> Option<Self> {
        match self.0.checked_add(rhs.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    #[inline]
    pub const fn checked_sub(self, rhs: Self) -> Option<Self> {
        match self.0.checked_sub(rhs.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    #[inline]
    pub const fn checked_mul(self, rhs: i64) -> Option<Self> {
        match self.0.checked_mul(rhs) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// Parses a decimal string (e.g. `"12.34"`, `"1,500"`, `"-0.50"`, `"100.5"`) into exact
    /// minor units using `unit_scale` (must be a power of 10 such as `1`, `100`, `1000`, `10000`).
    ///
    /// Rejects strings with more fractional digits than `unit_scale` supports rather than
    /// silently rounding.
    pub fn from_decimal_str(raw: &str, unit_scale: u32) -> Option<Self> {
        let scale = i64::from(unit_scale);
        let decimals = scale_decimal_places(unit_scale)?;
        let cleaned = raw.trim().replace([',', ' ', '\u{00a0}'], "");
        if cleaned.is_empty() {
            return None;
        }
        let (neg, rest) = if let Some(s) = cleaned.strip_prefix('-') {
            (true, s)
        } else if let Some(s) = cleaned.strip_prefix('+') {
            (false, s)
        } else {
            (false, cleaned.as_str())
        };
        if rest.is_empty() {
            return None;
        }

        let (int_part, frac_part) = match rest.split_once('.') {
            Some((i, f)) => {
                if f.contains('.') {
                    return None;
                }
                (i, f)
            }
            None => (rest, ""),
        };

        if (int_part.is_empty() && frac_part.is_empty())
            || !int_part.bytes().all(|b| b.is_ascii_digit())
            || !frac_part.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }

        let int_val: i64 = if int_part.is_empty() {
            0
        } else {
            int_part.parse().ok()?
        };

        let frac_trimmed = frac_part.trim_end_matches('0');
        if frac_trimmed.len() > decimals {
            return None;
        }

        let mut frac_val: i64 = 0;
        if !frac_trimmed.is_empty() {
            frac_val = frac_trimmed.parse().ok()?;
            let pad = decimals - frac_trimmed.len();
            for _ in 0..pad {
                frac_val = frac_val.checked_mul(10)?;
            }
        }

        let magnitude = int_val.checked_mul(scale)?.checked_add(frac_val)?;
        let signed = if neg {
            magnitude.checked_neg()?
        } else {
            magnitude
        };
        Some(Self(signed))
    }

    /// Formats exact integer units as a decimal string for the given `unit_scale`.
    pub fn to_decimal_string(self, unit_scale: u32) -> String {
        let decimals = scale_decimal_places(unit_scale).unwrap_or(0);
        if decimals == 0 {
            return self.0.to_string();
        }
        let scale = i128::from(unit_scale);
        let value = i128::from(self.0);
        let neg = value < 0;
        let abs = value.abs();
        let int_part = abs / scale;
        let frac_part = abs % scale;
        if neg {
            format!("-{int_part}.{frac_part:0width$}", width = decimals)
        } else {
            format!("{int_part}.{frac_part:0width$}", width = decimals)
        }
    }

    /// Converts units to big blinds strictly for display / analytics convenience.
    #[inline]
    pub fn to_bb(self, bb_units: Self) -> f64 {
        if bb_units.0 == 0 {
            0.0
        } else {
            self.0 as f64 / bb_units.0 as f64
        }
    }
}

/// Returns the base-10 exponent for a power-of-10 `unit_scale`, or `None` if not a power of 10.
pub const fn scale_decimal_places(unit_scale: u32) -> Option<usize> {
    match unit_scale {
        1 => Some(0),
        10 => Some(1),
        100 => Some(2),
        1_000 => Some(3),
        10_000 => Some(4),
        100_000 => Some(5),
        1_000_000 => Some(6),
        _ => None,
    }
}

impl fmt::Display for AmountUnits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Add for AmountUnits {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0 + rhs.0)
    }
}

impl AddAssign for AmountUnits {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.0 += rhs.0;
    }
}

impl Sub for AmountUnits {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0 - rhs.0)
    }
}

impl SubAssign for AmountUnits {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.0 -= rhs.0;
    }
}

impl Neg for AmountUnits {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self::Output {
        Self(-self.0)
    }
}

impl Sum for AmountUnits {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, |acc, x| acc + x)
    }
}

/// Supported poker rooms / networks.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomId {
    #[serde(rename = "pokerstars")]
    PokerStars,
    #[serde(rename = "ggpoker")]
    GgPoker,
    Winamax,
    WpnAcr,
    #[serde(rename = "coinpoker")]
    CoinPoker,
    Generic,
}

impl RoomId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PokerStars => "pokerstars",
            Self::GgPoker => "ggpoker",
            Self::Winamax => "winamax",
            Self::WpnAcr => "wpn_acr",
            Self::CoinPoker => "coinpoker",
            Self::Generic => "generic",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::PokerStars => "PokerStars",
            Self::GgPoker => "GGPoker",
            Self::Winamax => "Winamax",
            Self::WpnAcr => "WPN/ACR",
            Self::CoinPoker => "CoinPoker",
            Self::Generic => "Generic",
        }
    }

    /// Returns `true` when the room exports anonymized villain identities (e.g. GGPoker PokerCraft).
    pub const fn is_anonymous_room(self) -> bool {
        matches!(self, Self::GgPoker)
    }
}

impl fmt::Display for RoomId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for RoomId {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pokerstars" | "ps" | "stars" => Ok(Self::PokerStars),
            "ggpoker" | "gg" | "pokercraft" => Ok(Self::GgPoker),
            "winamax" | "wina" => Ok(Self::Winamax),
            "wpn_acr" | "wpn" | "acr" | "americascardroom" => Ok(Self::WpnAcr),
            "coinpoker" | "coin" => Ok(Self::CoinPoker),
            "generic" => Ok(Self::Generic),
            other => Err(format!("unknown room id: {other}")),
        }
    }
}

/// Computes the deterministic BLAKE3-128 hand fingerprint of `"{room}:{room_hand_id}"`.
pub fn compute_hand_fingerprint(room: RoomId, room_hand_id: &str) -> [u8; 16] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(room.as_str().as_bytes());
    hasher.update(b":");
    hasher.update(room_hand_id.trim().as_bytes());
    let hash = hasher.finalize();
    let mut out = [0u8; 16];
    out.copy_from_slice(&hash.as_bytes()[..16]);
    out
}

/// Formats a 16-byte fingerprint as lowercase hexadecimal.
pub fn fingerprint_to_hex(fp: &[u8; 16]) -> String {
    let mut out = String::with_capacity(32);
    for byte in fp {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Parses a 32-character hexadecimal string back into a 16-byte fingerprint.
pub fn fingerprint_from_hex(hex: &str) -> Option<[u8; 16]> {
    let s = hex.trim();
    if s.len() != 32 {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        let pair = &s[i * 2..i * 2 + 2];
        *byte = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

mod serde_fingerprint_hex {
    use super::*;

    pub fn serialize<S: Serializer>(fp: &[u8; 16], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&fingerprint_to_hex(fp))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 16], D::Error> {
        let hex = String::deserialize(d)?;
        fingerprint_from_hex(&hex)
            .ok_or_else(|| serde::de::Error::custom("invalid 32-char hex fingerprint"))
    }
}

/// High-level game format.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameFormat {
    #[default]
    Cash,
    Mtt,
    Sng,
    Spin,
}

impl GameFormat {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cash => "cash",
            Self::Mtt => "mtt",
            Self::Sng => "sng",
            Self::Spin => "spin",
        }
    }
}

/// Poker variant.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameType {
    #[default]
    Nlhe,
    Plo4,
    Plo5,
    Plo6,
    LimitHoldem,
    ShortDeck,
    Mixed,
}

impl GameType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nlhe => "nlhe",
            Self::Plo4 => "plo4",
            Self::Plo5 => "plo5",
            Self::Plo6 => "plo6",
            Self::LimitHoldem => "limit_holdem",
            Self::ShortDeck => "short_deck",
            Self::Mixed => "mixed",
        }
    }
}

/// Tournament structure variant matching PokerHindsight's canonical control-plane enum.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TournamentVariant {
    #[default]
    Freezeout,
    Pko,
    MysteryBounty,
    Sng,
    Spin,
}

impl TournamentVariant {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Freezeout => "freezeout",
            Self::Pko => "pko",
            Self::MysteryBounty => "mystery_bounty",
            Self::Sng => "sng",
            Self::Spin => "spin",
        }
    }
}

/// Ante mode for a hand.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnteType {
    #[default]
    None,
    Classic,
    Bba,
}

impl AnteType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Classic => "classic",
            Self::Bba => "bba",
        }
    }
}

/// Street / phase of a hand.
#[derive(
    Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Street {
    #[default]
    Preflop,
    Flop,
    Turn,
    River,
    Showdown,
    Summary,
}

impl Street {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Preflop => "preflop",
            Self::Flop => "flop",
            Self::Turn => "turn",
            Self::River => "river",
            Self::Showdown => "showdown",
            Self::Summary => "summary",
        }
    }
}

/// Canonical action types aligned 1:1 with PokerHindsight's DuckDB schema.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionType {
    PostSb,
    PostBb,
    PostAnte,
    PostBbAnte,
    PostStraddle,
    PostDeadBlind,
    Fold,
    Check,
    Call,
    Bet,
    Raise,
    AllIn,
    UncalledReturn,
    Cashout,
    Show,
    Muck,
    Collect,
}

impl ActionType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PostSb => "post_sb",
            Self::PostBb => "post_bb",
            Self::PostAnte => "post_ante",
            Self::PostBbAnte => "post_bb_ante",
            Self::PostStraddle => "post_straddle",
            Self::PostDeadBlind => "post_dead_blind",
            Self::Fold => "fold",
            Self::Check => "check",
            Self::Call => "call",
            Self::Bet => "bet",
            Self::Raise => "raise",
            Self::AllIn => "all_in",
            Self::UncalledReturn => "uncalled_return",
            Self::Cashout => "cashout",
            Self::Show => "show",
            Self::Muck => "muck",
            Self::Collect => "collect",
        }
    }

    /// Returns `true` for actions that move chips from a player's stack into the pot.
    pub const fn is_chip_contribution(self) -> bool {
        matches!(
            self,
            Self::PostSb
                | Self::PostBb
                | Self::PostAnte
                | Self::PostBbAnte
                | Self::PostStraddle
                | Self::PostDeadBlind
                | Self::Call
                | Self::Bet
                | Self::Raise
                | Self::AllIn
        )
    }

    /// Returns `true` for forced blinds / antes / straddles.
    pub const fn is_forced_post(self) -> bool {
        matches!(
            self,
            Self::PostSb
                | Self::PostBb
                | Self::PostAnte
                | Self::PostBbAnte
                | Self::PostStraddle
                | Self::PostDeadBlind
        )
    }

    /// Returns `true` for live street-level voluntary betting contributions (excluding forced posts).
    pub const fn is_street_bet_contribution(self) -> bool {
        matches!(self, Self::Call | Self::Bet | Self::Raise | Self::AllIn)
    }
}

/// Clarifies the underlying verb when `ActionType::AllIn` is emitted.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllInKind {
    Post,
    Call,
    Bet,
    Raise,
}

/// Card rank from `2` (`2`) through `Ace` (`14`).
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[repr(u8)]
pub enum Rank {
    Two = 2,
    Three = 3,
    Four = 4,
    Five = 5,
    Six = 6,
    Seven = 7,
    Eight = 8,
    Nine = 9,
    Ten = 10,
    Jack = 11,
    Queen = 12,
    King = 13,
    Ace = 14,
}

impl Rank {
    pub const fn as_char(self) -> char {
        match self {
            Self::Two => '2',
            Self::Three => '3',
            Self::Four => '4',
            Self::Five => '5',
            Self::Six => '6',
            Self::Seven => '7',
            Self::Eight => '8',
            Self::Nine => '9',
            Self::Ten => 'T',
            Self::Jack => 'J',
            Self::Queen => 'Q',
            Self::King => 'K',
            Self::Ace => 'A',
        }
    }

    pub const fn from_char(c: char) -> Option<Self> {
        match c {
            '2' => Some(Self::Two),
            '3' => Some(Self::Three),
            '4' => Some(Self::Four),
            '5' => Some(Self::Five),
            '6' => Some(Self::Six),
            '7' => Some(Self::Seven),
            '8' => Some(Self::Eight),
            '9' => Some(Self::Nine),
            'T' | 't' => Some(Self::Ten),
            'J' | 'j' => Some(Self::Jack),
            'Q' | 'q' => Some(Self::Queen),
            'K' | 'k' => Some(Self::King),
            'A' | 'a' => Some(Self::Ace),
            _ => None,
        }
    }
}

/// Card suit.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[repr(u8)]
pub enum Suit {
    Clubs = 0,
    Diamonds = 1,
    Hearts = 2,
    Spades = 3,
}

impl Suit {
    pub const fn as_char(self) -> char {
        match self {
            Self::Clubs => 'c',
            Self::Diamonds => 'd',
            Self::Hearts => 'h',
            Self::Spades => 's',
        }
    }

    pub const fn from_char(c: char) -> Option<Self> {
        match c {
            'c' | 'C' => Some(Self::Clubs),
            'd' | 'D' => Some(Self::Diamonds),
            'h' | 'H' => Some(Self::Hearts),
            's' | 'S' => Some(Self::Spades),
            _ => None,
        }
    }
}

/// A standard playing card serialized as a two-character string such as `"As"` or `"Td"`.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Card {
    pub rank: Rank,
    pub suit: Suit,
}

impl Card {
    pub const fn new(rank: Rank, suit: Suit) -> Self {
        Self { rank, suit }
    }

    pub fn as_code(self) -> String {
        let mut s = String::with_capacity(2);
        s.push(self.rank.as_char());
        s.push(self.suit.as_char());
        s
    }
}

impl fmt::Display for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.rank.as_char(), self.suit.as_char())
    }
}

impl FromStr for Card {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut chars = s.trim().chars();
        let r = chars.next().ok_or_else(|| format!("empty card: {s:?}"))?;
        let r = if r == '1' && chars.next() == Some('0') {
            'T'
        } else {
            r
        };
        let suit_char = if r == 'T' && s.trim().len() == 3 {
            s.trim().chars().nth(2)
        } else {
            s.trim().chars().nth(1)
        }
        .ok_or_else(|| format!("missing suit in card: {s:?}"))?;
        let rank = Rank::from_char(r).ok_or_else(|| format!("invalid rank in card: {s:?}"))?;
        let suit =
            Suit::from_char(suit_char).ok_or_else(|| format!("invalid suit in card: {s:?}"))?;
        Ok(Self { rank, suit })
    }
}

impl Serialize for Card {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.as_code())
    }
}

impl<'de> Deserialize<'de> for Card {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// Board runouts supporting normal single run, Run-It-Twice, and Run-It-Three-Times.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct BoardRuns {
    pub runs: Vec<Vec<Card>>,
}

impl BoardRuns {
    pub fn new(runs: Vec<Vec<Card>>) -> Self {
        Self { runs }
    }

    pub fn from_single(cards: Vec<Card>) -> Self {
        if cards.is_empty() {
            Self::default()
        } else {
            Self { runs: vec![cards] }
        }
    }

    pub fn run_count(&self) -> usize {
        self.runs.len()
    }

    pub fn is_run_it_multiple(&self) -> bool {
        self.runs.len() > 1
    }

    pub fn primary(&self) -> &[Card] {
        self.runs.first().map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn get_run(&self, index: usize) -> Option<&[Card]> {
        self.runs.get(index).map(Vec::as_slice)
    }

    pub fn ensure_run(&mut self, index: usize) -> &mut Vec<Card> {
        while self.runs.len() <= index {
            self.runs.push(Vec::new());
        }
        &mut self.runs[index]
    }

    pub fn set_run_cards(&mut self, index: usize, cards: Vec<Card>) {
        let run = self.ensure_run(index);
        *run = cards;
    }

    pub fn append_card(&mut self, index: usize, card: Card) {
        let run = self.ensure_run(index);
        if run.len() < 5 && !run.contains(&card) {
            run.push(card);
        }
    }

    pub fn flop(&self) -> &[Card] {
        let p = self.primary();
        if p.len() >= 3 {
            &p[..3]
        } else {
            p
        }
    }

    pub fn turn(&self) -> Option<Card> {
        self.primary().get(3).copied()
    }

    pub fn river(&self) -> Option<Card> {
        self.primary().get(4).copied()
    }

    pub fn is_empty(&self) -> bool {
        self.runs.is_empty() || self.runs.iter().all(Vec::is_empty)
    }
}

/// Voluntary or mandatory straddle posted preflop.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Straddle {
    pub seat: u8,
    pub amount_units: AmountUnits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_label: Option<String>,
    #[serde(default)]
    pub is_all_in: bool,
}

/// All-in EV Cashout / Insurance record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cashout {
    pub seat: u8,
    pub amount_units: AmountUnits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fee_units: Option<AmountUnits>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equity_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_index: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pot_label: Option<String>,
}

/// Bounty kind for Knockout / PKO / Mystery Bounty tournaments.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BountyKind {
    #[default]
    Progressive,
    Knockout,
    Mystery,
}

/// Bounty event recorded inside a hand.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Bounty {
    pub kind: BountyKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eliminated_seat: Option<u8>,
    pub winner_seat: u8,
    pub amount_units: AmountUnits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    #[serde(default)]
    pub unit_scale: u32,
}

/// Pot award entry covering main pot, side pots, split pots, and multi-board runouts.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PotAward {
    pub pot_index: u8,
    pub label: String,
    pub amount_units: AmountUnits,
    #[serde(default)]
    pub rake_units: AmountUnits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_index: Option<u8>,
    pub winners: Vec<u8>,
}

/// Seated player state and finalized exact-integer accounting.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Player {
    pub seat: u8,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_id: Option<String>,
    #[serde(default)]
    pub is_hero: bool,
    #[serde(default)]
    pub is_sitting_out: bool,
    pub starting_stack: AmountUnits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending_stack: Option<AmountUnits>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_cards: Option<Vec<Card>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounty_value_units: Option<AmountUnits>,
    #[serde(default)]
    pub bounty_won_units: AmountUnits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounty_currency: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounty_unit_scale: Option<u32>,
    #[serde(default)]
    pub committed_units: AmountUnits,
    #[serde(default)]
    pub uncalled_returned_units: AmountUnits,
    #[serde(default)]
    pub collected_units: AmountUnits,
    #[serde(default)]
    pub cashout_units: AmountUnits,
    /// Net chips put into the pot after uncalled bet returns (`committed - uncalled_returned`).
    #[serde(default)]
    pub invested_units: AmountUnits,
    /// Exact net chip delta (`collected + cashout + uncalled_returned - committed`).
    #[serde(default)]
    pub net_won_units: AmountUnits,
    #[serde(default)]
    pub went_to_showdown: bool,
    #[serde(default)]
    pub won_showdown: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
}

impl Player {
    pub fn new(seat: u8, name: impl Into<String>, starting_stack: AmountUnits) -> Self {
        Self {
            seat,
            name: name.into(),
            player_id: None,
            is_hero: false,
            is_sitting_out: false,
            starting_stack,
            ending_stack: None,
            hole_cards: None,
            bounty_value_units: None,
            bounty_won_units: AmountUnits::ZERO,
            bounty_currency: None,
            bounty_unit_scale: None,
            committed_units: AmountUnits::ZERO,
            uncalled_returned_units: AmountUnits::ZERO,
            collected_units: AmountUnits::ZERO,
            cashout_units: AmountUnits::ZERO,
            invested_units: AmountUnits::ZERO,
            net_won_units: AmountUnits::ZERO,
            went_to_showdown: false,
            won_showdown: false,
            position: None,
        }
    }
}

/// Canonical single action event in exact chronological order.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub seq: u32,
    pub street: Street,
    pub seat: u8,
    pub action_type: ActionType,
    /// Incremental chip delta for contributions, uncalled returns, collections, or cashouts.
    pub amount: AmountUnits,
    /// Street total committed by this action (e.g. `600` for `"raises 200 to 600"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_to: Option<AmountUnits>,
    #[serde(default)]
    pub is_all_in: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_in_kind: Option<AllInKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_index: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cards: Option<Vec<Card>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Action {
    pub fn new(
        seq: u32,
        street: Street,
        seat: u8,
        action_type: ActionType,
        amount: AmountUnits,
    ) -> Self {
        Self {
            seq,
            street,
            seat,
            action_type,
            amount,
            total_to: None,
            is_all_in: action_type == ActionType::AllIn,
            all_in_kind: None,
            run_index: None,
            cards: None,
            note: None,
        }
    }

    /// Returns the effective action verb, resolving `ActionType::AllIn` via `all_in_kind` when known.
    pub fn effective_action_type(&self) -> ActionType {
        if self.action_type != ActionType::AllIn {
            return self.action_type;
        }
        match self.all_in_kind {
            Some(AllInKind::Call) => ActionType::Call,
            Some(AllInKind::Bet) => ActionType::Bet,
            Some(AllInKind::Raise) => ActionType::Raise,
            Some(AllInKind::Post) | None => ActionType::AllIn,
        }
    }
}

/// Severity of a diagnostic or validation issue.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    Info,
    Warning,
    Error,
}

/// Validation outcome for a parsed hand.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationStatus {
    #[default]
    Valid,
    ValidWithWarnings,
    Invalid,
}

/// Structured validation issue attached to a `Hand`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub code: String,
    pub severity: DiagnosticSeverity,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<AmountUnits>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual: Option<AmountUnits>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seat: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub street: Option<Street>,
}

/// Canonical poker hand representation shared by all room parsers, codecs, and downstream analytics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hand {
    #[serde(with = "serde_fingerprint_hex")]
    pub hand_fingerprint: [u8; 16],
    pub room: RoomId,
    pub room_hand_id: String,
    pub is_anonymous_room: bool,
    pub format: GameFormat,
    pub game_type: GameType,
    #[serde(default)]
    pub is_fast_fold: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_name: Option<String>,
    pub max_seats: u8,
    pub button_seat: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub played_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub played_at_raw: Option<String>,
    pub currency: String,
    pub unit_scale: u32,
    pub sb_units: AmountUnits,
    pub bb_units: AmountUnits,
    #[serde(default)]
    pub ante_units: AmountUnits,
    #[serde(default)]
    pub ante_type: AnteType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tournament_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tournament_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tournament_variant: Option<TournamentVariant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tournament_level: Option<String>,
    #[serde(default)]
    pub tournament_buyin_units: AmountUnits,
    #[serde(default)]
    pub tournament_rake_units: AmountUnits,
    #[serde(default)]
    pub tournament_bounty_units: AmountUnits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero_seat: Option<u8>,
    pub players: Vec<Player>,
    #[serde(default)]
    pub straddles: Vec<Straddle>,
    pub actions: Vec<Action>,
    #[serde(default)]
    pub board: BoardRuns,
    #[serde(default)]
    pub pots: Vec<PotAward>,
    #[serde(default)]
    pub total_pot_units: AmountUnits,
    #[serde(default)]
    pub rake_units: AmountUnits,
    #[serde(default)]
    pub jackpot_units: AmountUnits,
    #[serde(default)]
    pub cashouts: Vec<Cashout>,
    #[serde(default)]
    pub bounties: Vec<Bounty>,
    #[serde(default)]
    pub validation_status: ValidationStatus,
    #[serde(default)]
    pub validation_issues: Vec<ValidationIssue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    #[serde(default)]
    pub start_line: usize,
    #[serde(default)]
    pub end_line: usize,
    #[serde(default)]
    pub raw_text: String,
}

impl Hand {
    /// Creates a new hand skeleton with deterministic `hand_fingerprint` and room anonymity flag.
    pub fn new(room: RoomId, room_hand_id: impl Into<String>) -> Self {
        let room_hand_id = room_hand_id.into();
        let hand_fingerprint = compute_hand_fingerprint(room, &room_hand_id);
        Self {
            hand_fingerprint,
            room,
            room_hand_id,
            is_anonymous_room: room.is_anonymous_room(),
            format: GameFormat::Cash,
            game_type: GameType::Nlhe,
            is_fast_fold: false,
            table_name: None,
            max_seats: 9,
            button_seat: 1,
            played_at: None,
            played_at_raw: None,
            currency: "USD".to_string(),
            unit_scale: 100,
            sb_units: AmountUnits::ZERO,
            bb_units: AmountUnits::ZERO,
            ante_units: AmountUnits::ZERO,
            ante_type: AnteType::None,
            tournament_id: None,
            tournament_name: None,
            tournament_variant: None,
            tournament_level: None,
            tournament_buyin_units: AmountUnits::ZERO,
            tournament_rake_units: AmountUnits::ZERO,
            tournament_bounty_units: AmountUnits::ZERO,
            hero_seat: None,
            players: Vec::new(),
            straddles: Vec::new(),
            actions: Vec::new(),
            board: BoardRuns::default(),
            pots: Vec::new(),
            total_pot_units: AmountUnits::ZERO,
            rake_units: AmountUnits::ZERO,
            jackpot_units: AmountUnits::ZERO,
            cashouts: Vec::new(),
            bounties: Vec::new(),
            validation_status: ValidationStatus::Valid,
            validation_issues: Vec::new(),
            source_file: None,
            start_line: 1,
            end_line: 1,
            raw_text: String::new(),
        }
    }

    pub fn recompute_fingerprint(&mut self) {
        self.hand_fingerprint = compute_hand_fingerprint(self.room, &self.room_hand_id);
    }

    pub fn hand_fingerprint_hex(&self) -> String {
        fingerprint_to_hex(&self.hand_fingerprint)
    }

    pub fn hero(&self) -> Option<&Player> {
        if let Some(seat) = self.hero_seat {
            self.players.iter().find(|p| p.seat == seat)
        } else {
            self.players.iter().find(|p| p.is_hero)
        }
    }

    pub fn player_by_seat(&self, seat: u8) -> Option<&Player> {
        self.players.iter().find(|p| p.seat == seat)
    }

    pub fn player_by_seat_mut(&mut self, seat: u8) -> Option<&mut Player> {
        self.players.iter_mut().find(|p| p.seat == seat)
    }

    pub fn player_seat_by_name(&self, name: &str) -> Option<u8> {
        let trimmed = name.trim();
        self.players
            .iter()
            .find(|p| p.name == trimmed)
            .or_else(|| {
                self.players
                    .iter()
                    .find(|p| p.player_id.as_deref() == Some(trimmed))
            })
            .map(|p| p.seat)
    }

    pub fn hero_net_won_units(&self) -> Option<AmountUnits> {
        self.hero().map(|p| p.net_won_units)
    }

    pub fn hero_cashout_units(&self) -> AmountUnits {
        self.hero()
            .map(|p| p.cashout_units)
            .unwrap_or(AmountUnits::ZERO)
    }

    /// Returns `true` if the hand ended preflop with a big-blind walk (no flop, no voluntary raises/calls).
    pub fn is_walk(&self) -> bool {
        if !self.board.is_empty() {
            return false;
        }
        let has_voluntary = self.actions.iter().any(|a| {
            a.street == Street::Preflop
                && matches!(
                    a.effective_action_type(),
                    ActionType::Call | ActionType::Bet | ActionType::Raise | ActionType::AllIn
                )
        });
        let has_fold = self
            .actions
            .iter()
            .any(|a| a.street == Street::Preflop && a.action_type == ActionType::Fold);
        !has_voluntary && has_fold
    }

    /// Assigns canonical table position labels (`BTN`, `SB`, `BB`, `UTG`, ..., `CO`) based on
    /// `button_seat` and active (non-sitting-out) seated players.
    pub fn compute_positions(&mut self) {
        let mut active_seats: Vec<u8> = self
            .players
            .iter()
            .filter(|p| !p.is_sitting_out)
            .map(|p| p.seat)
            .collect();
        active_seats.sort_unstable();
        if active_seats.len() < 2 {
            return;
        }

        // Rotate so the player closest at-or-before `button_seat` clockwise is last (index len-1).
        let btn_idx = active_seats
            .iter()
            .position(|&s| s == self.button_seat)
            .unwrap_or_else(|| {
                // Dead button: pick the highest seat strictly less than button_seat, wrapping around.
                active_seats
                    .iter()
                    .rposition(|&s| s < self.button_seat)
                    .unwrap_or(active_seats.len() - 1)
            });

        let n = active_seats.len();
        let mut ordered = Vec::with_capacity(n);
        for offset in 1..=n {
            ordered.push(active_seats[(btn_idx + offset) % n]);
        }
        // In heads-up (n == 2), ordered[0] is BB and ordered[1] is BTN/SB.
        let labels: Vec<&str> = match n {
            2 => vec!["BB", "BTN"],
            3 => vec!["SB", "BB", "BTN"],
            4 => vec!["SB", "BB", "UTG", "BTN"],
            5 => vec!["SB", "BB", "UTG", "CO", "BTN"],
            6 => vec!["SB", "BB", "UTG", "MP", "CO", "BTN"],
            7 => vec!["SB", "BB", "UTG", "MP", "HJ", "CO", "BTN"],
            8 => vec!["SB", "BB", "UTG", "UTG+1", "MP", "HJ", "CO", "BTN"],
            9 => vec!["SB", "BB", "UTG", "UTG+1", "UTG+2", "MP", "HJ", "CO", "BTN"],
            10 => vec![
                "SB", "BB", "UTG", "UTG+1", "UTG+2", "MP", "MP+1", "HJ", "CO", "BTN",
            ],
            _ => {
                for seat in &ordered {
                    if let Some(p) = self.player_by_seat_mut(*seat) {
                        p.position = None;
                    }
                }
                return;
            }
        };

        for (seat, label) in ordered.into_iter().zip(labels) {
            if let Some(p) = self.player_by_seat_mut(seat) {
                p.position = Some(label.to_string());
            }
        }
    }
}

/// Single bullet / re-entry inside a tournament summary.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TournamentEntry {
    pub entry_number: u16,
    pub buyin_units: AmountUnits,
    pub rake_units: AmountUnits,
    pub bounty_buyin_units: AmountUnits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero_finish_pos: Option<u32>,
    #[serde(default)]
    pub hero_payout_units: AmountUnits,
    #[serde(default)]
    pub hero_bounty_won_units: AmountUnits,
    #[serde(default)]
    pub is_reentry: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entered_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busted_at: Option<DateTime<Utc>>,
}

impl TournamentEntry {
    pub fn total_cost_units(&self) -> AmountUnits {
        self.buyin_units + self.rake_units + self.bounty_buyin_units
    }

    pub fn total_return_units(&self) -> AmountUnits {
        self.hero_payout_units + self.hero_bounty_won_units
    }
}

/// Canonical tournament summary supporting multi-bullet re-entries and PKO/Mystery bounties.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TournamentSummary {
    pub room: RoomId,
    pub room_tournament_id: String,
    pub name: String,
    pub variant: TournamentVariant,
    pub currency: String,
    pub unit_scale: u32,
    #[serde(default)]
    pub bounty_pool_pct: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_entrants: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_prize_pool_units: Option<AmountUnits>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounty_prize_pool_units: Option<AmountUnits>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero_name: Option<String>,
    pub entries: Vec<TournamentEntry>,
    #[serde(default)]
    pub payout_places: Vec<(u32, AmountUnits)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    #[serde(default)]
    pub start_line: usize,
    #[serde(default)]
    pub end_line: usize,
    #[serde(default)]
    pub raw_text: String,
}

impl TournamentSummary {
    pub fn bullet_count(&self) -> usize {
        self.entries.len()
    }

    pub fn total_invested_units(&self) -> AmountUnits {
        self.entries
            .iter()
            .map(TournamentEntry::total_cost_units)
            .sum()
    }

    pub fn total_payout_units(&self) -> AmountUnits {
        self.entries.iter().map(|e| e.hero_payout_units).sum()
    }

    pub fn total_bounty_won_units(&self) -> AmountUnits {
        self.entries.iter().map(|e| e.hero_bounty_won_units).sum()
    }

    pub fn net_profit_units(&self) -> AmountUnits {
        self.total_payout_units() + self.total_bounty_won_units() - self.total_invested_units()
    }
}

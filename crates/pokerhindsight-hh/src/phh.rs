use std::collections::HashMap;
use std::str::FromStr;

use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, Timelike, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::model::{
    Action, ActionType, AllInKind, AmountUnits, AnteType, BoardRuns, Bounty, Card, Cashout,
    GameFormat, GameType, Hand, Player, PotAward, RoomId, Straddle, Street, TournamentVariant,
    ValidationStatus,
};
use crate::validator::HandValidator;

#[derive(Debug, Error)]
pub enum PhhError {
    #[error("TOML error in PHH codec: {0}")]
    TomlSerialize(#[from] toml::ser::Error),
    #[error("TOML parse error in PHH codec: {0}")]
    TomlDeserialize(#[from] toml::de::Error),
    #[error("invalid PHH action '{0}'")]
    InvalidAction(String),
    #[error("invalid PHH card string '{0}'")]
    InvalidCards(String),
    #[error("invalid PHH numeric amount '{value}' for unit_scale {unit_scale}")]
    InvalidAmount { value: String, unit_scale: u32 },
}

/// UofT Poker Hand History (PHH TOML) document with optional `[pokerhindsight]` metadata table for
/// lossless canonical round-trips.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhhDocument {
    pub variant: String,
    #[serde(default)]
    pub ante_trimming_status: bool,
    pub antes: Vec<f64>,
    pub blinds_or_straddles: Vec<f64>,
    pub min_bet: f64,
    pub starting_stacks: Vec<f64>,
    pub actions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub players: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seats: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub finishing_stacks: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub venue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pokerhindsight: Option<PhhPokerHindsightExt>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhhExactAction {
    pub seq: u32,
    pub street: Street,
    pub seat: u8,
    pub action_type: ActionType,
    pub amount_units: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_to_units: Option<i64>,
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhhExactPlayer {
    pub seat: u8,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_id: Option<String>,
    #[serde(default)]
    pub is_hero: bool,
    #[serde(default)]
    pub is_sitting_out: bool,
    pub starting_stack_units: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending_stack_units: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_cards: Option<Vec<Card>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounty_value_units: Option<i64>,
    #[serde(default)]
    pub bounty_won_units: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounty_currency: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounty_unit_scale: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhhPokerHindsightExt {
    pub room: RoomId,
    pub room_hand_id: String,
    pub is_anonymous_room: bool,
    pub format: GameFormat,
    pub game_type: GameType,
    pub is_fast_fold: bool,
    pub unit_scale: u32,
    pub max_seats: u8,
    pub button_seat: u8,
    pub sb_units: i64,
    pub bb_units: i64,
    pub ante_units: i64,
    pub ante_type: AnteType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero_seat: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub played_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub played_at_raw: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tournament_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tournament_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tournament_variant: Option<TournamentVariant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tournament_level: Option<String>,
    #[serde(default)]
    pub tournament_buyin_units: i64,
    #[serde(default)]
    pub tournament_rake_units: i64,
    #[serde(default)]
    pub tournament_bounty_units: i64,
    #[serde(default)]
    pub total_pot_units: i64,
    #[serde(default)]
    pub rake_units: i64,
    #[serde(default)]
    pub jackpot_units: i64,
    #[serde(default)]
    pub board: BoardRuns,
    #[serde(default)]
    pub straddles: Vec<Straddle>,
    #[serde(default)]
    pub cashouts: Vec<Cashout>,
    #[serde(default)]
    pub bounties: Vec<Bounty>,
    #[serde(default)]
    pub pots: Vec<PotAward>,
    pub players: Vec<PhhExactPlayer>,
    pub actions: Vec<PhhExactAction>,
    #[serde(default)]
    pub validation_status: ValidationStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    #[serde(default)]
    pub start_line: usize,
    #[serde(default)]
    pub end_line: usize,
}

/// Converts a canonical [`Hand`] into a UofT PHH TOML [`PhhDocument`].
pub fn to_phh_doc(hand: &Hand) -> PhhDocument {
    let scale = hand.unit_scale.max(1) as f64;
    let variant = match hand.game_type {
        GameType::Nlhe => "NT",
        GameType::Plo4 | GameType::Plo5 | GameType::Plo6 => "PO",
        GameType::LimitHoldem => "FT",
        GameType::ShortDeck => "NS",
        GameType::Mixed => "NT",
    }
    .to_string();

    // Order players starting from SB (seat left of BTN) per the UofT PHH convention.
    let ordered_players = order_players_sb_first(hand);
    let mut seat_to_idx: HashMap<u8, usize> = HashMap::new();
    for (idx, p) in ordered_players.iter().enumerate() {
        seat_to_idx.insert(p.seat, idx + 1); // PHH uses 1-based p1..pN
    }

    let mut antes = vec![0.0; ordered_players.len()];
    let mut blinds_or_straddles = vec![0.0; ordered_players.len()];
    let mut starting_stacks = Vec::with_capacity(ordered_players.len());
    let mut finishing_stacks = Vec::with_capacity(ordered_players.len());
    let mut players = Vec::with_capacity(ordered_players.len());
    let mut seats = Vec::with_capacity(ordered_players.len());

    for (idx, p) in ordered_players.iter().enumerate() {
        players.push(p.name.clone());
        seats.push(p.seat);
        starting_stacks.push(p.starting_stack.as_i64() as f64 / scale);
        let end = p.ending_stack.unwrap_or(p.starting_stack + p.net_won_units);
        finishing_stacks.push(end.as_i64() as f64 / scale);
        for action in &hand.actions {
            if action.seat != p.seat {
                continue;
            }
            match action.action_type {
                ActionType::PostAnte | ActionType::PostBbAnte => {
                    antes[idx] += action.amount.as_i64() as f64 / scale;
                }
                ActionType::PostSb
                | ActionType::PostBb
                | ActionType::PostStraddle
                | ActionType::PostDeadBlind => {
                    blinds_or_straddles[idx] += action.amount.as_i64() as f64 / scale;
                }
                _ => {}
            }
        }
    }

    let mut phh_actions = Vec::new();
    for p in &ordered_players {
        if let Some(pid) = seat_to_idx.get(&p.seat) {
            let cards = p
                .hole_cards
                .as_ref()
                .map(|cs| cs.iter().map(|c| c.as_code()).collect::<String>())
                .unwrap_or_else(|| "????".to_string());
            phh_actions.push(format!("d dh p{pid} {cards}"));
        }
    }

    let mut dealt_flop = false;
    let mut dealt_turn = false;
    let mut dealt_river = false;
    for action in &hand.actions {
        if action.street >= Street::Flop && !dealt_flop && hand.board.flop().len() == 3 {
            let f: String = hand.board.flop().iter().map(|c| c.as_code()).collect();
            phh_actions.push(format!("d db {f}"));
            dealt_flop = true;
        }
        if action.street >= Street::Turn && !dealt_turn {
            if let Some(t) = hand.board.turn() {
                phh_actions.push(format!("d db {}", t.as_code()));
                dealt_turn = true;
            }
        }
        if action.street >= Street::River && !dealt_river {
            if let Some(r) = hand.board.river() {
                phh_actions.push(format!("d db {}", r.as_code()));
                dealt_river = true;
            }
        }

        let Some(pid) = seat_to_idx.get(&action.seat) else {
            continue;
        };
        match action.action_type {
            ActionType::Fold => phh_actions.push(format!("p{pid} f")),
            ActionType::Check => phh_actions.push(format!("p{pid} cc")),
            ActionType::Call => phh_actions.push(format!(
                "p{pid} cc {}",
                format_num(action.amount, hand.unit_scale)
            )),
            ActionType::Bet | ActionType::Raise => {
                let to = action.total_to.unwrap_or(action.amount);
                phh_actions.push(format!("p{pid} cbr {}", format_num(to, hand.unit_scale)));
            }
            ActionType::AllIn => match action.all_in_kind {
                Some(AllInKind::Call) => {
                    phh_actions.push(format!(
                        "p{pid} cc {}",
                        format_num(action.amount, hand.unit_scale)
                    ));
                }
                Some(AllInKind::Bet) | Some(AllInKind::Raise) | None => {
                    let to = action.total_to.unwrap_or(action.amount);
                    phh_actions.push(format!("p{pid} cbr {}", format_num(to, hand.unit_scale)));
                }
                Some(AllInKind::Post) => {}
            },
            ActionType::Show => {
                if let Some(cs) = &action.cards {
                    let code: String = cs.iter().map(|c| c.as_code()).collect();
                    phh_actions.push(format!("p{pid} sm {code}"));
                } else {
                    phh_actions.push(format!("p{pid} sm"));
                }
            }
            _ => {}
        }
    }

    let (year, month, day, time) = match hand.played_at {
        Some(dt) => (
            Some(dt.year()),
            Some(dt.month()),
            Some(dt.day()),
            Some(format!(
                "{:02}:{:02}:{:02}",
                dt.hour(),
                dt.minute(),
                dt.second()
            )),
        ),
        None => (None, None, None, None),
    };

    let ext = PhhPokerHindsightExt {
        room: hand.room,
        room_hand_id: hand.room_hand_id.clone(),
        is_anonymous_room: hand.is_anonymous_room,
        format: hand.format,
        game_type: hand.game_type,
        is_fast_fold: hand.is_fast_fold,
        unit_scale: hand.unit_scale.max(1),
        max_seats: hand.max_seats,
        button_seat: hand.button_seat,
        sb_units: hand.sb_units.as_i64(),
        bb_units: hand.bb_units.as_i64(),
        ante_units: hand.ante_units.as_i64(),
        ante_type: hand.ante_type,
        hero_seat: hand.hero_seat,
        played_at: hand
            .played_at
            .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
        played_at_raw: hand.played_at_raw.clone(),
        tournament_id: hand.tournament_id.clone(),
        tournament_name: hand.tournament_name.clone(),
        tournament_variant: hand.tournament_variant,
        tournament_level: hand.tournament_level.clone(),
        tournament_buyin_units: hand.tournament_buyin_units.as_i64(),
        tournament_rake_units: hand.tournament_rake_units.as_i64(),
        tournament_bounty_units: hand.tournament_bounty_units.as_i64(),
        total_pot_units: hand.total_pot_units.as_i64(),
        rake_units: hand.rake_units.as_i64(),
        jackpot_units: hand.jackpot_units.as_i64(),
        board: hand.board.clone(),
        straddles: hand.straddles.clone(),
        cashouts: hand.cashouts.clone(),
        bounties: hand.bounties.clone(),
        pots: hand.pots.clone(),
        players: hand
            .players
            .iter()
            .map(|p| PhhExactPlayer {
                seat: p.seat,
                name: p.name.clone(),
                player_id: p.player_id.clone(),
                is_hero: p.is_hero,
                is_sitting_out: p.is_sitting_out,
                starting_stack_units: p.starting_stack.as_i64(),
                ending_stack_units: p.ending_stack.map(AmountUnits::as_i64),
                hole_cards: p.hole_cards.clone(),
                bounty_value_units: p.bounty_value_units.map(AmountUnits::as_i64),
                bounty_won_units: p.bounty_won_units.as_i64(),
                bounty_currency: p.bounty_currency.clone(),
                bounty_unit_scale: p.bounty_unit_scale,
            })
            .collect(),
        actions: hand
            .actions
            .iter()
            .map(|a| PhhExactAction {
                seq: a.seq,
                street: a.street,
                seat: a.seat,
                action_type: a.action_type,
                amount_units: a.amount.as_i64(),
                total_to_units: a.total_to.map(AmountUnits::as_i64),
                is_all_in: a.is_all_in,
                all_in_kind: a.all_in_kind,
                run_index: a.run_index,
                cards: a.cards.clone(),
                note: a.note.clone(),
            })
            .collect(),
        validation_status: hand.validation_status,
        source_file: hand.source_file.clone(),
        start_line: hand.start_line,
        end_line: hand.end_line,
    };

    PhhDocument {
        variant,
        ante_trimming_status: hand.ante_type == AnteType::Bba,
        antes,
        blinds_or_straddles,
        min_bet: hand.bb_units.as_i64() as f64 / scale,
        starting_stacks,
        actions: phh_actions,
        players,
        seats,
        finishing_stacks,
        currency: Some(hand.currency.clone()),
        venue: Some(hand.room.display_name().to_string()),
        hand: Some(hand.room_hand_id.clone()),
        table: hand.table_name.clone(),
        event: hand.tournament_name.clone(),
        year,
        month,
        day,
        time,
        pokerhindsight: Some(ext),
    }
}

/// Converts a [`PhhDocument`] back into a canonical [`Hand`].
///
/// Handles both PokerHindsight-annotated PHH files (100% lossless) and bare external UofT PHH files.
pub fn from_phh_doc(doc: PhhDocument) -> Result<Hand, PhhError> {
    if let Some(ext) = doc.pokerhindsight {
        let mut hand = Hand::new(ext.room, &ext.room_hand_id);
        hand.is_anonymous_room = ext.is_anonymous_room;
        hand.format = ext.format;
        hand.game_type = ext.game_type;
        hand.is_fast_fold = ext.is_fast_fold;
        hand.table_name = doc.table;
        hand.max_seats = ext.max_seats;
        hand.button_seat = ext.button_seat;
        hand.currency = doc.currency.unwrap_or_else(|| "USD".to_string());
        hand.unit_scale = ext.unit_scale.max(1);
        hand.sb_units = AmountUnits(ext.sb_units);
        hand.bb_units = AmountUnits(ext.bb_units);
        hand.ante_units = AmountUnits(ext.ante_units);
        hand.ante_type = ext.ante_type;
        hand.hero_seat = ext.hero_seat;
        hand.played_at = ext
            .played_at
            .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
            .map(|dt| dt.with_timezone(&Utc));
        hand.played_at_raw = ext.played_at_raw;
        hand.tournament_id = ext.tournament_id;
        hand.tournament_name = ext.tournament_name;
        hand.tournament_variant = ext.tournament_variant;
        hand.tournament_level = ext.tournament_level;
        hand.tournament_buyin_units = AmountUnits(ext.tournament_buyin_units);
        hand.tournament_rake_units = AmountUnits(ext.tournament_rake_units);
        hand.tournament_bounty_units = AmountUnits(ext.tournament_bounty_units);
        hand.total_pot_units = AmountUnits(ext.total_pot_units);
        hand.rake_units = AmountUnits(ext.rake_units);
        hand.jackpot_units = AmountUnits(ext.jackpot_units);
        hand.board = ext.board;
        hand.straddles = ext.straddles;
        hand.cashouts = ext.cashouts;
        hand.bounties = ext.bounties;
        hand.pots = ext.pots;
        hand.source_file = ext.source_file;
        hand.start_line = ext.start_line;
        hand.end_line = ext.end_line;

        hand.players = ext
            .players
            .into_iter()
            .map(|p| {
                let mut pl = Player::new(p.seat, p.name, AmountUnits(p.starting_stack_units));
                pl.player_id = p.player_id;
                pl.is_hero = p.is_hero;
                pl.is_sitting_out = p.is_sitting_out;
                pl.ending_stack = p.ending_stack_units.map(AmountUnits);
                pl.hole_cards = p.hole_cards;
                pl.bounty_value_units = p.bounty_value_units.map(AmountUnits);
                pl.bounty_won_units = AmountUnits(p.bounty_won_units);
                pl.bounty_currency = p.bounty_currency;
                pl.bounty_unit_scale = p.bounty_unit_scale;
                pl
            })
            .collect();

        hand.actions = ext
            .actions
            .into_iter()
            .map(|a| {
                let mut act = Action::new(
                    a.seq,
                    a.street,
                    a.seat,
                    a.action_type,
                    AmountUnits(a.amount_units),
                );
                act.total_to = a.total_to_units.map(AmountUnits);
                act.is_all_in = a.is_all_in;
                act.all_in_kind = a.all_in_kind;
                act.run_index = a.run_index;
                act.cards = a.cards;
                act.note = a.note;
                act
            })
            .collect();

        hand.recompute_fingerprint();
        let _ = HandValidator::validate_and_finalize(&mut hand);
        return Ok(hand);
    }

    // Bare standard PHH fallback importer.
    let unit_scale = infer_phh_unit_scale(&doc);
    let room = doc
        .venue
        .as_deref()
        .and_then(|v| RoomId::from_str(v).ok())
        .unwrap_or(RoomId::Generic);
    let hand_id = doc.hand.unwrap_or_else(|| "phh_unknown".to_string());
    let mut hand = Hand::new(room, hand_id);
    hand.table_name = doc.table;
    hand.tournament_name = doc.event;
    hand.currency = doc.currency.unwrap_or_else(|| "USD".to_string());
    hand.game_type = match doc.variant.as_str() {
        "PO" => GameType::Plo4,
        "FT" => GameType::LimitHoldem,
        "NS" => GameType::ShortDeck,
        _ => GameType::Nlhe,
    };
    hand.unit_scale = unit_scale;
    let to_units = |v: f64| exact_f64_to_units(v, unit_scale);

    if let (Some(y), Some(m), Some(d)) = (doc.year, doc.month, doc.day) {
        if let Some(date) = NaiveDate::from_ymd_opt(y, m, d) {
            let t = doc
                .time
                .as_deref()
                .and_then(|ts| NaiveTime::parse_from_str(ts, "%H:%M:%S").ok())
                .unwrap_or_else(|| NaiveTime::from_hms_opt(0, 0, 0).expect("valid midnight"));
            hand.played_at = Some(DateTime::<Utc>::from_naive_utc_and_offset(
                date.and_time(t),
                Utc,
            ));
        }
    }

    let n = doc.starting_stacks.len();
    hand.max_seats = n.max(2) as u8;
    for i in 0..n {
        let seat = doc.seats.get(i).copied().unwrap_or((i + 1) as u8);
        let name = doc
            .players
            .get(i)
            .cloned()
            .unwrap_or_else(|| format!("Player{}", i + 1));
        hand.players
            .push(Player::new(seat, name, to_units(doc.starting_stacks[i])?));
    }
    hand.button_seat = hand.players.last().map(|p| p.seat).unwrap_or(1);
    hand.sb_units = match doc.blinds_or_straddles.first().copied() {
        Some(v) => to_units(v)?,
        None => AmountUnits::ZERO,
    };
    hand.bb_units = match doc.blinds_or_straddles.get(1).copied() {
        Some(v) => to_units(v)?,
        None => to_units(doc.min_bet)?,
    };
    if doc.antes.iter().any(|&a| a > 0.0) {
        hand.ante_type = if doc.ante_trimming_status {
            AnteType::Bba
        } else {
            AnteType::Classic
        };
        hand.ante_units = match doc.antes.iter().copied().find(|&a| a > 0.0) {
            Some(v) => to_units(v)?,
            None => AmountUnits::ZERO,
        };
    }

    let mut seq = 0u32;
    let mut street_committed: HashMap<u8, AmountUnits> = HashMap::new();
    let mut current_bet = AmountUnits::ZERO;

    for (i, p) in hand.players.iter().enumerate() {
        if let Some(&a) = doc.antes.get(i) {
            if a > 0.0 {
                let kind = if hand.ante_type == AnteType::Bba {
                    ActionType::PostBbAnte
                } else {
                    ActionType::PostAnte
                };
                hand.actions.push(Action::new(
                    seq,
                    Street::Preflop,
                    p.seat,
                    kind,
                    to_units(a)?,
                ));
                seq += 1;
            }
        }
        if let Some(&b) = doc.blinds_or_straddles.get(i) {
            if b > 0.0 {
                let amt = to_units(b)?;
                let kind = match i {
                    0 => ActionType::PostSb,
                    1 => ActionType::PostBb,
                    _ => ActionType::PostStraddle,
                };
                hand.actions
                    .push(Action::new(seq, Street::Preflop, p.seat, kind, amt));
                street_committed.insert(p.seat, amt);
                if amt > current_bet {
                    current_bet = amt;
                }
                seq += 1;
            }
        }
    }

    let mut street = Street::Preflop;
    for raw in doc.actions {
        let parts: Vec<&str> = raw.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        if parts[0] == "d" && parts.len() >= 3 {
            if parts[1] == "dh" && parts.len() >= 4 {
                let pid = parse_player_index(parts[2])
                    .ok_or_else(|| PhhError::InvalidAction(raw.clone()))?;
                if parts[3] != "????" {
                    let cards = parse_compact_cards(parts[3])?;
                    if let Some(p) = hand.players.get_mut(pid - 1) {
                        p.hole_cards = Some(cards);
                    }
                }
            } else if parts[1] == "db" {
                let cards = parse_compact_cards(parts[2])?;
                for c in cards {
                    hand.board.append_card(0, c);
                }
                street = match hand.board.primary().len() {
                    3 => Street::Flop,
                    4 => Street::Turn,
                    5 => Street::River,
                    _ => street,
                };
                street_committed.clear();
                current_bet = AmountUnits::ZERO;
            }
            continue;
        }
        let pid =
            parse_player_index(parts[0]).ok_or_else(|| PhhError::InvalidAction(raw.clone()))?;
        let seat = hand
            .players
            .get(pid - 1)
            .map(|p| p.seat)
            .ok_or_else(|| PhhError::InvalidAction(raw.clone()))?;
        let verb = parts.get(1).copied().unwrap_or("");
        match verb {
            "f" => {
                hand.actions.push(Action::new(
                    seq,
                    street,
                    seat,
                    ActionType::Fold,
                    AmountUnits::ZERO,
                ));
            }
            "cc" => {
                let already = street_committed
                    .get(&seat)
                    .copied()
                    .unwrap_or(AmountUnits::ZERO);
                let to_pay = if current_bet > already {
                    current_bet - already
                } else {
                    AmountUnits::ZERO
                };
                let kind = if to_pay.is_zero() {
                    ActionType::Check
                } else {
                    ActionType::Call
                };
                hand.actions
                    .push(Action::new(seq, street, seat, kind, to_pay));
                *street_committed.entry(seat).or_default() += to_pay;
            }
            "cbr" => {
                let target_tok = parts
                    .get(2)
                    .ok_or_else(|| PhhError::InvalidAction(raw.clone()))?;
                let target =
                    AmountUnits::from_decimal_str(target_tok, unit_scale).ok_or_else(|| {
                        PhhError::InvalidAmount {
                            value: (*target_tok).to_string(),
                            unit_scale,
                        }
                    })?;
                let already = street_committed
                    .get(&seat)
                    .copied()
                    .unwrap_or(AmountUnits::ZERO);
                let delta = if target > already {
                    target - already
                } else {
                    AmountUnits::ZERO
                };
                let kind = if current_bet.is_zero() {
                    ActionType::Bet
                } else {
                    ActionType::Raise
                };
                let mut act = Action::new(seq, street, seat, kind, delta);
                act.total_to = Some(target);
                hand.actions.push(act);
                street_committed.insert(seat, target);
                if target > current_bet {
                    current_bet = target;
                }
            }
            "sm" => {
                let mut act = Action::new(
                    seq,
                    Street::Showdown,
                    seat,
                    ActionType::Show,
                    AmountUnits::ZERO,
                );
                if let Some(code) = parts.get(2) {
                    act.cards = Some(parse_compact_cards(code)?);
                }
                hand.actions.push(act);
            }
            _ => return Err(PhhError::InvalidAction(raw)),
        }
        seq += 1;
    }

    hand.recompute_fingerprint();
    let _ = HandValidator::validate_and_finalize(&mut hand);
    Ok(hand)
}

pub fn to_phh_toml(hand: &Hand) -> Result<String, PhhError> {
    Ok(toml::to_string(&to_phh_doc(hand))?)
}

pub fn from_phh_toml(input: &str) -> Result<Hand, PhhError> {
    let doc: PhhDocument = toml::from_str(input)?;
    from_phh_doc(doc)
}

fn decimal_places_str(raw: &str) -> usize {
    let trimmed = raw.trim();
    match trimmed.split_once('.') {
        Some((_, frac)) => frac.trim_end_matches('0').len(),
        None => 0,
    }
}

fn infer_phh_unit_scale(doc: &PhhDocument) -> u32 {
    let mut max_decimals = 0usize;
    for &v in doc
        .antes
        .iter()
        .chain(doc.blinds_or_straddles.iter())
        .chain(doc.starting_stacks.iter())
        .chain(std::iter::once(&doc.min_bet))
    {
        if v.is_finite() {
            max_decimals = max_decimals.max(decimal_places_str(&v.to_string()));
        }
    }
    for raw in &doc.actions {
        let mut parts = raw.split_whitespace();
        if let (Some(_), Some("cbr"), Some(tok)) = (parts.next(), parts.next(), parts.next()) {
            max_decimals = max_decimals.max(decimal_places_str(tok));
        }
    }
    match max_decimals {
        0 => 1,
        1 => 10,
        2 => 100,
        3 => 1_000,
        4 => 10_000,
        5 => 100_000,
        _ => 1_000_000,
    }
}

fn exact_f64_to_units(value: f64, unit_scale: u32) -> Result<AmountUnits, PhhError> {
    let raw = value.to_string();
    AmountUnits::from_decimal_str(&raw, unit_scale).ok_or(PhhError::InvalidAmount {
        value: raw,
        unit_scale,
    })
}

fn order_players_sb_first(hand: &Hand) -> Vec<&Player> {
    let mut players: Vec<&Player> = hand.players.iter().collect();
    players.sort_by_key(|p| p.seat);
    if players.len() <= 1 {
        return players;
    }
    if let Some(btn_idx) = players.iter().position(|p| p.seat == hand.button_seat) {
        let start = (btn_idx + 1) % players.len();
        players.rotate_left(start);
    }
    players
}

fn format_num(units: AmountUnits, scale: u32) -> String {
    if scale <= 1 {
        units.as_i64().to_string()
    } else {
        units
            .to_decimal_string(scale)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

fn parse_player_index(token: &str) -> Option<usize> {
    token
        .strip_prefix('p')?
        .parse::<usize>()
        .ok()
        .filter(|&i| i >= 1)
}

fn parse_compact_cards(s: &str) -> Result<Vec<Card>, PhhError> {
    if !s.len().is_multiple_of(2) {
        return Err(PhhError::InvalidCards(s.to_string()));
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    for i in (0..s.len()).step_by(2) {
        let card =
            Card::from_str(&s[i..i + 2]).map_err(|_| PhhError::InvalidCards(s.to_string()))?;
        out.push(card);
    }
    Ok(out)
}

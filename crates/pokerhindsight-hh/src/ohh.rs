use std::collections::BTreeMap;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::model::{
    Action, ActionType, AllInKind, AmountUnits, AnteType, BoardRuns, Bounty, Card, Cashout,
    GameFormat, GameType, Hand, Player, PotAward, RoomId, Straddle, Street, TournamentVariant,
    ValidationStatus,
};
use crate::validator::HandValidator;

pub const OHH_SPEC_VERSION: &str = "1.4.6";

#[derive(Debug, Error)]
pub enum OhhError {
    #[error("JSON error in OHH codec: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid OHH numeric value '{value}' for unit_scale {unit_scale}")]
    InvalidAmount { value: String, unit_scale: u32 },
    #[error("invalid card '{0}' in OHH document")]
    InvalidCard(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OhhDocument {
    pub ohh: OhhHand,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OhhBetLimit {
    pub bet_type: String,
    pub bet_cap: serde_json::Number,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OhhPlayer {
    pub id: u8,
    pub seat: u8,
    pub name: String,
    pub display: String,
    pub starting_stack: serde_json::Number,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_bounty: Option<serde_json::Number>,
    #[serde(default)]
    pub is_sitting_out: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OhhAction {
    pub action_number: u32,
    pub player_id: u8,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<serde_json::Number>,
    #[serde(default)]
    pub is_allin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cards: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OhhRound {
    pub id: u32,
    pub street: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cards: Option<Vec<String>>,
    pub actions: Vec<OhhAction>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OhhPlayerWin {
    pub player_id: u8,
    pub win_amount: serde_json::Number,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cashout_amount: Option<serde_json::Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cashout_fee: Option<serde_json::Number>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OhhPot {
    pub number: u8,
    pub amount: serde_json::Number,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rake: Option<serde_json::Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jackpot: Option<serde_json::Number>,
    #[serde(default)]
    pub player_wins: Vec<OhhPlayerWin>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OhhTournamentInfo {
    pub tournament_number: String,
    pub name: String,
    pub currency: String,
    pub buyin_amount: serde_json::Number,
    pub fee_amount: serde_json::Number,
    pub bounty_fee_amount: serde_json::Number,
    pub initial_stack: serde_json::Number,
    pub type_name: String,
    pub speed: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OhhActionExt {
    pub action_type: ActionType,
    pub amount_units: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_to_units: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_in_kind: Option<AllInKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_index: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

pub type PlayerBountyMeta = (Option<i64>, i64, Option<String>, Option<u32>);

type RoundsMapEntry = (String, Option<Vec<String>>, Vec<OhhAction>);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OhhPokerHindsightExt {
    pub room: RoomId,
    pub is_anonymous_room: bool,
    pub format: GameFormat,
    pub game_type: GameType,
    pub is_fast_fold: bool,
    pub unit_scale: u32,
    pub ante_type: AnteType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub played_at_raw: Option<String>,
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
    #[serde(default)]
    pub player_ids: BTreeMap<u8, String>,
    #[serde(default)]
    pub player_hole_cards: BTreeMap<u8, Vec<Card>>,
    #[serde(default)]
    pub player_bounty_meta: BTreeMap<u8, PlayerBountyMeta>,
    #[serde(default)]
    pub actions_ext: BTreeMap<u32, OhhActionExt>,
    #[serde(default)]
    pub validation_status: ValidationStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    #[serde(default)]
    pub start_line: usize,
    #[serde(default)]
    pub end_line: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OhhHand {
    pub spec_version: String,
    pub site_name: String,
    pub network_name: String,
    pub internal_version: String,
    pub tournament: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tournament_info: Option<OhhTournamentInfo>,
    pub game_number: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_date_utc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_name: Option<String>,
    pub game_type: String,
    pub bet_limit: OhhBetLimit,
    pub table_size: u8,
    pub currency: String,
    pub dealer_seat: u8,
    pub small_blind_amount: serde_json::Number,
    pub big_blind_amount: serde_json::Number,
    pub ante_amount: serde_json::Number,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero_player_id: Option<u8>,
    pub players: Vec<OhhPlayer>,
    pub rounds: Vec<OhhRound>,
    pub pots: Vec<OhhPot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pokerhindsight_ext: Option<OhhPokerHindsightExt>,
}

/// Converts a canonical [`Hand`] into an OHH v1.4.6 [`OhhDocument`].
pub fn to_ohh_doc(hand: &Hand) -> OhhDocument {
    let scale = hand.unit_scale.max(1);
    let is_tournament = hand.format != GameFormat::Cash;
    let game_type = match hand.game_type {
        GameType::Nlhe | GameType::LimitHoldem | GameType::ShortDeck => "Holdem",
        GameType::Plo4 | GameType::Plo5 | GameType::Plo6 => "Omaha",
        GameType::Mixed => "Mixed",
    };
    let bet_type = match hand.game_type {
        GameType::Plo4 | GameType::Plo5 | GameType::Plo6 => "PL",
        GameType::LimitHoldem => "FL",
        _ => "NL",
    };

    let players: Vec<OhhPlayer> = hand
        .players
        .iter()
        .map(|p| OhhPlayer {
            id: p.seat,
            seat: p.seat,
            name: p.name.clone(),
            display: p.name.clone(),
            starting_stack: units_to_json_number(p.starting_stack, scale),
            player_bounty: p
                .bounty_value_units
                .map(|b| units_to_json_number(b, p.bounty_unit_scale.unwrap_or(scale))),
            is_sitting_out: p.is_sitting_out,
        })
        .collect();

    let mut actions_ext = BTreeMap::new();
    let mut rounds_map: BTreeMap<u32, RoundsMapEntry> = BTreeMap::new();

    for action in &hand.actions {
        let (round_id, street_name, street_cards) = match action.street {
            Street::Preflop => (0, "Preflop", None),
            Street::Flop => {
                let c = hand.board.flop();
                let cards = if c.len() == 3 {
                    Some(c.iter().map(|card| card.as_code()).collect())
                } else {
                    None
                };
                (1, "Flop", cards)
            }
            Street::Turn => (2, "Turn", hand.board.turn().map(|c| vec![c.as_code()])),
            Street::River => (3, "River", hand.board.river().map(|c| vec![c.as_code()])),
            Street::Showdown => (4, "Showdown", None),
            Street::Summary => (5, "Summary", None),
        };

        let entry = rounds_map
            .entry(round_id)
            .or_insert_with(|| (street_name.to_string(), street_cards, Vec::new()));

        let action_label = ohh_action_label(action);
        let amt = match action.action_type {
            ActionType::Fold | ActionType::Check | ActionType::Show | ActionType::Muck => None,
            ActionType::Raise => Some(units_to_json_number(
                action.total_to.unwrap_or(action.amount),
                scale,
            )),
            ActionType::AllIn if action.all_in_kind == Some(AllInKind::Raise) => Some(
                units_to_json_number(action.total_to.unwrap_or(action.amount), scale),
            ),
            _ => Some(units_to_json_number(action.amount, scale)),
        };

        entry.2.push(OhhAction {
            action_number: action.seq,
            player_id: action.seat,
            action: action_label.to_string(),
            amount: amt,
            is_allin: action.is_all_in || action.action_type == ActionType::AllIn,
            cards: action
                .cards
                .as_ref()
                .map(|cs| cs.iter().map(|c| c.as_code()).collect()),
        });

        actions_ext.insert(
            action.seq,
            OhhActionExt {
                action_type: action.action_type,
                amount_units: action.amount.as_i64(),
                total_to_units: action.total_to.map(AmountUnits::as_i64),
                all_in_kind: action.all_in_kind,
                run_index: action.run_index,
                note: action.note.clone(),
            },
        );
    }

    let rounds = rounds_map
        .into_iter()
        .map(|(id, (street, cards, actions))| OhhRound {
            id,
            street,
            cards,
            actions,
        })
        .collect();

    let pots = if !hand.pots.is_empty() {
        hand.pots
            .iter()
            .enumerate()
            .map(|(idx, pot)| {
                let mut player_wins: Vec<OhhPlayerWin> = pot
                    .winners
                    .iter()
                    .map(|&seat| {
                        let per_pot_win: AmountUnits = hand
                            .actions
                            .iter()
                            .filter(|a| {
                                a.action_type == ActionType::Collect
                                    && a.seat == seat
                                    && a.run_index == pot.run_index
                                    && a.note.as_deref() == Some(pot.label.as_str())
                            })
                            .map(|a| a.amount)
                            .sum();
                        let win_amt = if per_pot_win.is_positive() {
                            per_pot_win
                        } else if hand.pots.len() == 1 {
                            hand.player_by_seat(seat)
                                .map(|p| p.collected_units)
                                .unwrap_or(AmountUnits::ZERO)
                        } else {
                            AmountUnits::ZERO
                        };
                        let cashout_match = if idx == 0 {
                            hand.cashouts.iter().find(|c| c.seat == seat)
                        } else {
                            None
                        };
                        OhhPlayerWin {
                            player_id: seat,
                            win_amount: units_to_json_number(win_amt, scale),
                            cashout_amount: cashout_match
                                .map(|c| units_to_json_number(c.amount_units, scale)),
                            cashout_fee: cashout_match
                                .and_then(|c| c.fee_units)
                                .map(|f| units_to_json_number(f, scale)),
                        }
                    })
                    .collect();

                // Ensure cashout-only players (who did not collect from the pot) are still emitted on pot 0.
                if idx == 0 {
                    for co in &hand.cashouts {
                        if !player_wins.iter().any(|pw| pw.player_id == co.seat) {
                            player_wins.push(OhhPlayerWin {
                                player_id: co.seat,
                                win_amount: units_to_json_number(AmountUnits::ZERO, scale),
                                cashout_amount: Some(units_to_json_number(co.amount_units, scale)),
                                cashout_fee: co.fee_units.map(|f| units_to_json_number(f, scale)),
                            });
                        }
                    }
                }

                OhhPot {
                    number: pot.pot_index,
                    amount: units_to_json_number(pot.amount_units, scale),
                    rake: if pot.rake_units.is_positive() {
                        Some(units_to_json_number(pot.rake_units, scale))
                    } else {
                        None
                    },
                    jackpot: if idx == 0 && hand.jackpot_units.is_positive() {
                        Some(units_to_json_number(hand.jackpot_units, scale))
                    } else {
                        None
                    },
                    player_wins,
                }
            })
            .collect()
    } else {
        vec![OhhPot {
            number: 0,
            amount: units_to_json_number(hand.total_pot_units, scale),
            rake: if hand.rake_units.is_positive() {
                Some(units_to_json_number(hand.rake_units, scale))
            } else {
                None
            },
            jackpot: if hand.jackpot_units.is_positive() {
                Some(units_to_json_number(hand.jackpot_units, scale))
            } else {
                None
            },
            player_wins: hand
                .players
                .iter()
                .filter(|p| p.collected_units.is_positive() || p.cashout_units.is_positive())
                .map(|p| {
                    let fee = hand
                        .cashouts
                        .iter()
                        .find(|c| c.seat == p.seat)
                        .and_then(|c| c.fee_units)
                        .map(|f| units_to_json_number(f, scale));
                    OhhPlayerWin {
                        player_id: p.seat,
                        win_amount: units_to_json_number(p.collected_units, scale),
                        cashout_amount: if p.cashout_units.is_positive() {
                            Some(units_to_json_number(p.cashout_units, scale))
                        } else {
                            None
                        },
                        cashout_fee: fee,
                    }
                })
                .collect(),
        }]
    };

    let tournament_info = if is_tournament {
        Some(OhhTournamentInfo {
            tournament_number: hand.tournament_id.clone().unwrap_or_default(),
            name: hand.tournament_name.clone().unwrap_or_default(),
            currency: hand.currency.clone(),
            buyin_amount: units_to_json_number(hand.tournament_buyin_units, 100),
            fee_amount: units_to_json_number(hand.tournament_rake_units, 100),
            bounty_fee_amount: units_to_json_number(hand.tournament_bounty_units, 100),
            initial_stack: serde_json::Number::from(0),
            type_name: hand
                .tournament_variant
                .map(|v| v.as_str().to_string())
                .unwrap_or_else(|| "freezeout".to_string()),
            speed: "Regular".to_string(),
        })
    } else {
        None
    };

    let mut player_ids = BTreeMap::new();
    let mut player_hole_cards = BTreeMap::new();
    let mut player_bounty_meta = BTreeMap::new();
    for p in &hand.players {
        if let Some(pid) = &p.player_id {
            player_ids.insert(p.seat, pid.clone());
        }
        if let Some(cards) = &p.hole_cards {
            player_hole_cards.insert(p.seat, cards.clone());
        }
        if p.bounty_value_units.is_some()
            || !p.bounty_won_units.is_zero()
            || p.bounty_currency.is_some()
        {
            player_bounty_meta.insert(
                p.seat,
                (
                    p.bounty_value_units.map(AmountUnits::as_i64),
                    p.bounty_won_units.as_i64(),
                    p.bounty_currency.clone(),
                    p.bounty_unit_scale,
                ),
            );
        }
    }

    let ext = OhhPokerHindsightExt {
        room: hand.room,
        is_anonymous_room: hand.is_anonymous_room,
        format: hand.format,
        game_type: hand.game_type,
        is_fast_fold: hand.is_fast_fold,
        unit_scale: scale,
        ante_type: hand.ante_type,
        played_at_raw: hand.played_at_raw.clone(),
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
        player_ids,
        player_hole_cards,
        player_bounty_meta,
        actions_ext,
        validation_status: hand.validation_status,
        source_file: hand.source_file.clone(),
        start_line: hand.start_line,
        end_line: hand.end_line,
    };

    OhhDocument {
        ohh: OhhHand {
            spec_version: OHH_SPEC_VERSION.to_string(),
            site_name: hand.room.display_name().to_string(),
            network_name: hand.room.display_name().to_string(),
            internal_version: env!("CARGO_PKG_VERSION").to_string(),
            tournament: is_tournament,
            tournament_info,
            game_number: hand.room_hand_id.clone(),
            start_date_utc: hand
                .played_at
                .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
            table_name: hand.table_name.clone(),
            game_type: game_type.to_string(),
            bet_limit: OhhBetLimit {
                bet_type: bet_type.to_string(),
                bet_cap: serde_json::Number::from(0),
            },
            table_size: hand.max_seats,
            currency: hand.currency.clone(),
            dealer_seat: hand.button_seat,
            small_blind_amount: units_to_json_number(hand.sb_units, scale),
            big_blind_amount: units_to_json_number(hand.bb_units, scale),
            ante_amount: units_to_json_number(hand.ante_units, scale),
            hero_player_id: hand.hero_seat,
            players,
            rounds,
            pots,
            pokerhindsight_ext: Some(ext),
        },
    }
}

/// Converts an OHH v1.4 [`OhhDocument`] back into a canonical [`Hand`].
///
/// Uses exact decimal parsing when converting JSON numbers to `AmountUnits` and preserves all
/// PokerHindsight metadata when `pokerhindsight_ext` is present.
pub fn from_ohh_doc(doc: OhhDocument) -> Result<Hand, OhhError> {
    let ohh = doc.ohh;
    let room = ohh
        .pokerhindsight_ext
        .as_ref()
        .map(|e| e.room)
        .unwrap_or_else(|| RoomId::from_str(&ohh.site_name).unwrap_or(RoomId::Generic));
    let scale = ohh
        .pokerhindsight_ext
        .as_ref()
        .map(|e| e.unit_scale.max(1))
        .unwrap_or_else(|| infer_scale_from_ohh(&ohh));
    let ext = ohh.pokerhindsight_ext;

    let mut hand = Hand::new(room, &ohh.game_number);
    hand.is_anonymous_room = ext
        .as_ref()
        .map(|e| e.is_anonymous_room)
        .unwrap_or_else(|| room.is_anonymous_room());
    hand.format = ext.as_ref().map(|e| e.format).unwrap_or(if ohh.tournament {
        GameFormat::Mtt
    } else {
        GameFormat::Cash
    });
    hand.game_type = ext.as_ref().map(|e| e.game_type).unwrap_or_else(|| {
        match (ohh.game_type.as_str(), ohh.bet_limit.bet_type.as_str()) {
            ("Omaha", _) => GameType::Plo4,
            (_, "FL") => GameType::LimitHoldem,
            _ => GameType::Nlhe,
        }
    });
    hand.is_fast_fold = ext.as_ref().map(|e| e.is_fast_fold).unwrap_or(false);
    hand.table_name = ohh.table_name;
    hand.max_seats = ohh.table_size;
    hand.button_seat = ohh.dealer_seat;
    hand.currency = ohh.currency;
    hand.unit_scale = scale;
    hand.sb_units = json_number_to_units(&ohh.small_blind_amount, scale)?;
    hand.bb_units = json_number_to_units(&ohh.big_blind_amount, scale)?;
    hand.ante_units = json_number_to_units(&ohh.ante_amount, scale)?;
    hand.ante_type =
        ext.as_ref()
            .map(|e| e.ante_type)
            .unwrap_or(if hand.ante_units.is_positive() {
                AnteType::Classic
            } else {
                AnteType::None
            });

    if let Some(date_str) = ohh.start_date_utc {
        if let Ok(dt) = DateTime::parse_from_rfc3339(&date_str) {
            hand.played_at = Some(dt.with_timezone(&Utc));
        }
    }
    hand.hero_seat = ohh.hero_player_id;

    if let Some(ti) = ohh.tournament_info {
        hand.tournament_id = if ti.tournament_number.is_empty() {
            None
        } else {
            Some(ti.tournament_number)
        };
        hand.tournament_name = if ti.name.is_empty() {
            None
        } else {
            Some(ti.name)
        };
        hand.tournament_buyin_units = json_number_to_units(&ti.buyin_amount, 100)?;
        hand.tournament_rake_units = json_number_to_units(&ti.fee_amount, 100)?;
        hand.tournament_bounty_units = json_number_to_units(&ti.bounty_fee_amount, 100)?;
        hand.tournament_variant = Some(match ti.type_name.as_str() {
            "pko" => TournamentVariant::Pko,
            "mystery_bounty" => TournamentVariant::MysteryBounty,
            "sng" => TournamentVariant::Sng,
            "spin" => TournamentVariant::Spin,
            _ => TournamentVariant::Freezeout,
        });
    }

    for p in ohh.players {
        let stack = json_number_to_units(&p.starting_stack, scale)?;
        let mut player = Player::new(p.seat, p.name, stack);
        player.is_sitting_out = p.is_sitting_out;
        player.is_hero = hand.hero_seat == Some(p.seat);
        if let Some(b) = p.player_bounty {
            if let Some(bscale) = ext
                .as_ref()
                .and_then(|e| e.player_bounty_meta.get(&p.seat))
                .and_then(|meta| meta.3)
            {
                player.bounty_value_units = Some(json_number_to_units(&b, bscale)?);
            } else if ext.is_none() {
                player.bounty_value_units = Some(json_number_to_units(&b, scale)?);
            }
        }
        hand.players.push(player);
    }

    if let Some(ref e) = ext {
        hand.played_at_raw = e.played_at_raw.clone();
        hand.tournament_variant = e.tournament_variant.or(hand.tournament_variant);
        hand.tournament_level = e.tournament_level.clone();
        hand.tournament_buyin_units = AmountUnits(e.tournament_buyin_units);
        hand.tournament_rake_units = AmountUnits(e.tournament_rake_units);
        hand.tournament_bounty_units = AmountUnits(e.tournament_bounty_units);
        hand.total_pot_units = AmountUnits(e.total_pot_units);
        hand.rake_units = AmountUnits(e.rake_units);
        hand.jackpot_units = AmountUnits(e.jackpot_units);
        hand.board = e.board.clone();
        hand.straddles = e.straddles.clone();
        hand.cashouts = e.cashouts.clone();
        hand.bounties = e.bounties.clone();
        hand.pots = e.pots.clone();
        hand.source_file = e.source_file.clone();
        hand.start_line = e.start_line;
        hand.end_line = e.end_line;

        for p in &mut hand.players {
            if let Some(pid) = e.player_ids.get(&p.seat) {
                p.player_id = Some(pid.clone());
            }
            if let Some(cards) = e.player_hole_cards.get(&p.seat) {
                p.hole_cards = Some(cards.clone());
            }
            if let Some((bval, bwon, bcur, bscale)) = e.player_bounty_meta.get(&p.seat) {
                p.bounty_value_units = bval.map(AmountUnits);
                p.bounty_won_units = AmountUnits(*bwon);
                p.bounty_currency = bcur.clone();
                p.bounty_unit_scale = *bscale;
            }
        }
    } else if let Some(first_pot) = ohh.pots.first() {
        hand.total_pot_units = json_number_to_units(&first_pot.amount, scale)?;
        if let Some(ref r) = first_pot.rake {
            hand.rake_units = json_number_to_units(r, scale)?;
        }
        if let Some(ref j) = first_pot.jackpot {
            hand.jackpot_units = json_number_to_units(j, scale)?;
        }
    }

    for round in ohh.rounds {
        let street = match round.street.as_str() {
            "Preflop" | "preflop" => Street::Preflop,
            "Flop" | "flop" => Street::Flop,
            "Turn" | "turn" => Street::Turn,
            "River" | "river" => Street::River,
            "Showdown" | "showdown" => Street::Showdown,
            _ => Street::Summary,
        };
        if ext.is_none() {
            if let Some(cards) = round.cards {
                for code in cards {
                    let card = Card::from_str(&code).map_err(|_| OhhError::InvalidCard(code))?;
                    hand.board.append_card(0, card);
                }
            }
        }
        for act in round.actions {
            let cards = match act.cards {
                Some(cs) => {
                    let mut parsed = Vec::with_capacity(cs.len());
                    for code in cs {
                        parsed
                            .push(Card::from_str(&code).map_err(|_| OhhError::InvalidCard(code))?);
                    }
                    Some(parsed)
                }
                None => None,
            };

            let mut canonical = if let Some(ae) = ext
                .as_ref()
                .and_then(|e| e.actions_ext.get(&act.action_number))
            {
                let mut a = Action::new(
                    act.action_number,
                    street,
                    act.player_id,
                    ae.action_type,
                    AmountUnits(ae.amount_units),
                );
                a.total_to = ae.total_to_units.map(AmountUnits);
                a.is_all_in = act.is_allin || ae.action_type == ActionType::AllIn;
                a.all_in_kind = ae.all_in_kind;
                a.run_index = ae.run_index;
                a.note = ae.note.clone();
                a.cards = cards;
                a
            } else {
                let action_type = parse_ohh_action(&act.action, act.is_allin);
                let amt = match act.amount {
                    Some(ref n) => json_number_to_units(n, scale)?,
                    None => AmountUnits::ZERO,
                };
                let mut a = Action::new(act.action_number, street, act.player_id, action_type, amt);
                a.is_all_in = act.is_allin;
                a.cards = cards;
                a
            };

            if canonical.action_type == ActionType::Show && canonical.cards.is_some() {
                if let Some(p) = hand.player_by_seat_mut(canonical.seat) {
                    if p.hole_cards.is_none() {
                        p.hole_cards = canonical.cards.clone();
                    }
                }
            }
            if canonical.action_type == ActionType::AllIn && !canonical.is_all_in {
                canonical.is_all_in = true;
            }
            hand.actions.push(canonical);
        }
    }

    hand.recompute_fingerprint();
    let _ = HandValidator::validate_and_finalize(&mut hand);
    Ok(hand)
}

pub fn to_ohh_json(hand: &Hand) -> Result<String, OhhError> {
    Ok(serde_json::to_string(&to_ohh_doc(hand))?)
}

pub fn to_ohh_json_pretty(hand: &Hand) -> Result<String, OhhError> {
    Ok(serde_json::to_string_pretty(&to_ohh_doc(hand))?)
}

pub fn to_ohh_jsonl(hands: &[Hand]) -> Result<String, OhhError> {
    let mut out = String::new();
    for hand in hands {
        out.push_str(&to_ohh_json(hand)?);
        out.push('\n');
    }
    Ok(out)
}

pub fn from_ohh_json(input: &str) -> Result<Hand, OhhError> {
    let doc: OhhDocument = serde_json::from_str(input)?;
    from_ohh_doc(doc)
}

fn ohh_action_label(action: &Action) -> &'static str {
    match action.action_type {
        ActionType::PostSb => "Post SB",
        ActionType::PostBb => "Post BB",
        ActionType::PostAnte => "Post Ante",
        ActionType::PostBbAnte => "Post BB Ante",
        ActionType::PostStraddle => "Post Straddle",
        ActionType::PostDeadBlind => "Post Dead",
        ActionType::Fold => "Fold",
        ActionType::Check => "Check",
        ActionType::Call => "Call",
        ActionType::Bet => "Bet",
        ActionType::Raise => "Raise",
        ActionType::AllIn => match action.all_in_kind {
            Some(AllInKind::Call) => "Call",
            Some(AllInKind::Bet) => "Bet",
            Some(AllInKind::Raise) => "Raise",
            Some(AllInKind::Post) | None => "Post",
        },
        ActionType::UncalledReturn => "Uncalled Return",
        ActionType::Cashout => "Cashout",
        ActionType::Show => "Shows Cards",
        ActionType::Muck => "Mucks Cards",
        ActionType::Collect => "Collect",
    }
}

fn parse_ohh_action(label: &str, is_allin: bool) -> ActionType {
    if is_allin {
        return ActionType::AllIn;
    }
    match label {
        "Post SB" => ActionType::PostSb,
        "Post BB" => ActionType::PostBb,
        "Post Ante" => ActionType::PostAnte,
        "Post BB Ante" => ActionType::PostBbAnte,
        "Post Straddle" => ActionType::PostStraddle,
        "Post Dead" | "Post Extra Blind" => ActionType::PostDeadBlind,
        "Fold" => ActionType::Fold,
        "Check" => ActionType::Check,
        "Call" => ActionType::Call,
        "Bet" => ActionType::Bet,
        "Raise" => ActionType::Raise,
        "Uncalled Return" => ActionType::UncalledReturn,
        "Cashout" => ActionType::Cashout,
        "Shows Cards" => ActionType::Show,
        "Mucks Cards" => ActionType::Muck,
        "Collect" => ActionType::Collect,
        _ => ActionType::Check,
    }
}

fn units_to_json_number(units: AmountUnits, unit_scale: u32) -> serde_json::Number {
    if unit_scale <= 1 {
        return serde_json::Number::from(units.as_i64());
    }
    let dec = units.to_decimal_string(unit_scale);
    dec.parse::<serde_json::Number>()
        .unwrap_or_else(|_| serde_json::Number::from(units.as_i64()))
}

fn json_number_to_units(
    num: &serde_json::Number,
    unit_scale: u32,
) -> Result<AmountUnits, OhhError> {
    let raw = num.to_string();
    AmountUnits::from_decimal_str(&raw, unit_scale).ok_or(OhhError::InvalidAmount {
        value: raw,
        unit_scale,
    })
}

fn infer_scale_from_ohh(ohh: &OhhHand) -> u32 {
    let mut max_decimals = 0usize;
    let samples = [
        ohh.small_blind_amount.to_string(),
        ohh.big_blind_amount.to_string(),
        ohh.ante_amount.to_string(),
    ];
    for s in samples {
        if let Some((_, frac)) = s.split_once('.') {
            max_decimals = max_decimals.max(frac.trim_end_matches('0').len());
        }
    }
    match max_decimals {
        0 => 1,
        1..=2 => 100,
        3 => 1_000,
        _ => 10_000,
    }
}

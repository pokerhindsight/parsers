use std::collections::HashMap;

use crate::model::{
    Action, ActionType, AllInKind, AmountUnits, AnteType, Bounty, BountyKind, Cashout, GameFormat,
    GameType, Hand, Player, PotAward, RoomId, Straddle, Street, TournamentEntry, TournamentSummary,
    TournamentVariant,
};
use crate::rooms::{
    detect_currency_and_symbol, diag_warning, extract_bracketed_groups, match_player_prefix,
    parse_amount, parse_cards_list, parse_datetime_utc, parse_money_with_currency, parse_raise_to,
    parse_seat_line, parse_summary_pot_line, split_blocks, strip_all_in_suffix,
};
use crate::traits::{HandParser, ParseReport};

/// Offline parser for GGPoker PokerCraft exports (Cash, Rush & Cash, Straddles, RIT/3x,
/// EV Cashout, MTT Freezeout/PKO/Mystery Bounty, BBA, and Tournament Summaries).
///
/// Explicitly marks every parsed hand with `is_anonymous_room = true` because PokerCraft
/// anonymizes villain screen names.
pub struct GgPokerParser;

impl HandParser for GgPokerParser {
    fn room_id(&self) -> RoomId {
        RoomId::GgPoker
    }

    fn detect(&self, text: &str) -> bool {
        text.lines().any(|line| {
            let t = line.trim_start();
            t.starts_with("Poker Hand #HD")
                || t.starts_with("Poker Hand #RC")
                || t.starts_with("Poker Hand #TM")
                || t.starts_with("Poker Hand #SG")
                || t.starts_with("Poker Hand #BR")
                || t.starts_with("Poker Hand #GG")
                || t.starts_with("Tournament #")
                || (t.starts_with("Poker Hand #") && !t.contains("PokerStars"))
        })
    }

    fn supports_summaries(&self) -> bool {
        true
    }

    fn parse_str(&self, input: &str, source_name: Option<&str>) -> ParseReport {
        let mut report = ParseReport::new();
        let blocks = split_blocks(input, |line| {
            line.starts_with("Poker Hand #") || line.starts_with("Tournament #")
        });

        for (start_line, end_line, chunk) in blocks {
            let first = chunk.lines().next().unwrap_or("").trim_start();
            if first.starts_with("Tournament #") {
                if let Some(summary) =
                    parse_gg_summary(chunk, start_line, end_line, source_name, &mut report)
                {
                    report.tournament_summaries.push(summary);
                }
            } else if let Some(hand) =
                parse_gg_hand(chunk, start_line, end_line, source_name, &mut report)
            {
                report.hands.push(hand);
            }
        }

        report.files_processed = 1;
        report
    }
}

fn parse_gg_hand(
    chunk: &str,
    start_line: usize,
    end_line: usize,
    source_name: Option<&str>,
    report: &mut ParseReport,
) -> Option<Hand> {
    let mut lines = chunk.lines().enumerate();
    let (_, header_line) = lines.next()?;

    let mut hand = parse_gg_header(header_line, start_line, source_name, report)?;
    hand.is_anonymous_room = true;
    hand.end_line = end_line;
    hand.raw_text = chunk.to_string();

    let mut street = Street::Preflop;
    let mut in_summary = false;
    let mut seq = 0u32;
    let mut street_committed: HashMap<u8, AmountUnits> = HashMap::new();
    let mut pot_idx_counter = 0u8;
    let mut ante_posters: Vec<u8> = Vec::new();
    let mut bb_seat: Option<u8> = None;

    for (rel_idx, raw_line) in lines {
        let line_no = start_line + rel_idx;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if line.starts_with("Table '") {
            if let Some(after) = line.strip_prefix("Table '") {
                if let Some((tbl, rest)) = after.split_once('\'') {
                    hand.table_name = Some(tbl.to_string());
                    if let Some(max_tok) = rest.split('-').next() {
                        if let Ok(seats) = max_tok.trim().parse::<u8>() {
                            hand.max_seats = seats;
                        }
                    }
                    if let Some(seat_pos) = rest.find("Seat #") {
                        let digits: String = rest[seat_pos + 6..]
                            .chars()
                            .take_while(|c| c.is_ascii_digit())
                            .collect();
                        if let Ok(btn) = digits.parse::<u8>() {
                            hand.button_seat = btn;
                        }
                    }
                }
            }
            continue;
        }

        if let Some(after_open) = line.strip_prefix("*** ") {
            if let Some((raw_marker, _)) = after_open.split_once(" ***") {
                let marker = raw_marker.trim().to_ascii_uppercase();
                match marker.as_str() {
                    "HOLE CARDS" => {
                        street = Street::Preflop;
                        in_summary = false;
                    }
                    "SHOWDOWN" | "SHOW DOWN" | "FIRST SHOWDOWN" | "SECOND SHOWDOWN"
                    | "THIRD SHOWDOWN" => {
                        street = Street::Showdown;
                        in_summary = false;
                    }
                    "SUMMARY" => {
                        street = Street::Summary;
                        in_summary = true;
                    }
                    m if m.contains("FLOP") => {
                        let run_idx = detect_run_index(m).unwrap_or(0) as usize;
                        street = Street::Flop;
                        in_summary = false;
                        street_committed.clear();
                        if let Some(group) = extract_bracketed_groups(line).first() {
                            let cards = parse_cards_list(group);
                            if !cards.is_empty() {
                                hand.board.set_run_cards(run_idx, cards);
                            }
                        }
                    }
                    m if m.contains("TURN") => {
                        let run_idx = detect_run_index(m).unwrap_or(0) as usize;
                        street = Street::Turn;
                        in_summary = false;
                        street_committed.clear();
                        if let Some(last) = extract_bracketed_groups(line).last() {
                            for c in parse_cards_list(last) {
                                hand.board.append_card(run_idx, c);
                            }
                        }
                    }
                    m if m.contains("RIVER") => {
                        let run_idx = detect_run_index(m).unwrap_or(0) as usize;
                        street = Street::River;
                        in_summary = false;
                        street_committed.clear();
                        if let Some(last) = extract_bracketed_groups(line).last() {
                            for c in parse_cards_list(last) {
                                hand.board.append_card(run_idx, c);
                            }
                        }
                    }
                    _ => {}
                }
                continue;
            }
        }

        if in_summary {
            if line.starts_with("Total pot ") {
                let (tot, rake, jp) = parse_summary_pot_line(line, hand.unit_scale);
                if let Some(t) = tot {
                    hand.total_pot_units = t;
                }
                if let Some(r) = rake {
                    hand.rake_units = r;
                }
                if let Some(j) = jp {
                    hand.jackpot_units = j;
                }
            } else if line.starts_with("Board ")
                || line.starts_with("FIRST Board ")
                || line.starts_with("SECOND Board ")
                || line.starts_with("THIRD Board ")
            {
                let run_idx = detect_run_index(&line.to_ascii_uppercase()).unwrap_or(0) as usize;
                if let Some(group) = extract_bracketed_groups(line).first() {
                    let cards = parse_cards_list(group);
                    if !cards.is_empty() {
                        hand.board.set_run_cards(run_idx, cards);
                    }
                }
            }
            continue;
        }

        if line.starts_with("Seat ") && !line.contains(" collected ") {
            if let Some((seat, name, stack, bounty, sitting_out)) =
                parse_seat_line(line, hand.unit_scale, &hand.currency)
            {
                let mut player = Player::new(seat, name.clone(), stack);
                player.is_sitting_out = sitting_out;
                if name == "Hero" {
                    player.is_hero = true;
                    hand.hero_seat = Some(seat);
                } else {
                    // Preserve anonymized PokerCraft ID hash explicitly.
                    player.player_id = Some(name);
                }
                if let Some((b_units, b_cur, b_scale)) = bounty {
                    player.bounty_value_units = Some(b_units);
                    player.bounty_currency = Some(b_cur);
                    player.bounty_unit_scale = Some(b_scale);
                }
                hand.players.push(player);
                continue;
            }
        }

        if let Some(rest) = line.strip_prefix("Dealt to ") {
            if let Some(open) = rest.rfind('[') {
                let name = rest[..open].trim();
                let cards_str = rest[open + 1..].trim_end_matches(']');
                let cards = parse_cards_list(cards_str);
                if let Some(seat) = hand.player_seat_by_name(name) {
                    if name == "Hero" || hand.hero_seat.is_none() {
                        hand.hero_seat = Some(seat);
                        if let Some(p) = hand.player_by_seat_mut(seat) {
                            p.is_hero = true;
                            p.hole_cards = Some(cards);
                        }
                    } else if let Some(p) = hand.player_by_seat_mut(seat) {
                        p.hole_cards = Some(cards);
                    }
                }
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("Uncalled bet (") {
            if let Some((amt_str, tail)) = rest.split_once(") returned to ") {
                if let Some(amt) = parse_amount(amt_str, hand.unit_scale) {
                    if let Some(seat) = hand.player_seat_by_name(tail.trim()) {
                        hand.actions.push(Action::new(
                            seq,
                            street,
                            seat,
                            ActionType::UncalledReturn,
                            amt,
                        ));
                        seq += 1;
                        continue;
                    }
                }
            }
        }

        // GGPoker bounty & mystery bounty lines.
        if let Some((winner_seat, bounty_evt)) = parse_gg_bounty_line(line, &hand) {
            if bounty_evt.kind == BountyKind::Mystery {
                hand.tournament_variant = Some(TournamentVariant::MysteryBounty);
            } else if hand.tournament_variant == Some(TournamentVariant::Freezeout) {
                hand.tournament_variant = Some(TournamentVariant::Pko);
            }
            if let Some(p) = hand.player_by_seat_mut(winner_seat) {
                p.bounty_won_units += bounty_evt.amount_units;
                if p.bounty_currency.is_none() {
                    p.bounty_currency = bounty_evt.currency.clone();
                }
                if p.bounty_unit_scale.is_none() {
                    p.bounty_unit_scale = Some(bounty_evt.unit_scale);
                }
            }
            hand.bounties.push(bounty_evt);
            continue;
        }

        // Collection line ("Hero collected $24.50 from pot").
        if let Some(idx) = line.find(" collected ") {
            let name = line[..idx].trim();
            let after = &line[idx + " collected ".len()..];
            if let Some(seat) = hand.player_seat_by_name(name) {
                let amt_tok = after.split_whitespace().next().unwrap_or("");
                if let Some(amt) = parse_amount(amt_tok, hand.unit_scale) {
                    let pot_label = after
                        .find(" from ")
                        .map(|i| after[i + 6..].trim().to_string())
                        .unwrap_or_else(|| "pot".to_string());
                    let run_idx = detect_run_index(&pot_label.to_ascii_uppercase());
                    let mut action = Action::new(seq, street, seat, ActionType::Collect, amt);
                    action.run_index = run_idx;
                    action.note = Some(pot_label.clone());
                    hand.actions.push(action);
                    seq += 1;

                    if let Some(existing) = hand
                        .pots
                        .iter_mut()
                        .find(|p| p.label == pot_label && p.run_index == run_idx)
                    {
                        existing.amount_units += amt;
                        if !existing.winners.contains(&seat) {
                            existing.winners.push(seat);
                        }
                    } else {
                        hand.pots.push(PotAward {
                            pot_index: pot_idx_counter,
                            label: pot_label,
                            amount_units: amt,
                            rake_units: AmountUnits::ZERO,
                            run_index: run_idx,
                            winners: vec![seat],
                        });
                        pot_idx_counter += 1;
                    }
                    continue;
                }
            }
        }

        if let Some((seat, action_text)) = match_player_prefix(line, &hand.players) {
            if parse_gg_action(
                seat,
                action_text,
                street,
                &mut seq,
                &mut hand,
                &mut street_committed,
                &mut ante_posters,
                &mut bb_seat,
            ) {
                continue;
            }
            if is_ignored_player_event(action_text) {
                continue;
            }
        }

        if is_ignored_system_line(line) {
            continue;
        }

        report.diagnostics.push(diag_warning(
            RoomId::GgPoker,
            source_name,
            Some(&hand.room_hand_id),
            "unrecognized_line",
            format!("Unrecognized GGPoker line: {line}"),
            line_no,
            1,
            raw_line,
        ));
    }

    if !ante_posters.is_empty() {
        let mut unique = ante_posters;
        unique.sort_unstable();
        unique.dedup();
        if (unique.len() == 1 && Some(unique[0]) == bb_seat) || hand.ante_type == AnteType::Bba {
            hand.ante_type = AnteType::Bba;
            for act in &mut hand.actions {
                if act.action_type == ActionType::PostAnte && Some(act.seat) == bb_seat {
                    act.action_type = ActionType::PostBbAnte;
                }
            }
        } else {
            hand.ante_type = AnteType::Classic;
        }
    }

    Some(hand)
}

fn parse_gg_header(
    line: &str,
    start_line: usize,
    source_name: Option<&str>,
    report: &mut ParseReport,
) -> Option<Hand> {
    let trimmed = line.trim();
    let hash_pos = trimmed.find('#')?;
    let after_hash = &trimmed[hash_pos + 1..];
    let (hand_id, rest) = after_hash.split_once(':')?;
    let hand_id = hand_id.trim();

    let mut hand = Hand::new(RoomId::GgPoker, hand_id);
    hand.is_anonymous_room = true;
    hand.source_file = source_name.map(ToOwned::to_owned);
    hand.start_line = start_line;
    hand.is_fast_fold = hand_id.starts_with("RC");

    if let Some((_, ts_part)) = rest.rsplit_once(" - ") {
        let primary_ts = ts_part.split('[').next().unwrap_or(ts_part).trim();
        hand.played_at_raw = Some(primary_ts.to_string());
        hand.played_at = parse_datetime_utc(primary_ts);
    }

    let rest_lower = rest.to_ascii_lowercase();
    if hand_id.starts_with("TM") || rest_lower.contains("tournament #") {
        hand.format = GameFormat::Mtt;
        hand.unit_scale = 1;
        if let Some(t_pos) = rest_lower.find("tournament #") {
            let after_t = &rest[t_pos + "tournament #".len()..];
            let tid: String = after_t.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !tid.is_empty() {
                hand.tournament_id = Some(tid);
            }
        }
        if rest_lower.contains("mystery bounty") || rest_lower.contains("mystery") {
            hand.tournament_variant = Some(TournamentVariant::MysteryBounty);
        } else if rest_lower.contains("bounty") || rest_lower.contains("pko") {
            hand.tournament_variant = Some(TournamentVariant::Pko);
        } else {
            hand.tournament_variant = Some(TournamentVariant::Freezeout);
        }
        if let Some(lvl_pos) = rest.find("Level") {
            let after_lvl = &rest[lvl_pos..];
            let lvl = after_lvl.split('(').next().unwrap_or("").trim();
            if !lvl.is_empty() {
                hand.tournament_level = Some(lvl.to_string());
            }
        }
    } else if hand_id.starts_with("SG") {
        hand.format = GameFormat::Sng;
        hand.unit_scale = 1;
        hand.tournament_variant = Some(TournamentVariant::Sng);
    } else if hand_id.starts_with("BR") {
        hand.format = GameFormat::Spin;
        hand.unit_scale = 1;
        hand.tournament_variant = Some(TournamentVariant::Spin);
    } else {
        hand.format = GameFormat::Cash;
        hand.unit_scale = 100;
    }

    if rest_lower.contains("omaha") {
        hand.game_type = if rest_lower.contains("5") {
            GameType::Plo5
        } else {
            GameType::Plo4
        };
    } else if rest_lower.contains("short deck") || rest_lower.contains("6+") {
        hand.game_type = GameType::ShortDeck;
    } else {
        hand.game_type = GameType::Nlhe;
    }

    // Parse blinds e.g. "($0.50/$1)" or "(500/1,000)" or "($1/$2/$4)".
    if let Some(open) = rest.find('(') {
        if let Some(close) = rest[open..].find(')') {
            let inside = rest[open + 1..open + close].trim();
            let parts: Vec<&str> = inside.split('/').collect();
            if parts.len() >= 2 {
                let (det, _) = detect_currency_and_symbol(parts[0]);
                let (det2, _) = detect_currency_and_symbol(parts[1]);
                hand.currency = det
                    .or(det2)
                    .unwrap_or(if hand.format == GameFormat::Cash {
                        "USD"
                    } else {
                        "CHP"
                    })
                    .to_string();
                let scale = if hand.format == GameFormat::Cash
                    || parts[0].contains('.')
                    || parts[1].contains('.')
                {
                    100
                } else {
                    1
                };
                hand.unit_scale = scale;
                if let (Some(sb), Some(bb)) =
                    (parse_amount(parts[0], scale), parse_amount(parts[1], scale))
                {
                    hand.sb_units = sb;
                    hand.bb_units = bb;
                }
            }
        }
    } else {
        report.diagnostics.push(diag_warning(
            RoomId::GgPoker,
            source_name,
            Some(hand_id),
            "unparsed_blinds",
            "Could not parse blinds from GGPoker header.",
            start_line,
            1,
            line,
        ));
    }

    Some(hand)
}

#[allow(clippy::too_many_arguments)]
fn parse_gg_action(
    seat: u8,
    text: &str,
    street: Street,
    seq: &mut u32,
    hand: &mut Hand,
    street_committed: &mut HashMap<u8, AmountUnits>,
    ante_posters: &mut Vec<u8>,
    bb_seat: &mut Option<u8>,
) -> bool {
    let (clean, is_all_in) = strip_all_in_suffix(text);
    let lower = clean.to_ascii_lowercase();

    if lower.starts_with("posts small blind ") {
        if let Some(amt) = parse_amount(&clean["posts small blind ".len()..], hand.unit_scale) {
            let mut act = Action::new(
                *seq,
                street,
                seat,
                if is_all_in {
                    ActionType::AllIn
                } else {
                    ActionType::PostSb
                },
                amt,
            );
            act.is_all_in = is_all_in;
            if is_all_in {
                act.all_in_kind = Some(AllInKind::Post);
            }
            hand.actions.push(act);
            *street_committed.entry(seat).or_default() += amt;
            *seq += 1;
            return true;
        }
    } else if lower.starts_with("posts big blind ") {
        if let Some(amt) = parse_amount(&clean["posts big blind ".len()..], hand.unit_scale) {
            *bb_seat = Some(seat);
            let mut act = Action::new(
                *seq,
                street,
                seat,
                if is_all_in {
                    ActionType::AllIn
                } else {
                    ActionType::PostBb
                },
                amt,
            );
            act.is_all_in = is_all_in;
            if is_all_in {
                act.all_in_kind = Some(AllInKind::Post);
            }
            hand.actions.push(act);
            *street_committed.entry(seat).or_default() += amt;
            *seq += 1;
            return true;
        }
    } else if lower.starts_with("posts the ante ") || lower.starts_with("posts ante ") {
        let prefix_len = if lower.starts_with("posts the ante ") {
            "posts the ante ".len()
        } else {
            "posts ante ".len()
        };
        if let Some(amt) = parse_amount(&clean[prefix_len..], hand.unit_scale) {
            if hand.ante_units.is_zero() {
                hand.ante_units = amt;
            }
            ante_posters.push(seat);
            let mut act = Action::new(*seq, street, seat, ActionType::PostAnte, amt);
            act.is_all_in = is_all_in;
            hand.actions.push(act);
            *seq += 1;
            return true;
        }
    } else if lower.starts_with("posts straddle ")
        || lower.starts_with("posts mississippi straddle ")
    {
        let prefix_len = if lower.starts_with("posts mississippi straddle ") {
            "posts mississippi straddle ".len()
        } else {
            "posts straddle ".len()
        };
        if let Some(amt) = parse_amount(&clean[prefix_len..], hand.unit_scale) {
            hand.straddles.push(Straddle {
                seat,
                amount_units: amt,
                position_label: if lower.contains("mississippi") {
                    Some("BTN".to_string())
                } else {
                    Some("UTG".to_string())
                },
                is_all_in,
            });
            let mut act = Action::new(*seq, street, seat, ActionType::PostStraddle, amt);
            act.is_all_in = is_all_in;
            hand.actions.push(act);
            *street_committed.entry(seat).or_default() += amt;
            *seq += 1;
            return true;
        }
    } else if lower == "folds" {
        hand.actions.push(Action::new(
            *seq,
            street,
            seat,
            ActionType::Fold,
            AmountUnits::ZERO,
        ));
        *seq += 1;
        return true;
    } else if lower == "checks" {
        hand.actions.push(Action::new(
            *seq,
            street,
            seat,
            ActionType::Check,
            AmountUnits::ZERO,
        ));
        *seq += 1;
        return true;
    } else if lower.starts_with("calls ") {
        if let Some(amt) = parse_amount(&clean["calls ".len()..], hand.unit_scale) {
            let mut act = Action::new(
                *seq,
                street,
                seat,
                if is_all_in {
                    ActionType::AllIn
                } else {
                    ActionType::Call
                },
                amt,
            );
            act.is_all_in = is_all_in;
            if is_all_in {
                act.all_in_kind = Some(AllInKind::Call);
            }
            hand.actions.push(act);
            *street_committed.entry(seat).or_default() += amt;
            *seq += 1;
            return true;
        }
    } else if lower.starts_with("bets ") {
        if let Some(amt) = parse_amount(&clean["bets ".len()..], hand.unit_scale) {
            let new_total = street_committed
                .get(&seat)
                .copied()
                .unwrap_or(AmountUnits::ZERO)
                + amt;
            let mut act = Action::new(
                *seq,
                street,
                seat,
                if is_all_in {
                    ActionType::AllIn
                } else {
                    ActionType::Bet
                },
                amt,
            );
            act.total_to = Some(new_total);
            act.is_all_in = is_all_in;
            if is_all_in {
                act.all_in_kind = Some(AllInKind::Bet);
            }
            hand.actions.push(act);
            street_committed.insert(seat, new_total);
            *seq += 1;
            return true;
        }
    } else if lower.starts_with("raises ") {
        if let Some(target_to) = parse_raise_to(&clean["raises ".len()..], hand.unit_scale) {
            let prev = street_committed
                .get(&seat)
                .copied()
                .unwrap_or(AmountUnits::ZERO);
            let delta = target_to - prev;
            if delta >= AmountUnits::ZERO {
                let mut act = Action::new(
                    *seq,
                    street,
                    seat,
                    if is_all_in {
                        ActionType::AllIn
                    } else {
                        ActionType::Raise
                    },
                    delta,
                );
                act.total_to = Some(target_to);
                act.is_all_in = is_all_in;
                if is_all_in {
                    act.all_in_kind = Some(AllInKind::Raise);
                }
                hand.actions.push(act);
                street_committed.insert(seat, target_to);
                *seq += 1;
                return true;
            }
        }
    } else if lower.starts_with("pays cashout ")
        || lower.starts_with("cashed out for ")
        || lower.starts_with("receives cashout ")
    {
        let prefix_len = if lower.starts_with("pays cashout ") {
            "pays cashout ".len()
        } else if lower.starts_with("cashed out for ") {
            "cashed out for ".len()
        } else {
            "receives cashout ".len()
        };
        let tail = &clean[prefix_len..];
        let amt_tok = tail.split_whitespace().next().unwrap_or("");
        if let Some(amt) = parse_amount(amt_tok, hand.unit_scale) {
            let fee = lower
                .find("fee ")
                .and_then(|i| parse_amount(&clean[i + 4..], hand.unit_scale));
            hand.cashouts.push(Cashout {
                seat,
                amount_units: amt,
                fee_units: fee,
                equity_pct: None,
                run_index: None,
                pot_label: None,
            });
            hand.actions
                .push(Action::new(*seq, street, seat, ActionType::Cashout, amt));
            *seq += 1;
            return true;
        }
    } else if lower.starts_with("shows ") {
        let mut act = Action::new(*seq, street, seat, ActionType::Show, AmountUnits::ZERO);
        if let Some(group) = extract_bracketed_groups(clean).first() {
            let cards = parse_cards_list(group);
            if !cards.is_empty() {
                if let Some(p) = hand.player_by_seat_mut(seat) {
                    p.hole_cards = Some(cards.clone());
                }
                act.cards = Some(cards);
            }
        }
        hand.actions.push(act);
        *seq += 1;
        return true;
    } else if lower.starts_with("mucks hand") || lower == "doesn't show hand" {
        hand.actions.push(Action::new(
            *seq,
            street,
            seat,
            ActionType::Muck,
            AmountUnits::ZERO,
        ));
        *seq += 1;
        return true;
    }

    false
}

fn parse_gg_bounty_line(line: &str, hand: &Hand) -> Option<(u8, Bounty)> {
    // Examples:
    // "Hero wins $25.00 bounty"
    // "Hero wins $500.00 mystery bounty for eliminating 7a9f2c11"
    // "Hero receives $100.00 mystery bounty"
    let lower = line.to_ascii_lowercase();
    let is_mystery = lower.contains("mystery bounty");
    let is_bounty = is_mystery || lower.contains(" bounty");
    if !is_bounty {
        return None;
    }
    let (name_part, after) = lower
        .find(" wins ")
        .map(|idx| (&line[..idx], &line[idx + 6..]))
        .or_else(|| {
            lower
                .find(" receives ")
                .map(|idx| (&line[..idx], &line[idx + 10..]))
        })?;
    let winner_seat = hand.player_seat_by_name(name_part.trim())?;
    let amt_tok = after.split_whitespace().next()?;
    let (amt, cur, scale) = parse_money_with_currency(amt_tok, &hand.currency)?;
    let eliminated_seat = lower.find(" for eliminating ").and_then(|pos| {
        let rest = &line[pos + " for eliminating ".len()..];
        let elim_name = rest.split_whitespace().next()?.trim();
        hand.player_seat_by_name(elim_name)
    });
    let kind = if is_mystery {
        BountyKind::Mystery
    } else if lower.contains("progressive") || lower.contains("increases") {
        BountyKind::Progressive
    } else {
        BountyKind::Knockout
    };
    Some((
        winner_seat,
        Bounty {
            kind,
            eliminated_seat,
            winner_seat,
            amount_units: amt,
            currency: Some(cur),
            unit_scale: scale,
        },
    ))
}

fn parse_gg_summary(
    chunk: &str,
    start_line: usize,
    end_line: usize,
    source_name: Option<&str>,
    _report: &mut ParseReport,
) -> Option<TournamentSummary> {
    let mut lines = chunk.lines();
    let header = lines.next()?.trim();
    let after_hash = header.strip_prefix("Tournament #")?;
    let (tid, name_rest) = after_hash.split_once(',')?;
    let name = name_rest.trim().to_string();
    let name_lower = name.to_ascii_lowercase();

    let mut variant = if name_lower.contains("mystery") {
        TournamentVariant::MysteryBounty
    } else if name_lower.contains("bounty") || name_lower.contains("pko") {
        TournamentVariant::Pko
    } else if name_lower.contains("spin") {
        TournamentVariant::Spin
    } else {
        TournamentVariant::Freezeout
    };

    let mut currency = "USD".to_string();
    let mut buyin = AmountUnits::ZERO;
    let mut bounty_buyin = AmountUnits::ZERO;
    let mut rake = AmountUnits::ZERO;
    let mut total_entrants = None;
    let mut total_prize_pool = None;
    let mut bounty_prize_pool = None;
    let mut started_at = None;
    let mut finish_pos = None;
    let mut payout = AmountUnits::ZERO;
    let mut bounty_won = AmountUnits::ZERO;
    let mut reentries = 0u16;

    for raw in lines {
        let line = raw.trim();
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("buy-in:") {
            let orig = line[line.len() - rest.len()..].trim();
            let first = orig.split_whitespace().next().unwrap_or(orig);
            let parts: Vec<&str> = first.split('+').collect();
            if let (Some(det), _) = detect_currency_and_symbol(parts[0]) {
                currency = det.to_string();
            }
            if parts.len() == 3 {
                buyin = parse_amount(parts[0], 100).unwrap_or(AmountUnits::ZERO);
                bounty_buyin = parse_amount(parts[1], 100).unwrap_or(AmountUnits::ZERO);
                rake = parse_amount(parts[2], 100).unwrap_or(AmountUnits::ZERO);
                if bounty_buyin.is_positive() && variant == TournamentVariant::Freezeout {
                    variant = TournamentVariant::Pko;
                }
            } else if parts.len() == 2 {
                buyin = parse_amount(parts[0], 100).unwrap_or(AmountUnits::ZERO);
                rake = parse_amount(parts[1], 100).unwrap_or(AmountUnits::ZERO);
            }
        } else if lower.ends_with(" players") && total_entrants.is_none() {
            total_entrants = line
                .split_whitespace()
                .next()
                .and_then(|s| s.replace(',', "").parse().ok());
        } else if let Some(rest) = line.strip_prefix("Total Prize Pool:") {
            total_prize_pool = parse_amount(rest.split_whitespace().next().unwrap_or(""), 100);
        } else if let Some(rest) = line.strip_prefix("Bounty Prize Pool:") {
            bounty_prize_pool = parse_amount(rest.split_whitespace().next().unwrap_or(""), 100);
        } else if let Some(rest) = line.strip_prefix("Tournament started ") {
            started_at = parse_datetime_utc(rest.split('[').next().unwrap_or(rest));
        } else if let Some(rest) = lower.strip_prefix("re-entries:") {
            reentries = rest.trim().parse().unwrap_or(reentries);
        } else if let Some(rest) = lower.strip_prefix("you made ") {
            if let Some(n) = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u16>().ok())
            {
                reentries = n;
            }
        } else if let Some(rest) = line.strip_prefix("Hero :") {
            // e.g. "Hero : 14th, $215.00"
            if let Some((pos_str, amt_str)) = rest.split_once(',') {
                let digits: String = pos_str
                    .trim()
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                finish_pos = digits.parse().ok();
                payout = parse_amount(amt_str.split_whitespace().next().unwrap_or(""), 100)
                    .unwrap_or(payout);
            }
        } else if let Some(rest) = line.strip_prefix("You finished in ") {
            let digits: String = rest
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            finish_pos = digits.parse().ok();
        } else if let Some(rest) = line.strip_prefix("You received a total of ") {
            payout =
                parse_amount(rest.split_whitespace().next().unwrap_or(""), 100).unwrap_or(payout);
        } else if let Some(rest) = line.strip_prefix("Bounties Won:") {
            bounty_won = parse_amount(rest.split_whitespace().next().unwrap_or(""), 100)
                .unwrap_or(bounty_won);
        } else if lower.contains("mystery bounty prize:") {
            if let Some((_, val)) = line.split_once(':') {
                bounty_won += parse_amount(val.split_whitespace().next().unwrap_or(""), 100)
                    .unwrap_or(AmountUnits::ZERO);
            }
        }
    }

    let total_bullets = 1u16 + reentries;
    let entries = (1..=total_bullets)
        .map(|bullet| {
            let is_final = bullet == total_bullets;
            TournamentEntry {
                entry_number: bullet,
                buyin_units: buyin,
                rake_units: rake,
                bounty_buyin_units: bounty_buyin,
                hero_finish_pos: if is_final { finish_pos } else { None },
                hero_payout_units: if is_final { payout } else { AmountUnits::ZERO },
                hero_bounty_won_units: if is_final {
                    bounty_won
                } else {
                    AmountUnits::ZERO
                },
                is_reentry: bullet > 1,
                entered_at: started_at,
                busted_at: None,
            }
        })
        .collect();

    let bounty_pool_pct = match (total_prize_pool, bounty_prize_pool) {
        (Some(tot), Some(bounty)) if tot.is_positive() && bounty.is_positive() => {
            ((bounty.as_i64() * 100) / tot.as_i64()).clamp(0, 100) as u8
        }
        _ if bounty_buyin.is_positive() && buyin.is_positive() => ((bounty_buyin.as_i64() * 100)
            / (buyin.as_i64() + bounty_buyin.as_i64()))
        .clamp(0, 100) as u8,
        _ => 0,
    };

    Some(TournamentSummary {
        room: RoomId::GgPoker,
        room_tournament_id: tid.trim().to_string(),
        name,
        variant,
        currency,
        unit_scale: 100,
        bounty_pool_pct,
        total_entrants,
        total_prize_pool_units: total_prize_pool,
        bounty_prize_pool_units: bounty_prize_pool,
        started_at,
        finished_at: None,
        hero_name: Some("Hero".to_string()),
        entries,
        payout_places: Vec::new(),
        source_file: source_name.map(ToOwned::to_owned),
        start_line,
        end_line,
        raw_text: chunk.to_string(),
    })
}

fn detect_run_index(upper: &str) -> Option<u8> {
    if upper.contains("FIRST") {
        Some(0)
    } else if upper.contains("SECOND") {
        Some(1)
    } else if upper.contains("THIRD") {
        Some(2)
    } else {
        None
    }
}

fn is_ignored_player_event(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower == "is sitting out"
        || lower == "has returned"
        || lower == "is disconnected"
        || lower == "has timed out"
        || lower.starts_with("chooses to ev cashout")
        || lower.starts_with("declines ev cashout")
        || lower.starts_with("rabbit hunts")
        || lower.starts_with("said,")
}

fn is_ignored_system_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.starts_with("dealer:")
        || lower.contains("chose to run it")
        || lower.contains("cashdrop")
        || lower.starts_with("hand was run")
}

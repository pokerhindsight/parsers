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

/// Offline parser for PokerStars cash games (including Zoom, Run-It-Twice, EV Cashout),
/// MTTs/SNGs/Spins (Freezeout, PKO, Mystery Bounty, BBA), and multi-bullet tournament summaries.
pub struct PokerStarsParser;

impl HandParser for PokerStarsParser {
    fn room_id(&self) -> RoomId {
        RoomId::PokerStars
    }

    fn detect(&self, text: &str) -> bool {
        text.lines().any(|line| {
            let t = line.trim_start();
            t.starts_with("PokerStars Hand #")
                || t.starts_with("PokerStars Zoom Hand #")
                || t.starts_with("PokerStars Game #")
                || t.starts_with("PokerStars Tournament #")
        })
    }

    fn supports_summaries(&self) -> bool {
        true
    }

    fn parse_str(&self, input: &str, source_name: Option<&str>) -> ParseReport {
        let mut report = ParseReport::new();
        let blocks = split_blocks(input, |line| {
            line.starts_with("PokerStars Hand #")
                || line.starts_with("PokerStars Zoom Hand #")
                || line.starts_with("PokerStars Game #")
                || line.starts_with("PokerStars Tournament #")
        });

        for (start_line, end_line, chunk) in blocks {
            let first = chunk.lines().next().unwrap_or("").trim_start();
            if first.starts_with("PokerStars Tournament #") {
                if let Some(summary) =
                    parse_tournament_summary(chunk, start_line, end_line, source_name, &mut report)
                {
                    report.tournament_summaries.push(summary);
                }
            } else if let Some(hand) =
                parse_hand_block(chunk, start_line, end_line, source_name, &mut report)
            {
                report.hands.push(hand);
            }
        }

        report.files_processed = 1;
        report
    }
}

fn parse_hand_block(
    chunk: &str,
    start_line: usize,
    end_line: usize,
    source_name: Option<&str>,
    report: &mut ParseReport,
) -> Option<Hand> {
    let mut lines = chunk.lines().enumerate();
    let (_, header_line) = lines.next()?;

    let mut hand = parse_header(header_line, start_line, source_name, report)?;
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

        // Table line.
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

        // Section markers (e.g. "*** FLOP *** [As 8c 3d]").
        if let Some(after_open) = line.strip_prefix("*** ") {
            if let Some((raw_marker, _)) = after_open.split_once(" ***") {
                let marker = raw_marker.trim().to_ascii_uppercase();
                match marker.as_str() {
                    "HOLE CARDS" => {
                        street = Street::Preflop;
                        in_summary = false;
                    }
                    "SHOW DOWN" | "FIRST SHOW DOWN" | "SECOND SHOW DOWN" | "THIRD SHOW DOWN" => {
                        street = Street::Showdown;
                        in_summary = false;
                    }
                    "SUMMARY" => {
                        street = Street::Summary;
                        in_summary = true;
                    }
                    m if m.contains("FLOP") => {
                        let run_idx = detect_run_index(m);
                        street = Street::Flop;
                        in_summary = false;
                        street_committed.clear();
                        for group in extract_bracketed_groups(line) {
                            let cards = parse_cards_list(group);
                            if !cards.is_empty() {
                                if let Some(ri) = run_idx {
                                    hand.board.set_run_cards(ri as usize, cards);
                                } else {
                                    hand.board.set_run_cards(0, cards);
                                }
                            }
                        }
                    }
                    m if m.contains("TURN") => {
                        let run_idx = detect_run_index(m).unwrap_or(0) as usize;
                        street = Street::Turn;
                        in_summary = false;
                        street_committed.clear();
                        let groups = extract_bracketed_groups(line);
                        if let Some(last) = groups.last() {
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
                        let groups = extract_bracketed_groups(line);
                        if let Some(last) = groups.last() {
                            for c in parse_cards_list(last) {
                                hand.board.append_card(run_idx, c);
                            }
                        }
                    }
                    _ => {
                        // Preserve run markers like "*** FIRST RUN ***" gracefully without erroring.
                    }
                }
                continue;
            }
        }

        // Summary parsing.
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
            } else if line.starts_with("Hand was run ") {
                // Informational line e.g. "Hand was run twice"
            } else if line.starts_with("Seat ") {
                // Optional cross-check only; final numbers come from exact action ledger.
            }
            continue;
        }

        // Pre-action Seat lines.
        if line.starts_with("Seat ") && !line.contains(" collected ") {
            if let Some((seat, name, stack, bounty, sitting_out)) =
                parse_seat_line(line, hand.unit_scale, &hand.currency)
            {
                let mut player = Player::new(seat, name, stack);
                player.is_sitting_out = sitting_out;
                if let Some((b_units, b_cur, b_scale)) = bounty {
                    player.bounty_value_units = Some(b_units);
                    player.bounty_currency = Some(b_cur);
                    player.bounty_unit_scale = Some(b_scale);
                    if hand.tournament_variant.is_none() {
                        hand.tournament_variant = Some(TournamentVariant::Pko);
                    }
                }
                hand.players.push(player);
                continue;
            }
        }

        // Dealt hero cards.
        if let Some(rest) = line.strip_prefix("Dealt to ") {
            if let Some(open) = rest.rfind('[') {
                let name = rest[..open].trim();
                let cards_str = rest[open + 1..].trim_end_matches(']');
                let cards = parse_cards_list(cards_str);
                if let Some(seat) = hand.player_seat_by_name(name) {
                    hand.hero_seat = Some(seat);
                    if let Some(p) = hand.player_by_seat_mut(seat) {
                        p.is_hero = true;
                        p.hole_cards = Some(cards);
                    }
                }
            }
            continue;
        }

        // Uncalled bet return.
        if let Some(rest) = line.strip_prefix("Uncalled bet (") {
            if let Some((amt_str, tail)) = rest.split_once(") returned to ") {
                if let Some(amt) = parse_amount(amt_str, hand.unit_scale) {
                    let name = tail.trim();
                    if let Some(seat) = hand.player_seat_by_name(name) {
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
            report.diagnostics.push(diag_warning(
                RoomId::PokerStars,
                source_name,
                Some(&hand.room_hand_id),
                "unparsed_uncalled_return",
                "Could not parse uncalled bet return line.",
                line_no,
                1,
                raw_line,
            ));
            continue;
        }

        // Bounty lines ("Hero wins $12.50 for eliminating Villain and their own bounty increases by $12.50").
        if let Some((winner_seat, bounty_evt)) = parse_bounty_line(line, &hand) {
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

        // Collection lines ("Player collected $10.00 from main pot" / "from pot" / "from side pot-1").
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

        // Player-prefixed actions ("Name: ...").
        if let Some((seat, action_text)) = match_player_prefix(line, &hand.players) {
            if parse_player_action(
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

        // Known harmless system / table events.
        if is_ignored_system_line(line) {
            continue;
        }

        // Partial-warning resilience: emit diagnostic and continue parsing the hand.
        report.diagnostics.push(diag_warning(
            RoomId::PokerStars,
            source_name,
            Some(&hand.room_hand_id),
            "unrecognized_line",
            format!("Unrecognized PokerStars line: {line}"),
            line_no,
            1,
            raw_line,
        ));
    }

    // Determine exact ante type (Classic vs BBA).
    if !ante_posters.is_empty() {
        let mut unique_posters = ante_posters.clone();
        unique_posters.sort_unstable();
        unique_posters.dedup();
        let is_bba = unique_posters.len() == 1 && Some(unique_posters[0]) == bb_seat;
        if is_bba || hand.ante_type == AnteType::Bba {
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

fn parse_header(
    line: &str,
    start_line: usize,
    source_name: Option<&str>,
    report: &mut ParseReport,
) -> Option<Hand> {
    let trimmed = line.trim();
    let is_fast_fold = trimmed.starts_with("PokerStars Zoom Hand #");
    let hash_pos = trimmed.find('#')?;
    let after_hash = &trimmed[hash_pos + 1..];
    let (hand_id, rest) = after_hash.split_once(':')?;
    let hand_id = hand_id.trim();

    let mut hand = Hand::new(RoomId::PokerStars, hand_id);
    hand.is_fast_fold = is_fast_fold;
    hand.source_file = source_name.map(ToOwned::to_owned);
    hand.start_line = start_line;

    // Extract timestamp after last " - ".
    if let Some((_, ts_part)) = rest.rsplit_once(" - ") {
        let primary_ts = ts_part.split('[').next().unwrap_or(ts_part).trim();
        hand.played_at_raw = Some(primary_ts.to_string());
        hand.played_at = parse_datetime_utc(primary_ts);
    }

    let rest_lower = rest.to_ascii_lowercase();
    if rest_lower.contains("tournament #") {
        hand.format = GameFormat::Mtt;
        if let Some(t_pos) = rest_lower.find("tournament #") {
            let after_t = &rest[t_pos + "tournament #".len()..];
            let tid: String = after_t.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !tid.is_empty() {
                hand.tournament_id = Some(tid);
            }
            if let Some((_, after_comma)) = after_t.split_once(',') {
                let buyin_seg = after_comma.split(" Hold'em").next().unwrap_or(after_comma);
                let buyin_seg = buyin_seg.split(" Omaha").next().unwrap_or(buyin_seg).trim();
                parse_buyin_components(buyin_seg, &mut hand);
                let buyin_lower = buyin_seg.to_ascii_lowercase();
                if buyin_lower.contains("mystery") {
                    hand.tournament_variant = Some(TournamentVariant::MysteryBounty);
                } else if hand.tournament_bounty_units.is_positive()
                    || buyin_lower.contains("bounty")
                    || buyin_lower.contains("pko")
                {
                    hand.tournament_variant = Some(TournamentVariant::Pko);
                } else {
                    hand.tournament_variant = Some(TournamentVariant::Freezeout);
                }
            }
        }
        hand.unit_scale = 1;
        if let Some(lvl_pos) = rest.find("Level ") {
            let after_lvl = &rest[lvl_pos..];
            let lvl = after_lvl.split('(').next().unwrap_or("").trim();
            if !lvl.is_empty() {
                hand.tournament_level = Some(lvl.to_string());
            }
        }
    } else {
        hand.format = GameFormat::Cash;
        hand.unit_scale = 100;
    }

    if rest_lower.contains("pot limit omaha") {
        hand.game_type = if rest_lower.contains("5-card") || rest_lower.contains("5 card") {
            GameType::Plo5
        } else {
            GameType::Plo4
        };
    } else if rest_lower.contains("short deck") || rest_lower.contains("6+") {
        hand.game_type = GameType::ShortDeck;
    } else if rest_lower.contains("hold'em limit") {
        hand.game_type = GameType::LimitHoldem;
    } else {
        hand.game_type = GameType::Nlhe;
    }

    // Parse blinds inside the first parentheses containing '/'.
    if let Some((sb, bb, cur, scale)) =
        parse_blinds_from_header(rest, hand.format == GameFormat::Cash)
    {
        hand.sb_units = sb;
        hand.bb_units = bb;
        hand.currency = cur;
        hand.unit_scale = scale;
    } else {
        report.diagnostics.push(diag_warning(
            RoomId::PokerStars,
            source_name,
            Some(hand_id),
            "unparsed_blinds",
            "Could not parse blinds from PokerStars header.",
            start_line,
            1,
            line,
        ));
    }

    if rest_lower.contains("bba") || rest_lower.contains("big blind ante") {
        hand.ante_type = AnteType::Bba;
    }

    Some(hand)
}

fn parse_blinds_from_header(
    rest: &str,
    is_cash: bool,
) -> Option<(AmountUnits, AmountUnits, String, u32)> {
    let mut cursor = rest;
    while let Some(open) = cursor.find('(') {
        let after = &cursor[open + 1..];
        let close = after.find(')')?;
        let inside = after[..close].trim();
        if let Some((sb_raw, bb_part)) = inside.split_once('/') {
            let bb_raw = bb_part.split_whitespace().next().unwrap_or(bb_part);
            let (det_cur, _) = detect_currency_and_symbol(sb_raw);
            let (det_cur2, _) = detect_currency_and_symbol(bb_raw);
            let cur = det_cur
                .or(det_cur2)
                .unwrap_or(if is_cash { "USD" } else { "CHP" });
            let scale = if is_cash || sb_raw.contains('.') || bb_raw.contains('.') {
                100
            } else {
                1
            };
            let sb = parse_amount(sb_raw, scale)?;
            let bb = parse_amount(bb_raw, scale)?;
            return Some((sb, bb, cur.to_string(), scale));
        }
        cursor = &after[close + 1..];
    }
    None
}

fn parse_buyin_components(seg: &str, hand: &mut Hand) {
    // Examples: "$10+$10+$2 USD" or "$100+$9 USD"
    let first = seg.split_whitespace().next().unwrap_or(seg);
    let parts: Vec<&str> = first.split('+').collect();
    if let (Some(det), _) = detect_currency_and_symbol(parts[0]) {
        hand.currency = det.to_string();
    }
    if parts.len() == 3 {
        if let Some(b) = parse_amount(parts[0], 100) {
            hand.tournament_buyin_units = b;
        }
        if let Some(k) = parse_amount(parts[1], 100) {
            hand.tournament_bounty_units = k;
        }
        if let Some(r) = parse_amount(parts[2], 100) {
            hand.tournament_rake_units = r;
        }
    } else if parts.len() == 2 {
        if let Some(b) = parse_amount(parts[0], 100) {
            hand.tournament_buyin_units = b;
        }
        if let Some(r) = parse_amount(parts[1], 100) {
            hand.tournament_rake_units = r;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn parse_player_action(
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
    } else if lower.starts_with("posts the ante ") {
        if let Some(amt) = parse_amount(&clean["posts the ante ".len()..], hand.unit_scale) {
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
    } else if lower.starts_with("posts small & big blinds ") {
        if let Some(amt) =
            parse_amount(&clean["posts small & big blinds ".len()..], hand.unit_scale)
        {
            hand.actions.push(Action::new(
                *seq,
                street,
                seat,
                ActionType::PostDeadBlind,
                amt,
            ));
            let live_bb = hand.bb_units.min(amt);
            *street_committed.entry(seat).or_default() += live_bb;
            *seq += 1;
            return true;
        }
    } else if lower.starts_with("posts straddle ") {
        if let Some(amt) = parse_amount(&clean["posts straddle ".len()..], hand.unit_scale) {
            hand.straddles.push(Straddle {
                seat,
                amount_units: amt,
                position_label: None,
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
    } else if lower.starts_with("cashed out the hand for ") {
        // e.g. "cashed out the hand for $59.40 | Cash Out Fee $0.60"
        let tail = &clean["cashed out the hand for ".len()..];
        let (amt_part, fee_part) = match tail.split_once('|') {
            Some((a, f)) => (a.trim(), Some(f.trim())),
            None => (tail.trim(), None),
        };
        if let Some(amt) = parse_amount(amt_part, hand.unit_scale) {
            let fee = fee_part.and_then(|fp| {
                let f_low = fp.to_ascii_lowercase();
                f_low
                    .find("fee ")
                    .and_then(|i| parse_amount(&fp[i + 4..], hand.unit_scale))
            });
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

fn parse_bounty_line(line: &str, hand: &Hand) -> Option<(u8, Bounty)> {
    // Examples:
    // "Hero wins $12.50 for eliminating Villain and their own bounty increases by $12.50"
    // "Hero wins $50.00 bounty"
    let lower = line.to_ascii_lowercase();
    let wins_idx = lower.find(" wins ")?;
    if !lower.contains(" for eliminating ") && !lower.contains(" bounty") {
        return None;
    }
    let winner_name = line[..wins_idx].trim();
    let winner_seat = hand.player_seat_by_name(winner_name)?;
    let amt_tok = line[wins_idx + 6..].split_whitespace().next()?;
    let (amt, cur, scale) = parse_money_with_currency(amt_tok, &hand.currency)?;

    let eliminated_seat = lower.find(" for eliminating ").and_then(|pos| {
        let after = &line[pos + " for eliminating ".len()..];
        let elim_name = after.split(" and their ").next().unwrap_or(after).trim();
        hand.player_seat_by_name(elim_name)
    });

    let kind = if lower.contains("mystery") {
        BountyKind::Mystery
    } else if lower.contains("increases by") {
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

fn parse_tournament_summary(
    chunk: &str,
    start_line: usize,
    end_line: usize,
    source_name: Option<&str>,
    _report: &mut ParseReport,
) -> Option<TournamentSummary> {
    let mut lines = chunk.lines();
    let header = lines.next()?.trim();
    let after_hash = header.strip_prefix("PokerStars Tournament #")?;
    let (tid, name_rest) = after_hash.split_once(',')?;
    let name = name_rest.trim().to_string();

    let mut variant = TournamentVariant::Freezeout;
    let name_lower = name.to_ascii_lowercase();
    if name_lower.contains("mystery") {
        variant = TournamentVariant::MysteryBounty;
    } else if name_lower.contains("bounty") || name_lower.contains("pko") {
        variant = TournamentVariant::Pko;
    } else if name_lower.contains("spin") {
        variant = TournamentVariant::Spin;
    }

    let mut currency = "USD".to_string();
    let mut buyin = AmountUnits::ZERO;
    let mut bounty_buyin = AmountUnits::ZERO;
    let mut rake = AmountUnits::ZERO;
    let mut total_entrants = None;
    let mut total_prize_pool = None;
    let mut regular_prize_pool = None;
    let mut bounty_prize_pool = None;
    let mut started_at = None;
    let mut finished_at = None;
    let mut hero_name = None;
    let mut finish_pos = None;
    let mut payout_total = AmountUnits::ZERO;
    let mut bounty_total = AmountUnits::ZERO;
    let mut reentries = 0u16;
    let mut explicit_entries: Vec<TournamentEntry> = Vec::new();
    let mut payout_places = Vec::new();

    for raw in lines {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();

        if let Some(rest) = line.strip_prefix("Buy-In:") {
            let tok = rest.split_whitespace().next().unwrap_or("");
            let parts: Vec<&str> = tok.split('/').collect();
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
            let num = line.split_whitespace().next().unwrap_or("");
            total_entrants = num.replace(',', "").parse::<u32>().ok();
        } else if let Some(rest) = line.strip_prefix("Total Prize Pool:") {
            total_prize_pool = parse_amount(rest.split_whitespace().next().unwrap_or(""), 100);
        } else if let Some(rest) = line.strip_prefix("Regular Prize Pool:") {
            regular_prize_pool = parse_amount(rest.split_whitespace().next().unwrap_or(""), 100);
        } else if let Some(rest) = line.strip_prefix("Bounty Prize Pool:") {
            bounty_prize_pool = parse_amount(rest.split_whitespace().next().unwrap_or(""), 100);
        } else if let Some(rest) = line.strip_prefix("Tournament started ") {
            let primary = rest.split('[').next().unwrap_or(rest).trim();
            started_at = parse_datetime_utc(primary);
        } else if let Some(rest) = line.strip_prefix("Tournament finished ") {
            let primary = rest.split('[').next().unwrap_or(rest).trim();
            finished_at = parse_datetime_utc(primary);
        } else if let Some(rest) = line.strip_prefix("You made ") {
            if let Some(cnt) = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u16>().ok())
            {
                reentries = cnt;
            }
            if let Some(idx) = lower.find("received a total of ") {
                let tok = line[idx + "received a total of ".len()..]
                    .split_whitespace()
                    .next()
                    .unwrap_or("");
                payout_total = parse_amount(tok, 100).unwrap_or(payout_total);
            }
        } else if let Some(rest) = line.strip_prefix("You finished in ") {
            finish_pos = parse_ordinal_u32(rest);
        } else if let Some(rest) = line.strip_prefix("You received a total of ") {
            payout_total = parse_amount(rest.split_whitespace().next().unwrap_or(""), 100)
                .unwrap_or(payout_total);
        } else if lower.starts_with("you won ") && lower.contains("bount") {
            if let Some(idx) = lower.find("total of ") {
                let tok = line[idx + 9..].split_whitespace().next().unwrap_or("");
                bounty_total = parse_amount(tok, 100).unwrap_or(bounty_total);
            }
        } else if line.starts_with("Entry #") {
            // Optional explicit per-bullet line: "Entry #1: finished 84th, payout $0.00, bounties $12.50"
            if let Some((entry_hdr, detail)) = line.split_once(':') {
                let num = entry_hdr["Entry #".len()..]
                    .trim()
                    .parse::<u16>()
                    .unwrap_or(1);
                let mut e_pos = None;
                let mut e_pay = AmountUnits::ZERO;
                let mut e_bounty = AmountUnits::ZERO;
                for seg in detail.split(',') {
                    let s = seg.trim();
                    let sl = s.to_ascii_lowercase();
                    if let Some(r) = sl.strip_prefix("finished ") {
                        e_pos = parse_ordinal_u32(r);
                    } else if let Some(r) = sl.strip_prefix("payout ") {
                        e_pay =
                            parse_amount(&s[s.len() - r.len()..], 100).unwrap_or(AmountUnits::ZERO);
                    } else if let Some(r) = sl.strip_prefix("bounties ") {
                        e_bounty =
                            parse_amount(&s[s.len() - r.len()..], 100).unwrap_or(AmountUnits::ZERO);
                    }
                }
                explicit_entries.push(TournamentEntry {
                    entry_number: num,
                    buyin_units: buyin,
                    rake_units: rake,
                    bounty_buyin_units: bounty_buyin,
                    hero_finish_pos: e_pos,
                    hero_payout_units: e_pay,
                    hero_bounty_won_units: e_bounty,
                    is_reentry: num > 1,
                    entered_at: started_at,
                    busted_at: None,
                });
            }
        } else if line.contains(':') && line.contains("),") && line.contains(" (") {
            // Payout place line e.g. "  1: Hero (Country), $1,250.00 (18.5%)"
            if let Some((rank_str, rest)) = line.split_once(':') {
                if let Ok(rank) = rank_str.trim().parse::<u32>() {
                    let who = rest.split(" (").next().unwrap_or("").trim();
                    if rest.contains("(still playing)")
                        || hero_name.is_none() && finish_pos == Some(rank)
                    {
                        hero_name = Some(who.to_string());
                    }
                    if let Some((_, prize_part)) = rest.split_once("),") {
                        let ptok = prize_part.split_whitespace().next().unwrap_or("");
                        if let Some(amt) = parse_amount(ptok, 100) {
                            payout_places.push((rank, amt));
                        }
                    }
                }
            }
        }
    }

    let entries = if !explicit_entries.is_empty() {
        explicit_entries
    } else {
        let total_bullets = 1u16 + reentries;
        let mut out = Vec::with_capacity(total_bullets as usize);
        for bullet in 1..=total_bullets {
            let is_final = bullet == total_bullets;
            out.push(TournamentEntry {
                entry_number: bullet,
                buyin_units: buyin,
                rake_units: rake,
                bounty_buyin_units: bounty_buyin,
                hero_finish_pos: if is_final { finish_pos } else { None },
                hero_payout_units: if is_final {
                    payout_total
                } else {
                    AmountUnits::ZERO
                },
                hero_bounty_won_units: if is_final {
                    bounty_total
                } else {
                    AmountUnits::ZERO
                },
                is_reentry: bullet > 1,
                entered_at: started_at,
                busted_at: if is_final { finished_at } else { None },
            });
        }
        out
    };

    let combined_prize_pool = match (total_prize_pool, regular_prize_pool, bounty_prize_pool) {
        (Some(tot), _, _) => Some(tot),
        (None, Some(reg), Some(bounty)) => Some(reg + bounty),
        (None, Some(reg), None) => Some(reg),
        (None, None, Some(bounty)) => Some(bounty),
        (None, None, None) => None,
    };

    let bounty_pool_pct = match (total_prize_pool, regular_prize_pool, bounty_prize_pool) {
        (Some(tot), _, Some(bounty)) if tot.is_positive() && bounty.is_positive() => {
            ((bounty.as_i64() * 100) / tot.as_i64()).clamp(0, 100) as u8
        }
        (None, Some(reg), Some(bounty)) if reg.is_positive() && bounty.is_positive() => {
            ((bounty.as_i64() * 100) / (reg.as_i64() + bounty.as_i64())).clamp(0, 100) as u8
        }
        _ if bounty_buyin.is_positive() && buyin.is_positive() => ((bounty_buyin.as_i64() * 100)
            / (buyin.as_i64() + bounty_buyin.as_i64()))
        .clamp(0, 100) as u8,
        _ => 0,
    };

    Some(TournamentSummary {
        room: RoomId::PokerStars,
        room_tournament_id: tid.trim().to_string(),
        name,
        variant,
        currency,
        unit_scale: 100,
        bounty_pool_pct,
        total_entrants,
        total_prize_pool_units: combined_prize_pool,
        bounty_prize_pool_units: bounty_prize_pool,
        started_at,
        finished_at,
        hero_name,
        entries,
        payout_places,
        source_file: source_name.map(ToOwned::to_owned),
        start_line,
        end_line,
        raw_text: chunk.to_string(),
    })
}

fn parse_ordinal_u32(s: &str) -> Option<u32> {
    let digits: String = s
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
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
        || lower == "is connected"
        || lower == "has timed out"
        || lower == "has timed out while disconnected"
        || lower == "has timed out while being disconnected"
        || lower == "finished the tournament"
        || lower.starts_with("finished the tournament in ")
        || lower.starts_with("said,")
        || lower.starts_with("doesn't show")
}

fn is_ignored_system_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains(" joins the table ")
        || lower.contains(" leaves the table")
        || lower.contains(" was removed from the table ")
        || lower.starts_with("time has expired")
        || lower.contains(" will be allowed to play after the button")
        || lower.contains(" chose to run it ")
        || lower.contains(" doesn't want to run it ")
        || lower.starts_with("dealer:")
        || lower.starts_with("button ")
        || lower.contains(" finished the tournament")
}

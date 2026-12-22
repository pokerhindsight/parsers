use std::collections::HashMap;

use crate::model::{
    Action, ActionType, AllInKind, AmountUnits, AnteType, Bounty, BountyKind, GameFormat, GameType,
    Hand, Player, PotAward, RoomId, Street, TournamentVariant,
};
use crate::rooms::{
    detect_currency_and_symbol, diag_warning, extract_bracketed_groups, parse_amount,
    parse_cards_list, parse_datetime_utc, parse_money_with_currency, parse_raise_to,
    parse_summary_pot_line, split_blocks, strip_all_in_suffix,
};
use crate::traits::{HandParser, ParseReport};

/// Offline parser for Winning Poker Network (WPN) / Americas Cardroom (ACR) hand histories.
pub struct WpnAcrParser;

impl HandParser for WpnAcrParser {
    fn room_id(&self) -> RoomId {
        RoomId::WpnAcr
    }

    fn detect(&self, text: &str) -> bool {
        text.lines().any(|l| {
            let t = l.trim_start();
            t.starts_with("Game Hand #")
                || (t.starts_with("Hand #")
                    && !t.contains("PokerStars")
                    && !t.contains("CoinPoker"))
        })
    }

    fn parse_str(&self, input: &str, source_name: Option<&str>) -> ParseReport {
        let mut report = ParseReport::new();
        let blocks = split_blocks(input, |line| {
            line.starts_with("Game Hand #") || line.starts_with("Hand #")
        });

        for (start_line, end_line, chunk) in blocks {
            if let Some(hand) =
                parse_wpn_hand(chunk, start_line, end_line, source_name, &mut report)
            {
                report.hands.push(hand);
            }
        }

        report.files_processed = 1;
        report
    }
}

fn parse_wpn_hand(
    chunk: &str,
    start_line: usize,
    end_line: usize,
    source_name: Option<&str>,
    report: &mut ParseReport,
) -> Option<Hand> {
    let mut lines = chunk.lines().enumerate();
    let (_, header_line) = lines.next()?;

    let mut hand = parse_wpn_header(header_line, start_line, source_name, report)?;
    hand.end_line = end_line;
    hand.raw_text = chunk.to_string();

    let mut street = Street::Preflop;
    let mut in_summary = false;
    let mut seq = 0u32;
    let mut street_committed: HashMap<u8, AmountUnits> = HashMap::new();
    let mut ante_posters: Vec<u8> = Vec::new();
    let mut bb_seat: Option<u8> = None;
    let mut pot_idx_counter = 0u8;

    for (rel_idx, raw_line) in lines {
        let line_no = start_line + rel_idx;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if line.starts_with("Table '") || line.starts_with("Table:") {
            if let Some(open) = line.find('\'') {
                if let Some((tbl, rest)) = line[open + 1..].split_once('\'') {
                    hand.table_name = Some(tbl.to_string());
                    if let Some(max_tok) = rest.trim().split('-').next() {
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
                    "SHOW DOWN" | "SHOWDOWN" => {
                        street = Street::Showdown;
                        in_summary = false;
                    }
                    "SUMMARY" => {
                        street = Street::Summary;
                        in_summary = true;
                    }
                    m if m.contains("FLOP") => {
                        street = Street::Flop;
                        in_summary = false;
                        street_committed.clear();
                        if let Some(group) = extract_bracketed_groups(line).first() {
                            let cards = parse_cards_list(group);
                            if !cards.is_empty() {
                                hand.board.set_run_cards(0, cards);
                            }
                        }
                    }
                    m if m.contains("TURN") => {
                        street = Street::Turn;
                        in_summary = false;
                        street_committed.clear();
                        if let Some(last) = extract_bracketed_groups(line).last() {
                            for c in parse_cards_list(last) {
                                hand.board.append_card(0, c);
                            }
                        }
                    }
                    m if m.contains("RIVER") => {
                        street = Street::River;
                        in_summary = false;
                        street_committed.clear();
                        if let Some(last) = extract_bracketed_groups(line).last() {
                            for c in parse_cards_list(last) {
                                hand.board.append_card(0, c);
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
            } else if line.starts_with("Board ") || line.starts_with("Board:") {
                if let Some(group) = extract_bracketed_groups(line).first() {
                    let cards = parse_cards_list(group);
                    if !cards.is_empty() {
                        hand.board.set_run_cards(0, cards);
                    }
                }
            }
            continue;
        }

        if line.starts_with("Seat ") && !line.contains(" collected ") {
            if let Some(player) = parse_wpn_seat(line, hand.unit_scale) {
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
                    hand.hero_seat = Some(seat);
                    if let Some(p) = hand.player_by_seat_mut(seat) {
                        p.is_hero = true;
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

        if let Some((seat, action_text)) = match_player_flex(line, &hand.players) {
            let (clean, is_all_in) = strip_all_in_suffix(action_text);
            let lower = clean.to_ascii_lowercase();

            if lower.starts_with("collected ") {
                let after = &clean["collected ".len()..];
                let amt_tok = after.split_whitespace().next().unwrap_or("");
                if let Some(amt) = parse_amount(amt_tok, hand.unit_scale) {
                    let label = after
                        .find(" from ")
                        .map(|i| after[i + 6..].trim().to_string())
                        .unwrap_or_else(|| "pot".to_string());
                    let mut act = Action::new(seq, street, seat, ActionType::Collect, amt);
                    act.note = Some(label.clone());
                    hand.actions.push(act);
                    seq += 1;
                    if let Some(existing) = hand.pots.iter_mut().find(|p| p.label == label) {
                        existing.amount_units += amt;
                        if !existing.winners.contains(&seat) {
                            existing.winners.push(seat);
                        }
                    } else {
                        hand.pots.push(PotAward {
                            pot_index: pot_idx_counter,
                            label,
                            amount_units: amt,
                            rake_units: AmountUnits::ZERO,
                            run_index: None,
                            winners: vec![seat],
                        });
                        pot_idx_counter += 1;
                    }
                    continue;
                }
            } else if lower.starts_with("wins ") && lower.contains("bounty") {
                let amt_tok = clean[5..].split_whitespace().next().unwrap_or("");
                if let Some((amt, cur, scale)) = parse_money_with_currency(amt_tok, &hand.currency)
                {
                    let eliminated_seat = lower.find(" for eliminating ").and_then(|pos| {
                        let rest = &clean[pos + " for eliminating ".len()..];
                        hand.player_seat_by_name(rest.split_whitespace().next()?.trim())
                    });
                    hand.tournament_variant = Some(TournamentVariant::Pko);
                    if let Some(p) = hand.player_by_seat_mut(seat) {
                        p.bounty_won_units += amt;
                        if p.bounty_currency.is_none() {
                            p.bounty_currency = Some(cur.clone());
                        }
                        if p.bounty_unit_scale.is_none() {
                            p.bounty_unit_scale = Some(scale);
                        }
                    }
                    hand.bounties.push(Bounty {
                        kind: BountyKind::Progressive,
                        eliminated_seat,
                        winner_seat: seat,
                        amount_units: amt,
                        currency: Some(cur),
                        unit_scale: scale,
                    });
                    continue;
                }
            } else if parse_wpn_action(
                seat,
                clean,
                is_all_in,
                street,
                &mut seq,
                &mut hand,
                &mut street_committed,
                &mut ante_posters,
                &mut bb_seat,
            ) {
                continue;
            }
        }

        if is_ignored_line(line) {
            continue;
        }

        report.diagnostics.push(diag_warning(
            RoomId::WpnAcr,
            source_name,
            Some(&hand.room_hand_id),
            "unrecognized_line",
            format!("Unrecognized WPN/ACR line: {line}"),
            line_no,
            1,
            raw_line,
        ));
    }

    if !ante_posters.is_empty() {
        let mut unique = ante_posters;
        unique.sort_unstable();
        unique.dedup();
        if unique.len() == 1 && Some(unique[0]) == bb_seat {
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

fn parse_wpn_header(
    line: &str,
    start_line: usize,
    source_name: Option<&str>,
    report: &mut ParseReport,
) -> Option<Hand> {
    let hash_pos = line.find('#')?;
    let after_hash = &line[hash_pos + 1..];
    let hand_id = after_hash
        .split([' ', '-', ':'])
        .next()
        .unwrap_or("")
        .trim();
    if hand_id.is_empty() {
        return None;
    }

    let mut hand = Hand::new(RoomId::WpnAcr, hand_id);
    hand.source_file = source_name.map(ToOwned::to_owned);
    hand.start_line = start_line;

    let lower = line.to_ascii_lowercase();
    hand.is_fast_fold = lower.contains("blitz");
    if lower.contains("tournament #") {
        hand.format = GameFormat::Mtt;
        hand.unit_scale = 1;
        hand.currency = "CHP".to_string();
        hand.tournament_variant = Some(if lower.contains("mystery") {
            TournamentVariant::MysteryBounty
        } else if lower.contains("pko") || lower.contains("bounty") || lower.contains("ko") {
            TournamentVariant::Pko
        } else {
            TournamentVariant::Freezeout
        });
        if let Some(pos) = lower.find("tournament #") {
            let tid: String = line[pos + "tournament #".len()..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !tid.is_empty() {
                hand.tournament_id = Some(tid);
            }
        }
    } else {
        hand.format = GameFormat::Cash;
        hand.unit_scale = 100;
        hand.currency = "USD".to_string();
    }

    if lower.contains("omaha") {
        hand.game_type = GameType::Plo4;
    } else {
        hand.game_type = GameType::Nlhe;
    }

    if let Some((_, ts_part)) = line.rsplit_once(" - ") {
        hand.played_at_raw = Some(ts_part.trim().to_string());
        hand.played_at = parse_datetime_utc(ts_part.trim());
    }

    // Find blinds segment containing '/'.
    let mut found_blinds = false;
    for seg in line.split(" - ") {
        let s = seg.trim();
        let candidate = if let Some(open) = s.rfind('(') {
            if let Some(close) = s[open..].find(')') {
                &s[open + 1..open + close]
            } else {
                s
            }
        } else {
            s
        };
        if let Some((sb_raw, bb_raw)) = candidate.split_once('/') {
            if sb_raw.chars().any(|c| c.is_ascii_digit())
                && bb_raw.chars().any(|c| c.is_ascii_digit())
            {
                let (det, _) = detect_currency_and_symbol(sb_raw);
                let (det2, _) = detect_currency_and_symbol(bb_raw);
                if let Some(c) = det.or(det2) {
                    hand.currency = c.to_string();
                }
                let scale = if hand.format == GameFormat::Cash
                    || sb_raw.contains('.')
                    || bb_raw.contains('.')
                {
                    100
                } else {
                    1
                };
                hand.unit_scale = scale;
                if let (Some(sb), Some(bb)) =
                    (parse_amount(sb_raw, scale), parse_amount(bb_raw, scale))
                {
                    hand.sb_units = sb;
                    hand.bb_units = bb;
                    found_blinds = true;
                    break;
                }
            }
        }
    }
    if !found_blinds {
        report.diagnostics.push(diag_warning(
            RoomId::WpnAcr,
            source_name,
            Some(hand_id),
            "unparsed_blinds",
            "Could not parse blinds from WPN/ACR header.",
            start_line,
            1,
            line,
        ));
    }

    Some(hand)
}

fn parse_wpn_seat(line: &str, unit_scale: u32) -> Option<Player> {
    let rest = line.strip_prefix("Seat ")?;
    let (seat_str, after_colon) = rest.split_once(':')?;
    let seat: u8 = seat_str.trim().parse().ok()?;
    let after = after_colon.trim();
    let open = after.rfind('(')?;
    let close = after[open..].find(')')? + open;
    let name = after[..open].trim().to_string();
    let inside = &after[open + 1..close];
    let stack_tok = inside.split_whitespace().next()?;
    let stack = parse_amount(stack_tok, unit_scale)?;
    Some(Player::new(seat, name, stack))
}

#[allow(clippy::too_many_arguments)]
fn parse_wpn_action(
    seat: u8,
    clean: &str,
    is_all_in: bool,
    street: Street,
    seq: &mut u32,
    hand: &mut Hand,
    street_committed: &mut HashMap<u8, AmountUnits>,
    ante_posters: &mut Vec<u8>,
    bb_seat: &mut Option<u8>,
) -> bool {
    let lower = clean.to_ascii_lowercase();

    if let Some(rest) = lower
        .strip_prefix("posts the small blind ")
        .or_else(|| lower.strip_prefix("posts small blind "))
    {
        let raw = &clean[clean.len() - rest.len()..];
        if let Some(amt) = parse_amount(raw, hand.unit_scale) {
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
    } else if let Some(rest) = lower
        .strip_prefix("posts the big blind ")
        .or_else(|| lower.strip_prefix("posts big blind "))
    {
        let raw = &clean[clean.len() - rest.len()..];
        if let Some(amt) = parse_amount(raw, hand.unit_scale) {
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
    } else if let Some(rest) = lower
        .strip_prefix("posts the ante ")
        .or_else(|| lower.strip_prefix("posts ante "))
    {
        let raw = &clean[clean.len() - rest.len()..];
        if let Some(amt) = parse_amount(raw, hand.unit_scale) {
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
    } else if lower.starts_with("mucks") || lower.starts_with("does not show") {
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

fn match_player_flex<'a>(line: &'a str, players: &[Player]) -> Option<(u8, &'a str)> {
    let mut best: Option<(u8, usize)> = None;
    for p in players {
        let name = p.name.as_str();
        if let Some(after) = line.strip_prefix(name) {
            if (after.starts_with(' ') || after.starts_with(": "))
                && best.map(|(_, len)| name.len() > len).unwrap_or(true)
            {
                best = Some((p.seat, name.len()));
            }
        }
    }
    best.map(|(seat, len)| {
        let rest = line[len..].trim_start();
        (seat, rest.strip_prefix(':').unwrap_or(rest).trim_start())
    })
}

fn is_ignored_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains(" sits out")
        || lower.contains(" is sitting out")
        || lower.contains(" waits for big blind")
        || lower.contains(" has returned")
        || lower.contains(" finished the tournament")
}

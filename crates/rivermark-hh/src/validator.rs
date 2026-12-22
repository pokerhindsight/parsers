use std::collections::{BTreeMap, HashMap, HashSet};

use crate::model::{
    ActionType, AmountUnits, DiagnosticSeverity, Hand, Street, ValidationIssue, ValidationStatus,
};
use crate::traits::ParseDiagnostic;

/// Computed theoretical pot slice derived purely from exact player net contributions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComputedPot {
    pub pot_index: u8,
    pub amount_units: AmountUnits,
    pub eligible_seats: Vec<u8>,
}

/// Exact-integer chip-conservation and legality validator for canonical [`Hand`] values.
pub struct HandValidator;

impl HandValidator {
    /// Computes player accounting aggregates, derives missing positions, validates legality and
    /// exact chip conservation, updates `hand.validation_status` / `hand.validation_issues`,
    /// and returns corresponding source-anchored [`ParseDiagnostic`] items.
    pub fn validate_and_finalize(hand: &mut Hand) -> Vec<ParseDiagnostic> {
        let mut issues = Vec::new();
        let mut diagnostics = Vec::new();

        // 1. Metadata checks.
        if hand.room_hand_id.trim().is_empty() {
            push_issue(
                &mut issues,
                &mut diagnostics,
                hand,
                DiagnosticSeverity::Error,
                "missing_hand_id",
                "Hand is missing a room hand ID.".to_string(),
                None,
                None,
                None,
                None,
            );
        }
        if hand.sb_units.is_negative() {
            push_issue(
                &mut issues,
                &mut diagnostics,
                hand,
                DiagnosticSeverity::Error,
                "negative_sb",
                format!("Small blind cannot be negative: {}", hand.sb_units),
                Some(AmountUnits::ZERO),
                Some(hand.sb_units),
                None,
                Some(Street::Preflop),
            );
        }
        if hand.bb_units.is_negative() {
            push_issue(
                &mut issues,
                &mut diagnostics,
                hand,
                DiagnosticSeverity::Error,
                "negative_bb",
                format!("Big blind cannot be negative: {}", hand.bb_units),
                Some(AmountUnits::ZERO),
                Some(hand.bb_units),
                None,
                Some(Street::Preflop),
            );
        }
        if hand.players.is_empty() {
            push_issue(
                &mut issues,
                &mut diagnostics,
                hand,
                DiagnosticSeverity::Error,
                "no_players",
                "Hand contains zero seated players.".to_string(),
                None,
                None,
                None,
                None,
            );
        }

        // 2. Seat uniqueness & index.
        let mut seat_set = HashSet::new();
        for p in &hand.players {
            if !seat_set.insert(p.seat) {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Error,
                    "duplicate_seat",
                    format!("Duplicate seat {} in hand.", p.seat),
                    None,
                    None,
                    Some(p.seat),
                    None,
                );
            }
        }
        if !hand.players.is_empty()
            && !seat_set.contains(&hand.button_seat)
            && hand.button_seat > hand.max_seats
        {
            push_issue(
                &mut issues,
                &mut diagnostics,
                hand,
                DiagnosticSeverity::Warning,
                "invalid_button_seat",
                format!(
                    "Button seat {} exceeds max_seats {}.",
                    hand.button_seat, hand.max_seats
                ),
                None,
                None,
                Some(hand.button_seat),
                None,
            );
        }

        // 3. Reset player accounting before recomputing from actions + cashouts.
        for p in &mut hand.players {
            p.committed_units = AmountUnits::ZERO;
            p.uncalled_returned_units = AmountUnits::ZERO;
            p.collected_units = AmountUnits::ZERO;
            p.cashout_units = AmountUnits::ZERO;
            p.invested_units = AmountUnits::ZERO;
            p.net_won_units = AmountUnits::ZERO;
            p.went_to_showdown = false;
            p.won_showdown = false;
        }

        let mut committed_by_seat: HashMap<u8, AmountUnits> = HashMap::new();
        let mut uncalled_by_seat: HashMap<u8, AmountUnits> = HashMap::new();
        let mut collected_by_seat: HashMap<u8, AmountUnits> = HashMap::new();
        let mut cashout_by_seat: HashMap<u8, AmountUnits> = HashMap::new();
        let mut folded_seats: HashSet<u8> = HashSet::new();
        let mut showed_seats: HashSet<u8> = HashSet::new();
        let mut mucked_seats: HashSet<u8> = HashSet::new();
        let mut showdown_seen = false;
        let mut last_street = Street::Preflop;

        let mut gross_committed = AmountUnits::ZERO;
        let mut total_uncalled = AmountUnits::ZERO;
        let mut total_collected = AmountUnits::ZERO;
        let mut total_cashout_from_actions = AmountUnits::ZERO;

        for action in &hand.actions {
            if !seat_set.contains(&action.seat) {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Error,
                    "unknown_action_seat",
                    format!(
                        "Action seq {} references unknown seat {}.",
                        action.seq, action.seat
                    ),
                    None,
                    None,
                    Some(action.seat),
                    Some(action.street),
                );
                continue;
            }

            if action.street < last_street {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Warning,
                    "street_out_of_order",
                    format!(
                        "Action seq {} on street '{}' follows later street '{}'.",
                        action.seq,
                        action.street.as_str(),
                        last_street.as_str()
                    ),
                    None,
                    None,
                    Some(action.seat),
                    Some(action.street),
                );
            } else {
                last_street = action.street;
            }

            if action.street == Street::Showdown {
                showdown_seen = true;
            }

            if action.amount.is_negative() {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Error,
                    "negative_action_amount",
                    format!(
                        "Action seq {} ({}) has negative amount {}.",
                        action.seq,
                        action.action_type.as_str(),
                        action.amount
                    ),
                    Some(AmountUnits::ZERO),
                    Some(action.amount),
                    Some(action.seat),
                    Some(action.street),
                );
            }

            if folded_seats.contains(&action.seat)
                && matches!(
                    action.action_type,
                    ActionType::Fold
                        | ActionType::Check
                        | ActionType::Call
                        | ActionType::Bet
                        | ActionType::Raise
                        | ActionType::AllIn
                )
            {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Warning,
                    "action_after_fold",
                    format!(
                        "Seat {} performed '{}' after already folding.",
                        action.seat,
                        action.action_type.as_str()
                    ),
                    None,
                    None,
                    Some(action.seat),
                    Some(action.street),
                );
            }

            match action.action_type {
                t if t.is_chip_contribution() => {
                    *committed_by_seat.entry(action.seat).or_default() += action.amount;
                    gross_committed += action.amount;
                }
                ActionType::UncalledReturn => {
                    *uncalled_by_seat.entry(action.seat).or_default() += action.amount;
                    total_uncalled += action.amount;
                }
                ActionType::Collect => {
                    *collected_by_seat.entry(action.seat).or_default() += action.amount;
                    total_collected += action.amount;
                }
                ActionType::Cashout => {
                    *cashout_by_seat.entry(action.seat).or_default() += action.amount;
                    total_cashout_from_actions += action.amount;
                }
                ActionType::Fold => {
                    folded_seats.insert(action.seat);
                }
                ActionType::Show => {
                    showed_seats.insert(action.seat);
                }
                ActionType::Muck => {
                    mucked_seats.insert(action.seat);
                }
                ActionType::Check => {}
                _ => {}
            }
        }

        // Fold in structured cashout records when a parser emits them separately from actions.
        let mut total_cashout_records = AmountUnits::ZERO;
        let mut cashout_record_by_seat: HashMap<u8, AmountUnits> = HashMap::new();
        let mut total_cashout_fees = AmountUnits::ZERO;
        for co in &hand.cashouts {
            if !seat_set.contains(&co.seat) {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Error,
                    "unknown_cashout_seat",
                    format!("Cashout references unknown seat {}.", co.seat),
                    None,
                    None,
                    Some(co.seat),
                    None,
                );
            }
            if co.amount_units.is_negative() {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Error,
                    "negative_cashout",
                    format!("Cashout amount cannot be negative: {}", co.amount_units),
                    Some(AmountUnits::ZERO),
                    Some(co.amount_units),
                    Some(co.seat),
                    None,
                );
            }
            total_cashout_records += co.amount_units;
            *cashout_record_by_seat.entry(co.seat).or_default() += co.amount_units;
            if let Some(fee) = co.fee_units {
                total_cashout_fees += fee;
            }
        }

        let effective_cashout_by_seat = if !cashout_by_seat.is_empty() {
            cashout_by_seat
        } else {
            cashout_record_by_seat
        };
        let total_cashout = if !total_cashout_from_actions.is_zero() {
            total_cashout_from_actions
        } else {
            total_cashout_records
        };
        let has_cashout = !hand.cashouts.is_empty() || !total_cashout.is_zero();

        // Populate finalized player figures.
        let mut sum_player_net = AmountUnits::ZERO;
        let mut deferred_player_issues: Vec<(
            DiagnosticSeverity,
            &'static str,
            String,
            AmountUnits,
            AmountUnits,
            u8,
        )> = Vec::new();
        for p in &mut hand.players {
            let committed = committed_by_seat
                .get(&p.seat)
                .copied()
                .unwrap_or(AmountUnits::ZERO);
            let uncalled = uncalled_by_seat
                .get(&p.seat)
                .copied()
                .unwrap_or(AmountUnits::ZERO);
            let collected = collected_by_seat
                .get(&p.seat)
                .copied()
                .unwrap_or(AmountUnits::ZERO);
            let cashout = effective_cashout_by_seat
                .get(&p.seat)
                .copied()
                .unwrap_or(AmountUnits::ZERO);

            if uncalled > committed {
                deferred_player_issues.push((
                    DiagnosticSeverity::Error,
                    "uncalled_exceeds_committed",
                    format!(
                        "Seat {} received uncalled return {} exceeding committed {}.",
                        p.seat, uncalled, committed
                    ),
                    committed,
                    uncalled,
                    p.seat,
                ));
            }

            if p.starting_stack.is_positive() && committed > p.starting_stack {
                deferred_player_issues.push((
                    DiagnosticSeverity::Warning,
                    "committed_exceeds_stack",
                    format!(
                        "Seat {} committed {} which exceeds starting stack {}.",
                        p.seat, committed, p.starting_stack
                    ),
                    p.starting_stack,
                    committed,
                    p.seat,
                ));
            }

            p.committed_units = committed;
            p.uncalled_returned_units = uncalled;
            p.collected_units = collected;
            p.cashout_units = cashout;
            p.invested_units = committed - uncalled;
            p.net_won_units = collected + cashout + uncalled - committed;
            sum_player_net += p.net_won_units;

            if p.ending_stack.is_none() && p.starting_stack.is_positive() {
                p.ending_stack = Some(p.starting_stack + p.net_won_units);
            }

            let saw_sd = showdown_seen
                && !folded_seats.contains(&p.seat)
                && (showed_seats.contains(&p.seat) || mucked_seats.contains(&p.seat));
            p.went_to_showdown = saw_sd;
            p.won_showdown = saw_sd && collected.is_positive();
        }
        for (sev, code, msg, exp, act, seat) in deferred_player_issues {
            push_issue(
                &mut issues,
                &mut diagnostics,
                hand,
                sev,
                code,
                msg,
                Some(exp),
                Some(act),
                Some(seat),
                None,
            );
        }

        // 4. Exact-integer chip-conservation checks.
        if total_uncalled > gross_committed {
            push_issue(
                &mut issues,
                &mut diagnostics,
                hand,
                DiagnosticSeverity::Error,
                "total_uncalled_exceeds_committed",
                format!(
                    "Total uncalled return {total_uncalled} exceeds gross committed {gross_committed}."
                ),
                Some(gross_committed),
                Some(total_uncalled),
                None,
                None,
            );
        }

        let net_pot_contributed = gross_committed - total_uncalled;
        if hand.total_pot_units.is_zero() && net_pot_contributed.is_positive() {
            hand.total_pot_units = net_pot_contributed;
        }

        if hand.total_pot_units.is_positive() && hand.total_pot_units != net_pot_contributed {
            push_issue(
                &mut issues,
                &mut diagnostics,
                hand,
                DiagnosticSeverity::Error,
                "pot_total_mismatch",
                format!(
                    "Reported total pot {} does not equal exact net contributions {}.",
                    hand.total_pot_units, net_pot_contributed
                ),
                Some(net_pot_contributed),
                Some(hand.total_pot_units),
                None,
                Some(Street::Summary),
            );
        }

        let house_take = hand.rake_units + hand.jackpot_units;
        if house_take.is_negative() {
            push_issue(
                &mut issues,
                &mut diagnostics,
                hand,
                DiagnosticSeverity::Error,
                "negative_rake",
                format!("Combined rake + jackpot cannot be negative: {house_take}"),
                Some(AmountUnits::ZERO),
                Some(house_take),
                None,
                Some(Street::Summary),
            );
        }

        if !has_cashout {
            let expected_payout = net_pot_contributed - house_take;
            if total_collected != expected_payout {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Error,
                    "chip_conservation_mismatch",
                    format!(
                        "Chip conservation violated: net_pot({net_pot_contributed}) - rake({}+{}) = {expected_payout}, but collected = {total_collected}.",
                        hand.rake_units, hand.jackpot_units
                    ),
                    Some(expected_payout),
                    Some(total_collected),
                    None,
                    Some(Street::Summary),
                );
            }

            if sum_player_net + house_take != AmountUnits::ZERO {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Error,
                    "zero_sum_violation",
                    format!(
                        "Zero-sum invariant violated: sum(player_net)={sum_player_net} + house_take={house_take} != 0."
                    ),
                    Some(AmountUnits::ZERO),
                    Some(sum_player_net + house_take),
                    None,
                    Some(Street::Summary),
                );
            }
        } else {
            // EV Cashout: pot formation must still conserve chips exactly; the room insurance
            // absorbs the variance delta between equity cashout and the realized runout share.
            let max_collectable = net_pot_contributed - house_take;
            if total_collected > max_collectable {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Error,
                    "cashout_collected_overflow",
                    format!(
                        "Collected {total_collected} exceeds pot minus rake/jackpot {max_collectable}."
                    ),
                    Some(max_collectable),
                    Some(total_collected),
                    None,
                    Some(Street::Summary),
                );
            }
            let house_insurance_delta = net_pot_contributed
                - (total_collected + total_cashout + total_cashout_fees + house_take);
            if !house_insurance_delta.is_zero() {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Info,
                    "ev_cashout_variance_delta",
                    format!(
                        "EV Cashout house insurance delta = {house_insurance_delta} units (net_pot={net_pot_contributed}, collected={total_collected}, cashout={total_cashout}, fees={total_cashout_fees}, rake+jackpot={house_take})."
                    ),
                    None,
                    Some(house_insurance_delta),
                    None,
                    Some(Street::Summary),
                );
            }
        }

        // 5. Check PotAward consistency when present.
        if !hand.pots.is_empty() && !has_cashout {
            let pot_award_sum: AmountUnits = hand.pots.iter().map(|p| p.amount_units).sum();
            let pot_rake_sum: AmountUnits = hand.pots.iter().map(|p| p.rake_units).sum();
            if pot_award_sum != total_collected && pot_award_sum != net_pot_contributed {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Warning,
                    "pot_awards_sum_mismatch",
                    format!(
                        "Pot award entries sum to {pot_award_sum}, which matches neither collected ({total_collected}) nor total pot ({net_pot_contributed})."
                    ),
                    Some(total_collected),
                    Some(pot_award_sum),
                    None,
                    Some(Street::Summary),
                );
            }
            if pot_rake_sum.is_positive()
                && hand.rake_units.is_positive()
                && pot_rake_sum > hand.rake_units
            {
                push_issue(
                    &mut issues,
                    &mut diagnostics,
                    hand,
                    DiagnosticSeverity::Warning,
                    "pot_rake_exceeds_total_rake",
                    format!(
                        "Sum of per-pot rakes ({pot_rake_sum}) exceeds reported total rake ({}).",
                        hand.rake_units
                    ),
                    Some(hand.rake_units),
                    Some(pot_rake_sum),
                    None,
                    Some(Street::Summary),
                );
            }
        }

        // 6. Compute positions if missing.
        if hand.players.iter().any(|p| p.position.is_none()) {
            hand.compute_positions();
        }

        // 7. Derive validation status (preserving any existing warnings attached by the parser).
        let mut status = hand.validation_status;
        hand.validation_issues.extend(issues);
        for issue in &hand.validation_issues {
            match issue.severity {
                DiagnosticSeverity::Error => status = ValidationStatus::Invalid,
                DiagnosticSeverity::Warning if status == ValidationStatus::Valid => {
                    status = ValidationStatus::ValidWithWarnings;
                }
                _ => {}
            }
        }
        hand.validation_status = status;

        diagnostics
    }

    /// Computes exact main + side pot slices from exact live contributions minus uncalled returns,
    /// pooling dead money (`PostAnte`, `PostBbAnte`, and dead portion of `PostDeadBlind`) into the
    /// main pot and coalescing adjacent slices with identical eligible seats.
    ///
    /// Useful for verifying side-pot eligibility and downstream multiway All-in Adjusted EV.
    pub fn compute_side_pots(hand: &Hand) -> Vec<ComputedPot> {
        let folded: HashSet<u8> = hand
            .actions
            .iter()
            .filter(|a| a.action_type == ActionType::Fold)
            .map(|a| a.seat)
            .collect();

        let mut dead_money = AmountUnits::ZERO;
        let mut live_by_seat: HashMap<u8, AmountUnits> = HashMap::new();
        let mut uncalled_by_seat: HashMap<u8, AmountUnits> = HashMap::new();

        if hand.actions.is_empty() {
            for p in &hand.players {
                let invested = if !p.invested_units.is_zero() {
                    p.invested_units
                } else {
                    p.committed_units - p.uncalled_returned_units
                };
                if invested.is_positive() {
                    *live_by_seat.entry(p.seat).or_default() += invested;
                }
            }
        } else {
            for action in &hand.actions {
                match action.action_type {
                    ActionType::PostAnte | ActionType::PostBbAnte => {
                        dead_money += action.amount;
                    }
                    ActionType::PostDeadBlind => {
                        let live_bb = hand.bb_units.min(action.amount).max(AmountUnits::ZERO);
                        let dead = action.amount - live_bb;
                        dead_money += dead;
                        if live_bb.is_positive() {
                            *live_by_seat.entry(action.seat).or_default() += live_bb;
                        }
                    }
                    ActionType::PostSb
                    | ActionType::PostBb
                    | ActionType::PostStraddle
                    | ActionType::Call
                    | ActionType::Bet
                    | ActionType::Raise
                    | ActionType::AllIn => {
                        if action.amount.is_positive() {
                            *live_by_seat.entry(action.seat).or_default() += action.amount;
                        }
                    }
                    ActionType::UncalledReturn => {
                        *uncalled_by_seat.entry(action.seat).or_default() += action.amount;
                    }
                    _ => {}
                }
            }
        }

        let mut player_live: Vec<(u8, AmountUnits, bool)> = Vec::new();
        let mut levels: BTreeMap<AmountUnits, ()> = BTreeMap::new();
        for p in &hand.players {
            let gross_live = live_by_seat
                .get(&p.seat)
                .copied()
                .unwrap_or(AmountUnits::ZERO);
            let uncalled = uncalled_by_seat
                .get(&p.seat)
                .copied()
                .unwrap_or(AmountUnits::ZERO);
            let net_live = (gross_live - uncalled).max(AmountUnits::ZERO);
            if net_live.is_positive() {
                levels.insert(net_live, ());
                player_live.push((p.seat, net_live, !folded.contains(&p.seat)));
            }
        }

        let mut pots: Vec<ComputedPot> = Vec::new();
        let mut prev_level = AmountUnits::ZERO;

        for level in levels.into_keys() {
            let slice = level - prev_level;
            if !slice.is_positive() {
                continue;
            }
            let mut amount = AmountUnits::ZERO;
            let mut eligible = Vec::new();
            for &(seat, live_amt, is_live) in &player_live {
                if live_amt >= level {
                    amount += slice;
                    if is_live {
                        eligible.push(seat);
                    }
                }
            }
            eligible.sort_unstable();
            if amount.is_positive() {
                if let Some(prev) = pots.last_mut() {
                    if prev.eligible_seats == eligible {
                        prev.amount_units += amount;
                        prev_level = level;
                        continue;
                    }
                }
                let idx = pots.len() as u8;
                pots.push(ComputedPot {
                    pot_index: idx,
                    amount_units: amount,
                    eligible_seats: eligible,
                });
            }
            prev_level = level;
        }

        if dead_money.is_positive() {
            if let Some(main_pot) = pots.first_mut() {
                main_pot.amount_units += dead_money;
            } else {
                let mut eligible: Vec<u8> = hand
                    .players
                    .iter()
                    .filter(|p| !folded.contains(&p.seat) && !p.is_sitting_out)
                    .map(|p| p.seat)
                    .collect();
                eligible.sort_unstable();
                pots.push(ComputedPot {
                    pot_index: 0,
                    amount_units: dead_money,
                    eligible_seats: eligible,
                });
            }
        }

        pots
    }
}

#[allow(clippy::too_many_arguments)]
fn push_issue(
    issues: &mut Vec<ValidationIssue>,
    diagnostics: &mut Vec<ParseDiagnostic>,
    hand: &Hand,
    severity: DiagnosticSeverity,
    code: &str,
    message: String,
    expected: Option<AmountUnits>,
    actual: Option<AmountUnits>,
    seat: Option<u8>,
    street: Option<Street>,
) {
    issues.push(ValidationIssue {
        code: code.to_string(),
        severity,
        message: message.clone(),
        expected,
        actual,
        seat,
        street,
    });
    let diag = ParseDiagnostic::new(severity, code, message, hand.start_line.max(1), 1)
        .with_source(hand.source_file.as_deref())
        .with_room(hand.room)
        .with_hand_id(hand.room_hand_id.clone());
    diagnostics.push(diag);
}

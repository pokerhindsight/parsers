use std::io::{Cursor, Write};
use std::path::PathBuf;

use pokerhindsight_hh::{
    compute_hand_fingerprint, fingerprint_to_hex, ohh, phh, ActionType, AmountUnits, AnteType,
    BountyKind, DiagnosticSeverity, GameFormat, HandValidator, ParserRegistry, RoomId,
    TournamentVariant, ValidationStatus,
};

fn fixture_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures")
        .join(rel)
}

#[test]
fn amount_units_exact_decimal_parsing() {
    assert_eq!(
        AmountUnits::from_decimal_str("$12.34".trim_start_matches('$'), 100),
        Some(AmountUnits(1234))
    );
    assert_eq!(
        AmountUnits::from_decimal_str("1,500", 1),
        Some(AmountUnits(1500))
    );
    assert_eq!(
        AmountUnits::from_decimal_str("-0.50", 100),
        Some(AmountUnits(-50))
    );
    assert_eq!(
        AmountUnits::from_decimal_str("100.5", 100),
        Some(AmountUnits(10050))
    );
    assert_eq!(
        AmountUnits::from_decimal_str("0.005", 1000),
        Some(AmountUnits(5))
    );
    // Refuse silent rounding when precision exceeds unit_scale.
    assert_eq!(AmountUnits::from_decimal_str("1.234", 100), None);
    assert_eq!(AmountUnits(1234).to_decimal_string(100), "12.34");
    assert_eq!(AmountUnits(-50).to_decimal_string(100), "-0.50");
    assert_eq!(AmountUnits(1500).to_decimal_string(1), "1500");
}

#[test]
fn pokerstars_cash_zoom_rit_and_cashout() {
    let reg = ParserRegistry::with_defaults();
    let report = reg
        .parse_path(&fixture_path("pokerstars/cash_6max_nl100_rit_cashout.txt"))
        .expect("parse fixture");

    assert_eq!(report.hands.len(), 2);
    assert_eq!(
        report.hands_invalid, 0,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(
        report.hands_with_warnings, 0,
        "diagnostics: {:?}",
        report.diagnostics
    );

    // Hand 1: Zoom Run-It-Twice.
    let rit = &report.hands[0];
    assert_eq!(rit.room, RoomId::PokerStars);
    assert!(!rit.is_anonymous_room);
    assert!(rit.is_fast_fold);
    assert_eq!(rit.format, GameFormat::Cash);
    assert_eq!(rit.currency, "USD");
    assert_eq!(rit.unit_scale, 100);
    assert_eq!(rit.sb_units, AmountUnits(50));
    assert_eq!(rit.bb_units, AmountUnits(100));
    assert_eq!(rit.total_pot_units, AmountUnits(20050));
    assert_eq!(rit.rake_units, AmountUnits(250));
    assert_eq!(rit.board.run_count(), 2);
    assert!(rit.board.is_run_it_multiple());
    assert_eq!(rit.board.get_run(0).unwrap().len(), 5);
    assert_eq!(rit.board.get_run(1).unwrap().len(), 5);
    assert_eq!(rit.hero_net_won_units(), Some(AmountUnits(-100))); // put in $100, got $99
    assert_eq!(
        rit.hand_fingerprint,
        compute_hand_fingerprint(RoomId::PokerStars, "254001001001")
    );
    assert_eq!(
        rit.hand_fingerprint_hex(),
        fingerprint_to_hex(&rit.hand_fingerprint)
    );
    assert_eq!(rit.validation_status, ValidationStatus::Valid);

    // Hand 2: EV Cashout.
    let co = &report.hands[1];
    assert!(!co.is_fast_fold);
    assert_eq!(co.total_pot_units, AmountUnits(20050));
    assert_eq!(co.rake_units, AmountUnits(250));
    assert_eq!(co.cashouts.len(), 1);
    assert_eq!(co.cashouts[0].amount_units, AmountUnits(4000));
    assert_eq!(co.cashouts[0].fee_units, Some(AmountUnits(40)));
    assert_eq!(co.validation_status, ValidationStatus::Valid);
}

#[test]
fn pokerstars_mtt_pko_bba_sidepot() {
    let reg = ParserRegistry::with_defaults();
    let report = reg
        .parse_path(&fixture_path("pokerstars/mtt_pko_bba_sidepot.txt"))
        .expect("parse fixture");

    assert_eq!(report.hands.len(), 1);
    assert_eq!(
        report.hands_invalid, 0,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(
        report.hands_with_warnings, 0,
        "diagnostics: {:?}",
        report.diagnostics
    );

    let h = &report.hands[0];
    assert_eq!(h.format, GameFormat::Mtt);
    assert_eq!(h.tournament_id.as_deref(), Some("3781234567"));
    assert_eq!(h.tournament_variant, Some(TournamentVariant::Pko));
    assert_eq!(h.tournament_buyin_units, AmountUnits(2500));
    assert_eq!(h.tournament_bounty_units, AmountUnits(2500));
    assert_eq!(h.tournament_rake_units, AmountUnits(500));
    assert_eq!(h.ante_type, AnteType::Bba);
    assert_eq!(h.ante_units, AmountUnits(1000));
    assert!(h
        .actions
        .iter()
        .any(|a| a.action_type == ActionType::PostBbAnte && a.amount == AmountUnits(1000)));
    assert_eq!(h.total_pot_units, AmountUnits(61000));
    assert_eq!(h.bounties.len(), 1);
    assert_eq!(h.bounties[0].kind, BountyKind::Progressive);
    assert_eq!(h.bounties[0].amount_units, AmountUnits(1125));
    assert_eq!(h.hero().unwrap().bounty_won_units, AmountUnits(1125));
    assert_eq!(h.hero().unwrap().bounty_unit_scale, Some(100));

    let pots = HandValidator::compute_side_pots(h);
    let pot_sum: AmountUnits = pots.iter().map(|p| p.amount_units).sum();
    assert_eq!(pot_sum, AmountUnits(61000));
    assert_eq!(pots[0].eligible_seats, vec![1, 2, 3]);
    assert_eq!(pots[1].eligible_seats, vec![2, 3]);
}

#[test]
fn pokerstars_mtt_walk_uncalled_and_split_pot() {
    let reg = ParserRegistry::with_defaults();
    let report = reg
        .parse_path(&fixture_path("pokerstars/mtt_walk_uncalled_splitpot.txt"))
        .expect("parse fixture");

    assert_eq!(report.hands.len(), 3);
    assert_eq!(
        report.hands_invalid, 0,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(
        report.hands_with_warnings, 0,
        "diagnostics: {:?}",
        report.diagnostics
    );

    // Walk.
    let walk = &report.hands[0];
    assert!(walk.is_walk());
    assert_eq!(walk.hero_net_won_units(), Some(AmountUnits(600)));

    // Uncalled bet return on river.
    let uncalled = &report.hands[1];
    assert_eq!(uncalled.ante_type, AnteType::Classic);
    assert_eq!(
        uncalled.hero().unwrap().uncalled_returned_units,
        AmountUnits(3500)
    );
    assert_eq!(uncalled.total_pot_units, AmountUnits(10800));
    assert_eq!(uncalled.hero_net_won_units(), Some(AmountUnits(6100)));

    // Split pot.
    let split = &report.hands[2];
    assert_eq!(split.total_pot_units, AmountUnits(5600));
    assert_eq!(split.pots[0].winners.len(), 2);
    assert_eq!(split.hero_net_won_units(), Some(AmountUnits(450)));
}

#[test]
fn pokerstars_multibullet_tournament_summary() {
    let reg = ParserRegistry::with_defaults();
    let report = reg
        .parse_path(&fixture_path(
            "pokerstars/mtt_tournament_summary_reentry.txt",
        ))
        .expect("parse summary");

    assert_eq!(report.tournament_summaries.len(), 1);
    let s = &report.tournament_summaries[0];
    assert_eq!(s.room, RoomId::PokerStars);
    assert_eq!(s.room_tournament_id, "3781234567");
    assert_eq!(s.variant, TournamentVariant::Pko);
    assert_eq!(s.total_entrants, Some(214));
    assert_eq!(s.bullet_count(), 3);
    assert_eq!(s.total_invested_units(), AmountUnits(16500)); // 3 * ($25 + $25 + $5)
    assert_eq!(s.total_payout_units(), AmountUnits(34210));
    assert_eq!(s.total_bounty_won_units(), AmountUnits(11250));
    assert_eq!(s.net_profit_units(), AmountUnits(28960));
    assert_eq!(s.entries[2].hero_finish_pos, Some(6));
}

#[test]
fn ggpoker_cash_rush_straddle_rit_cashout_and_mystery_bounty() {
    let reg = ParserRegistry::with_defaults();
    let cash = reg
        .parse_path(&fixture_path("ggpoker/pokercraft_cash_rush_straddle.txt"))
        .expect("parse gg cash");

    assert_eq!(cash.hands.len(), 2);
    assert_eq!(cash.hands_invalid, 0, "diagnostics: {:?}", cash.diagnostics);
    assert_eq!(
        cash.hands_with_warnings, 0,
        "diagnostics: {:?}",
        cash.diagnostics
    );

    let rush = &cash.hands[0];
    assert_eq!(rush.room, RoomId::GgPoker);
    assert!(rush.is_anonymous_room);
    assert!(rush.is_fast_fold);
    assert_eq!(rush.straddles.len(), 1);
    assert_eq!(rush.straddles[0].amount_units, AmountUnits(200));
    assert_eq!(rush.jackpot_units, AmountUnits(25));
    assert_eq!(rush.rake_units, AmountUnits(150));
    assert_eq!(rush.total_pot_units, AmountUnits(6350));

    let rit_co = &cash.hands[1];
    assert!(rit_co.is_anonymous_room);
    assert_eq!(rit_co.board.run_count(), 2);
    assert_eq!(rit_co.cashouts.len(), 1);
    assert_eq!(rit_co.cashouts[0].amount_units, AmountUnits(12000));
    assert_eq!(rit_co.cashouts[0].fee_units, Some(AmountUnits(120)));

    let mtt = reg
        .parse_path(&fixture_path("ggpoker/pokercraft_mtt_bounty_mystery.txt"))
        .expect("parse gg mtt");
    assert_eq!(mtt.hands.len(), 1);
    assert_eq!(mtt.hands_invalid, 0, "diagnostics: {:?}", mtt.diagnostics);
    let mh = &mtt.hands[0];
    assert!(mh.is_anonymous_room);
    assert_eq!(
        mh.tournament_variant,
        Some(TournamentVariant::MysteryBounty)
    );
    assert_eq!(mh.ante_type, AnteType::Bba);
    assert_eq!(mh.bounties.len(), 1);
    assert_eq!(mh.bounties[0].kind, BountyKind::Mystery);
    assert_eq!(mh.bounties[0].amount_units, AmountUnits(100000));

    let sum = reg
        .parse_path(&fixture_path("ggpoker/pokercraft_summary.txt"))
        .expect("parse gg summary");
    assert_eq!(sum.tournament_summaries.len(), 1);
    let s = &sum.tournament_summaries[0];
    assert_eq!(s.room, RoomId::GgPoker);
    assert_eq!(s.variant, TournamentVariant::MysteryBounty);
    assert_eq!(s.bullet_count(), 2);
    assert_eq!(s.total_invested_units(), AmountUnits(42000));
    assert_eq!(s.total_payout_units(), AmountUnits(68500));
    assert_eq!(s.total_bounty_won_units(), AmountUnits(125000));
}

#[test]
fn ggpoker_zip_bundle_with_bom_and_crlf() {
    let reg = ParserRegistry::with_defaults();
    let report = reg
        .parse_path(&fixture_path("ggpoker/pokercraft_export_bundle.zip"))
        .expect("parse zip bundle");

    assert_eq!(report.files_processed, 3);
    assert_eq!(report.hands.len(), 3);
    assert_eq!(report.tournament_summaries.len(), 1);
    assert_eq!(
        report.hands_invalid, 0,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert!(report.hands.iter().all(|h| h.is_anonymous_room));
}

#[test]
fn partial_warning_resilience_and_conservation_failure_detection() {
    let reg = ParserRegistry::with_defaults();

    // Hand 1 has an unknown garbage line (warning, hand still valid_with_warnings).
    // Hand 2 has a tampered pot collection mismatch (invalid).
    // Hand 3 is clean (valid).
    let input = "\
PokerStars Hand #1001: Hold'em No Limit ($0.50/$1.00 USD) - 2026/12/20 10:00:00 ET
Table 'Test' 6-max Seat #1 is the button
Seat 1: A ($50.00 in chips)
Seat 2: B ($50.00 in chips)
A: posts small blind $0.50
B: posts big blind $1.00
*** HOLE CARDS ***
SOMETHING WEIRD HAPPENED ON THIS LINE
A: folds
Uncalled bet ($0.50) returned to B
B collected $1.00 from pot
*** SUMMARY ***
Total pot $1.00 | Rake $0.00

PokerStars Hand #1002: Hold'em No Limit ($0.50/$1.00 USD) - 2026/12/20 10:01:00 ET
Table 'Test' 6-max Seat #1 is the button
Seat 1: A ($50.00 in chips)
Seat 2: B ($50.00 in chips)
A: posts small blind $0.50
B: posts big blind $1.00
*** HOLE CARDS ***
A: calls $0.50
B: checks
*** FLOP *** [As Kd 2c]
B: checks
A: bets $1.00
B: folds
Uncalled bet ($1.00) returned to A
A collected $1.50 from pot
*** SUMMARY ***
Total pot $2.00 | Rake $0.00

PokerStars Hand #1003: Hold'em No Limit ($0.50/$1.00 USD) - 2026/12/20 10:02:00 ET
Table 'Test' 6-max Seat #1 is the button
Seat 1: A ($50.00 in chips)
Seat 2: B ($50.00 in chips)
A: posts small blind $0.50
B: posts big blind $1.00
*** HOLE CARDS ***
A: folds
Uncalled bet ($0.50) returned to B
B collected $1.00 from pot
*** SUMMARY ***
Total pot $1.00 | Rake $0.00
";

    let report = reg.parse_str(input, Some("resilience.txt"));
    assert_eq!(report.hands.len(), 3);
    assert_eq!(
        report.hands[0].validation_status,
        ValidationStatus::ValidWithWarnings
    );
    assert_eq!(report.hands[1].validation_status, ValidationStatus::Invalid);
    assert_eq!(report.hands[2].validation_status, ValidationStatus::Valid);

    let warn = report
        .diagnostics
        .iter()
        .find(|d| d.code == "unrecognized_line")
        .expect("warning diagnostic");
    assert_eq!(warn.severity, DiagnosticSeverity::Warning);
    assert_eq!(warn.line, 8);
    assert_eq!(warn.column, 1);
    assert!(warn
        .raw_snippet
        .as_deref()
        .unwrap()
        .contains("SOMETHING WEIRD"));
}

#[test]
fn ohh_and_phh_lossless_round_trips() {
    let reg = ParserRegistry::with_defaults();
    let files = [
        "pokerstars/cash_6max_nl100_rit_cashout.txt",
        "pokerstars/mtt_pko_bba_sidepot.txt",
        "pokerstars/mtt_walk_uncalled_splitpot.txt",
        "ggpoker/pokercraft_cash_rush_straddle.txt",
        "ggpoker/pokercraft_mtt_bounty_mystery.txt",
    ];

    for rel in files {
        let report = reg.parse_path(&fixture_path(rel)).expect("parse");
        for hand in &report.hands {
            // OHH v1.4 JSON round-trip.
            let ohh_json = ohh::to_ohh_json(hand).expect("to ohh");
            let from_ohh = ohh::from_ohh_json(&ohh_json).expect("from ohh");
            assert_eq!(from_ohh.hand_fingerprint, hand.hand_fingerprint);
            assert_eq!(from_ohh.sb_units, hand.sb_units);
            assert_eq!(from_ohh.bb_units, hand.bb_units);
            assert_eq!(from_ohh.ante_type, hand.ante_type);
            assert_eq!(from_ohh.board, hand.board);
            assert_eq!(from_ohh.total_pot_units, hand.total_pot_units);
            assert_eq!(from_ohh.rake_units, hand.rake_units);
            assert_eq!(from_ohh.jackpot_units, hand.jackpot_units);
            assert_eq!(from_ohh.is_anonymous_room, hand.is_anonymous_room);
            assert_eq!(from_ohh.cashouts.len(), hand.cashouts.len());
            assert_eq!(from_ohh.bounties, hand.bounties);
            assert_eq!(from_ohh.actions.len(), hand.actions.len());
            assert_eq!(from_ohh.validation_status, hand.validation_status);
            for (orig_p, rt_p) in hand.players.iter().zip(from_ohh.players.iter()) {
                assert_eq!(rt_p.net_won_units, orig_p.net_won_units);
                assert_eq!(rt_p.committed_units, orig_p.committed_units);
                assert_eq!(rt_p.bounty_won_units, orig_p.bounty_won_units);
            }

            // PHH TOML round-trip.
            let phh_toml = phh::to_phh_toml(hand).expect("to phh");
            let from_phh = phh::from_phh_toml(&phh_toml).expect("from phh");
            assert_eq!(from_phh.hand_fingerprint, hand.hand_fingerprint);
            assert_eq!(from_phh.sb_units, hand.sb_units);
            assert_eq!(from_phh.bb_units, hand.bb_units);
            assert_eq!(from_phh.ante_type, hand.ante_type);
            assert_eq!(from_phh.board, hand.board);
            assert_eq!(from_phh.total_pot_units, hand.total_pot_units);
            assert_eq!(from_phh.rake_units, hand.rake_units);
            assert_eq!(from_phh.jackpot_units, hand.jackpot_units);
            assert_eq!(from_phh.is_anonymous_room, hand.is_anonymous_room);
            assert_eq!(from_phh.bounties, hand.bounties);
            assert_eq!(from_phh.actions.len(), hand.actions.len());
            assert_eq!(from_phh.validation_status, hand.validation_status);
            for (orig_p, rt_p) in hand.players.iter().zip(from_phh.players.iter()) {
                assert_eq!(rt_p.net_won_units, orig_p.net_won_units);
                assert_eq!(rt_p.committed_units, orig_p.committed_units);
            }
        }
    }
}

#[test]
fn bare_external_phh_toml_parses() {
    let bare = r#"
variant = "NT"
ante_trimming_status = false
antes = [0.0, 0.0]
blinds_or_straddles = [50.0, 100.0]
min_bet = 100.0
starting_stacks = [10000.0, 10000.0]
actions = [
  "d dh p1 AsKh",
  "d dh p2 QdQc",
  "p1 cbr 300",
  "p2 f"
]
players = ["Alice", "Bob"]
venue = "PokerStars"
hand = "ext-phh-1"
"#;
    let hand = phh::from_phh_toml(bare).expect("parse bare PHH");
    assert_eq!(hand.room, RoomId::PokerStars);
    assert_eq!(hand.room_hand_id, "ext-phh-1");
    assert_eq!(hand.players.len(), 2);
    assert_eq!(hand.players[0].hole_cards.as_ref().unwrap().len(), 2);
    assert!(hand
        .actions
        .iter()
        .any(|a| a.action_type == ActionType::Raise));
}

#[test]
fn zip_rejects_path_traversal() {
    let mut buf = Vec::new();
    {
        let mut writer = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        writer.start_file("../evil.txt", opts).expect("start file");
        writer.write_all(b"boom").expect("write");
        writer.finish().expect("finish");
    }
    let reg = ParserRegistry::with_defaults();
    let err = reg.parse_zip_bytes(&buf, Some("bad.zip")).unwrap_err();
    assert!(err.to_string().contains("unsafe zip entry path"));
}

#[test]
fn side_pots_pool_dead_antes_into_main_pot() {
    let reg = ParserRegistry::with_defaults();

    // PokerStars PKO BBA: Shorty 10k, MidStack 25k, Hero 25k + 1000 BBA dead money.
    let ps = reg
        .parse_path(&fixture_path("pokerstars/mtt_pko_bba_sidepot.txt"))
        .expect("parse ps pko");
    let ps_pots = HandValidator::compute_side_pots(&ps.hands[0]);
    assert_eq!(ps_pots.len(), 2, "unexpected slices: {:?}", ps_pots);
    assert_eq!(ps_pots[0].amount_units, AmountUnits(31000));
    assert_eq!(ps_pots[0].eligible_seats, vec![1, 2, 3]);
    assert_eq!(ps_pots[1].amount_units, AmountUnits(30000));
    assert_eq!(ps_pots[1].eligible_seats, vec![2, 3]);

    // GGPoker Mystery Bounty BBA: 18k + 18k + 1k SB folded + 2k BBA = single 39k pot eligible [1, 3].
    let gg = reg
        .parse_path(&fixture_path("ggpoker/pokercraft_mtt_bounty_mystery.txt"))
        .expect("parse gg mtt");
    let gg_pots = HandValidator::compute_side_pots(&gg.hands[0]);
    assert_eq!(gg_pots.len(), 1, "unexpected slices: {:?}", gg_pots);
    assert_eq!(gg_pots[0].amount_units, AmountUnits(39000));
    assert_eq!(gg_pots[0].eligible_seats, vec![1, 3]);

    // WPN/ACR classic ante: 4 * 200 dead antes pooled with live chips -> single 32k pot eligible [1, 3].
    let wpn = reg
        .parse_path(&fixture_path("wpn_acr/mtt_pko_sidepot.txt"))
        .expect("parse wpn mtt");
    let wpn_pots = HandValidator::compute_side_pots(&wpn.hands[0]);
    assert_eq!(wpn_pots.len(), 1, "unexpected slices: {:?}", wpn_pots);
    assert_eq!(wpn_pots[0].amount_units, AmountUnits(32000));
    assert_eq!(wpn_pots[0].eligible_seats, vec![1, 3]);
}

#[test]
fn ohh_multi_pot_win_amounts_and_cashouts_are_exact() {
    let reg = ParserRegistry::with_defaults();

    // CoinPoker RIT: two 93.00 pots -> each pot's win_amount must be 93.0, not total 186.0.
    let coin = reg
        .parse_path(&fixture_path("coinpoker/cash_and_mtt_usdt.txt"))
        .expect("parse coin");
    let coin_ohh = ohh::to_ohh_doc(&coin.hands[0]);
    assert_eq!(coin_ohh.ohh.pots.len(), 2);
    for pot in &coin_ohh.ohh.pots {
        assert_eq!(pot.player_wins.len(), 1);
        assert_eq!(
            AmountUnits::from_decimal_str(&pot.player_wins[0].win_amount.to_string(), 100),
            Some(AmountUnits(9300))
        );
    }

    // GGPoker RIT + EV Cashout: Hero's $120.00 cashout and $1.20 fee must appear on pot 0.
    let gg = reg
        .parse_path(&fixture_path("ggpoker/pokercraft_cash_rush_straddle.txt"))
        .expect("parse gg cash");
    let gg_ohh = ohh::to_ohh_doc(&gg.hands[1]);
    let hero_pw = gg_ohh.ohh.pots[0]
        .player_wins
        .iter()
        .find(|pw| pw.player_id == 2)
        .expect("hero win entry");
    assert_eq!(
        AmountUnits::from_decimal_str(&hero_pw.win_amount.to_string(), 100),
        Some(AmountUnits(19600))
    );
    assert_eq!(
        AmountUnits::from_decimal_str(&hero_pw.cashout_amount.as_ref().unwrap().to_string(), 100),
        Some(AmountUnits(12000))
    );
    assert_eq!(
        AmountUnits::from_decimal_str(&hero_pw.cashout_fee.as_ref().unwrap().to_string(), 100),
        Some(AmountUnits(120))
    );
}

#[test]
fn room_id_serde_matches_as_str_and_from_str() {
    for room in [
        RoomId::PokerStars,
        RoomId::GgPoker,
        RoomId::Winamax,
        RoomId::WpnAcr,
        RoomId::CoinPoker,
        RoomId::Generic,
    ] {
        let json = serde_json::to_string(&room).expect("serialize room");
        assert_eq!(json, format!("\"{}\"", room.as_str()));
        let back: RoomId = serde_json::from_str(&json).expect("deserialize room");
        assert_eq!(back, room);
        assert_eq!(room.as_str().parse::<RoomId>().unwrap(), room);
    }
}

#[test]
fn bare_external_phh_preserves_high_precision_decimals() {
    let bare = r#"
variant = "NT"
ante_trimming_status = false
antes = [0.0, 0.0]
blinds_or_straddles = [0.005, 0.01]
min_bet = 0.01
starting_stacks = [1.0, 1.0]
actions = [
  "d dh p1 AsKh",
  "d dh p2 QdQc",
  "p1 cbr 0.0275",
  "p2 f"
]
players = ["Alice", "Bob"]
venue = "CoinPoker"
hand = "ext-crypto-1"
"#;
    let hand = phh::from_phh_toml(bare).expect("parse high-precision PHH");
    assert_eq!(hand.room, RoomId::CoinPoker);
    assert_eq!(hand.unit_scale, 10_000);
    assert_eq!(hand.sb_units, AmountUnits(50));
    assert_eq!(hand.bb_units, AmountUnits(100));
    let raise_act = hand
        .actions
        .iter()
        .find(|a| a.action_type == ActionType::Raise)
        .expect("raise action");
    assert_eq!(raise_act.total_to, Some(AmountUnits(275)));
}

#[test]
fn pokerstars_summary_bounty_pct_handles_total_vs_regular_prize_pool() {
    let reg = ParserRegistry::with_defaults();
    let with_total = "\
PokerStars Tournament #999000111, Bounty Builder $55
Buy-In: $25.00/$25.00/$5.00 USD
100 players
Total Prize Pool: $5,000.00
Bounty Prize Pool: $2,500.00
Tournament started 2026/12/20 17:00:00 ET
You finished in 10th place
You received a total of $100.00
";
    let report = reg.parse_str(with_total, Some("total_pool.txt"));
    let s = &report.tournament_summaries[0];
    assert_eq!(s.total_prize_pool_units, Some(AmountUnits(500_000)));
    assert_eq!(s.bounty_prize_pool_units, Some(AmountUnits(250_000)));
    assert_eq!(s.bounty_pool_pct, 50);

    let with_regular = reg
        .parse_path(&fixture_path(
            "pokerstars/mtt_tournament_summary_reentry.txt",
        ))
        .expect("parse regular pool summary");
    let sr = &with_regular.tournament_summaries[0];
    assert_eq!(sr.total_prize_pool_units, Some(AmountUnits(1_070_000)));
    assert_eq!(sr.bounty_pool_pct, 50);
}

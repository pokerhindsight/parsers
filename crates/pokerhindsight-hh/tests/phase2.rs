use std::path::PathBuf;

use pokerhindsight_hh::{
    ohh, phh, AmountUnits, AnteType, BountyKind, GameFormat, ParserRegistry, RoomId,
    TournamentVariant, ValidationStatus,
};

fn fixture_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures")
        .join(rel)
}

#[test]
fn winamax_cash_and_mtt_ko_fixture() {
    let reg = ParserRegistry::with_defaults();
    let report = reg
        .parse_path(&fixture_path("winamax/cash_and_mtt_ko.txt"))
        .expect("parse winamax");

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

    let cash = &report.hands[0];
    assert_eq!(cash.room, RoomId::Winamax);
    assert!(!cash.is_anonymous_room);
    assert_eq!(cash.format, GameFormat::Cash);
    assert_eq!(cash.currency, "EUR");
    assert_eq!(cash.unit_scale, 100);
    assert_eq!(cash.sb_units, AmountUnits(50));
    assert_eq!(cash.bb_units, AmountUnits(100));
    assert_eq!(cash.total_pot_units, AmountUnits(1050));
    assert_eq!(cash.rake_units, AmountUnits(60));
    assert_eq!(
        cash.hero().unwrap().uncalled_returned_units,
        AmountUnits(700)
    );
    assert_eq!(cash.hero_net_won_units(), Some(AmountUnits(490)));

    let mtt = &report.hands[1];
    assert_eq!(mtt.room, RoomId::Winamax);
    assert_eq!(mtt.format, GameFormat::Mtt);
    assert_eq!(mtt.tournament_name.as_deref(), Some("Monster Stack"));
    assert_eq!(mtt.tournament_buyin_units, AmountUnits(4500));
    assert_eq!(mtt.tournament_rake_units, AmountUnits(500));
    assert_eq!(mtt.ante_type, AnteType::Classic);
    assert_eq!(mtt.ante_units, AmountUnits(250));
    assert_eq!(mtt.total_pot_units, AmountUnits(38500));
    assert_eq!(mtt.rake_units, AmountUnits::ZERO);
    assert_eq!(mtt.validation_status, ValidationStatus::Valid);
    assert_eq!(mtt.players[0].bounty_value_units, Some(AmountUnits(2250)));
}

#[test]
fn wpn_acr_mtt_pko_fixture() {
    let reg = ParserRegistry::with_defaults();
    let report = reg
        .parse_path(&fixture_path("wpn_acr/mtt_pko_sidepot.txt"))
        .expect("parse wpn_acr");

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
    assert_eq!(h.room, RoomId::WpnAcr);
    assert!(!h.is_anonymous_room);
    assert_eq!(h.format, GameFormat::Mtt);
    assert_eq!(h.tournament_id.as_deref(), Some("44556677"));
    assert_eq!(h.tournament_variant, Some(TournamentVariant::Pko));
    assert_eq!(h.ante_type, AnteType::Classic);
    assert_eq!(h.ante_units, AmountUnits(200));
    assert_eq!(h.total_pot_units, AmountUnits(32000));
    assert_eq!(h.bounties.len(), 1);
    assert_eq!(h.bounties[0].kind, BountyKind::Progressive);
    assert_eq!(h.bounties[0].amount_units, AmountUnits(2500));
    assert_eq!(h.hero_net_won_units(), Some(AmountUnits(17000)));
}

#[test]
fn coinpoker_usdt_straddle_uncalled_rit_fixture() {
    let reg = ParserRegistry::with_defaults();
    let report = reg
        .parse_path(&fixture_path("coinpoker/cash_and_mtt_usdt.txt"))
        .expect("parse coinpoker");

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
    assert_eq!(h.room, RoomId::CoinPoker);
    assert!(!h.is_anonymous_room);
    assert_eq!(h.format, GameFormat::Cash);
    assert_eq!(h.currency, "USDT");
    assert_eq!(h.unit_scale, 100);
    assert_eq!(h.sb_units, AmountUnits(50));
    assert_eq!(h.bb_units, AmountUnits(100));
    assert_eq!(h.straddles.len(), 1);
    assert_eq!(h.straddles[0].amount_units, AmountUnits(200));
    assert_eq!(h.board.run_count(), 2);
    assert_eq!(h.total_pot_units, AmountUnits(19100));
    assert_eq!(h.rake_units, AmountUnits(500));
    assert_eq!(h.hero().unwrap().uncalled_returned_units, AmountUnits(500));
    assert_eq!(h.hero_net_won_units(), Some(AmountUnits(9100)));
}

#[test]
fn phase2_ohh_and_phh_round_trips() {
    let reg = ParserRegistry::with_defaults();
    for rel in [
        "winamax/cash_and_mtt_ko.txt",
        "wpn_acr/mtt_pko_sidepot.txt",
        "coinpoker/cash_and_mtt_usdt.txt",
    ] {
        let report = reg.parse_path(&fixture_path(rel)).expect("parse");
        for hand in &report.hands {
            let ohh_json = ohh::to_ohh_json(hand).expect("to ohh");
            let from_ohh = ohh::from_ohh_json(&ohh_json).expect("from ohh");
            assert_eq!(from_ohh.hand_fingerprint, hand.hand_fingerprint);
            assert_eq!(from_ohh.room, hand.room);
            assert_eq!(from_ohh.total_pot_units, hand.total_pot_units);
            assert_eq!(from_ohh.hero_net_won_units(), hand.hero_net_won_units());
            assert_eq!(from_ohh.validation_status, ValidationStatus::Valid);

            let phh_toml = phh::to_phh_toml(hand).expect("to phh");
            let from_phh = phh::from_phh_toml(&phh_toml).expect("from phh");
            assert_eq!(from_phh.hand_fingerprint, hand.hand_fingerprint);
            assert_eq!(from_phh.room, hand.room);
            assert_eq!(from_phh.total_pot_units, hand.total_pot_units);
            assert_eq!(from_phh.hero_net_won_units(), hand.hero_net_won_units());
            assert_eq!(from_phh.validation_status, ValidationStatus::Valid);
        }
    }
}

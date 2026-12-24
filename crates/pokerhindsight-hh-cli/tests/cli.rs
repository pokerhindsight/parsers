use std::path::PathBuf;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_pokerhindsight-hh"))
}

fn fixture(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures")
        .join(rel)
}

#[test]
fn cli_parse_validate_convert_debug_all_pass() {
    let out = bin()
        .args(["parse"])
        .arg(fixture("ggpoker/pokercraft_export_bundle.zip"))
        .output()
        .expect("run parse");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("files=3 hands=3 (valid=3, warnings=0, invalid=0) summaries=1"));

    let val = bin()
        .args(["validate", "--strict"])
        .arg(fixture("pokerstars/mtt_pko_bba_sidepot.txt"))
        .output()
        .expect("run validate");
    assert!(
        val.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&val.stderr)
    );

    let ohh = bin()
        .args(["convert", "--to", "ohh"])
        .arg(fixture("pokerstars/mtt_pko_bba_sidepot.txt"))
        .output()
        .expect("run convert ohh");
    assert!(ohh.status.success());
    let json: serde_json::Value = serde_json::from_slice(&ohh.stdout).expect("valid ohh json");
    assert_eq!(json["ohh"]["spec_version"], "1.4.6");

    let phh = bin()
        .args(["convert", "--to", "phh"])
        .arg(fixture("pokerstars/mtt_pko_bba_sidepot.txt"))
        .output()
        .expect("run convert phh");
    assert!(phh.status.success());
    let phh_txt = String::from_utf8_lossy(&phh.stdout);
    assert!(phh_txt.contains("variant = \"NT\""));

    let dbg = bin()
        .args(["debug"])
        .arg(fixture("coinpoker/cash_and_mtt_usdt.txt"))
        .output()
        .expect("run debug");
    assert!(dbg.status.success());
    let dbg_txt = String::from_utf8_lossy(&dbg.stdout);
    assert!(dbg_txt.contains("CoinPoker Hand #8841223344"));
    assert!(dbg_txt.contains("board[1]:"));
}

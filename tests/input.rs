#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

#[test]
fn truncated_input_tables_are_an_error() {
    assert!(ok_vf4_converter::fightdata::parse_input_evo(&[]).is_err());
    assert!(ok_vf4_converter::fightdata::parse_input_evo(&[0; 128]).is_err());
}

/// Values checked at 0x548960 / 0x3e86b0 in PCSX2 2.8.2, SLUS-20616,
/// on 2026-12-05. Keep the real-disc assertion separate from synthetic parsing.
#[test]
fn evolution_branch_tables_match_the_running_game() {
    let Some(path) = std::env::var_os("T_VF4EVO") else {
        eprintln!("skipped: T_VF4EVO is unset");
        return;
    };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "SLUS_206.16").unwrap();
    let v = ok_vf4_converter::fightdata::parse_input_evo(&game.read(file).unwrap()).unwrap();
    assert_eq!(v["conditions"].as_array().unwrap().len(), 54);
    assert_eq!(v["holds"].as_array().unwrap().len(), 16);
    assert_eq!(v["conditions"][25], serde_json::json!([0x240, 0x3c0, 1]));
    assert_eq!(v["conditions"][47], serde_json::json!([0x240, 0x3c0, 2]));
    assert_eq!(v["conditions"][26], serde_json::json!([0x800, 0xf00, 1]));
    assert_eq!(v["conditions"][27], serde_json::json!([0x400, 0xf00, 1]));
    assert_eq!(v["holds"][7], serde_json::json!([7, 0x8000, 0]));
    assert_eq!(v["holds"][14], serde_json::json!([0, 2, 0x140]));
    // Exercise the actual pack's gameplay assembly, not just a standalone parser.
    let files = ok_vf4_converter::assemble::gameplay(&game).unwrap();
    assert_eq!(files.iter().find(|f| f.file == "input.json").unwrap().value, v);
}

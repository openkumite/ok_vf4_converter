//! Disc-backed camera export, including malformed-input rejection.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#[test]
fn evolution_winner_camera_curves() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "SLUS_206.16").unwrap();
    let elf = game.read(file).unwrap();
    let data = ok_vf4_converter::fightdata::parse_cameras_evo(&elf).unwrap();
    assert_eq!(data["cameras"].as_array().unwrap().len(), 288);
    assert_eq!(data["winners"][0][0], serde_json::json!({"motion":1043,"camera":4}));
    assert_eq!(data["winners"][0][5], serde_json::json!({"motion":1294,"camera":193}));
    assert_eq!(data["cameras"][4]["channels"][7]["default"], 30.0);
    assert!(data["cameras"][4]["channels"][0]["keys"].as_array().unwrap().len() > 1);
    assert!(ok_vf4_converter::fightdata::parse_cameras_evo(&elf[..256]).is_err());
    if let Some(out) = std::env::var_os("VF4_CAMERA_EXPORT") {
        std::fs::write(out, serde_json::to_vec_pretty(&data).unwrap()).unwrap();
    }
}

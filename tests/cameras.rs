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
    assert_eq!(data["throws"].as_array().unwrap().len(), 202);
    assert_eq!(data["flights"].as_array().unwrap().len(), 115);
    assert!(data["flights"].as_array().unwrap().iter().all(|f| f["end"].as_f64().unwrap() >= 4.0));
    // the first and last arms of change_pose_camera
    assert_eq!(data["old_cameras"].as_object().unwrap().len(), 37);
    assert_eq!(data["throws"][174]["channels"][0]["keys"][0][0], -28);
    let gameplay = ok_vf4_converter::assemble::gameplay(&game).unwrap();
    let jdk = &gameplay.iter().find(|f| f.file == "moves_jdk.json").unwrap().value;
    let back = jdk["mothead"]["motions"].as_array().unwrap().iter().find(|m| m["name"] == "JD_BACK_YA").unwrap();
    let camera = back["timeline"].as_array().unwrap().iter().find(|e| e["type"] == 17).unwrap();
    assert_eq!(camera["kind"], "camera");
    assert_eq!(camera["frame"], 15);
    assert_eq!(camera["camera"], 27);
    assert_eq!(camera["bank"], 1);
    assert_eq!(camera["raw"].as_str().unwrap().len(), 16);
    assert_eq!(data["intros"].as_array().unwrap().len(), 17);
    assert!(data["intros"].as_array().unwrap().iter().all(|p| p.as_array().unwrap().len() == 3));
    assert_eq!(data["intros"][14][0], serde_json::json!({"motion":5782,"camera":251}));
    assert_eq!(data["intros"][14][2], serde_json::json!({"motion":5784,"camera":253}));
    assert_eq!(data["intros"][1][0], serde_json::json!({"motion":3877,"camera":161}));
    assert_eq!(data["winners"][0][0], serde_json::json!({"motion":1043,"camera":4}));
    assert_eq!(data["winners"][0][5], serde_json::json!({"motion":1294,"camera":193}));
    assert_eq!(data["cameras"][4]["channels"][7]["default"], 30.0);
    assert!(data["cameras"][4]["channels"][0]["keys"].as_array().unwrap().len() > 1);
    assert!(ok_vf4_converter::fightdata::parse_cameras_evo(&elf[..256]).is_err());
    if let Some(out) = std::env::var_os("VF4_CAMERA_EXPORT") {
        std::fs::write(out, serde_json::to_vec_pretty(&data).unwrap()).unwrap();
    }
}

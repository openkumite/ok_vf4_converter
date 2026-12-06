//! Disc-backed regressions for UI images observed scrambled in the native UI.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

#[test]
fn evolution_free_training_windows_and_character_states() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "SLUS_206.16").unwrap();
    let elf = game.read(file).unwrap();
    let data = ok_vf4_converter::charlogic::parse_free_training_evo(&elf).unwrap();
    assert_eq!(
        data["windows"]["root"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["text"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        (4..14).collect::<Vec<_>>()
    );
    assert_eq!(data["windows"]["cpu"]["origin"], serde_json::json!([154.0, 22.0]));
    assert_eq!(data["windows"]["cpu"]["rows"][3]["choices"], serde_json::json!([56, 57, 58, 59, 60, 61]));
    let edge = data["edge_positions"].as_array().unwrap();
    assert_eq!(edge.len(), 2);
    assert!((edge[0][0].as_f64().unwrap() + 3.6).abs() < 1e-5);
    assert!((edge[1][0].as_f64().unwrap() + 1.8).abs() < 1e-5);
    assert_eq!(edge[0][1], 4.0);
    assert_eq!(data["command_icons"]["P"], serde_json::json!([0.0, 0.0, 24.0, 24.0]));
    assert_eq!(data["command_icons"]["2"], serde_json::json!([96.0, 0.0, 24.0, 24.0]));
    assert_eq!(data["command_icons"].as_object().unwrap().len(), 12);
    assert_eq!(data["states_by_character"][1], serde_json::json!([40, 41, 42, 43, 44]));
    assert_eq!(data["states_by_character"][15], serde_json::json!([40, 41, 42, 43]));
    assert!(ok_vf4_converter::charlogic::parse_free_training_evo(&elf[..256]).is_err());
}

#[test]
fn evolution_shared_window_atlases_are_images_not_opaque_binary() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    for (i, size) in [(0, (128, 64)), (1, (256, 256)), (2, (128, 128)), (3, (128, 256))] {
        let name = format!("VF4FILES/SCROLL/WINTEX_{i:02}.PTI");
        let file = game.files.iter().find(|f| f.path == name).unwrap();
        let image = ok_vf4_converter::texture::decode_raw_image(&game.read(file).unwrap()).unwrap();
        assert_eq!((image.w, image.h), size);
    }
    assert!(!game.files.iter().any(|f| f.path == "VF4FILES/SCROLL/WINTEX_01.BIN"));
}

#[test]
fn evolution_selector_rounded_borders() {
    let Some(path) = std::env::var_os("T_VF4EVO") else {
        eprintln!("skipped: T_VF4EVO is unset");
        return;
    };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "VF4FILES/SCROLL/DSP_SELECTOR.DSX_GZ").unwrap();
    let data = ok_vf4_converter::util::maybe_gunzip(&game.read(file).unwrap()).unwrap().unwrap();
    let dsx = ok_vf4_converter::layout::parse_dsx(&data).unwrap();
    let index = dsx.names.iter().position(|n| n == "_sel_waku.gs").unwrap();
    let image = ok_vf4_converter::texture::decode_raw_image(dsx.images[index]).unwrap();
    assert_eq!((image.w, image.h), (128, 256));
    // Rounded white/grey/yellow selection cells. The old horizontal RGB score
    // retained GS row order (RGB roughness only 16), yielding striped blocks.
    for (x, y, expected) in [
        (0, 104, [255, 255, 255, 0]),
        (32, 104, [255, 255, 255, 249]),
        (32, 130, [255, 255, 255, 255]),
        (32, 159, [255, 255, 255, 0]),
        (96, 130, [189, 189, 189, 255]),
        (32, 180, [255, 179, 1, 255]),
    ] {
        let at = (y * 128 + x) * 4;
        assert_eq!(&image.rgba[at..at + 4], &expected, "{x},{y}");
    }
}

#[test]
fn evolution_selector_sky_matches_live_decoder() {
    let Some(path) = std::env::var_os("T_VF4EVO") else {
        eprintln!("skipped: T_VF4EVO is unset");
        return;
    };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "VF4FILES/SEL_SKY.VQM").unwrap();
    let data = game.read(file).unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_selector_sky.json")).unwrap();
    let image =
        ok_vf4_converter::texture::decode_vqm_frame(&data, 256, 128, reference["frame"].as_u64().unwrap() as usize)
            .unwrap();
    let hash = image.rgba.iter().fold(0xcbf29ce484222325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3));
    assert_eq!(format!("{hash:016x}"), reference["rgba_fnv1a64"].as_str().unwrap());
    for f in 0..60 {
        assert_eq!(ok_vf4_converter::texture::decode_vqm_frame(&data, 256, 128, f).unwrap().rgba.len(), 256 * 128 * 4);
    }
    assert!(ok_vf4_converter::texture::decode_vqm_frame(&data, 256, 128, 60).is_err());
}

#[test]
fn vqm_rejects_bad_frame_ranges() {
    use ok_vf4_converter::texture::decode_vqm_frame;
    assert!(decode_vqm_frame(&[], 256, 128, 0).is_err());
    assert!(decode_vqm_frame(&[0; 2049], 2, 2, usize::MAX).is_err());
    assert!(decode_vqm_frame(&[0; 2049], 3, 2, 0).is_err());
    assert!(decode_vqm_frame(&[0; 2049], u32::MAX, 2, 0).is_err());
}

#[test]
fn evolution_selector_positions_match_live_requests() {
    let Some(path) = std::env::var_os("T_VF4EVO") else {
        eprintln!("skipped: T_VF4EVO is unset");
        return;
    };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path.ends_with("SLUS_206.16")).unwrap();
    let elf = game.read(file).unwrap();
    let selector = ok_vf4_converter::charlogic::parse_selector_evo(&elf).unwrap();
    // Independent live requests at 0x756900, after the entry animation:
    // Akira portrait (0,20), figure (-5,20); Goh (-25,-5), (10,10).
    let rows = [(0, [0, 20], [-5, 20], 0, [0, 1]), (14, [-25, -5], [10, 10], 3, [7, 8])];
    for (id, portrait, figure, profile, names) in rows {
        let row = &selector["characters"][id];
        assert_eq!(row["costumes"][0]["portrait"], serde_json::json!(portrait));
        assert_eq!(row["costumes"][0]["figure"], serde_json::json!(figure));
        assert_eq!(row["profile_frame"], profile);
        assert_eq!(row["name_frames"], serde_json::json!(names));
    }
    assert!(selector["characters"][13]["profile_frame"].is_null());
    // Live split-screen requests: Goh P1 and Brad P2, default costume.
    assert_eq!(selector["characters"][14]["versus"][0][0]["portrait"], serde_json::json!([-20, 10]));
    assert_eq!(selector["characters"][14]["versus"][0][0]["figure"], serde_json::json!([-10, -50]));
    assert_eq!(selector["characters"][15]["versus"][1][0]["portrait"], serde_json::json!([0, 10]));
    assert_eq!(selector["characters"][15]["versus"][1][0]["figure"], serde_json::json!([5, -40]));
    assert_eq!(selector["characters"][15]["appearance_xor"], 1);
    assert!(ok_vf4_converter::charlogic::parse_selector_evo(&elf[..0x1000]).is_err());
}

#[test]
fn evolution_main_menu_direct_sound_requests() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "SLUS_206.16").unwrap();
    let elf = game.read(file).unwrap();
    let data = ok_vf4_converter::charlogic::parse_main_menu_evo(&elf).unwrap();
    assert_eq!(data["music_stream"], 41);
    for (cue, request) in
        [("move", 0x802), ("confirm", 0x903), ("submenu", 0x900), ("open", 0x904), ("restore", 0x807), ("mask", 0x806)]
    {
        assert_eq!(data["sounds"][cue]["request"], request);
    }
    assert_eq!(data["sounds"]["selector_move"]["sound_id"], 926);
    assert_eq!(data["sounds"]["selector_move"]["set"], 0);
    assert_eq!(data["sounds"]["selector_move"]["sequence"], 0);
    assert_eq!(data["sounds"]["selector_confirm"]["sound_id"], 925);
    assert_eq!(data["sounds"]["selector_confirm"]["sequence"], 1);
    let mut bad = elf.clone();
    bad[0x25901c - 0xfff80..0x259020 - 0xfff80].fill(0);
    assert!(ok_vf4_converter::charlogic::parse_main_menu_evo(&bad).is_err());
    assert!(ok_vf4_converter::charlogic::parse_main_menu_evo(&elf[..256]).is_err());
}

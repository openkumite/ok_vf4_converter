//! Disc-backed regressions for UI images observed scrambled in the native UI.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

#[test]
fn evolution_dynamic_lights_retain_search_light_parameters() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "SLUS_206.16").unwrap();
    let elf = game.read(file).unwrap();
    let data = ok_vf4_converter::fightdata::parse_dynamic_lights_evo(&elf).unwrap();
    assert_eq!(data["NYC"]["positions"], serde_json::json!([[-20.0, 20.0, 9.0], [18.0, 20.0, 10.0]]));
    assert_eq!(data["NYC"]["spread_degrees"], 75.0);
    assert_eq!(data["NYC"]["gain"], 3.5);
    assert_eq!(data["water"]["size"], 46);
    assert_eq!(data["water"]["height"].as_f64().unwrap() as f32, 4.3);
    assert_eq!(data["water"]["damping"].as_f64().unwrap() as f32, 0.985);
    assert_eq!(data["water"]["courant"], 0.25);
    assert_eq!(data["water"]["contacts"].as_array().unwrap().len(), 11);
    assert_eq!(data["water"]["contacts"][0]["joint"], "k_toe_r");
    assert_eq!(data["programs"].as_array().unwrap().len(), 7);
    assert_eq!(data["programs"][0]["lights"].as_array().unwrap().len(), 2);
    assert_eq!(data["programs"][6]["lights"].as_array().unwrap().len(), 3);
    assert_eq!(data["NYC"]["beam_length"], 32.0);
    assert_eq!(data["NYC"]["fighter_beam_groups"], serde_json::json!([3, 4]));
    assert!((data["NYC"]["beacon_position"][0].as_f64().unwrap() - 5.9).abs() < 0.00001);
    assert_eq!(data["NYC"]["color"][1].as_f64().unwrap() as f32, 1.1);
    assert_eq!(data["NYC"]["color"][2].as_f64().unwrap() as f32, 1.4);
    // the Great Wall's flags: 40 in a fight, VF4's stage all 50, the first pair beside the steps
    for (stage, count) in [("BAN", 40), ("BAN_OLD", 50)] {
        let wall = &data["great_wall"][stage];
        assert_eq!((wall["count"].as_u64(), wall["flags"].as_array().unwrap().len()), (Some(count), 50));
        assert_eq!(wall["flags"][1]["yaw"], -208);
        assert_eq!(wall["flags"][1]["position"][0], -4.5);
    }
    assert!(ok_vf4_converter::fightdata::parse_dynamic_lights_evo(&elf[..1024]).is_err());
}

#[test]
fn evolution_aoi_throw_change_has_motion_and_continuation() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path.ends_with("/CTRL_AOI.BIN")).unwrap();
    let data = ok_vf4_converter::charlogic::parse_ctrl_evo(&game.read(file).unwrap(), &Default::default()).unwrap();
    let changes = data["sections"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["code"].as_array().unwrap())
        .filter(|i| i["op"] == 73)
        .collect::<Vec<_>>();
    assert_eq!(changes.len(), 4);
    for (i, motion) in changes.into_iter().zip([1726, 1727, 1724, 1725]) {
        assert_eq!(i["name"], "change_throw");
        assert_eq!(i["args"], serde_json::json!([0x05000000 | motion, {"target":0}]));
    }
    assert_eq!(data["unaligned_targets"], 0);
}

#[test]
fn evolution_stance_tables_stop_at_character_boundaries() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "SLUS_206.16").unwrap();
    let data =
        ok_vf4_converter::charlogic::parse_basic_motions(&game.read(file).unwrap(), &Default::default(), game.version)
            .unwrap();
    let counts = [1, 2, 2, 5, 1, 1, 1, 2, 1, 1, 1, 5, 2, 1, 1, 1, 1];
    for (id, count) in counts.into_iter().enumerate() {
        assert_eq!(data["characters"][id]["tables"].as_array().unwrap().len(), count, "character {id}");
    }
    assert_eq!(data["characters"][1]["tables"][1][0], 3967); // SAR_KI_KAMAE
    assert_eq!(data["characters"][12]["tables"][1][0], 5629); // BLK_TA_IDOL_OF
    assert_eq!(data["characters"][1]["styles"][1], serde_json::json!({"guard":false,"movement":0,"reaction":0}));
    assert_eq!(data["characters"][2]["styles"][1], serde_json::json!({"guard":false,"movement":2,"reaction":0}));
    assert_eq!(data["characters"][3]["styles"][1]["reaction"], 2);
    assert_eq!(data["characters"][12]["styles"][1], serde_json::json!({"guard":true,"movement":3,"reaction":1}));
    for (id, height) in [(3, -0.06f32), (4, 0.065), (5, -0.02), (9, 0.05), (10, -0.04)] {
        assert_eq!(data["characters"][id]["hip_offset"].as_f64().unwrap() as f32, height);
    }
    // Lion's low attack alignment is independent of his zero hip offset.
    assert_eq!(data["characters"][8]["hip_offset"], 0.0);
    assert_eq!(data["characters"][8]["attack_height"].as_f64().unwrap() as f32, -0.08);
    let alignment = &data["attack_alignment"];
    assert_eq!(alignment["weights"].as_array().unwrap().len(), 8);
    assert_eq!(alignment["reactions"].as_array().unwrap().len(), 49);
    assert_eq!(alignment["weights"][2], serde_json::json!([-0.5, -0.5, 0.0, 0.5, 0.5]));
    assert_eq!(alignment["reactions"][3], 2);
    assert_eq!(alignment["reactions"][4], 3);
}

#[test]
fn evolution_throw_fallbacks_and_reach() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "SLUS_206.16").unwrap();
    let elf = game.read(file).unwrap();
    let data = ok_vf4_converter::fightdata::parse_throws_evo(&elf).unwrap();
    assert_eq!(data["fallback"].as_array().unwrap().len(), 11);
    assert_eq!(data["fallback"][2], serde_json::json!({"eligibility":4,"link":256,"offset":0,"basic":71}));
    assert_eq!(data["fallback"][4], serde_json::json!({"eligibility":16,"link":512,"offset":65536,"basic":75}));
    assert_eq!(data["ranges"].as_array().unwrap().len(), 17);
    for (id, range) in data["ranges"].as_array().unwrap().iter().enumerate() {
        assert!((range[0].as_f64().unwrap() - if matches!(id, 4 | 9) { 1.6 } else { 1.5 }).abs() < 1e-6);
        assert!((range[1].as_f64().unwrap() - 1.7).abs() < 1e-6);
    }
    assert!(ok_vf4_converter::fightdata::parse_throws_evo(&elf[..256]).is_err());
}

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
    assert_eq!(data["windows"]["record"]["origin"], serde_json::json!([242.0, 22.0]));
    assert_eq!(data["windows"]["record"]["rows"][2]["text"], 194);
    assert_eq!(data["windows"]["record"]["rows"][8]["text"], 205);
    assert_eq!(data["windows"]["playback_settings"]["rows"][7]["text"], 223);
    assert_eq!(data["windows"]["record_confirm"]["rows"][0]["text"], 211);
    assert_eq!(data["windows"]["record_load"]["rows"][6]["text"], 198);
    assert_eq!(data["sounds"]["move"]["sequence"], 7);
    assert_eq!(data["sounds"]["confirm"]["sequence"], 3);
    assert_eq!(data["sounds"]["back"]["sequence"], 1);
    assert_eq!(data["action_files"]["keyboard"].as_array().unwrap().len(), 6);
    assert_eq!(data["action_files"]["keyboard"][0], "ＡＢＣＤＥＦＧＨＩＪＫＬＭ　７８９　￥");
    assert_eq!(data["action_files"]["comment_limit"], 15);
    let keyboard_font = game.files.iter().find(|f| f.path == "VF4FILES/FTX_US/KANJI_COM.FTX").unwrap();
    let keyboard_font = ok_vf4_converter::misc::decode_ftx(&game.read(keyboard_font).unwrap()).unwrap();
    assert!(keyboard_font.atlas.is_some());
    for row in data["action_files"]["keyboard"].as_array().unwrap() {
        for c in row.as_str().unwrap().chars().filter(|c| !matches!(c, '￥' | '£' | '→' | '〒')) {
            assert!(keyboard_font.chars.contains(c), "keyboard glyph {c}");
        }
    }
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

#[test]
fn evolution_command_exercises_keep_text_lookup_and_empty_parry_demo() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let mut count = 0;
    for file in &game.files {
        let name = file.path.rsplit('/').next().unwrap();
        if !name.starts_with("CMTR_") || !name.ends_with(".BIN") {
            continue;
        }
        let value = ok_vf4_converter::cmtr::parse(&game.read(file).unwrap()).unwrap();
        let entries = value["entries"].as_array().unwrap();
        for entry in entries {
            let text = entry["text_indices"][0].as_u64().unwrap() as usize;
            assert_eq!(value["menu_order"][text / 2], entry["id"]);
            assert_eq!(entry["initial_states"][0].as_u64().unwrap(), entry["u16"].as_u64().unwrap() >> 16);
            assert_eq!(entry["initial_states"][1].as_u64().unwrap(), entry["u20"].as_u64().unwrap() & 0xffff);
        }
        if name == "CMTR_GOH.BIN" {
            // Live retail count, 2026-12-07; its text table has 99 names.
            assert_eq!(entries.len(), 98);
            assert!(entries.iter().any(|e| e["u20"] == 33), "opponent setup must survive conversion");
            assert_eq!(value["menu_order"].as_array().unwrap().len(), 99);
        }
        if name == "CMTR_JAC.BIN" {
            let parry = entries.iter().find(|e| e["id"] == 138).unwrap();
            assert_eq!(parry["steps"], serde_json::json!([]));
        }
        count += 1;
    }
    assert_eq!(count, 16);
}

#[test]
fn evolution_command_training_placements() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "SLUS_206.16").unwrap();
    let elf = game.read(file).unwrap();
    let data = ok_vf4_converter::fightdata::parse_command_training_evo(&elf).unwrap();
    let input = &data["input_display"];
    assert_eq!(input["controller_sprites"].as_array().unwrap().len(), 20);
    assert_eq!(input["command_sprites"][13], serde_json::json!([120.0, 0.0, 8.0, 16.0]));
    assert_eq!(input["controller_sprites"][18], serde_json::json!([184.0, 136.0, 72.0, 72.0]));
    assert_eq!(input["buttons"][0], serde_json::json!({"mask":1,"released":13,"pressed":14,"x":129.0}));
    assert_eq!(input["stick_offsets"][4], serde_json::json!([0.0, 0.0]));
    assert_eq!(input["direction_effects"][0], serde_json::json!([16, -1, 1, -13, -13]));
    let drinks = data["drink_requirements"].as_array().unwrap();
    assert_eq!(
        data["demo_timing"],
        serde_json::json!({
            "default": 15, "overrides": [{"character": 7, "exercises": [136, 137], "delay": 2}]
        })
    );
    assert_eq!(drinks.len(), 23);
    assert_eq!(drinks[0], serde_json::json!([35, 6]));
    assert!(drinks.contains(&serde_json::json!([68, 16])));
    assert!(drinks.contains(&serde_json::json!([99, 1])));
    assert_eq!(data["cameras"].as_array().unwrap().len(), 7);
    let ground: Vec<f32> = serde_json::from_value(data["cameras"][6].clone()).unwrap();
    assert!((ground[1] - 5.14).abs() < 0.0001 && (ground[2] - 3.96).abs() < 0.0001);
    assert_eq!(&ground[6..9], &[0.0, 5.14, 0.0]);
    let attacks = data["dummy_attacks"].as_array().unwrap();
    assert_eq!(attacks.len(), 23);
    for (state, pad) in [(5, 194), (6, 196)] {
        assert_eq!(
            attacks.iter().find(|a| a["state"] == state).unwrap()["steps"],
            serde_json::json!([{"pad":pad,"frames":2}])
        );
    }
    assert_eq!(
        data["ground_approach"],
        serde_json::json!({
            "start_distance":1.0,"stop_distance":0.5,"steps":[
                {"pad":0,"frames":1},{"pad":16,"frames":1},{"pad":0,"frames":1},{"pad":16,"frames":50}
            ]
        })
    );
    let low_punch = attacks.iter().find(|a| a["state"] == 33).unwrap();
    let approach = &data["reactive_approaches"][0];
    assert_eq!(approach["character"], 12);
    assert_eq!(approach["exercises"], serde_json::json!([94, 96]));
    assert_eq!(approach["motions"], serde_json::json!([5503, 5501]));
    assert_eq!(approach["before_frame"], 5);
    assert!((approach["max_distance"].as_f64().unwrap() - 2.6).abs() < 0.000001);
    let reversal = &data["counter_reversal"];
    assert!((reversal["distance"].as_f64().unwrap() - 1.8).abs() < 0.000001);
    assert_eq!(reversal["lead_frames"], 9);
    assert_eq!(reversal["short_window"], 11);
    assert_eq!(reversal["mask"], 0x40004);
    assert_eq!(reversal["mid_levels"], serde_json::json!([2, 4]));
    assert_eq!(reversal["mid"], serde_json::json!({"pad":198,"frames":2}));
    assert_eq!(reversal["other"], serde_json::json!({"pad":54,"frames":2}));
    assert_eq!(low_punch["steps"], serde_json::json!([{"pad":66,"frames":2}]));
    assert_eq!(
        data["counter_guards"],
        serde_json::json!([
            {"character":12,"exercise":44,"move_number":40,"pad":65},
            {"character":15,"exercise":51,"move_number":49,"pad":65},
            {"character":15,"exercise":64,"move_number":61,"pad":1},
            {"character":15,"exercise":64,"move_number":62,"pad":81}
        ])
    );
    let p = &data["placements"];
    assert_eq!(
        data["neutral_guards"],
        serde_json::json!([
            {"character":4,"exercise":55,"move_number":53,"pad":65}
        ])
    );
    assert_eq!(p["special"].as_array().unwrap().len(), 5);
    assert_eq!(p["special"][0][0]["yaw"], 0xc000);
    assert_eq!(p["special"][0][0]["position"], serde_json::json!([-0.75, 4.0, 0.0]));
    assert_eq!(p["response"][1][1]["position"], serde_json::json!([0.5, 4.0, 0.0]));
    assert_eq!(p["down"].as_array().unwrap().len(), 8);
    assert_eq!(p["side"][0][1]["yaw"], 0x8000);
    assert_eq!(p["side"][1][1]["yaw"], 0x4000);
    assert!(ok_vf4_converter::fightdata::parse_command_training_evo(&elf[..256]).is_err());
}

#[test]
fn evolution_contact_sound_tables() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "SLUS_206.16").unwrap();
    let data = ok_vf4_converter::fightdata::parse_sounds_evo(&game.read(file).unwrap()).unwrap();
    assert_eq!(
        data["hit_effects"],
        serde_json::json!([
            [778],
            [778],
            [778],
            [776],
            [776],
            [781],
            [773],
            [777],
            [777],
            [773],
            [771],
            [781],
            [781],
            [781],
            [781],
            [781]
        ])
    );
    assert_eq!(data["characters"][14]["sounds_1p"]["ids"][5], 347);
}

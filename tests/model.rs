//! Real-disc geometry regressions. T_VF4EVO points to the user's USA Evolution disc.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

#[test]
fn training_room_flat_textured_panels_are_whole_quads() {
    let Some(path) = std::env::var_os("T_VF4EVO") else {
        eprintln!("skipped: T_VF4EVO is unset");
        return;
    };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "VF4FILES/STAGE/EVOPS2_ST_TRA1.PLY").unwrap();
    let model = ok_vf4_converter::model::parse(&game.read(file).unwrap()).unwrap();
    for (name, group) in [("obj_584", 1), ("obj_1000", 0)] {
        let object = model.objects.iter().find(|o| o.name == name).unwrap();
        assert_eq!(object.group, Some(group));
        assert_eq!(object.verts.len(), 4);
        assert_eq!(object.prims.len(), 1);
        assert_eq!(object.prims[0].tris, [[0, 1, 2], [0, 2, 3]]);
        let normal = |t: [u32; 3]| {
            let [a, b, c] = t.map(|i| object.verts[i as usize].pos);
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
        };
        let a = normal(object.prims[0].tris[0]);
        let b = normal(object.prims[0].tris[1]);
        assert!(a.into_iter().zip(b).map(|(x, y)| x * y).sum::<f32>() > 0., "folded {name}");
    }
}

#[test]
fn evolution_stage_texture_sequences_resolve_and_decode() {
    let Some(path) = std::env::var_os("T_VF4EVO") else {
        eprintln!("skipped: T_VF4EVO is unset");
        return;
    };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let (arenas, _) = ok_vf4_converter::fighters::arenas(game.version);
    let mut training_checked = false;
    for &(code, _, _) in arenas {
        let Some(animation) = ok_vf4_converter::stage_texture::export(&game, code, false).unwrap() else { continue };
        if code == "TRA1" {
            let tracks = animation.table["tracks"].as_array().unwrap();
            assert_eq!(tracks.len(), 4);
            for (track, (frames, speed)) in tracks.iter().zip([(18, 0.25), (18, 0.15), (14, 0.25), (6, 0.25)]) {
                assert_eq!(track["frames"].as_array().unwrap().len(), frames);
                assert!((track["speed"].as_f64().unwrap() - speed).abs() < 1e-7);
                assert!(!track["materials"].as_array().unwrap().is_empty());
            }
            assert_eq!(animation.files.len(), 56);
            training_checked = true;
        }
    }
    assert!(training_checked);
}

/// The placeholder pictures of the mist (BAN), fog and light (VF4's stages) get their sliding frames.
#[test]
fn sliding_stage_textures_replace_their_placeholders() {
    let Some(path) = std::env::var_os("T_VF4EVO") else {
        eprintln!("skipped: T_VF4EVO is unset");
        return;
    };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    for (code, old, name, speed, frames) in [
        ("BAN", false, "efban_dust_dmy", 0.25, 64),
        ("CAV", true, "cav_spot_dummy", 0.5, 32),
        ("DJO", true, "djo_light_damy", 0.0, 1),
        ("ROM", true, "rom_fog_damy", 0.5, 160),
        ("YAM", true, "efyam_moya32", 0.5, 32),
    ] {
        let animation = ok_vf4_converter::stage_texture::export(&game, code, old).unwrap().unwrap();
        let track = animation.table["tracks"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(track["speed"].as_f64().unwrap(), speed, "{code}");
        assert_eq!(track["frames"].as_array().unwrap().len(), frames, "{code}");
        assert!(!track["materials"].as_array().unwrap().is_empty(), "{code}");
    }
}

/// GS dump 20261206000702, TRA1: PSMT4 CLUT block 12412 holds alpha
/// 70 for every colour of bank entry 32. The source palette stores 140.
#[test]
fn training_room_palette_alpha_matches_the_gs_upload() {
    let Some(path) = std::env::var_os("T_VF4EVO") else {
        eprintln!("skipped: T_VF4EVO is unset");
        return;
    };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "VF4FILES/STAGE/EVOPS2_ST_TRA1.TEX").unwrap();
    let bank = ok_vf4_converter::texture::decode_tex_bank(&game.read(file).unwrap(), false).unwrap();
    let image = &bank[32].as_ref().unwrap().image;
    assert_eq!((image.w, image.h), (64, 64));
    assert_eq!(image.alpha_kind(), 2);
    assert!(image.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 140));
}

/// A seam's vertices are numbered in the high half of the word that names their weights (Brad's
/// shoulders, every neck): they follow their joints like the rest.
#[test]
fn every_vertex_of_a_skinned_body_has_weights() {
    let Some(path) = std::env::var_os("T_VF4EVO") else {
        eprintln!("skipped: T_VF4EVO is unset");
        return;
    };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    for (dir, code, name) in [("MUE", "MUE", "o_mune"), ("JDK", "JDK", "o_arm_1")] {
        let stem = format!("VF4FILES/CH_{dir}/PS2CH_{code}");
        let (_, _, model) = ok_vf4_converter::assemble::load_model(&game, &stem).unwrap();
        let object = model.objects.iter().find(|o| o.name == name).unwrap();
        assert!(object.verts.iter().all(|v| v.wset.is_some()), "{code} {name}");
    }
}

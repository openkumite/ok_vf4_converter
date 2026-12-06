//! Independent samples from the original game's live sand buffers.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use ok_vf4_converter::{disc::Game, sand::initial_surface};

#[test]
fn island_sand_matches_original_buffers() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path.ends_with("SLUS_206.16")).unwrap();
    let surface = initial_surface(&game.read(file).unwrap()).unwrap();
    let reference: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_sand.json")).unwrap();
    for row in reference["rows"].as_array().unwrap() {
        let index = row["index"].as_u64().unwrap() as usize;
        let vertex = &surface.verts[index];
        for (field, actual) in [("position", vertex.pos.as_slice()), ("uv", vertex.uv.as_ref().unwrap().as_slice())] {
            for (axis, value) in actual.iter().enumerate() {
                let expected = row[field][axis].as_f64().unwrap() as f32;
                assert!((value - expected).abs() < 0.00005, "{index} {field}/{axis}: {value} != {expected}");
            }
        }
        for (axis, value) in vertex.col.unwrap().iter().take(3).enumerate() {
            let expected = row["color"][axis].as_i64().unwrap();
            assert!((i64::from(*value) - expected).abs() <= 1, "{index} color/{axis}: {value} != {expected}");
        }
    }
    assert_eq!(surface.verts.len(), 76 * 76);
    assert_eq!(surface.prims[0].tris.len(), 74 * 74 * 2);
    assert!(!surface.prims[0].blend);
    assert!(surface.prims[0].tris.iter().flatten().all(|&i| (i as usize) < surface.verts.len()));
    assert!(initial_surface(&[]).is_err());
    assert!(initial_surface(b"\x7fELF").is_err());
}

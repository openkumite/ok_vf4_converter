//! Preserve the separate material and vertex-colour paths used by El3D.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use ok_vf4_converter::{
    gltf::{TexRef, model_to_glb},
    model::{Model, Object, Prim, Vertex},
};

#[test]
fn scenery_materials_do_not_tint_vertex_coloured_meshes() {
    let object = |colors: bool| Object {
        name: format!("colored_{colors}"),
        verts: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]
            .map(|pos| Vertex {
                pos,
                nrm: Some([0.0, 1.0, 0.0]),
                uv: Some([0.0, 0.0]),
                col: colors.then_some([255, 128, 64, 128]),
                ..Default::default()
            })
            .to_vec(),
        prims: vec![Prim {
            texture: Some(0),
            blend: false,
            additive: false,
            clamp: (false, false),
            region: [None; 2],
            tris: vec![[0, 1, 2]],
        }],
        weight_sets: vec![],
        group: Some(1),
        flags: 0,
    };
    let model = Model { objects: vec![object(true), object(false)], scenery: true, ..Default::default() };
    let png = ok_vf4_converter::texture::Image { w: 1, h: 1, rgba: vec![255; 4] }.to_png().unwrap();
    for png in [png, vec![]] {
        let textures = [(0, TexRef { png, alpha: 0, size: (1, 1), color: [0.5, 0.5, 0.5, 1.0], ambient: 0.25 })].into();
        let glb = model_to_glb(&model, "test", &textures).unwrap();
        let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let j: serde_json::Value = serde_json::from_slice(&glb[20..20 + n]).unwrap();
        assert_eq!(j["materials"].as_array().unwrap().len(), 2);
        assert!(j["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"].is_null());
        assert_eq!(
            j["materials"][1]["pbrMetallicRoughness"]["baseColorFactor"],
            serde_json::json!([0.5, 0.5, 0.5, 1.0])
        );
        assert_eq!(j["materials"][1]["extras"]["ambient"], 0.25);
        assert_eq!(j["nodes"][0]["extras"]["color_scale"], 255.0 / 128.0);
        assert!(j["nodes"][1]["extras"]["color_scale"].is_null());
    }
}

#[test]
fn original_fence_layouts_have_panels_posts_and_remnants() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "SLUS_206.16").unwrap();
    let elf = game.read(file).unwrap();
    let data = ok_vf4_converter::fightdata::parse_fences_evo(&elf).unwrap();
    for code in ["ROM", "YAM"] {
        assert_eq!(data["stages"][code]["panels"].as_array().unwrap().len(), 24);
        assert_eq!(data["stages"][code]["posts"].as_array().unwrap().len(), 24);
    }
    assert_eq!(data["stages"]["ROM"]["panels"][0]["position"], serde_json::json!([-5.0, 0.0, -6.0]));
    assert_eq!(data["stages"]["ROM"]["panels"][0]["object"], 167);
    assert_eq!(data["stages"]["YAM"]["posts"][1]["remnant"], 170);
    assert!(ok_vf4_converter::fightdata::parse_fences_evo(&elf[..256]).is_err());
}

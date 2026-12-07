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
        let textures = [(
            0,
            TexRef {
                png,
                alpha: 0,
                size: (1, 1),
                color: [0.5, 0.5, 0.5, 1.0],
                ambient: 0.25,
                specular: [0.4, 0.3, 0.2],
                spec_power: 8.0,
                mapping_flags: 4,
            },
        )]
        .into();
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
        assert!(j["materials"][0]["extras"]["specular"].is_null());
        let spec = &j["materials"][1]["extras"]["specular"];
        for (i, expected) in [0.4, 0.3, 0.2].into_iter().enumerate() {
            assert!((spec[i].as_f64().unwrap() - expected).abs() < 0.000001);
        }
        assert_eq!(j["materials"][1]["extras"]["spec_power"], 8.0);
        assert_eq!(j["materials"][0]["extras"]["mapping_flags"], 4);
        assert_eq!(j["materials"][1]["extras"]["mapping_flags"], 4);
        assert_eq!(j["nodes"][0]["extras"]["color_scale"], 255.0 / 128.0);
        assert!(j["nodes"][1]["extras"]["color_scale"].is_null());
    }
}

#[test]
fn dural_original_materials_keep_generated_texture_coordinates() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    for name in ["PS2CH_DUR.LNK", "SHAPE_DUR_TE.LNK"] {
        let file = game.files.iter().find(|f| f.path == format!("VF4FILES/CH_DUR/{name}")).unwrap();
        let raw = game.read(file).unwrap();
        let materials = ok_vf4_converter::texid::parse_materials(&raw).unwrap();
        assert!(!materials.is_empty());
        assert!(materials.iter().all(|m| m.mapping_flags & 4 != 0), "{name}");
        assert_eq!(materials[0].tex, 0);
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

#[test]
fn rome_sky_and_afterimages_are_exported_from_retail_tables() {
    let Some(path) = std::env::var_os("T_VF4EVO") else { return };
    let game = ok_vf4_converter::disc::Game::open(std::path::Path::new(&path)).unwrap();
    let file = game.files.iter().find(|f| f.path == "SLUS_206.16").unwrap();
    let elf = game.read(file).unwrap();
    let data = ok_vf4_converter::fightdata::parse_dynamic_lights_evo(&elf).unwrap();
    assert_eq!(data["rome"]["variants"][0]["sky"], 672);
    assert_eq!(data["rome"]["variants"][4]["bolts"].as_array().unwrap().len(), 3);
    assert_eq!(data["rome"]["variants"][1]["bolts"].as_array().unwrap().len(), 0);
    assert_eq!(data["rome"]["afterimages"][0], 604);
    assert_eq!(data["rome"]["afterimages"][10], 605);
    assert!(ok_vf4_converter::fightdata::parse_dynamic_lights_evo(&elf[..256]).is_err());
}

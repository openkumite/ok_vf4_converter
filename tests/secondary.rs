#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use ok_vf4_converter::fightdata::{parse_dynamic_lights_evo, parse_fences_evo, parse_secondary_evo};

#[test]
fn retail_destruction_and_secondary_tables() {
    let Some(file) = std::env::var_os("VF4_EVO_ELF") else { return };
    let data = std::fs::read(file).unwrap();
    let secondary = parse_secondary_evo(&data).unwrap();
    assert_eq!(secondary["costumes"].as_object().unwrap().len(), 48);
    let sarah = &secondary["costumes"]["SAR"][0];
    assert_eq!(sarah["root"]["joint"], "j_kubi");
    assert_eq!(sarah["joints"].as_array().unwrap().len(), 8);
    assert_eq!(sarah["joints"][0]["joint"], "j_ex_02");
    for chains in secondary["costumes"].as_object().unwrap().values() {
        for chain in chains.as_array().unwrap() {
            for link in chain["joints"].as_array().unwrap() {
                assert!((0.001..2.0).contains(&link["length"].as_f64().unwrap()));
                assert!((0..=3).contains(&link["limits"][0].as_i64().unwrap()));
            }
        }
    }
    // each link's own shapes, which it stays out of
    let shapes = |code: &str, joint: &str| {
        let chains = secondary["costumes"][code].as_array().unwrap();
        let link = chains.iter().flat_map(|c| c["joints"].as_array().unwrap()).find(|l| l["joint"] == joint).unwrap();
        link["colliders"].as_array().unwrap().clone()
    };
    assert_eq!(shapes("SH3", "j_ex_29").len(), 2);
    let sarah = shapes("SAR", "j_ex_02");
    assert!(!sarah.is_empty() && sarah.iter().all(|c| c["radius"].as_f64().unwrap() > 0.0));
    let fences = parse_fences_evo(&data).unwrap();
    for (stage, motion) in [("ROM", 37), ("YAM", 35)] {
        let row = &fences["stages"][stage];
        assert_eq!(row["panels"].as_array().unwrap().len(), 24);
        assert_eq!(row["animations"][0]["motion"], motion);
        assert_eq!(row["animations"][1]["motion"], motion + 1);
        assert!(!row["animations"][0]["skip"].as_array().unwrap().is_empty());
    }
    let lights = parse_dynamic_lights_evo(&data).unwrap();
    assert_eq!(lights["rome"]["destruction"].as_array().unwrap().len(), 10);
    assert_eq!(lights["rome"]["motions"].as_array().unwrap().len(), 11);
    assert_eq!(lights["rome"]["destruction"][7]["intact"], 548);
    assert_eq!(lights["rome"]["destruction"][7]["broken"], 547);
    assert!(parse_secondary_evo(&data[..256]).is_err());
    if let Some(root) = std::env::var_os("VF4_EVO_RAW") {
        let full = ok_vf4_converter::fightdata::parse_secondary_with_items_evo(&data, |name| {
            std::fs::read_dir(&root).ok()?.flatten().find_map(|dir| std::fs::read(dir.path().join(name)).ok())
        })
        .unwrap();
        let braid = full["costumes"]["LAU"].as_array().unwrap().iter().find(|c| c["item"] == "LAU_ATAM_00").unwrap();
        assert_eq!(braid["joints"].as_array().unwrap().len(), 9);
        assert_eq!(braid["joints"][0]["joint"], "j_ex_21");
        assert_eq!(braid["joints"][8]["joint"], "j_ex_29");
    }
}

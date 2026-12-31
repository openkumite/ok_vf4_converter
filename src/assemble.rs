//! vf4conv's assembly of fighters and arenas, and its gameplay tables, as its command line had them (moved here
//! from cli.rs, as written, so `pack` writes the same): texture lookups, hands, hanging cloth and ribbons.
use crate::disc::{Game, GameFile};
use crate::util::*;
use crate::{charlogic, fightdata, fighters, gltf, misc_data, model, texid, texture};
use anyhow::Context;
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// Accessory/face models reference shared slots (eye highlights, reflections) in the
/// character's main PS2CH_<code>.TEX bank. Pick the bank whose costume code matches.
pub fn shared_bank(
    banks: &HashMap<String, Arc<Vec<Option<gltf::TexRef>>>>,
    stem: &str,
) -> Option<Arc<Vec<Option<gltf::TexRef>>>> {
    let (dir, file) = stem.rsplit_once('/')?;
    if !dir.contains("/CH_") || file.starts_with("PS2CH_") {
        return None;
    }
    let mut cands: Vec<(&String, &Arc<Vec<Option<gltf::TexRef>>>)> =
        banks.iter().filter(|(k, _)| k.starts_with(&format!("{dir}/PS2CH_"))).collect();
    cands.sort_by_key(|(k, _)| k.as_str());
    let code_match = cands.iter().find(|(k, _)| {
        let code = k.rsplit('_').next().unwrap_or("");
        code.len() == 3 && file.split('_').any(|part| part == code)
    });
    code_match
        .or_else(|| cands.iter().find(|(k, _)| !k.ends_with(char::is_numeric)))
        .or(cands.first())
        .map(|(_, b)| Arc::clone(b))
}

/// One gameplay file: its name in the output's `gameplay/`, its JSON and the gallery's labels.
pub struct Gameplay {
    pub file: String,
    pub value: Value,
    pub name: String,
    pub cat: String,
    pub desc: String,
    pub src: String,
}

/// Move data, command scripts, reactions, basic motions, collision and physics (`gameplay/*.json`).
pub fn gameplay(game: &Game) -> Result<Vec<Gameplay>> {
    let by_name: HashMap<String, &GameFile> =
        game.files.iter().map(|f| (f.path.rsplit('/').next().unwrap_or(&f.path).to_ascii_uppercase(), f)).collect();
    let read = |n: &str| -> Option<Vec<u8>> { by_name.get(&n.to_ascii_uppercase()).and_then(|f| game.read(f).ok()) };
    let src = |n: &str| by_name.get(&n.to_ascii_uppercase()).map(|f| f.path.clone()).unwrap_or_default();
    let mut items = vec![];
    let push = |items: &mut Vec<Gameplay>,
                file: &str,
                v: &Value,
                name: String,
                cat: &str,
                desc: String,
                src: String|
     -> Result<()> {
        items.push(Gameplay { file: file.into(), value: v.clone(), name, cat: cat.into(), desc, src });
        Ok(())
    };
    // global motion names
    let mut g = charlogic::GlobalMotionNames::new();
    let mut banks = vec![];
    for b in charlogic::motion_banks(game.version).iter() {
        let Some(d) = read(&format!("MOTDAT_MASK_{}.BIN", b.key)) else { continue };
        let Ok(n) = charlogic::parse_motion_names(&d) else { continue };
        g.add(b.id_base(), n.clone());
        banks.push((b, n));
    }
    // training command lists from the executable
    let elf = game.files.iter().find(|f| f.path.starts_with("SLUS_")).and_then(|f| game.read(f).ok());
    if game.version == crate::version::Version::EvoUsa {
        let secondary = fightdata::parse_secondary_with_items_evo(elf.as_deref().context("Evolution's executable is missing")?, read)?;
        push(&mut items, "secondary.json", &secondary, "Secondary motion".into(), "rig", "Authored cloth and hair chains, lengths and tuning".into(), "SLUS_206.16".into())?;
        let lights = fightdata::parse_dynamic_lights_evo(elf.as_deref().context("Evolution's executable is missing")?)?;
        push(
            &mut items,
            "dynamic_lights.json",
            &lights,
            "Dynamic fighter lights".into(),
            "lights",
            "New York's per-fighter search-light sources and camera-dependent colour parameters".into(),
            "SLUS_206.16".into(),
        )?;
        let fences = fightdata::parse_fences_evo(elf.as_deref().context("Evolution's executable is missing")?)?;
        push(
            &mut items,
            "fences.json",
            &fences,
            "Breakable fences".into(),
            "stages",
            "original panel and post placements and broken remnants".into(),
            "SLUS_206.16".into(),
        )?;
        let facial =
            fightdata::parse_facial_animation_evo(elf.as_deref().context("Evolution's executable is missing")?)?;
        push(
            &mut items,
            "facial_animation.json",
            &facial,
            "Facial animation rig".into(),
            "faces",
            "33-node face rig and per-costume deformation corrections".into(),
            "SLUS_206.16".into(),
        )?;
        let cameras = fightdata::parse_cameras_evo(elf.as_deref().context("Evolution's executable is missing")?)?;
        push(
            &mut items,
            "cameras.json",
            &cameras,
            "Entrance, throw and winner cameras".into(),
            "cameras",
            "authored eye, target, roll and FOV Hermite curves and per-character victory motion mappings".into(),
            "SLUS_206.16".into(),
        )?;
        let command =
            fightdata::parse_command_training_evo(elf.as_deref().context("Evolution's executable is missing")?)?;
        push(
            &mut items,
            "command_training.json",
            &command,
            "Command Training setup".into(),
            "training",
            "exercise placement and facing presets".into(),
            "SLUS_206.16".into(),
        )?;
        let throws = fightdata::parse_throws_evo(elf.as_deref().context("Evolution's executable is missing")?)?;
        push(
            &mut items,
            "throws.json",
            &throws,
            "Throw selection".into(),
            "combat",
            "situation-dependent motion links, basic throws and character reach".into(),
            "SLUS_206.16".into(),
        )?;
        let input = fightdata::parse_input_evo(elf.as_deref().context("Evolution's executable is missing")?)?;
        push(
            &mut items,
            "input.json",
            &input,
            "Motion branch input".into(),
            "input",
            "direction/button conditions and release counters for motion-specific branches".into(),
            "SLUS_206.16".into(),
        )?;
    }
    // (Evolution: these tables are not located in SLUS_206.16 yet)
    let all = game.version.addrs().all_tables;
    if !all {
        eprintln!(
            "  note: {}: VF4's CPU tables do not apply (Evolution: its own CPU tables by symbol, command lists from OTHER/CMTR_*.BIN)",
            game.version.boot()
        );
    }
    let elf_all = elf.as_deref().filter(|_| all);
    let lists = elf_all.and_then(|e| charlogic::parse_training_command_lists(e).ok());
    if let Some(r) = elf.as_deref().and_then(|e| {
        charlogic::parse_reaction_tables(e, &g, game.version).map_err(|e| eprintln!("  warn: reactions: {e:#}")).ok()
    }) {
        push(
            &mut items,
            "reactions.json",
            &r,
            "Hit reaction tables".into(),
            "reactions",
            "victim motion per attack reaction class, hit type and side, from the executable".into(),
            "SLUS_203.23".into(),
        )?;
    }
    if let Some(r) = elf.as_deref().and_then(|e| {
        charlogic::parse_basic_motions(e, &g, game.version).map_err(|e| eprintln!("  warn: basic motions: {e:#}")).ok()
    }) {
        push(
            &mut items,
            "basic_motions.json",
            &r,
            "Basic motion tables".into(),
            "basic",
            "per-character stance, guard, walk, dash and evade motions that resolve class-coded requests".into(),
            "SLUS_203.23".into(),
        )?;
    }
    if let Some(r) =
        elf_all.and_then(|e| charlogic::parse_cpu_ai(e).map_err(|e| eprintln!("  warn: cpu ai: {e:#}")).ok())
    {
        push(
            &mut items,
            "cpu_ai.json",
            &r,
            "Arcade CPU opponent".into(),
            "cpu",
            "difficulty tables, probabilities and per-character action sequences of the arcade CPU".into(),
            "SLUS_203.23".into(),
        )?;
    } else if let Some(r) = elf
        .as_deref()
        .filter(|_| game.version == crate::version::Version::EvoUsa)
        .and_then(|e| charlogic::parse_cpu_ai_evo(e).map_err(|e| eprintln!("  warn: cpu ai: {e:#}")).ok())
    {
        push(
            &mut items,
            "cpu_ai.json",
            &r,
            "CPU opponent (Evolution)".into(),
            "cpu",
            "the rewritten CPU's command sequences and per-character tables, by their symbol names".into(),
            "SLUS_206.16".into(),
        )?;
    }
    if let Some(r) = elf
        .as_deref()
        .filter(|_| game.version == crate::version::Version::EvoUsa)
        .and_then(|e| charlogic::parse_modes_evo(e).map_err(|e| eprintln!("  warn: modes: {e:#}")).ok())
    {
        push(
            &mut items,
            "modes.json",
            &r,
            "Modes and items (Evolution)".into(),
            "modes",
            "costume items, Quest, Training and main menu tables, by their symbol names (docs/modes_evo.md)".into(),
            "SLUS_206.16".into(),
        )?;
    }
    if let Some(l) = &lists {
        push(
            &mut items,
            "command_lists.json",
            l,
            "Command lists (training mode)".into(),
            "commands",
            "move names and button commands per character, from the executable".into(),
            "SLUS_203.23".into(),
        )?;
    }
    let mut motheads: Vec<(String, Value)> = vec![];
    for (b, n) in &banks {
        let mf = format!("MOTHEAD_{}.BIN", b.key);
        let Some(d) = read(&mf) else { continue };
        let parse = if game.version == crate::version::Version::EvoUsa {
            charlogic::parse_mothead_evo
        } else {
            charlogic::parse_mothead
        };
        let mut v = match parse(&d, &n[(b.first - b.id_base()) as usize..], b.first, &g) {
            Ok(m) => json!({"bank": b.key, "mothead": m}),
            Err(e) => {
                eprintln!("  warn: {mf}: {e:#}");
                continue;
            }
        };
        if let Some(sm) = b.smooth.and_then(|s| read(&format!("SMOOTH_{s}.BIN"))) {
            let parse = if game.version == crate::version::Version::EvoUsa {
                charlogic::parse_smooth_evo
            } else {
                charlogic::parse_smooth
            };
            if let Ok(x) = parse(&sm) {
                v["smooth"] = x;
            }
        }
        push(
            &mut items,
            &format!("moves_{}.json", b.key.to_lowercase()),
            &v,
            format!("Moves: {}", b.key),
            "moves",
            format!("{} motions: frame data, damage, hit level, events", n.len()),
            src(&mf),
        )?;
        motheads.push((b.key.to_lowercase(), v["mothead"].clone()));
    }
    // collision and physics tables (docs/collision.md, docs/physics.md)
    if let Some(e) = elf.as_deref() {
        let stage_cols: Vec<(String, Vec<u8>)> = game
            .files
            .iter()
            .filter_map(|f| {
                let n = f.path.rsplit('/').next().unwrap_or(&f.path).to_ascii_uppercase();
                // (Evolution: its own stages' collision, EVOST_*; VF4's stages it keeps as the VS select's old
                // versions, PS2_<code>.MRG's ST_<code>_COL.BIN, as <code>_OLD)
                let n = match game.version {
                    crate::version::Version::Vf4Usa => n,
                    crate::version::Version::EvoUsa => match n.strip_prefix("EVO") {
                        Some(e) => e.to_string(),
                        None => n.strip_suffix("_COL.BIN").map(|c| format!("{c}_OLD_COL.BIN")).unwrap_or_default(),
                    },
                };
                (n.starts_with("ST_") && n.ends_with("_COL.BIN")).then(|| game.read(f).ok().map(|d| (n, d))).flatten()
            })
            .collect();
        let common = motheads
            .iter()
            .find(|(k, _)| *k == charlogic::motion_banks(game.version)[0].key.to_lowercase())
            .map(|(_, v)| v);
        match fightdata::parse_collision(e, &stage_cols, common, game.version) {
            Ok(r) => {
                push(
                    &mut items,
                    "collision.json",
                    &r,
                    "Collision".into(),
                    "collision",
                    "body spheres, limb masks, wall and ring-out motions, stage collision meshes".into(),
                    "SLUS_203.23 + ST_*_COL.BIN".into(),
                )?;
                if game.version == crate::version::Version::EvoUsa {
                    match fightdata::parse_stages_evo(e, &r) {
                        Ok(s) => push(&mut items, "stages.json", &s, "Stages".into(), "stages",
                            "per stage: collision key, ring kind, light block, music, wall sounds, effects; the VS select list".into(), "SLUS_206.16".into())?,
                        Err(e) => eprintln!("  warn: stages: {e:#}"),
                    }
                    match fightdata::parse_arcade_evo(e, game.version.addrs().char_ids) {
                        Ok(a) => push(
                            &mut items,
                            "arcade.json",
                            &a,
                            "Arcade".into(),
                            "arcade",
                            "the four courses' opponents and stages, the CPU's rank by difficulty and stage".into(),
                            "SLUS_206.16".into(),
                        )?,
                        Err(e) => eprintln!("  warn: arcade: {e:#}"),
                    }
                    match fightdata::parse_hud_evo(e) {
                        Ok(h) => push(&mut items, "hud.json", &h, "In-game HUD".into(), "hud",
                            "the HUD pieces' layouts, frames and places, life bars, timer, win marks, round / judge messages".into(), "SLUS_206.16".into())?,
                        Err(e) => eprintln!("  warn: hud: {e:#}"),
                    }
                    match fightdata::parse_flow_evo(e) {
                        Ok(h) => push(&mut items, "flow.json", &h, "Game flow".into(), "flow",
                            "the main menu's items and callbacks, the arcade's progression and ending, Dural's music, continue, the match".into(), "SLUS_206.16".into())?,
                        Err(e) => eprintln!("  warn: flow: {e:#}"),
                    }
                    match fightdata::parse_sounds_evo(e) {
                        Ok(h) => push(&mut items, "sounds.json", &h, "Sound requests".into(), "sounds",
                            "sound id -> bank port, Sesq set / sequence or stream; the ports' banks; per character banks, voice lists and hit sound ids".into(), "SLUS_206.16".into())?,
                        Err(e) => eprintln!("  warn: sounds: {e:#}"),
                    }
                }
            }
            Err(e) => eprintln!("  warn: collision: {e:#}"),
        }
        match fightdata::parse_physics(e, &motheads, game.version) {
            Ok(r) => push(
                &mut items,
                "physics.json",
                &r,
                "Physics".into(),
                "physics",
                "gravity, knockback classes, turn rates, character jump and weight records".into(),
                "SLUS_203.23".into(),
            )?,
            Err(e) => eprintln!("  warn: physics: {e:#}"),
        }
    }
    // the lights the game reads at run time (`stage_light.def`, set_stage_light 0x28ea90; PCSX2: TRA1's in RAM 0x78c2c0)
    if let Some(d) = read("STAGE_LIGHT.DEF") {
        push(
            &mut items,
            "stage_light.json",
            &misc_data::convert_def(&d, "STAGE_LIGHT").1,
            "Stage lights".into(),
            "lights",
            "per stage: the stage's and the fighters' ambient and infinite lights, fog; per fighter adjustments".into(),
            src("STAGE_LIGHT.DEF"),
        )?;
    }
    // AI scripts and command-check tables
    for f in &game.files {
        let name = f.path.rsplit('/').next().unwrap_or(&f.path).to_string();
        let up = name.to_ascii_uppercase();
        let kind = if up.starts_with("CTRL_") || up.starts_with("CTTR_") {
            "ai"
        } else if up.starts_with("CHECKCOMMAND_") {
            "checkcommand"
        } else if up.starts_with("CMTRCC_") {
            // (Evolution: VF4's CHECKCOMMAND beside its CMTR list)
            "checkcommand"
        } else if up.starts_with("CMTR_") && up.ends_with(".BIN") {
            "cmtr"
        } else if up.ends_with(".DEMO") {
            "demo"
        } else {
            continue;
        };
        let Ok(d) = game.read(f) else { continue };
        let r = match kind {
            "ai" if game.version == crate::version::Version::EvoUsa => charlogic::parse_ctrl_evo(&d, &g),
            "ai" => charlogic::parse_ctrl(&d, &g),
            "checkcommand" => charlogic::parse_checkcommand(&d),
            "cmtr" => crate::cmtr::parse(&d),
            _ => {
                let suffix = up.trim_start_matches("CMTR_").trim_end_matches(".DEMO");
                let moves = charlogic::training_char_id(suffix)
                    .and_then(|i| lists.as_ref().map(|l| l["characters"][i]["moves"].clone()));
                charlogic::parse_demo(&d, moves.as_ref())
            }
        };
        match r {
            Ok(v) => {
                let desc = match kind {
                    "ai" => "CPU opponent script (decoded bytecode)",
                    "checkcommand" => "command check table (raw words)",
                    "cmtr" => "command training list: moves, demo inputs, motions",
                    _ => "training-mode demo inputs per move",
                };
                push(
                    &mut items,
                    &format!("{}.json", up.to_lowercase()),
                    &v,
                    name.clone(),
                    kind,
                    desc.into(),
                    f.path.clone(),
                )?;
            }
            Err(e) => eprintln!("  warn: {}: {e:#}", f.path),
        }
    }
    Ok(items)
}

/// Resolve a model's texture/material IDs to embedded textures or flat colours.
/// The 0x0b argument indexes the model's material table, whose records point into the bank
/// paired with this model file (.tex_gz for .lnk_gz when present, else .tex).
/// Returns (textures by ID, unresolved IDs, material table present, bank path).
pub fn model_textures(
    path: &str,
    d: &[u8],
    m: &model::Model,
    banks: &HashMap<String, Arc<Vec<Option<gltf::TexRef>>>>,
) -> (HashMap<u32, gltf::TexRef>, Vec<u32>, bool, Option<String>) {
    let f_path = path;
    // The 0x0b argument indexes the model's material table, whose records point into the
    // bank paired with this model file (.tex_gz for .lnk_gz when present, else .tex).
    let mut texs: HashMap<u32, gltf::TexRef> = HashMap::new();
    let mut missing = vec![];
    let mats = texid::parse_materials(&d).ok().filter(|m| !m.is_empty());
    let bank_key = texid::bank_path_for(f_path, banks.keys());
    let bank = bank_key.as_ref().and_then(|k| banks.get(k));
    let stem = stem_path(f_path.trim_end_matches("_GZ"));
    let shared = if mats.is_none() { shared_bank(banks, &stem) } else { None };
    for t in m.textures_used() {
        let tr = match &mats {
            Some(mats) => match mats.get(t as usize) {
                Some(mt) if mt.tex < 0 => {
                    let c = mt.diffuse_rgba8();
                    Some(gltf::TexRef {
                        png: vec![],
                        alpha: 0,
                        size: (0, 0),
                        color: [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0],
                        ambient: mt.ambient_ratio(),
                        specular: std::array::from_fn(|i| mt.specular[i] as f32 / 255.0), spec_power: mt.spec_power, mapping_flags: mt.mapping_flags,
                    })
                }
                // the material's diffuse (0xff = white) lights the texture: Lion's dark vest, blue wristbands
                Some(mt) => bank.and_then(|b| b.get(mt.tex as usize)).and_then(|x| x.as_ref()).map(|r| {
                    let c = mt.diffuse.map(|c| c as f32 / 255.0);
                    gltf::TexRef {
                        png: r.png.clone(),
                        alpha: r.alpha,
                        color: [c[0], c[1], c[2], 1.0],
                        size: r.size,
                        ambient: mt.ambient_ratio(),
                        specular: std::array::from_fn(|i| mt.specular[i] as f32 / 255.0), spec_power: mt.spec_power, mapping_flags: mt.mapping_flags,
                    }
                }),
                None => None,
            },
            None => bank
                .and_then(|b| b.get(t as usize))
                .and_then(|x| x.as_ref())
                .or_else(|| shared.as_ref().and_then(|b| b.get(t as usize)).and_then(|x| x.as_ref()))
                .map(|r| gltf::TexRef {
                    png: r.png.clone(),
                    alpha: r.alpha,
                    color: [1.0; 4],
                    size: r.size,
                    ambient: 1.0,
                    specular: [0.0; 3], spec_power: 2.0, mapping_flags: 0,
                }),
        };
        match tr {
            Some(tr) => {
                texs.insert(t, tr);
            }
            None => missing.push(t),
        }
    }
    let mats_ok = mats.is_some();
    (texs, missing, mats_ok, bank_key)
}

/// Read and parse a model by game path, preferring the `.lnk_gz` revision the game loads.
pub fn load_model(game: &Game, stem: &str) -> Option<(String, Vec<u8>, model::Model)> {
    for ext in [".LNK_GZ", ".LNK", ".PLY_GZ", ".PLY"] {
        let path = format!("{stem}{ext}");
        if let Some(f) = game.files.iter().find(|f| f.path == path) {
            let raw = game.read(f).ok()?;
            let d = maybe_gunzip(&raw).ok()?.unwrap_or(raw);
            let m = model::parse(&d).ok()?;
            return Some((path, d, m));
        }
    }
    None
}

/// True when some triangle of `m` covers `p` (in x/z) within `tol` of its height.
pub fn covers_point(m: &model::Model, p: [f32; 3], tol: f32) -> bool {
    let side = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| (a[0] - c[0]) * (b[2] - c[2]) - (b[0] - c[0]) * (a[2] - c[2]);
    m.objects.iter().any(|o| {
        o.prims.iter().any(|pr| {
            pr.tris.iter().any(|t| {
                let [a, b, c] = t.map(|i| o.verts[i as usize].pos);
                let (d1, d2, d3) = (side(p, a, b), side(p, b, c), side(p, c, a));
                let inside = !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0));
                inside && ((a[1] + b[1] + c[1]) / 3.0 - p[1]).abs() < tol
            })
        })
    })
}

/// A translucent surface over the collision floor polygons (fighting area) at `y`.
pub fn collision_floor(c: &misc_data::Col, y: f32, color: [f32; 4]) -> (model::Object, gltf::TexRef) {
    let mut verts = vec![];
    let mut tris = vec![];
    for f in c.faces.iter().filter(|f| misc_data::col_category(f) == "floor") {
        let base = verts.len() as u32;
        for &vi in &f.verts {
            let v = c.verts[vi];
            verts.push(model::Vertex {
                pos: [v[0], y, v[2]],
                nrm: Some([0.0, 1.0, 0.0]),
                uv: None,
                col: None,
                wset: None,
            });
        }
        for k in 1..f.verts.len().saturating_sub(1) as u32 {
            tris.push([base, base + k, base + k + 1]);
        }
    }
    let prims = if tris.is_empty() {
        vec![]
    } else {
        vec![model::Prim {
            texture: Some(0),
            blend: true,
            additive: false,
            clamp: (false, false),
            region: [None, None],
            tris,
        }]
    };
    (
        model::Object {
            name: "ring_surface (reconstructed)".into(),
            verts,
            prims,
            weight_sets: vec![],
            group: None,
            flags: 0,
        },
        gltf::TexRef { png: vec![], alpha: 0, size: (0, 0), color, ambient: 1.0, specular: [0.0; 3], spec_power: 2.0, mapping_flags: 0 },
    )
}

pub const HAND_TEX_BASE: u32 = 90_000;

/// Attach the 8 hand shapes of a SHAPE_*_TE model (right hand, in hand-joint space) to both hand
/// joints; the left hand is the mirror image across the body's X = 0 plane. Placeholder hand
/// objects (`k_te_l`/`k_te_r` from add-on parts) are removed. Returns false if nothing was attached.
pub fn attach_hands(m: &mut model::Model, hands: &model::Model) -> bool {
    let joint = |n: &str| m.joints.iter().find(|j| j.name == n).map(|j| j.inv_bind);
    let (Some(ib_l), Some(ib_r)) = (joint("k_te_l"), joint("k_te_r")) else { return false };
    let Some(bind_r) = gltf::invert(&ib_r) else { return false };
    let mirror: gltf::M4 = [-1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    // left-hand local = inv_bind_l * mirror_x * bind_r * right-hand local
    let to_left = gltf::mul(&ib_l, &gltf::mul(&mirror, &bind_r));
    let xf = |a: &gltf::M4, p: [f32; 3], w: f32| {
        [0, 1, 2].map(|r| a[r] * p[0] + a[4 + r] * p[1] + a[8 + r] * p[2] + a[12 + r] * w)
    };
    let mut groups: Vec<Vec<model::Object>> = (0..8).map(|_| vec![]).collect();
    for o in &hands.objects {
        let digits: String =
            o.name.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
        let Ok(k) = digits.parse::<usize>() else { continue };
        if k < 8 && !o.prims.is_empty() {
            let mut o = o.clone();
            o.weight_sets.clear();
            for v in &mut o.verts {
                v.wset = None;
            }
            for p in &mut o.prims {
                p.texture = p.texture.map(|t| t + HAND_TEX_BASE);
            }
            groups[k].push(o);
        }
    }
    if groups.iter().all(|g| g.is_empty()) {
        return false;
    }
    m.objects.retain(|o| o.name != "k_te_l" && o.name != "k_te_r");
    for (k, objs) in groups.into_iter().enumerate() {
        let left: Vec<model::Object> = objs
            .iter()
            .map(|o| {
                let mut l = o.clone();
                l.name = format!("{}_L", o.name);
                for v in &mut l.verts {
                    v.pos = xf(&to_left, v.pos, 1.0);
                    v.nrm = v.nrm.map(|n| xf(&to_left, n, 0.0));
                }
                for p in &mut l.prims {
                    for t in &mut p.tris {
                        t.swap(1, 2); // mirroring flips the winding
                    }
                }
                l
            })
            .collect();
        m.attachments.push(model::Attachment {
            joint: "k_te_l".into(),
            group: gltf::hand_group(0, k),
            visible: k == 0,
            objects: left,
        });
        m.attachments.push(model::Attachment {
            joint: "k_te_r".into(),
            group: gltf::hand_group(1, k),
            visible: k == 0,
            objects: objs,
        });
    }
    true
}

/// Cloth and hair chains (`j_ex_*` helper bones) are authored sticking out (Kage's hood tail points
/// straight back, Lau's sash sideways); the game's cloth physics lets them hang. Approximate
/// gravity: for each chain root (a helper bone whose parent is not a helper) whose skinned geometry
/// lies mostly sideways, rotate the whole chain about the root so it hangs down. Returns the
/// inverse bind matrices to pose with (unchanged for every other joint).
pub fn cloth_droop(model: &model::Model, worlds: &[gltf::M4], parents: &[Option<usize>]) -> Vec<gltf::M4> {
    let nj = model.joints.len();
    let mut out: Vec<gltf::M4> = model.joints.iter().map(|j| j.inv_bind).collect();
    let helper = |i: usize| model.joints[i].name.starts_with("j_ex");
    // chain root of every helper joint
    let root_of = |mut i: usize| -> Option<usize> {
        if !helper(i) {
            return None;
        }
        while let Some(p) = parents[i] {
            if !helper(p) {
                break;
            }
            i = p;
        }
        Some(i)
    };
    let mut roots: Vec<Option<usize>> = (0..nj).map(root_of).collect();
    // helpers sharing vertices form one cloth piece: union them, keeping as root the member
    // nearest to a body bone (the attachment end)
    let mut uf: Vec<usize> = (0..nj).collect();
    fn find(uf: &mut Vec<usize>, x: usize) -> usize {
        let mut r = x;
        while uf[r] != r {
            r = uf[r];
        }
        uf[x] = r;
        r
    }
    for o in &model.objects {
        for set in &o.weight_sets {
            let hs: Vec<usize> = set
                .iter()
                .filter(|(b, w)| *w > 0.0 && (*b as usize) < nj)
                .filter_map(|(b, _)| roots[*b as usize])
                .collect();
            for w in hs.windows(2) {
                let (a, b) = (find(&mut uf, w[0]), find(&mut uf, w[1]));
                uf[a] = b;
            }
        }
    }
    let body_dist = |j: usize| -> f32 {
        let p = parents[j].unwrap_or(j);
        let d = [worlds[j][12] - worlds[p][12], worlds[j][13] - worlds[p][13], worlds[j][14] - worlds[p][14]];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    };
    let mut best: HashMap<usize, usize> = HashMap::new();
    for j in 0..nj {
        if let Some(r) = roots[j] {
            let g = find(&mut uf, r);
            let e = best.entry(g).or_insert(r);
            if body_dist(r) < body_dist(*e) {
                *e = r;
            }
        }
    }
    for j in 0..nj {
        if let Some(r) = roots[j] {
            let g = find(&mut uf, r);
            roots[j] = Some(best[&g]);
        }
    }
    // centroid of vertices mostly weighted to each chain
    let mut acc: HashMap<usize, ([f32; 3], f32)> = HashMap::new();
    for o in &model.objects {
        for v in &o.verts {
            let Some(set) = v.wset.and_then(|w| o.weight_sets.get(w as usize)) else { continue };
            let mut per: HashMap<usize, f32> = HashMap::new();
            for &(b, w) in set {
                if let Some(Some(r)) = roots.get(b as usize) {
                    *per.entry(*r).or_default() += w;
                }
            }
            for (r, w) in per {
                if w >= 0.5 {
                    let e = acc.entry(r).or_insert(([0.0; 3], 0.0));
                    for k in 0..3 {
                        e.0[k] += v.pos[k];
                    }
                    e.1 += 1.0;
                }
            }
        }
    }
    for (r, (sum, n)) in acc {
        if n < 4.0 {
            continue;
        }
        let pivot = [worlds[r][12], worlds[r][13], worlds[r][14]];
        let d = [sum[0] / n - pivot[0], sum[1] / n - pivot[1], sum[2] / n - pivot[2]];
        let h = (d[0] * d[0] + d[2] * d[2]).sqrt();
        let len = (h * h + d[1] * d[1]).sqrt();
        // only chains reaching well out sideways, not hanging or short ones
        if h < 0.2 || d[1] < -h * 0.7 {
            continue;
        }
        // target: mostly down, keeping a little of the outward direction
        let t = [d[0] / h * 0.3, -1.0, d[2] / h * 0.3];
        let tl = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
        let (a, b) = ([d[0] / len, d[1] / len, d[2] / len], [t[0] / tl, t[1] / tl, t[2] / tl]);
        let axis = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let s = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        if s < 1e-4 {
            continue;
        }
        let c = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let k = [axis[0] / s, axis[1] / s, axis[2] / s];
        let ang = s.atan2(c);
        let (sn, cs) = ang.sin_cos();
        let v = 1.0 - cs;
        // rotation about axis k (column-major), then about the pivot
        let r3 = [
            cs + k[0] * k[0] * v,
            k[1] * k[0] * v + k[2] * sn,
            k[2] * k[0] * v - k[1] * sn,
            k[0] * k[1] * v - k[2] * sn,
            cs + k[1] * k[1] * v,
            k[2] * k[1] * v + k[0] * sn,
            k[0] * k[2] * v + k[1] * sn,
            k[1] * k[2] * v - k[0] * sn,
            cs + k[2] * k[2] * v,
        ];
        let mut rot: gltf::M4 = gltf::IDENT;
        for col in 0..3 {
            for row in 0..3 {
                rot[col * 4 + row] = r3[col * 3 + row];
            }
        }
        for row in 0..3 {
            rot[12 + row] = pivot[row] - (r3[row] * pivot[0] + r3[3 + row] * pivot[1] + r3[6 + row] * pivot[2]);
        }
        for j in 0..nj {
            if roots[j] == Some(r) {
                if let Some(ib) = gltf::invert(&gltf::mul(&rot, &worlds[j])) {
                    out[j] = ib;
                }
            }
        }
    }
    out
}

/// `d_*` objects are ribbons the game simulates (headband tails, Kage's hood scarf). They are
/// authored sticking straight out; rotate each about its attachment end (the vertex nearest to the
/// joint it is skinned to) so it hangs down, slanting slightly back the way it pointed.
pub fn hang_ribbons(m: &mut model::Model) {
    let jpos: Vec<[f32; 3]> =
        m.joints.iter().map(|j| gltf::invert(&j.inv_bind).map(|w| [w[12], w[13], w[14]]).unwrap_or([0.0; 3])).collect();
    for o in m.objects.iter_mut().filter(|o| o.name.starts_with("d_") && !o.verts.is_empty()) {
        // dominant joint
        let mut tally = std::collections::BTreeMap::<usize, f32>::new();
        for v in &o.verts {
            if let Some(set) = v.wset.and_then(|w| o.weight_sets.get(w as usize)) {
                for &(b, w) in set {
                    if (b as usize) < jpos.len() && w > 0.0 {
                        *tally.entry(b as usize).or_default() += w;
                    }
                }
            }
        }
        let Some((jb, _)) = tally.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)) else { continue };
        let jp = jpos[jb];
        let dist = |p: [f32; 3]| (p[0] - jp[0]).powi(2) + (p[1] - jp[1]).powi(2) + (p[2] - jp[2]).powi(2);
        let pivot = o.verts.iter().map(|v| v.pos).min_by(|a, b| dist(*a).total_cmp(&dist(*b))).unwrap();
        let n = o.verts.len() as f32;
        let c = o.verts.iter().fold([0f32; 3], |a, v| [a[0] + v.pos[0] / n, a[1] + v.pos[1] / n, a[2] + v.pos[2] / n]);
        let d = [c[0] - pivot[0], c[1] - pivot[1], c[2] - pivot[2]];
        let h = (d[0] * d[0] + d[2] * d[2]).sqrt();
        if h < 0.1 || d[1] < -h * 0.7 {
            continue;
        }
        let len = (h * h + d[1] * d[1]).sqrt();
        let t = [d[0] / h * 0.35, -1.0, d[2] / h * 0.35];
        let tl = (t[0] * t[0] + 1.0 + t[2] * t[2]).sqrt();
        let (a, b) = ([d[0] / len, d[1] / len, d[2] / len], [t[0] / tl, t[1] / tl, t[2] / tl]);
        let ax = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let sn = (ax[0] * ax[0] + ax[1] * ax[1] + ax[2] * ax[2]).sqrt();
        if sn < 1e-4 {
            continue;
        }
        let k = [ax[0] / sn, ax[1] / sn, ax[2] / sn];
        let cs = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let v1 = 1.0 - cs;
        // Rodrigues rotation (sin = sn, cos = cs)
        let rot = |p: [f32; 3]| {
            let kxp = [k[1] * p[2] - k[2] * p[1], k[2] * p[0] - k[0] * p[2], k[0] * p[1] - k[1] * p[0]];
            let kd = k[0] * p[0] + k[1] * p[1] + k[2] * p[2];
            [0, 1, 2].map(|i| p[i] * cs + kxp[i] * sn + k[i] * kd * v1)
        };
        for v in &mut o.verts {
            let r = rot([v.pos[0] - pivot[0], v.pos[1] - pivot[1], v.pos[2] - pivot[2]]);
            v.pos = [r[0] + pivot[0], r[1] + pivot[1], r[2] + pivot[2]];
            v.nrm = v.nrm.map(rot);
        }
    }
}

/// A texture bank (`TEX` / `TEX_GZ` file path) -> its decoded entries.
pub type Banks = HashMap<String, Arc<Vec<Option<gltf::TexRef>>>>;

/// The costume items each body wears (`CH_<code>` -> item model stems): Evolution's executable defaults, VF4's
/// `ROB_OPTION.DEF` (its text `rob_text`).
pub fn costume_items(game: &Game, rob_text: &str) -> HashMap<String, Vec<String>> {
    let addrs = game.version.addrs();
    match addrs.items {
        // Evolution: the executable's default items (no ROB_OPTION.DEF)
        Some(_) => game
            .files
            .iter()
            .find(|f| f.path.starts_with("SLUS_"))
            .and_then(|f| game.read(f).ok())
            .and_then(|e| {
                crate::fighters::default_items(&e, &addrs).map_err(|e| eprintln!("  warn: costume items: {e:#}")).ok()
            })
            .unwrap_or_default(),
        None => crate::fighters::rob_options(rob_text),
    }
}

/// Evolution's every costume item a player can put on, per robot name (`fighters::all_items`), and the rigid ones'
/// joints (`fighters::rigid_items`); VF4's: none.
pub fn all_costume_items(game: &Game) -> (HashMap<String, Vec<String>>, HashMap<String, String>) {
    let addrs = game.version.addrs();
    addrs
        .items
        .and_then(|_| game.files.iter().find(|f| f.path.starts_with("SLUS_")))
        .and_then(|f| game.read(f).ok())
        .and_then(|e| {
            Some((crate::fighters::all_items(&e, &addrs).ok()?, crate::fighters::rigid_items(&e, &addrs).ok()?))
                .or_else(|| {
                    eprintln!("  warn: costume items: not read");
                    None
                })
        })
        .unwrap_or_default()
}

/// A rigid item (no skin; `fighters::rigid_items`): its vertices put from `joint`'s own space into the body's bind
/// pose and weighted to that joint alone, as the game draws it on that joint.
fn pin_rigid(item: &mut model::Model, body: &model::Model, joint: &str) {
    let Some(j) = body.joints.iter().find(|j| j.name == joint) else { return };
    let Some(w) = gltf::invert(&j.inv_bind) else { return };
    if item.objects.iter().any(|o| !o.weight_sets.is_empty()) {
        return;
    }
    let [a0, a1, a2, _, b0, b1, b2, _, c0, c1, c2, _, d0, d1, d2, _] = w;
    let tf = |[x, y, z]: [f32; 3], t: f32| {
        [a0 * x + b0 * y + c0 * z + t * d0, a1 * x + b1 * y + c1 * z + t * d1, a2 * x + b2 * y + c2 * z + t * d2]
    };
    item.joints = vec![model::Joint { name: joint.into(), inv_bind: j.inv_bind }];
    for o in &mut item.objects {
        o.weight_sets = vec![[(0, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]];
        for v in &mut o.verts {
            v.pos = tf(v.pos, 1.0);
            v.nrm = v.nrm.map(|n| tf(n, 0.0));
            v.wset = Some(0);
        }
    }
}

/// Costume `code`'s `items` one by one, each alone on the body's joints (the body's binds, an item's own joints after
/// them) and recoloured as the costume: the pieces `rob_option_load` puts on at their body positions. Items without
/// a model file are left out. An item whose record names colours (`fighters::item_colours`, `set_item_color`
/// 0x2b7300) has its own change baked in and returns the body's textures it changes (material key, texture).
pub fn fighter_items(
    game: &Game,
    banks: &Banks,
    rigid: &HashMap<String, String>,
    item_colours: &HashMap<String, (u32, [u8; 3])>,
    dir: &str,
    fdir: &str,
    ci: usize,
    code: &str,
    items: &[String],
) -> Vec<(String, model::Model, HashMap<u32, gltf::TexRef>, Vec<(u32, gltf::TexRef)>)> {
    let Some((bp, bd, body)) = load_model(game, &format!("{dir}/PS2CH_{code}")) else { return vec![] };
    let colours = default_colours(game, dir, fdir, ci, code).unwrap_or_default();
    let (mut body_tex, _, _, body_bank) = model_textures(&bp, &bd, &body, banks);
    recolour(game, &colours, &bd, body_bank.clone(), banks, &mut body_tex);
    let file =
        |m: &str| game.files.iter().find(|f| f.path == format!("{dir}/{m}_{code}.BIN")).and_then(|f| game.read(f).ok());
    let (k, j) = (file("K"), file("J"));
    let set = |position: u8, set: u8| -> Vec<fighters::ColourChange> {
        let (Some(k), Some(j)) = (&k, &j) else { return vec![] };
        if position == 0xff || set == 0xff {
            return vec![];
        }
        fighters::colour_set(k, j, position as usize, set as usize).unwrap_or_else(|e| {
            eprintln!("  warn: {dir} costume {code} colour {position} / {set:#x}: {e:#}");
            vec![]
        })
    };
    let skeleton = || model::Model {
        joints: body.joints.iter().map(|j| model::Joint { name: j.name.clone(), inv_bind: j.inv_bind }).collect(),
        ..Default::default()
    };
    items
        .iter()
        .filter_map(|item| {
            let (ip, id, mut im) = load_model(game, &format!("{dir}/{item}"))?;
            let (mut it, _, _, ik) = model_textures(&ip, &id, &im, banks);
            let (pos, [b1, b2, b3]) = item_colours.get(item).copied().unwrap_or((0, [0xff; 3]));
            let own: Vec<_> = colours.iter().copied().chain(set(4 + pos as u8, b3)).collect();
            recolour(game, &own, &id, ik, banks, &mut it);
            // the body's textures this item recolours (colchg position +1, set +2), as the costume shows them
            let mut changed = vec![];
            let body_set = set(b1, b2);
            if !body_set.is_empty() {
                let mut bt = body_tex.clone();
                recolour(game, &body_set, &bd, body_bank.clone(), banks, &mut bt);
                let mut keys: Vec<_> = bt
                    .keys()
                    .copied()
                    .filter(|m| body_tex.get(m).map(|t| &t.png) != bt.get(m).map(|t| &t.png))
                    .collect();
                keys.sort();
                changed = keys.into_iter().filter_map(|m| Some((m, bt.remove(&m)?))).collect();
            }
            if let Some(j) = rigid.get(item) {
                pin_rigid(&mut im, &body, j);
            }
            let (mut m, t) = crate::fighters::merge(vec![(skeleton(), HashMap::new()), (im, it)]);
            hang_ribbons(&mut m);
            Some((item.clone(), m, t, changed))
        })
        .collect()
}

/// A costume's face expressions besides the default `t_kao_00` (`t_kao_01` .. `03`, dropped from the assembled fighter)
/// each alone on the body's joints, as `rob_face_set` 0x1fc380 swaps them (gameplay/faces.json).
pub fn fighter_faces(
    game: &Game,
    banks: &Banks,
    dir: &str,
    fdir: &str,
    ci: usize,
    code: &str,
) -> Vec<(String, model::Model, HashMap<u32, gltf::TexRef>)> {
    let Some((bp, bd, body)) = load_model(game, &format!("{dir}/PS2CH_{code}")) else { return vec![] };
    let colours = default_colours(game, dir, fdir, ci, code).unwrap_or_default();
    let mut out = vec![];
    for n in 1..4 {
        let objects: Vec<_> =
            body.objects.iter().filter(|o| fighters::face_variant(&o.name) == Some(n)).cloned().collect();
        if objects.is_empty() {
            continue;
        }
        let joints =
            || body.joints.iter().map(|j| model::Joint { name: j.name.clone(), inv_bind: j.inv_bind }).collect();
        let only = model::Model { objects, joints: joints(), ..Default::default() };
        let skeleton = model::Model { joints: joints(), ..Default::default() };
        let (mut bt, _, _, bk) = model_textures(&bp, &bd, &body, banks);
        recolour(game, &colours, &bd, bk, banks, &mut bt);
        let (m, t) = crate::fighters::merge_ex(vec![(skeleton, HashMap::new()), (only, bt)], false);
        out.push((format!("{code}_KAO_{n:02}"), m, t));
    }
    out
}

/// Authored talking face, with only joints used by the mesh. Its vertices are
/// already in body bind space; the runtime applies head skinning plus the
/// facial rig's translation deltas (apply_face_mesh_mat), not a second bind.
pub fn fighter_talking_face(
    game: &Game,
    banks: &Banks,
    dir: &str,
    fdir: &str,
    ci: usize,
    code: &str,
) -> Option<(model::Model, HashMap<u32, gltf::TexRef>)> {
    let (path, data, mut m) = load_model(game, &format!("{dir}/KAO_{code}"))?;
    let (mut tex, _, _, bank) = model_textures(&path, &data, &m, banks);
    recolour(game, &default_colours(game, dir, fdir, ci, code).unwrap_or_default(), &data, bank, banks, &mut tex);
    let mut used = std::collections::BTreeSet::new();
    for o in &m.objects {
        for set in &o.weight_sets {
            for &(j, w) in set {
                if w > 0.0 {
                    used.insert(j);
                }
            }
        }
    }
    if used.is_empty() {
        return None;
    }
    let map: HashMap<_, _> = used.iter().enumerate().map(|(i, &j)| (j, i as u32)).collect();
    for o in &mut m.objects {
        for set in &mut o.weight_sets {
            for (j, w) in set {
                *j = if *w > 0.0 { map[j] } else { 0 };
            }
        }
    }
    m.joints = used
        .iter()
        .map(|&i| model::Joint { name: m.joints[i as usize].name.clone(), inv_bind: crate::rig::identity() })
        .collect();
    Some((m, tex))
}

/// Shun's gourd's joint, and the last link of the cord it hangs from (pp_hyoutan puts it in a hand).
const GOURD: &str = "t_hyoutan";
const GOURD_CORD: &str = "j_ex_29";

/// A fighter's costume `code` (in `VF4FILES/CH_<dir>`) as the game shows it: body, costume items, hands; with its
/// textures and the files it is made of.
pub fn fighter(
    game: &Game,
    banks: &Banks,
    options: &HashMap<String, Vec<String>>,
    rigid: &HashMap<String, String>,
    dir: &str,
    fdir: &str,
    ci: usize,
    code: &str,
) -> Option<(model::Model, HashMap<u32, gltf::TexRef>, Vec<String>)> {
    let (bpath, bd, body) = load_model(game, &format!("{dir}/PS2CH_{code}"))?;
    let colours = default_colours(game, dir, fdir, ci, code).unwrap_or_else(|e| {
        eprintln!("  warn: {dir} costume {code} colours: {e:#}");
        vec![]
    });
    let (mut bt, _, _, bk) = model_textures(&bpath, &bd, &body, banks);
    recolour(game, &colours, &bd, bk, banks, &mut bt);
    let mut parts = vec![(body, bt)];
    let mut used = vec![bpath.clone()];
    for item in options.get(&format!("CH_{code}")).into_iter().flatten() {
        if let Some((ip, id, mut im)) = load_model(game, &format!("{dir}/{item}")) {
            if let (Some(j), Some((b, _))) = (rigid.get(item), parts.first()) {
                pin_rigid(&mut im, b, j);
            }
            let (mut it, _, _, ik) = model_textures(&ip, &id, &im, banks);
            recolour(game, &colours, &id, ik, banks, &mut it);
            parts.push((im, it));
            used.push(ip);
        }
    }
    // Shun's gourd is in none of the item lists (sh3_hyoutan_data: JOHA_00 goes with the default clothes)
    let cord = parts.first().and_then(|(b, _)| b.joints.iter().find(|j| j.name == GOURD_CORD)).map(|j| j.inv_bind);
    if let (true, Some(cord)) = (matches!(code, "SH3" | "SH4") && parts.len() > 1, cord)
        && let Some((ip, id, mut im)) = load_model(game, &format!("{dir}/{code}_JOHA_00"))
    {
        let (mut it, _, _, ik) = model_textures(&ip, &id, &im, banks);
        recolour(game, &colours, &id, ik, banks, &mut it);
        // its long axis lies along the cord's last link, a quarter turn about it (hyoutan_xang 0x4000)
        let turn = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let hung = model::Joint { name: GOURD.into(), inv_bind: gltf::mul(&turn, &cord) };
        pin_rigid(&mut im, &model::Model { joints: vec![hung], ..Default::default() }, GOURD);
        parts.push((im, it));
        used.push(ip);
    }
    let (mut merged, mut texs) = crate::fighters::merge(parts);
    hang_ribbons(&mut merged);
    // hands: the body ends at the wrist; the game draws one of 8 hand shapes from
    // SHAPE_<code>_TE per hand (00 fist .. 07 open), chosen per frame by the motion
    if let Some((hp, hd, hm)) = load_model(game, &format!("{dir}/SHAPE_{code}_TE")) {
        let (ht, ..) = model_textures(&hp, &hd, &hm, banks);
        if attach_hands(&mut merged, &hm) {
            for (id, t) in ht {
                texs.insert(id + HAND_TEX_BASE, t);
            }
            used.push(hp);
        }
    }
    Some((merged, texs, used))
}

/// A stage (`code`, model files `VF4FILES/STAGE/<prefix><code>`) as rigid scenery, with its textures, the files it is
/// made of, the ring floor's height and what of it was rebuilt from the collision (mirror, water, glass floors).
pub fn arena(
    game: &Game,
    banks: &Banks,
    code: &str,
    stage_prefix: &str,
) -> Option<(model::Model, HashMap<u32, gltf::TexRef>, Vec<String>, f32, Option<&'static str>)> {
    let mut parts = vec![];
    let mut used = vec![];
    if let Some((p, d, m)) = load_model(game, &format!("VF4FILES/STAGE/{stage_prefix}{code}")) {
        let (t, ..) = model_textures(&p, &d, &m, banks);
        parts.push((m, t));
        used.push(p);
    }
    if parts.is_empty() {
        return None;
    }
    // ring floor height from the stage collision (the authoritative fighting plane)
    let col = game
        .files
        .iter()
        .find(|f| {
            f.path.ends_with(&format!("/{}ST_{code}_COL.BIN", if stage_prefix == "EVOPS2_ST_" { "EVO" } else { "" }))
                || (code == "TRA" && f.path.ends_with("/ST_TRA1_COL.BIN"))
        })
        .and_then(|f| game.read(f).ok())
        .and_then(|d| misc_data::parse_col(&d).ok());
    let floor_y = col
        .as_ref()
        .map(|c| misc_data::col_to_json(c, code)["floor_height"].as_f64().unwrap_or(4.0) as f32)
        .unwrap_or(4.0);
    let mut reconstructed = None;
    if code == "UMI" && stage_prefix == "EVOPS2_ST_" {
        let (obj, tex) = crate::sand::export(game, banks).ok()?;
        parts.push((model::Model { objects: vec![obj], ..Default::default() }, HashMap::from([(0, tex)])));
        reconstructed = Some("initial sand surface");
    }
    if let Some(c) = &col {
        let samples = [[0.0, 0.0], [2.0, 2.0], [-2.0, -1.0], [3.0, -2.5], [-2.5, 3.0]];
        let covered = samples.iter().filter(|[x, z]| covers_point(&parts[0].0, [*x, floor_y, *z], 0.7)).count();
        if covered <= 1 && reconstructed.is_none() {
            // Palace (mirror floor), Island (water) and Aquarium (glass): the game draws the
            // fighting surface at run time; rebuild it from the collision floor polygons
            let (what, color) = match code {
                "VIP" => ("reflective floor", [0.10, 0.09, 0.14, 0.38]),
                "UMI" => ("water surface", [0.45, 0.72, 0.78, 0.42]),
                _ => ("glass floor", [0.62, 0.82, 0.92, 0.28]),
            };
            // (the water stands a centimetre under the rim that the collision floor also covers, or the two flicker)
            let (obj, tex) = collision_floor(c, if code == "UMI" { floor_y - 0.01 } else { floor_y }, color);
            if !obj.prims.is_empty() {
                let mut t = HashMap::new();
                t.insert(0u32, tex);
                parts.push((model::Model { objects: vec![obj], ..Default::default() }, t));
                reconstructed = Some(what);
            }
        }
    }
    let (merged, texs) = crate::fighters::merge_ex(parts, false);
    // stages are rigid scenery: drop the per-object matrix list so no skin is written
    let merged = model::Model { objects: merged.objects, scenery: true, ..Default::default() };
    Some((merged, texs, used, floor_y, reconstructed))
}

/// A stage's effect objects (Evolution: `STAGE/EVOEF_<code>` and `EVOEF2_<code>`, members of its EVOPS2_ST_<code>
/// archive; the `efc_*` effects put them by object number: ROME's sky, TRA's fence posts, ...): per file its rigid
/// model (objects `obj_<n>` as in the stage glbs) and its GID group names.
pub fn effect_models(
    game: &Game,
    banks: &Banks,
    code: &str,
) -> Vec<(String, model::Model, HashMap<u32, gltf::TexRef>, Vec<String>)> {
    let mut out = vec![];
    // (`EF_<code>`: VF4's own, which Evolution keeps for its old arenas: the castle's flags, the dojo's skies, ...)
    for prefix in ["EVOEF_", "EVOEF2_", "EF_"] {
        let stem = format!("VF4FILES/STAGE/{prefix}{code}");
        let Some((p, d, m)) = load_model(game, &stem) else { continue };
        let (t, ..) = model_textures(&p, &d, &m, banks);
        let (merged, texs) = crate::fighters::merge_ex(vec![(m, t)], false);
        let gid = game
            .files
            .iter()
            .find(|f| f.path == format!("{stem}.GID"))
            .and_then(|f| game.read(f).ok())
            .and_then(|d| misc_data::parse_gid(&d).ok())
            .unwrap_or_default();
        out.push((
            format!("{prefix}{code}"),
            model::Model { objects: merged.objects, scenery: true, ..Default::default() },
            texs,
            gid,
        ));
    }
    out
}

/// The colour changes of a costume without a player card (`fighters::default_colours`), from its archive's members k
/// and j; none for VF4 (no such members).
pub fn default_colours(
    game: &Game,
    dir: &str,
    fdir: &str,
    costume: usize,
    code: &str,
) -> Result<Vec<fighters::ColourChange>> {
    let file = |m: &str| game.files.iter().find(|f| f.path == format!("{dir}/{m}_{code}.BIN"));
    let (Some(k), Some(j)) = (file("K"), file("J")) else { return Ok(vec![]) };
    fighters::default_colours(fdir, costume, &game.read(k)?, &game.read(j)?)
}

/// Evolution changes a fighter's textures as it loads them (`make_texture_list2` 0x1d8690): the bank entry whose id
/// (`fighters::bank_ids`) is a change's key takes the pixels of the entry with the swap id, then `change_pixel_color`
/// 0x1d9e30 (`fighters::tune_texel_hls`) unless lum, sat and hue are all 0; a change's material colour is baked into
/// the pixels. Every material on that entry shows it.
pub fn recolour(
    game: &Game,
    changes: &[fighters::ColourChange],
    model: &[u8],
    bank: Option<String>,
    banks: &Banks,
    texs: &mut HashMap<u32, gltf::TexRef>,
) {
    if changes.is_empty() {
        return;
    }
    let r = (|| -> Result<()> {
        let Some(bank) = bank else { return Ok(()) };
        let f = game.files.iter().find(|f| f.path == bank).context("no bank file")?;
        let raw = game.read(f)?;
        let Some(ids) = fighters::bank_ids(&maybe_gunzip(&raw)?.unwrap_or(raw)) else { return Ok(()) };
        let decoded = banks.get(&bank).context("bank not decoded")?;
        let mats = texid::parse_materials(model)?;
        for (m, tr) in texs.iter_mut() {
            let Some(id) = mats.get(*m as usize).and_then(|mt| ids.get(usize::try_from(mt.tex).ok()?)) else {
                continue;
            };
            for c in changes.iter().filter(|c| c.key == *id) {
                if c.swap != -1 {
                    let src = ids
                        .iter()
                        .position(|&i| i == c.swap)
                        .and_then(|k| decoded.get(k))
                        .and_then(|t| t.as_ref())
                        .with_context(|| format!("swap texture {} not in {bank}", c.swap))?;
                    *tr = gltf::TexRef {
                        png: src.png.clone(),
                        alpha: src.alpha,
                        color: tr.color,
                        size: src.size,
                        ambient: tr.ambient,
                        specular: tr.specular, spec_power: tr.spec_power, mapping_flags: tr.mapping_flags,
                    };
                }
                if (c.lum, c.sat, c.hue, c.colour) != (0, 0, 0, None) {
                    let mut dec = png::Decoder::new(std::io::Cursor::new(&tr.png[..])).read_info()?;
                    let mut rgba = vec![0; dec.output_buffer_size().context("png size")?];
                    dec.next_frame(&mut rgba)?;
                    if (c.lum, c.sat, c.hue) != (0, 0, 0) {
                        fighters::tune_texel_hls(&mut rgba, c);
                    }
                    // the material colour modulates the texture (0xff = the materials' usual white): baked in
                    for p in rgba.chunks_exact_mut(4).filter(|_| c.colour.is_some()) {
                        for (v, m) in p.iter_mut().zip(c.colour.unwrap_or([255; 3])) {
                            *v = (*v as u32 * m as u32 / 255) as u8;
                        }
                    }
                    tr.png = texture::Image { w: tr.size.0, h: tr.size.1, rgba }.to_png()?;
                    if c.colour.is_some() {
                        // (bind_texture_mater_list2 0x1d8ff0: the ambient half the colour)
                        tr.color = [1.0; 4];
                        tr.ambient = 0.5;
                    }
                }
            }
        }
        Ok(())
    })();
    if let Err(e) = r {
        eprintln!("  warn: colour change: {e:#}");
    }
}

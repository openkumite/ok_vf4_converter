//! The pack OpenKumite plays Virtua Fighter 4 from (kind `"vf4"`, a game of its own: `packs/vf4/`), made from the
//! player's disc image (or a folder of its files):
//!
//! ```text
//! manifest.json                     {"pack": "vf4", "format", "source", "fingerprint", "fighters", "stages"}
//! assets/fighters/<dir>_<n>.glb     costume n (1: 1P, 2: 2P) as the game shows it (vf4conv's assembly)
//! assets/fighters/<dir>_<n>.rig.json  its rig: the skeleton table (rig::skeleton_for_model), each joint's parent
//!                                   and the inverse bind it is posed with (cloth chains hung: vf4conv's bake)
//! assets/fighters/<dir>_<n>_body.glb  Evolution: that costume's body and hands without items (manifest `body`)
//! assets/fighters/items/<item>.glb  Evolution: every costume item a player can put on (`<costume>_<POSITION>_<nn>`,
//!                                   manifest costume `items`: name, file, rig, default), alone on the body's joints;
//!                                   its .rig.json: the body's joints and its own cloth chains
//! assets/fighters/items/<item>_body_<key>.png  Evolution: a body texture the item recolours (manifest item
//!                                   `body_textures`: the body glb's image `tex_<key>` shown with the file instead)
//! assets/fighters/items/<costume>_kao_0N.glb  Evolution: the costume's face expressions 1..3 (manifest costume
//!                                   `faces`; t_kao_00 is the body's), swapped as gameplay/faces.json says
//! assets/stages/<code>.glb          a stage (rigid scenery), its ring floor's height in the manifest
//! assets/motion/<bank>.json         a motion bank's MOTDAT curves (60 fps Hermite keys, vf4conv's gallery format)
//! assets/gameplay/*.json            move data, CTRL scripts, reactions, basic motions, collision, physics, CMTR lists
//! assets/gameplay/input.json        Evolution's motion-branch conditions and hold-counter rules (format 6)
//! assets/audio/music/<name>.flac    every ADX stream (audio/music.json: each ADX's file and loop start)
//! assets/audio/se/<bank>/<set>_<seq>.flac  every SP2 bank's Sesq sequence rendered (audio/se.json); which sound id
//!                                   plays which: gameplay/sounds.json
//! assets/ui/title.png               the title screen (DSP_LOGO's title layout, 640 x 448)
//! assets/ui/<dsx>.json              Evolution's 2D layouts (SCROLL/<DSX>.DSX_GZ: parts, frames; layout.rs's JSON,
//!                                   `images` [{name, file, size}]); their atlases ui/<dsx>/<atlas>.png
//! assets/ui/sel_cha/<name>.json     the select screen's portraits (OTHER/SEL_CHA_*: DSP + its packed picture, .png)
//! assets/ui/wallpaper/<wp_nnn>.png  the main menu's wallpapers (OTHER/WP_*.PTI)
//! assets/ui/scroll/<name>.png       SCROLL's loose pictures (training's _tra_*, windows, fonts, NOW LOADING ...)
//! assets/ui/text/<name>.json, .png  Evolution FTX_US subset fonts and strings; full-width glyph keys and inline
//!                                   tags preserved, font pages stacked vertically (custom codes use PUA keys)
//! assets/video/<name>.avi, .flac     the Sofdec movies (VF4STRMS/*.SFD) as Motion-JPEG and FLAC (manifest `movies`)
//! assets/gameplay/quest_npcs.json   Quest's 520 NPC players (name, its picture ui/quest_npc/npc_<n>.png, values)
//! assets/gameplay/hud.json          the in-game HUD: which layout / frame goes where (Console_InGame_*), messages
//! ```
//!
//! The fingerprint (FNV-1a 64 of every file's path and bytes, in the order written) names the conversion.

use crate::assemble::{self, Banks};
use crate::disc::Game;
use crate::{audio, charlogic, fighters, gltf, layout, motion, rig, sp2seq, texture, util};
use anyhow::{Context, Result, anyhow};
use ok_converter_common::io::Ctx;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

pub const KIND: &str = "vf4";
/// The pack's layout and content version (the engine asks to convert again when it is older).
pub const FORMAT: i64 = 14;
/// The folder of the files the game reads (its game root).
pub const ASSETS: &str = "assets";

/// Motion bank label -> character folder code (`VF4FILES/CH_<code>`): VF4's labels, then Evolution's MOTMRG codes.
#[rustfmt::skip]
pub const BANK_DIRS: [(&str, &str); 28] = [
    ("AKIRA", "AKI"), ("AOI", "AOI"), ("JACKY", "JAK"), ("JEFFRY", "JEF"), ("KAGE", "KAG"), ("LAU", "LAU"), ("LION", "LIO"),
    ("PAI", "PAI"), ("SARAH", "SAR"), ("SHUN", "SHN"), ("WOLF", "WOL"), ("BOZ", "BOZ"), ("AYU", "BLK"), ("DURAL", "DUR"),
    ("AKI", "AKI"), ("JAK", "JAK"), ("JEF", "JEF"), ("KAG", "KAG"), ("LIO", "LIO"), ("SAR", "SAR"), ("SHN", "SHN"),
    ("WLF", "WOL"), ("LEI", "BOZ"), ("VAN", "BLK"), ("JDK", "JDK"), ("MUE", "MUE"), ("DUR", "DUR"), ("CMN", "-"),
];

/// A motion set as `assets/motion/<bank>.json` (and the gallery's `motion/`): node names, then per motion its
/// frames and channels `[node, kind, keys]`, keys `[frame, value]`, `[frame, value, tangent]` or
/// `[frame, value, in, out]` (units per second), values rounded to 1e-5.
pub fn motion_json(set: &motion::MotionSet, nodes: &[String], src: &str) -> Value {
    let r6 = |x: f32| ((x as f64) * 1e5).round() / 1e5;
    let motions: Vec<Value> = set
        .motions
        .iter()
        .map(|(name, m)| {
            let ch: Vec<Value> = m
                .channels
                .iter()
                .map(|c| {
                    let keys: Vec<Value> = c
                        .keys
                        .iter()
                        .map(|k| {
                            if k.tin == 0.0 && k.tout == 0.0 {
                                json!([k.frame, r6(k.value)])
                            } else if k.tin == k.tout {
                                json!([k.frame, r6(k.value), r6(k.tin)])
                            } else {
                                json!([k.frame, r6(k.value), r6(k.tin), r6(k.tout)])
                            }
                        })
                        .collect();
                    json!([c.node, c.kind, keys])
                })
                .collect();
            json!({"name": name, "frames": m.frames, "ch": ch})
        })
        .collect();
    json!({
        "label": set.label, "fps": 60, "source": src,
        "nodes": if set.label == "EP" { Value::Null } else { json!(nodes) },
        "interpolation": "cubic hermite over time in seconds: v = h00*v0 + h01*v1 + dt*(h10*out0 + h11*in1), dt = (f1-f0)/fps; keys are [frame, value] | [frame, value, tangent] | [frame, value, in, out]; tangents are units per second",
        "motions": motions,
    })
}

/// The texture banks of the fighters' and stages' folders.
fn banks(game: &Game) -> Banks {
    let mut out = Banks::new();
    for f in &game.files {
        let up = f.path.to_ascii_uppercase();
        let tex = up.ends_with(".TEX") || up.ends_with(".TEX_GZ");
        if !tex || !(up.starts_with("VF4FILES/CH_") || up.starts_with("VF4FILES/STAGE/")) {
            continue;
        }
        let Ok(raw) = game.read(f) else { continue };
        let d = util::maybe_gunzip(&raw).ok().flatten().unwrap_or(raw);
        let Ok(ents) = texture::decode_tex_bank(&d, false) else { continue };
        let refs = ents
            .iter()
            .map(|e| {
                let e = e.as_ref()?;
                Some(gltf::TexRef {
                    alpha: e.image.alpha_kind(),
                    png: e.image.to_png().ok()?,
                    color: [1.0; 4],
                    size: (e.image.w, e.image.h),
                    ambient: 1.0,
                    specular: [0.0; 3],
                    spec_power: 2.0,
                    mapping_flags: 0,
                })
            })
            .collect();
        out.insert(f.path.clone(), Arc::new(refs));
    }
    out
}

/// A fighter model's rig as vf4conv bakes with it: the skeleton table, each joint's parent and its inverse bind (joints
/// hung where cloth chains stick out).
fn rig_json(model: &crate::model::Model, fdir: &str) -> Value {
    let worlds: Vec<gltf::M4> = model.joints.iter().map(|j| gltf::invert(&j.inv_bind).unwrap_or(gltf::IDENT)).collect();
    let parents = gltf::skeleton_parents(model, &worlds);
    let droop = assemble::cloth_droop(model, &worlds, &parents);
    let joints: Vec<Value> = model
        .joints
        .iter()
        .zip(&parents)
        .zip(&droop)
        .map(|((j, p), ib)| json!({"name": j.name, "parent": p, "inv_bind": ib}))
        .collect();
    json!({"skeleton": rig::skeleton_for_model(&format!("CH_{fdir}")), "joints": joints})
}

/// The stage's run-time textures (`stage_texture`): the frames, `stages/<code>_animation.json` and its entry in the
/// stage's manifest record.
fn put_animation(
    put: &mut impl FnMut(&str, &[u8]) -> Result<()>,
    game: &Game,
    code: &str,
    old: bool,
    stage: &mut Value,
) -> Result<()> {
    let Some(animation) = crate::stage_texture::export(game, code, old)? else { return Ok(()) };
    for (file, bytes) in animation.files {
        put(&file, &bytes)?;
    }
    let file = format!("stages/{}{}_animation.json", code.to_lowercase(), if old { "_old" } else { "" });
    put(&file, &serde_json::to_vec(&animation.table)?)?;
    stage.as_object_mut().context("stage manifest record is not an object")?.insert("animation".into(), json!(file));
    Ok(())
}

/// Converts the disc image (or folder) `disc` into the pack in `ctx.out`.
pub fn convert(ctx: &Ctx, disc: &Path) -> Result<()> {
    // (vf4conv's modules index their data directly: a panic on a bad disc is an error)
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| write(ctx, disc))).map_err(|p| {
        anyhow!("the disc's data is not as expected: {}", p.downcast_ref::<String>().map_or("", |s| s.as_str()))
    })?
}

/// Convert a host-opened disc (including browser OPFS streams).
pub fn convert_disc(ctx: &Ctx, disc: ok_converter_common::disc::Disc) -> Result<()> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| write_game(ctx, Game::from_disc(disc)?)))
        .map_err(|_| anyhow!("the disc's data is not as expected"))?
}

fn write(ctx: &Ctx, disc: &Path) -> Result<()> {
    ctx.log(&format!("[vf4] opening {}", disc.display()));
    write_game(ctx, Game::open(disc)?)
}

fn write_game(ctx: &Ctx, game: Game) -> Result<()> {
    ctx.log(&format!("[vf4] {}: {} files", game.version.name(), game.files.len()));
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut put = |path: &str, data: &[u8]| -> Result<()> {
        for b in path.bytes().chain(data.iter().copied()) {
            hash = (hash ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        ctx.out.write(&format!("{ASSETS}/{path}"), data)
    };

    ctx.log("[vf4] texture banks");
    let banks = banks(&game);
    let options = assemble::costume_items(&game, "");
    let (all_items, rigid) = assemble::all_costume_items(&game);
    let item_colours = game
        .files
        .iter()
        .find(|f| f.path.starts_with("SLUS_"))
        .and_then(|f| game.read(f).ok())
        .and_then(|e| fighters::item_colours(&e, &game.version.addrs()).ok())
        .unwrap_or_default();
    let no_items = HashMap::new();
    let char_ids = game.version.addrs().char_ids;
    let mut fighter_list = vec![];
    for ft in fighters::fighters(game.version) {
        ctx.log(&format!("[vf4] {}", ft.name));
        let dir = format!("VF4FILES/CH_{}", ft.dir);
        let mut costumes = vec![];
        for (ci, code) in ft.costumes.iter().enumerate() {
            let Some((model, texs, _)) = assemble::fighter(&game, &banks, &options, &rigid, &dir, ft.dir, ci, code)
            else {
                continue;
            };
            let stem = format!("fighters/{}_{}", ft.dir.to_lowercase(), ci + 1);
            put(&format!("{stem}.glb"), &gltf::model_to_glb(&model, ft.name, &texs)?)?;
            put(&format!("{stem}.rig.json"), &serde_json::to_vec(&rig_json(&model, ft.dir))?)?;
            let mut costume = serde_json::Map::new();
            costume.insert("code".into(), json!(code));
            costume.insert("file".into(), json!(format!("{stem}.glb")));
            costume.insert("rig".into(), json!(format!("{stem}.rig.json")));
            // Evolution's costume items: the body and hands alone, and every item that goes on it (the defaults
            // among them) alone on the body's joints, to put on by body position (`<costume>_<POSITION>_<nn>`)
            if let Some(names) = all_items.get(&format!("CH_{code}")) {
                if let Some((body, btex, _)) =
                    assemble::fighter(&game, &banks, &no_items, &rigid, &dir, ft.dir, ci, code)
                {
                    put(&format!("{stem}_body.glb"), &gltf::model_to_glb(&body, ft.name, &btex)?)?;
                    costume.insert("body".into(), json!(format!("{stem}_body.glb")));
                }
                // (the defaults are not all in the add lists: AKI_ATAM_00)
                let defaults = options.get(&format!("CH_{code}")).cloned().unwrap_or_default();
                let mut names = names.clone();
                names.extend(defaults.iter().cloned());
                names.sort();
                names.dedup();
                let mut items = vec![];
                for (name, m, t, body_tex) in
                    assemble::fighter_items(&game, &banks, &rigid, &item_colours, &dir, ft.dir, ci, code, &names)
                {
                    let stem = format!("fighters/items/{}", name.to_lowercase());
                    put(&format!("{stem}.glb"), &gltf::model_to_glb(&m, &name, &t)?)?;
                    // (its rig: the body's joints and its own cloth chains, hung as the costume's)
                    put(&format!("{stem}.rig.json"), &serde_json::to_vec(&rig_json(&m, ft.dir))?)?;
                    let default = defaults.contains(&name);
                    let mut item = json!({"name": name, "file": format!("{stem}.glb"), "rig": format!("{stem}.rig.json"), "default": default});
                    // the body's textures it recolours (set_item_color): the body glb's image `tex_<key>` takes the file
                    if !body_tex.is_empty() {
                        let mut list = vec![];
                        for (key, tr) in body_tex {
                            let file = format!("{stem}_body_{key}.png");
                            put(&file, &tr.png)?;
                            list.push(json!({"image": format!("tex_{key}"), "file": file}));
                        }
                        if let Some(o) = item.as_object_mut() {
                            o.insert("body_textures".into(), json!(list));
                        }
                    }
                    items.push(item);
                }
                costume.insert("items".into(), json!(items));
                // the face expressions t_kao_01..03 (the costume shows t_kao_00), each alone with its rig
                let mut faces = vec![];
                for (name, m, t) in assemble::fighter_faces(&game, &banks, &dir, ft.dir, ci, code) {
                    let stem = format!("fighters/items/{}", name.to_lowercase());
                    put(&format!("{stem}.glb"), &gltf::model_to_glb(&m, &name, &t)?)?;
                    put(&format!("{stem}.rig.json"), &serde_json::to_vec(&rig_json(&m, ft.dir))?)?;
                    faces.push(json!({"name": name, "file": format!("{stem}.glb"), "rig": format!("{stem}.rig.json")}));
                }
                costume.insert("faces".into(), json!(faces));
                if let Some((m, t)) = assemble::fighter_talking_face(&game, &banks, &dir, ft.dir, ci, code) {
                    let file = format!("fighters/{}_talking_face.glb", code.to_lowercase());
                    put(&file, &gltf::model_to_glb(&m, code, &t)?)?;
                    costume.insert("talking_face".into(), json!(file));
                }
            }
            costumes.push(Value::Object(costume));
        }
        let bank = BANK_DIRS
            .iter()
            .filter(|(_, d)| *d == ft.dir)
            .map(|(l, _)| *l)
            .find(|l| charlogic::motion_banks(game.version).iter().any(|b| b.key == *l));
        let char_id = char_ids.iter().position(|c| ft.name.starts_with(c));
        if costumes.is_empty() || bank.is_none() {
            continue;
        }
        let ctrl = format!("gameplay/ctrl_{}.bin.json", ft.costumes[0].to_lowercase());
        fighter_list.push(json!({"dir": ft.dir, "name": ft.name, "char_id": char_id, "bank": bank, "ctrl": ctrl, "costumes": costumes}));
    }

    ctx.log("[vf4] stages");
    let (arenas, prefix) = fighters::arenas(game.version);
    let mut stages = vec![];
    for &(code, name, _) in arenas {
        let Some((model, texs, _, floor_y, _)) = assemble::arena(&game, &banks, code, prefix) else { continue };
        let file = format!("stages/{}.glb", code.to_lowercase());
        put(&file, &gltf::model_to_glb(&model, name, &texs)?)?;
        let mut stage = json!({"code": code, "name": name, "file": file, "floor_y": floor_y});
        if game.version == crate::version::Version::EvoUsa {
            put_animation(&mut put, &game, code, false, &mut stage)?;
        }
        stages.push(stage);
    }
    // the stages' effect objects (stages/effects/<file>.glb; gameplay/stage_effects.json: per stage its files and their
    // GID names; the effects themselves are code: stages.json `effects`, docs/stages_evo.md)
    let mut effects = serde_json::Map::new();
    for &(code, _, _) in arenas {
        let mut files = vec![];
        for (name, model, texs, gid) in assemble::effect_models(&game, &banks, code) {
            let file = format!("stages/effects/{}.glb", name.to_lowercase());
            put(&file, &gltf::model_to_glb(&model, &name, &texs)?)?;
            files.push(json!({"name": name, "file": file, "objects": model.objects.len(), "gid": gid}));
        }
        if !files.is_empty() {
            effects.insert(code.to_string(), json!(files));
        }
    }
    if !effects.is_empty() {
        let v = json!({"format": "vf4evo_stage_effects", "source": "STAGE/EVOEF_<code>, EVOEF2_<code>, EF_<code> (.PLY, .TEX, .GID)", "stages": effects});
        put("gameplay/stage_effects.json", &serde_json::to_vec(&v)?)?;
    }
    // Evolution keeps VF4's stages whole (STAGE/PS2_<code>.MRG_GZ: model, bank, collision) for the VS select's old
    // versions (`select_old_stage`): stages.json's `<code>_OLD`
    if game.version == crate::version::Version::EvoUsa {
        for &(stem, name, _) in &fighters::ARENAS {
            let Some((model, texs, _, floor_y, _)) = assemble::arena(&game, &banks, stem, "PS2_") else { continue };
            let code = format!("{stem}_OLD");
            let file = format!("stages/{}.glb", code.to_lowercase());
            put(&file, &gltf::model_to_glb(&model, &format!("{name} (VF4)"), &texs)?)?;
            let mut stage = json!({"code": code, "name": format!("{name} (VF4)"), "file": file, "floor_y": floor_y});
            put_animation(&mut put, &game, stem, true, &mut stage)?;
            stages.push(stage);
        }
    }

    ctx.log("[vf4] motions");
    let mut files = vec![];
    let mut ep = None;
    let mut elf = None;
    for f in &game.files {
        let name = f.path.rsplit('/').next().unwrap_or(&f.path);
        if let Some(label) = name.strip_prefix("MOTDAT_MASK_").and_then(|n| n.strip_suffix(".BIN")) {
            files.push((label.to_string(), game.read(f)?));
        } else if name == "MOTDAT_EP.BIN" {
            ep = Some(game.read(f)?);
        } else if name.starts_with("SLUS_") {
            elf = Some(game.read(f)?);
        }
    }
    let nodes = motion::node_names(elf.as_deref(), game.version);
    for set in motion::decode_all(&files, ep.as_deref(), game.version) {
        let set = set.context("motions")?;
        let v = motion_json(&set, &nodes, &set.label);
        put(&format!("motion/{}.json", set.label.to_lowercase()), &serde_json::to_vec(&v)?)?;
    }

    ctx.log("[vf4] gameplay");
    for g in assemble::gameplay(&game)? {
        put(&format!("gameplay/{}", g.file), &serde_json::to_vec(&g.value)?)?;
    }
    // the face expressions' rule (rob_face_set 0x1fc380, run per frame; the costume's `faces` are t_kao_01..03)
    let faces = json!({
        "format": "vf4evo_faces",
        "source": "SLUS_206.16 rob_face_set 0x1fc380, pp_face 0x1fe090 (motion timeline type 14 `face`), pp_eye 0x1fce10 (type 41)",
        "state": "F+0x518 bits, F+0x510 a frame count",
        "rule": [
            "no face list for the costume (model +0x44 [costume] +8) or F+0x18 & 0x4000_0000: no swapping",
            "bit 8 (timeline face 2): face 2 while set",
            "bit 2 (timeline face 1): face 1, the count = 10, bit 2 -> bit 4",
            "bit 4: face 1 while the count, less 1 a frame, is >= 0; then cleared",
            "bit 0x10: face 3 (eyes shut) while the count, less 1 a frame, is >= 0; then cleared",
            "otherwise nlRand % 100 == 0 (not in main mode 1 sub mode 11): bit 0x10 and the count = nlRand % 9 (a blink); else face 0",
            "timeline face 0 (or any other value): all bits cleared"
        ]
    });
    if game.version == crate::version::Version::EvoUsa {
        put("gameplay/faces.json", &serde_json::to_vec(&faces)?)?;
    }

    // Quest's NPC players (LVA_NPC.MRG's LVA_NPC_<n>.BIN, misc_data::parse_quest_npc): gameplay/quest_npcs.json and
    // each name's picture ui/quest_npc/npc_<n>.png
    let mut npcs: Vec<(u32, Value)> = vec![];
    for f in &game.files {
        let Some(n) = f.path.strip_prefix("VF4FILES/LVA_NPC_").and_then(|n| n.strip_suffix(".BIN")) else { continue };
        let Ok(index) = n.parse::<u32>() else { continue };
        let (mut v, img) = crate::misc_data::parse_quest_npc(&game.read(f)?).with_context(|| f.path.clone())?;
        let file = format!("ui/quest_npc/npc_{index:03}.png");
        put(&file, &img.to_png()?)?;
        if let Some(o) = v.as_object_mut() {
            o.insert("index".into(), json!(index));
            o.insert("picture".into(), json!(file));
        }
        npcs.push((index, v));
    }
    if !npcs.is_empty() {
        npcs.sort_by_key(|n| n.0);
        let v = json!({
            "format": "vf4evo_quest_npcs",
            "source": "VF4FILES/LVA_NPC.MRG members LVA_NPC_<n>.BIN (misc_data::parse_quest_npc); the NPCs' table is modes.json's va_npc_data (40 bytes each, the same index)",
            "npcs": npcs.into_iter().map(|n| n.1).collect::<Vec<_>>(),
        });
        put("gameplay/quest_npcs.json", &serde_json::to_vec(&v)?)?;
    }

    // every stream (stage, menu and ending music, jingles, win quotes; sounds.json's `streams`): the ADX as FLAC,
    // `audio/music/<name>.flac`, with its loop start in `audio/music.json` (`flag_sound` 0x2cd5c0 streams it looped)
    ctx.log("[vf4] music");
    let mut tracks = serde_json::Map::new();
    for f in game.files.iter().filter(|f| f.path.starts_with("VF4STRMS/ADX/") && f.path.ends_with(".ADX")) {
        let disc = &f.path;
        let (pcm, info) = audio::decode_adx(&game.read(f)?).with_context(|| format!("{disc}: not ADX"))?;
        let name = disc.rsplit('/').next().unwrap_or(disc).to_lowercase().replace(".adx", "");
        let file = format!("audio/music/{name}.flac");
        let pcm = ok_converter_common::psx::Pcm { rate: pcm.rate, channels: pcm.channels, samples: pcm.samples };
        put(&file, &ok_converter_common::psx::flac(&pcm)?)?;
        let loop_at = info.loop_start.map_or(0.0, |l| f64::from(l) / f64::from(pcm.rate.max(1)));
        tracks.insert(disc.clone(), json!({"file": file, "loop_seconds": loop_at}));
    }
    put("audio/music.json", &serde_json::to_vec(&json!({"format": 1, "tracks": tracks}))?)?;

    // the sound banks (OTHER/*.SP2: se_fd's hits, se_system, the voices vo_<chr>, the stages' ...): every Sesq
    // sequence rendered with the bank's samples (sp2seq, 48 kHz stereo) as `audio/se/<bank>/<set>_<sequence>.flac`,
    // MIDI songs as `midi<n>.flac`; `audio/se.json` lists them (sounds.json says which id plays which)
    ctx.log("[vf4] sound banks");
    let mut se = serde_json::Map::new();
    for f in game.files.iter().filter(|f| f.path.starts_with("VF4FILES/OTHER/") && f.path.ends_with(".SP2")) {
        let stem = f.path.rsplit('/').next().unwrap_or(&f.path).trim_end_matches(".SP2").to_string();
        let bank = sp2seq::parse_sp2(&game.read(f)?).with_context(|| f.path.clone())?;
        let opts = sp2seq::RenderOpts::default();
        let mut flac = |name: String, r: sp2seq::Rendered| -> Result<String> {
            let file = format!("audio/se/{}/{name}.flac", stem.to_lowercase());
            let pcm = ok_converter_common::psx::Pcm { rate: r.rate, channels: 2, samples: r.samples };
            put(&file, &ok_converter_common::psx::flac(&pcm)?)?;
            Ok(file)
        };
        let mut seqs = serde_json::Map::new();
        for (i, q) in bank.se_seqs.iter().enumerate() {
            let r = sp2seq::render_se(&bank, i, &opts)
                .with_context(|| format!("{}: set {} sequence {}", f.path, q.set, q.index))?;
            seqs.insert(format!("{}_{}", q.set, q.index), json!(flac(format!("{}_{}", q.set, q.index), r)?));
        }
        let mut midi = vec![];
        for (i, m) in bank.midis.iter().enumerate() {
            midi.push(json!(flac(format!("midi{}", m.index), sp2seq::render_midi(&bank, i, &opts)?)?));
        }
        se.insert(stem, json!({"sequences": seqs, "midi": midi}));
    }
    put("audio/se.json", &serde_json::to_vec(&json!({"format": 1, "rate": sp2seq::OUT_RATE, "banks": se}))?)?;

    // the title screen (DSP_LOGO's `title1.scr` layout, its first frame: the picture with the logo and the copyright)
    // on its 640 x 448 screen
    ctx.log("[vf4] title");
    if let Some(f) = game.files.iter().find(|f| f.path.eq_ignore_ascii_case("VF4FILES/SCROLL/DSP_LOGO.DSX_GZ")) {
        let raw = game.read(f)?;
        let d = util::maybe_gunzip(&raw)?.unwrap_or(raw);
        let dsx = layout::parse_dsx(&d)?;
        let tex = layout::dsx_textures(&dsx);
        let dsp = dsx
            .dsps
            .iter()
            .find(|l| l.parts.first().is_some_and(|p| p.scr == "title1.scr"))
            .context("DSP_LOGO: no title layout")?;
        put("ui/title.png", &layout::render_layers(&[(dsp, 0)], &tex, 640, 448, [0, 0, 0, 255]).0.to_png()?)?;
    }

    // Evolution's 2D layouts (SCROLL/*.DSX_GZ, the English ones): `ui/<name>.json` (layout.rs's JSON, each atlas's
    // file) and the atlases `ui/<name>/<atlas>.png`; gameplay/hud.json says which piece goes where in a fight
    ctx.log("[vf4] 2D layouts");
    if let Some(f) = game.files.iter().find(|f| f.path == "VF4FILES/SEL_SKY.VQM") {
        let data = game.read(f)?;
        anyhow::ensure!(data.len() == 60 * (2048 + 256 * 128 / 4), "unexpected selector VQM size");
        let mut frames = Vec::new();
        for frame in 0..60 {
            let path = format!("ui/selector_sky/{frame:03}.png");
            put(&path, &crate::texture::decode_vqm_frame(&data, 256, 128, frame)?.to_png()?)?;
            frames.push(path);
        }
        put(
            "ui/selector_sky.json",
            &serde_json::to_vec(&json!({"format": "vf4evo_vqm", "size": [256, 128], "fps": 30, "loop": true,
            "frames": frames, "brightness": 130.0 / 128.0, "rect": [0, 0, 512, 256],
            "source": "SLUS-20616 ts_sel_sky_start 0x1ec400, decode_vq 0x1ecbf0"}))?,
        )?;
    }
    // Keep the original text together with its subset font. FTS layout tags
    // remain declarative data for OpenKumite's native window renderer.
    if let Some(file) = game.files.iter().find(|f| f.path.eq_ignore_ascii_case("VF4FILES/FTX_US/KANJI_COM.FTX")) {
        let font = crate::misc::decode_ftx(&game.read(file)?)?;
        let atlas = font.atlas.context("comment keyboard font atlas")?;
        let image = "ui/text/kanji_com.png";
        put(image, &atlas.to_png()?)?;
        put(
            "ui/text/kanji_com.json",
            &serde_json::to_vec(&json!({"format": "vf4evo_font_strings", "image": image,
            "size": [atlas.w, atlas.h], "glyphs": font.glyphs, "strings": []}))?,
        )?;
    }
    for f in &game.files {
        let up = f.path.to_ascii_uppercase();
        let Some(stem) = up.strip_prefix("VF4FILES/FTX_US/").and_then(|s| s.strip_suffix(".FTS")) else { continue };
        let text = crate::misc::decode_fts(&game.read(f)?).with_context(|| f.path.clone())?;
        let stem = stem.to_ascii_lowercase();
        let image = format!("ui/text/{stem}.png");
        let atlas = text.font.atlas.context("FTS atlas could not be decoded")?;
        put(&image, &atlas.to_png()?)?;
        let data = json!({"format": "vf4evo_font_strings", "image": image, "size": [atlas.w, atlas.h],
            "glyphs": text.font.glyphs, "strings": text.strings});
        put(&format!("ui/text/{stem}.json"), &serde_json::to_vec(&data)?)?;
    }
    for f in &game.files {
        let up = f.path.to_ascii_uppercase();
        let Some(stem) = up.strip_prefix("VF4FILES/SCROLL/").and_then(|n| n.strip_suffix(".DSX_GZ")) else { continue };
        if ["_FR", "_GE", "_IT", "_KO", "_SP"].iter().any(|l| stem.ends_with(l)) {
            continue;
        }
        let stem = stem.to_lowercase();
        let raw = game.read(f)?;
        let d = util::maybe_gunzip(&raw)?.unwrap_or(raw);
        let dsx = layout::parse_dsx(&d).with_context(|| f.path.clone())?;
        let tex = layout::dsx_textures(&dsx);
        let mut images = vec![];
        for n in &dsx.names {
            let Some(img) = tex.get(&layout::tex_key(n)) else { continue };
            let file = format!("ui/{stem}/{}.png", n.trim_start_matches('_').trim_end_matches(".gs").to_lowercase());
            put(&file, &img.to_png()?)?;
            images.push(json!({"name": n, "file": file, "size": [img.w, img.h]}));
        }
        let mut v = layout::dsx_to_json(&dsx);
        if let Some(o) = v.as_object_mut() {
            o.insert("images".into(), json!(images));
        }
        put(&format!("ui/{stem}.json"), &serde_json::to_vec(&v)?)?;
    }

    // the character select's portraits (OTHER/SEL_CHA_<chr>_<1P|2P>[_VF1].MRG: a DSP and its CRICMP- / LZX-packed picture) as
    // `ui/sel_cha/<name>.json` + `.png`, and the main menu's wallpapers (OTHER/WP_*.PTI) as `ui/wallpaper/<name>.png`
    for f in &game.files {
        let up = f.path.to_ascii_uppercase();
        let Some(name) = up.strip_prefix("VF4FILES/OTHER/") else { continue };
        if let Some(stem) = name.strip_suffix(".DSP").filter(|n| n.starts_with("SEL_CHA_")) {
            let Some(pic) =
                game.files.iter().find(|g| g.path.eq_ignore_ascii_case(&format!("VF4FILES/OTHER/{stem}.BIN")))
            else {
                continue;
            };
            let stem = stem.to_lowercase();
            let dsp = layout::parse_dsp(&game.read(f)?, 0).with_context(|| f.path.clone())?;
            let d = game.read(pic)?;
            let img = match d.starts_with(b"CRICMP") {
                true => crate::cricmp::decode(&d).and_then(|p| texture::decode_raw_image(&p)),
                false => crate::lzx::decode_lzx_image(&d),
            }
            .with_context(|| pic.path.clone())?;
            let file = format!("ui/sel_cha/{stem}.png");
            put(&file, &img.to_png()?)?;
            let mut v = layout::dsp_to_json(&dsp);
            if let Some(o) = v.as_object_mut() {
                o.insert(
                    "images".into(),
                    json!([{"name": dsp.parts.first().map(|p| p.tex.clone()), "file": file, "size": [img.w, img.h]}]),
                );
            }
            put(&format!("ui/sel_cha/{stem}.json"), &serde_json::to_vec(&v)?)?;
        } else if let Some(stem) = name.strip_suffix(".PTI").filter(|n| n.starts_with("WP_")) {
            let img = texture::decode_raw_image(&game.read(f)?).with_context(|| f.path.clone())?;
            put(&format!("ui/wallpaper/{}.png", stem.to_lowercase()), &img.to_png()?)?;
        }
    }
    // SCROLL's loose pictures (training's plates and command pictures _TRA_*, windows, fonts, NOW LOADING ...) as
    // `ui/scroll/<name>.png`
    for f in game.files.iter().filter(|f| f.path.starts_with("VF4FILES/SCROLL/") && f.path.ends_with(".PTI")) {
        let stem = f.path.rsplit('/').next().unwrap_or(&f.path).trim_end_matches(".PTI").to_lowercase();
        let img = texture::decode_raw_image(&game.read(f)?).with_context(|| f.path.clone())?;
        put(&format!("ui/scroll/{stem}.png"), &img.to_png()?)?;
    }

    // the movies (VF4STRMS/*.SFD): `video/<name>.avi` (Motion-JPEG) and `video/<name>.flac`, listed in the manifest
    ctx.log("[vf4] movies");
    let mut movies = vec![];
    for f in game.files.iter().filter(|f| f.path.starts_with("VF4STRMS/") && f.path.ends_with(".SFD")) {
        let name = f.path.rsplit('/').next().unwrap_or(&f.path).trim_end_matches(".SFD").to_lowercase();
        let m = crate::movie::convert(&game.read(f)?).with_context(|| f.path.clone())?;
        if m.errors > 0 {
            ctx.log(&format!(
                "[vf4] {}: {} damaged pictures (concealed): the image is not a good copy",
                f.path, m.errors
            ));
        }
        put(&format!("video/{name}.avi"), &m.avi)?;
        let audio = match &m.sound {
            Some(pcm) => {
                put(&format!("video/{name}.flac"), &ok_converter_common::psx::flac(pcm)?)?;
                json!(format!("{name}.flac"))
            }
            None => Value::Null,
        };
        movies.push(
            json!({"name": name, "file": format!("{name}.avi"), "audio_file": audio, "fps": m.fps, "frames": m.frames,
            "seconds": m.frames as f64 / f64::from(m.fps)}),
        );
    }

    let manifest = json!({
        "pack": KIND, "format": FORMAT,
        "source": {"name": game.version.name(), "boot": game.version.boot()},
        "fingerprint": format!("{hash:016x}"),
        "fighters": fighter_list, "stages": stages, "movies": movies,
    });
    let manifest = serde_json::to_string_pretty(&manifest)?;
    // The runtime root is self-contained when served or opened in a browser.
    ctx.out.write(&format!("{ASSETS}/manifest.json"), manifest.as_bytes())?;
    ctx.out.write("manifest.json", manifest.as_bytes())
}

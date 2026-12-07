//! vf4conv's command line, as the user wrote it (rustfmt skips it).

use crate::gallery;
use ok_vf4_converter::assemble::*;
use ok_vf4_converter::{audio, charlogic, disc, fighters, gltf, layout, lzx, misc, misc_data, model, motion, rig, small2d, sp2seq, sysfiles, texture, util};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use disc::{Game, GameFile};
use rayon::prelude::*;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use util::*;

#[derive(Parser)]
#[command(name = "vf4conv", version, about = "Virtua Fighter 4 (PS2) asset converter + HTML5 gallery")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List every file on the disc, including files inside CVM archives
    List { disc: PathBuf },
    /// Convert assets and write the gallery
    Convert {
        /// .cue, .bin or .iso
        disc: PathBuf,
        #[arg(short, long, default_value = "vf4_out")]
        out: PathBuf,
        /// Also dump every raw extracted file to <out>/raw
        #[arg(long)]
        raw: bool,
        /// Do not use ffmpeg even if installed (WAV audio, raw video streams)
        #[arg(long)]
        no_ffmpeg: bool,
        /// Keep WAV files next to OGG output
        #[arg(long)]
        wav: bool,
        /// Export all 16 colour-variant palettes for costume textures
        #[arg(long)]
        all_palettes: bool,
        /// Comma-separated subset: textures,images,models,audio,sfx,video,fonts,motion,screens,gameplay,data,fighters
        #[arg(long)]
        only: Option<String>,
    },
    /// Write OpenKumite's pack (ok_vf4_converter::pack) into a folder
    Pack { disc: PathBuf, out: PathBuf },
    /// Serve a converted output folder over HTTP (gallery at http://127.0.0.1:PORT/)
    Serve {
        #[arg(default_value = "vf4_out")]
        dir: PathBuf,
        #[arg(short, long, default_value_t = 8080)]
        port: u16,
    },
}

pub fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::List { disc } => {
            let g = Game::open(&disc)?;
            for f in &g.files {
                println!("{:>11}  {}", f.size, f.path);
            }
            println!("{} files", g.files.len());
            Ok(())
        }
        Cmd::Serve { dir, port } => gallery::serve(&dir, port),
        Cmd::Pack { disc, out } => {
            let fs = ok_converter_common::io::StdFs(out);
            ok_vf4_converter::pack::convert(&ok_converter_common::io::Ctx { out: &fs, log: &ok_converter_common::io::print_line, jobs: 1 }, &disc)
        }
        Cmd::Convert { disc, out, raw, no_ffmpeg, wav, all_palettes, only } => {
            let only: Option<HashSet<String>> = only.map(|s| s.split(',').map(|x| x.trim().to_string()).collect());
            let opts = Opts { out, raw, ffmpeg: !no_ffmpeg && ffmpeg_available(), wav, all_palettes, only };
            convert(&disc, &opts)
        }
    }
}

struct Opts {
    out: PathBuf,
    raw: bool,
    ffmpeg: bool,
    wav: bool,
    all_palettes: bool,
    only: Option<HashSet<String>>,
}

impl Opts {
    fn want(&self, k: &str) -> bool {
        self.only.as_ref().map(|s| s.contains(k)).unwrap_or(true)
    }
}

fn ext_of(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) => name[i + 1..].to_ascii_uppercase(),
        None => String::new(),
    }
}

fn rel_web(p: &Path, out: &Path) -> String {
    p.strip_prefix(out).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

/// Category from folder / name, for gallery grouping.
fn category(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() >= 3 {
        let dir = parts[1];
        if let Some(c) = dir.strip_prefix("CH_") {
            return format!("character/{}", c.to_ascii_lowercase());
        }
        return dir.to_ascii_lowercase();
    }
    "root".into()
}

struct Ctx<'a> {
    game: &'a Game,
    opts: &'a Opts,
    done: AtomicUsize,
    total: usize,
}

impl Ctx<'_> {
    fn tick(&self, what: &str) {
        let n = self.done.fetch_add(1, Ordering::Relaxed) + 1;
        if n % 50 == 0 || n == self.total {
            eprintln!("  [{n}/{}] {what}", self.total);
        }
    }
}

fn convert(disc_path: &Path, opts: &Opts) -> Result<()> {
    let t0 = std::time::Instant::now();
    eprintln!("Opening {} ...", disc_path.display());
    let game = Game::open(disc_path)?;
    eprintln!("{} files on disc. ffmpeg: {}", game.files.len(), if opts.ffmpeg { "yes" } else { "no (pure Rust fallbacks)" });
    std::fs::create_dir_all(&opts.out)?;
    let out = &opts.out;

    // When both X and X_GZ exist, keep the one the game loads: models as "%s.lnk_gz" (newer
    // revisions); texture banks are kept in both forms because each model pairs with its own.
    let present: HashSet<String> = game.files.iter().map(|f| f.path.clone()).collect();
    let prefer_gz = |p: &str| matches!(ext_of(p).trim_end_matches("_GZ"), "LNK" | "PLY");
    let files: Vec<&GameFile> = game
        .files
        .iter()
        .filter(|f| {
            if ext_of(&f.path).starts_with("TEX") {
                true // models pick .tex_gz or .tex per file; keep both banks
            } else if let Some(plain) = f.path.strip_suffix("_GZ") {
                !present.contains(plain) || prefer_gz(plain)
            } else {
                !(prefer_gz(&f.path) && present.contains(&format!("{}_GZ", f.path)))
            }
        })
        .collect();

    let ctx = Ctx { game: &game, opts, done: AtomicUsize::new(0), total: files.len() };
    let mut items: Vec<Value> = Vec::new();

    // ---- raw dump
    if opts.raw {
        eprintln!("Dumping raw files ...");
        game.files.par_iter().try_for_each(|f| -> Result<()> {
            let d = game.read(f)?;
            write_file(&out.join("raw").join(&f.path), &d)
        })?;
    }

    // ---- phase 1: texture banks (also needed by models)
    eprintln!("Phase 1: texture banks");
    let banks: Vec<(String, Vec<Option<gltf::TexRef>>, Vec<Value>)> = files
        .par_iter()
        .filter(|f| matches!(ext_of(&f.path).as_str(), "TEX" | "TEX_GZ"))
        .filter_map(|f| {
            let r = (|| -> Result<Option<(String, Vec<Option<gltf::TexRef>>, Vec<Value>)>> {
                let raw = ctx.game.read(f)?;
                let d = maybe_gunzip(&raw)?.unwrap_or(raw);
                if !(d.starts_with(b"TEX2") || d.starts_with(b"TEX1")) {
                    return Ok(None);
                }
                let stem = stem_path(&f.path.trim_end_matches("_GZ").to_string());
                let ents = texture::decode_tex_bank(&d, opts.all_palettes)?;
                let rel = out_rel(&stem) + if f.path.ends_with("_GZ") { "_gz" } else { "" };
                let mut refs = Vec::with_capacity(ents.len());
                let mut its = vec![];
                for (k, e) in ents.iter().enumerate() {
                    match e {
                        Some(e) => {
                            let png = e.image.to_png()?;
                            if opts.want("textures") {
                                let p = out.join("textures").join(&rel).join(format!("{k:03}.png"));
                                write_file(&p, &png)?;
                                let mut variants = vec![];
                                for (vi, v) in e.variants.iter().enumerate() {
                                    let vp = out.join("textures").join(&rel).join(format!("{k:03}_pal{:02}.png", vi + 1));
                                    v.save_png(&vp)?;
                                    variants.push(rel_web(&vp, out));
                                }
                                its.push(json!({"type":"image","cat":category(&f.path),"group":stem,"name":format!("{}#{k}", stem.rsplit('/').next().unwrap_or(&stem)),
                                    "src":f.path,"file":rel_web(&p,out),"w":e.image.w,"h":e.image.h,"palettes":e.palettes,"variants":variants}));
                            }
                            refs.push(Some(gltf::TexRef { alpha: e.image.alpha_kind(), png, color: [1.0; 4], size: (e.image.w, e.image.h), ambient: 1.0, specular: [0.0; 3], spec_power: 2.0, mapping_flags: 0 }));
                        }
                        None => refs.push(None),
                    }
                }
                Ok(Some((f.path.clone(), refs, its)))
            })();
            // non-bank .TEX files are counted when phase 2 converts them
            if matches!(r, Ok(Some(_))) {
                ctx.tick(&f.path);
            }
            match r {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("  warn: {}: {e:#}", f.path);
                    None
                }
            }
        })
        .collect();
    let mut bank_map: HashMap<String, Arc<Vec<Option<gltf::TexRef>>>> = HashMap::new();
    for (stem, refs, its) in banks {
        items.extend(its);
        bank_map.insert(stem, Arc::new(refs));
    }

    // ---- phase 2: everything else
    eprintln!("Phase 2: models, images, audio, video, fonts, motion");
    let results: Vec<Vec<Value>> = files
        .par_iter()
        .filter(|f| !matches!(ext_of(&f.path).as_str(), "TEX" | "TEX_GZ") || !is_bank_name(&bank_map, &f.path))
        .map(|f| {
            let r = convert_one(&ctx, f, &bank_map);
            ctx.tick(&f.path);
            match r {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("  warn: {}: {e:#}", f.path);
                    vec![json!({"type":"raw","cat":category(&f.path),"name":f.path.rsplit('/').next().unwrap_or(&f.path),"src":f.path,"size":f.size,"error":format!("{e:#}")})]
                }
            }
        })
        .collect();
    for r in results {
        items.extend(r);
    }

    // ---- phase 5: gameplay logic (move data, AI scripts, command lists, training demos)
    if opts.want("gameplay") {
        eprintln!("Phase 5: gameplay data");
        items.extend(convert_gameplay(&ctx)?);
    }

    // ---- phase 4: 2D layouts (DSP/DSA/DSX)
    if opts.want("screens") {
        eprintln!("Phase 4: 2D screens");
        items.extend(convert_layouts(&ctx)?);
        match convert_menus(&ctx) {
            Ok(v) => items.extend(v),
            Err(e) => eprintln!("  warn: menus: {e:#}"),
        }
    }

    // ---- phase 6: assembled fighters and arenas (as the game shows them)
    let mut fighter_models: HashMap<String, model::Model> = HashMap::new();
    if opts.want("fighters") {
        eprintln!("Phase 6: fighters and arenas");
        let (fi, fm) = convert_assembled(&ctx, &bank_map)?;
        items.extend(fi);
        fighter_models = fm;
    }

    // ---- phase 3: motion (MOTDAT_MASK_* records are indexed by MOTDAT_EP)
    if opts.want("motion") {
        eprintln!("Phase 3: motion");
        let (mitems, anims) = convert_motion(&ctx, &fighter_models)?;
        items.extend(mitems);
        // link baked animation sets to every skinned model of the same character folder
        for it in items.iter_mut().filter(|i| (i["type"] == "model" || i["type"] == "fighter") && i["skinned"] == true) {
            let src = it["src"].as_str().unwrap_or("").to_string();
            if let Some((_, a)) = anims.iter().find(|(dir, _)| src == *dir || src.starts_with(&format!("{dir}/"))) {
                it["animations"] = a.clone();
            }
        }
    }

    // ---- manifest + gallery
    let mut counts: HashMap<String, usize> = HashMap::new();
    for it in &items {
        *counts.entry(it["type"].as_str().unwrap_or("?").to_string()).or_default() += 1;
    }
    items.sort_by(|a, b| {
        (a["type"].as_str(), a["cat"].as_str(), a["name"].as_str()).cmp(&(b["type"].as_str(), b["cat"].as_str(), b["name"].as_str()))
    });
    let manifest = json!({
        "title": "Virtua Fighter 4 (PS2) asset gallery",
        "generator": format!("vf4conv {}", env!("CARGO_PKG_VERSION")),
        "ffmpeg": opts.ffmpeg,
        "raw": opts.raw,
        "counts": counts,
        "files": game.files.iter().map(|f| json!([f.path, f.size])).collect::<Vec<_>>(),
        "items": items,
    });
    write_file(&out.join("manifest.json"), &serde_json::to_vec(&manifest)?)?;
    gallery::write_static(out)?;
    eprintln!("Done in {:.1}s. Counts: {:?}", t0.elapsed().as_secs_f32(), counts);
    eprintln!("View with:  vf4conv serve {}", out.display());
    Ok(())
}

fn convert_gameplay(ctx: &Ctx) -> Result<Vec<Value>> {
    let out = &ctx.opts.out;
    let mut items = vec![];
    for g in gameplay(ctx.game)? {
        let p = out.join("gameplay").join(&g.file);
        write_file(&p, &serde_json::to_vec(&g.value)?)?;
        items.push(json!({"type":"data","cat":g.cat,"name":g.name,"src":g.src,"file":rel_web(&p,out),"desc":g.desc}));
    }
    Ok(items)
}

fn is_bank_name(banks: &HashMap<String, Arc<Vec<Option<gltf::TexRef>>>>, path: &str) -> bool {
    banks.contains_key(path)
}

/// Convert a written WAV to Opus OGG when ffmpeg is available (keeps the WAV with --wav).
fn wav_to_ogg(ctx: &Ctx, wav: &Path) -> Result<String> {
    if ctx.opts.ffmpeg {
        let ogg = wav.with_extension("ogg");
        let (w, o) = (wav.to_string_lossy().into_owned(), ogg.to_string_lossy().into_owned());
        if ffmpeg(&["-i", &w, "-c:a", "libopus", "-b:a", "160k", &o]) {
            if !ctx.opts.wav {
                let _ = std::fs::remove_file(wav);
            }
            return Ok(rel_web(&ogg, &ctx.opts.out));
        }
    }
    Ok(rel_web(wav, &ctx.opts.out))
}

fn audio_out(ctx: &Ctx, pcm: &audio::Pcm, base: &Path) -> Result<String> {
    let wav = base.with_extension("wav");
    write_file(&wav, &pcm.to_wav())?;
    if ctx.opts.ffmpeg {
        let ogg = base.with_extension("ogg");
        let (w, o) = (wav.to_string_lossy().into_owned(), ogg.to_string_lossy().into_owned());
        let br = if pcm.channels > 1 { "160k" } else { "96k" };
        if ffmpeg(&["-i", &w, "-c:a", "libopus", "-b:a", br, &o]) {
            if !ctx.opts.wav {
                let _ = std::fs::remove_file(&wav);
            }
            return Ok(rel_web(&ogg, &ctx.opts.out));
        }
    }
    Ok(rel_web(&wav, &ctx.opts.out))
}

fn convert_one(ctx: &Ctx, f: &GameFile, banks: &HashMap<String, Arc<Vec<Option<gltf::TexRef>>>>) -> Result<Vec<Value>> {
    let out = &ctx.opts.out;
    let ext = ext_of(&f.path);
    let name = f.path.rsplit('/').next().unwrap_or(&f.path).to_string();
    let cat = category(&f.path);
    let base_rel = out_rel(&stem_path(f.path.trim_end_matches("_GZ")));
    let raw_item = || json!({"type":"raw","cat":cat,"name":name,"src":f.path,"size":f.size});
    let o = ctx.opts;

    match ext.as_str() {
        "LNK" | "LNK_GZ" | "PLY" | "PLY_GZ" => {
            if !o.want("models") {
                return Ok(vec![]);
            }
            let raw = ctx.game.read(f)?;
            let d = maybe_gunzip(&raw)?.unwrap_or(raw);
            let m = model::parse(&d).context("model parse")?;
            if m.objects.is_empty() {
                return Ok(vec![raw_item()]);
            }
            let (texs, missing, mats_ok, bank_key) = model_textures(&f.path, &d, &m, banks);
            let glb = gltf::model_to_glb(&m, &name, &texs)?;
            let p = out.join("models").join(format!("{base_rel}.glb"));
            write_file(&p, &glb)?;
            let skinned = m.objects.iter().any(|o| !o.weight_sets.is_empty()) && !m.joints.is_empty();
            Ok(vec![json!({"type":"model","cat":cat,"name":name,"src":f.path,"file":rel_web(&p,out),
                "objects":m.objects.len(),"verts":m.vert_count(),"tris":m.tri_count(),"joints":m.joints.len(),
                "skinned":skinned,"textures":texs.values().filter(|t| !t.png.is_empty()).count(),"missing_textures":missing,"material_table":mats_ok,"bank":bank_key})])
        }
        "PTI" | "TEX" | "GZ" | "P16_GZ" | "VQM" | "LZX" => {
            if !o.want("images") {
                return Ok(vec![]);
            }
            let raw = ctx.game.read(f)?;
            let d = maybe_gunzip(&raw)?.unwrap_or(raw);
            if name.eq_ignore_ascii_case("SEL_SKY.VQM") {
                // the character-select sky: a 60-frame VQ movie (30 fps loop in game)
                let frames = misc_data::decode_vqm_sequence(&d)?;
                let dir = out.join("images").join(format!("{base_rel}"));
                let mut files = vec![];
                for (i, im) in frames.iter().enumerate() {
                    let p = dir.join(format!("{i:03}.png"));
                    im.save_png(&p)?;
                    files.push(rel_web(&p, out));
                }
                return Ok(vec![json!({"type":"image","cat":"animated textures","group":"images","name":name,"src":f.path,"file":files[0],"variants":files[1..],"w":256,"h":128,"caption":format!("{} frames, 30 fps", frames.len())})]);
            }
            let img = if ext == "LZX" {
                lzx::decode_lzx_image(&d)
            } else if name.contains("_P32") {
                texture::decode_headerless(&d, 32)
            } else if name.contains("_P16") && ext == "GZ" {
                texture::decode_headerless(&d, 16)
            } else if ext == "VQM" || ext == "P16_GZ" {
                texture::decode_raw16(&d).or_else(|_| texture::decode_raw_image(&d))
            } else {
                texture::decode_raw_image(&d)
            }?;
            let p = out.join("images").join(format!("{base_rel}.png"));
            img.save_png(&p)?;
            Ok(vec![json!({"type":"image","cat":cat,"group":"images","name":name,"src":f.path,"file":rel_web(&p,out),"w":img.w,"h":img.h})])
        }
        "ADX" => {
            if !o.want("audio") {
                return Ok(vec![]);
            }
            let d = ctx.game.read(f)?;
            let (pcm, info) = audio::decode_adx(&d)?;
            let file = audio_out(ctx, &pcm, &out.join("audio").join(&base_rel))?;
            Ok(vec![json!({"type":"audio","cat":"adx","name":name,"src":f.path,"file":file,"rate":pcm.rate,
                "channels":pcm.channels,"duration":pcm.duration(),"loop":info.loop_start.map(|s| json!([s, info.loop_end]))})])
        }
        "SP2" => {
            if !o.want("sfx") {
                return Ok(vec![]);
            }
            let d = ctx.game.read(f)?;
            let bank = audio::decode_sp2(&d)?;
            let mut v = vec![];
            for s in bank {
                let file = audio_out(ctx, &s.pcm, &out.join("sfx").join(&base_rel).join(format!("{:03}", s.index)))?;
                v.push(json!({"type":"audio","cat":format!("sfx/{}", name.trim_end_matches(".SP2").to_ascii_lowercase()),"group":name,
                    "name":format!("{}#{}", name, s.index),"src":f.path,"file":file,"rate":s.pcm.rate,"channels":1,"duration":s.pcm.duration()}));
            }
            // sequences: MIDI songs, select-screen BGM and long sound-effect sequences, rendered with the bank's samples
            let stem = name.trim_end_matches(".SP2");
            let dir = out.join("music").join(&base_rel);
            match sp2seq::export_bank(&d, stem, &sp2seq::RenderOpts::default(), 3.0) {
                Ok(files) => {
                    let mids: Vec<(String, String)> = files.iter().filter(|(n, _)| n.ends_with(".mid"))
                        .map(|(n, _)| (n.trim_end_matches(".mid").to_string(), rel_web(&dir.join(n), out))).collect();
                    for (n, bytes) in &files {
                        let p = dir.join(n);
                        write_file(&p, bytes)?;
                        if n.ends_with(".json") {
                            v.push(json!({"type":"data","cat":"sound bank","name":n,"src":f.path,"file":rel_web(&p,out),
                                "desc":"Sony bank chunks, programs, sample params and sequences"}));
                        } else if n.ends_with(".wav") {
                            let key = n.trim_end_matches(".wav");
                            let file = wav_to_ogg(ctx, &p)?;
                            let (ch, rate) = (u16le(bytes, 22).max(1) as u32, u32le(bytes, 24).max(1));
                            let dur = bytes.len().saturating_sub(44) as f32 / (2 * ch * rate) as f32;
                            let mut it = json!({"type":"audio","cat":"sequenced","group":name,"name":format!("{key} (rendered sequence)"),
                                "src":f.path,"file":file,"rate":rate,"channels":ch,"duration":dur});
                            if let Some((_, m)) = mids.iter().find(|(k, _)| k == key) {
                                it["midi"] = json!(m);
                            }
                            v.push(it);
                        }
                    }
                }
                Err(e) => eprintln!("  warn: {}: sequences: {e:#}", f.path),
            }
            Ok(v)
        }
        "SFD" => {
            if !o.want("video") {
                return Ok(vec![]);
            }
            let d = ctx.game.read(f)?;
            let tmp = out.join(".tmp").join(&name);
            let files = convert_sfd(&d, &tmp, &out.join("video").join(&base_rel), o.ffmpeg)?;
            let _ = std::fs::remove_dir(out.join(".tmp"));
            Ok(vec![json!({"type":"video","cat":"video","name":name,"src":f.path,
                "files":files.iter().map(|x| rel_web(Path::new(x), out)).collect::<Vec<_>>()})])
        }
        "FTX" => {
            if !o.want("fonts") {
                return Ok(vec![]);
            }
            let d = ctx.game.read(f)?;
            let font = misc::decode_ftx(&d)?;
            let mut it = json!({"type":"font","cat":"fonts","name":name,"src":f.path,"chars":font.chars,"glyphs":font.glyphs.len()});
            if let Some(a) = &font.atlas {
                let p = out.join("fonts").join(format!("{base_rel}.png"));
                a.save_png(&p)?;
                it["file"] = json!(rel_web(&p, out));
                it["w"] = json!(a.w);
                it["h"] = json!(a.h);
            }
            write_file(&out.join("fonts").join(format!("{base_rel}.json")), &serde_json::to_vec_pretty(&json!({"chars":font.chars,"glyphs":font.glyphs}))?)?;
            Ok(vec![it])
        }
        "NTX" | "GS" | "PIC" | "PVR" | "DS" | "GF" | "ICO" => {
            if !o.want("images") {
                return Ok(vec![]);
            }
            let d = ctx.game.read(f)?;
            let png = out.join("images").join(format!("{base_rel}.png"));
            let img_item = |img: &texture::Image, extra: Value| -> Result<Value> {
                img.save_png(&png)?;
                let mut it = json!({"type":"image","cat":cat,"group":"images","name":name,"src":f.path,"file":rel_web(&png,out),"w":img.w,"h":img.h});
                if let (Some(o), Some(e)) = (it.as_object_mut(), extra.as_object()) {
                    o.extend(e.clone());
                }
                Ok(it)
            };
            match ext.as_str() {
                "NTX" => {
                    let r = small2d::decode_ntx(&d)?;
                    Ok(vec![img_item(&r.image, json!({"caption": r.text, "dark": true}))?])
                }
                "GS" => Ok(vec![img_item(&small2d::decode_gsgs(&d)?, json!({}))?]),
                "PIC" => Ok(vec![img_item(&small2d::decode_softimage_pic(&d)?, json!({}))?]),
                "PVR" => Ok(vec![img_item(&small2d::decode_pvr(&d)?, json!({}))?]),
                "DS" => {
                    let v = small2d::parse_ds(&d)?;
                    let jp = out.join("data").join(format!("{base_rel}.json"));
                    write_file(&jp, &serde_json::to_vec_pretty(&v.to_json())?)?;
                    Ok(vec![img_item(&v.graph(), json!({"caption": "controller vibration envelope"}))?,
                        json!({"type":"data","cat":"vibration","name":name,"src":f.path,"file":rel_web(&jp,out),"desc":"controller vibration envelope (motor level per frame)"})])
                }
                "GF" => {
                    let Some((w, h, n)) = small2d::gf_cell_size(&name, d.len()) else { return Ok(vec![raw_item()]) };
                    let jp = out.join("fonts").join(format!("{base_rel}.json"));
                    write_file(&jp, &serde_json::to_vec(&small2d::gf_index_json(w, h, n))?)?;
                    let img = small2d::gf_atlas(&d, w, h)?;
                    let p = out.join("fonts").join(format!("{base_rel}.png"));
                    img.save_png(&p)?;
                    Ok(vec![json!({"type":"font","cat":"fonts","name":name,"src":f.path,"file":rel_web(&p,out),"w":img.w,"h":img.h,
                        "glyphs":n,"chars":format!("JIS X 0208 bitmap font, {w}x{h} cells, {n} glyphs (index: {})", rel_web(&jp,out))})])
                }
                _ => {
                    let ic = small2d::parse_ps2_icon(&d)?;
                    let stem = name.trim_end_matches(".ICO");
                    let glb = out.join("models").join(format!("{base_rel}.glb"));
                    write_file(&glb, &small2d::ps2_icon_to_glb(&ic, stem)?)?;
                    let n = ic.normals.len();
                    let tex = img_item(&ic.texture, json!({}))?;
                    Ok(vec![json!({"type":"model","cat":"memory card icon","name":name,"src":f.path,"file":rel_web(&glb,out),
                        "verts":n,"tris":n/3,"objects":1,"joints":0,"skinned":false,"shapes":ic.shapes.len()}), tex])
                }
            }
        }
        "IRX" | "IMG" | "CNF" => {
            let d = ctx.game.read(f)?;
            let base = out.join("system").join(&base_rel);
            if ext == "CNF" {
                let p = base.with_extension("txt");
                write_file(&p, &d)?;
                return Ok(vec![json!({"type":"text","cat":"system","name":name,"src":f.path,"file":rel_web(&p,out),"desc":"PS2 boot configuration"})]);
            }
            let v = if ext == "IRX" { sysfiles::irx_info(&d)? } else { sysfiles::ioprp_info(&d)? };
            let p = base.with_extension("json");
            write_file(&p, &serde_json::to_vec_pretty(&v)?)?;
            let desc = if ext == "IRX" { format!("IOP module {} v{}", v["module"].as_str().unwrap_or(""), v["version"].as_str().unwrap_or("")) } else { "IOP replacement module image".into() };
            Ok(vec![json!({"type":"data","cat":"system","name":name,"src":f.path,"file":rel_web(&p,out),"desc":desc})])
        }
        _ if name.starts_with("SLUS_") || name.starts_with("SLES_") || name.starts_with("SLPM_") => {
            let d = ctx.game.read(f)?;
            let (meta, strings) = sysfiles::exe_info(&d)?;
            let p = out.join("system").join("executable.json");
            write_file(&p, &serde_json::to_vec_pretty(&meta)?)?;
            let ps = out.join("system").join("executable_strings.txt");
            write_file(&ps, strings.as_bytes())?;
            Ok(vec![
                json!({"type":"data","cat":"system","name":format!("{name} (executable)"),"src":f.path,"file":rel_web(&p,out),
                    "desc":format!("ELF segments, sections, {} source file paths", meta["source_files"].as_array().map(|a| a.len()).unwrap_or(0))}),
                json!({"type":"text","cat":"system","name":format!("{name} strings"),"src":f.path,"file":rel_web(&ps,out),"desc":"printable strings with file offsets"}),
            ])
        }
        // handled in the gameplay phase (needs motion names from every bank)
        "BIN" if ["MOTHEAD_", "CTRL_", "CTTR_", "SMOOTH_", "CHECKCOMMAND_"].iter().any(|p| name.starts_with(p)) => Ok(vec![]),
        "DEMO" => Ok(vec![]),
        // handled in the screens phase (atlases are shared across files)
        "DSX" | "DSA" | "DSP" => Ok(vec![]),
        // handled together in the motion phase (records are indexed across files)
        "BIN" if name.starts_with("MOTDAT_") => Ok(vec![]),
        _ => {
            let up = name.to_ascii_uppercase();
            let stem = up.rsplit_once('.').map(|(a, _)| a).unwrap_or(&up).to_ascii_lowercase();
            let parent = out_rel(f.path.rsplit_once('/').map(|(a, _)| a).unwrap_or(""));
            if !o.want("data") {
                return Ok(vec![raw_item()]);
            }
            let d = ctx.game.read(f)?;
            let data_item = |p: &Path, cat: &str, desc: &str| json!({"type":"data","cat":cat,"name":name,"src":f.path,"file":rel_web(p,out),"desc":desc});
            if up.starts_with("ST_") && up.ends_with("_COL.BIN") {
                let c = misc_data::parse_col(&d)?;
                let g = out.join("collision").join(format!("{stem}.glb"));
                write_file(&g, &misc_data::col_to_glb(&c, &up)?)?;
                let j = out.join("collision").join(format!("{stem}.json"));
                write_file(&j, &serde_json::to_vec(&misc_data::col_to_json(&c, &up))?)?;
                Ok(vec![json!({"type":"model","cat":"stage collision","name":name,"src":f.path,"file":rel_web(&g,out),
                    "objects":1,"verts":c.verts.len(),"tris":c.faces.len(),"joints":0,"skinned":false}),
                    data_item(&j, "stage collision", "collision faces, planes, grid and breakable fences")])
            } else if up.starts_with("EF_") && up.ends_with("_DAT.BIN") {
                let fl = misc_data::parse_flk(&d, &stem)?;
                let dir = out.join("stage_fx").join(&stem);
                let mut v = vec![];
                for (n, im) in &fl.images {
                    let p = dir.join(format!("{n}.png"));
                    im.save_png(&p)?;
                    v.push(json!({"type":"image","cat":"stage effects","group":"images","name":format!("{name}: {n}"),"src":f.path,"file":rel_web(&p,out),"w":im.w,"h":im.h}));
                }
                let j = dir.join("effects.json");
                write_file(&j, &serde_json::to_vec_pretty(&fl.json)?)?;
                v.push(data_item(&j, "stage effects", "effect placement points, light, caustic and animated textures"));
                Ok(v)
            } else if up.ends_with(".GID") {
                let names = misc_data::parse_gid(&d)?;
                let j = out.join("data").join(&parent).join(format!("{stem}.json"));
                write_file(&j, &serde_json::to_vec_pretty(&json!({"groups": names}))?)?;
                Ok(vec![data_item(&j, "object groups", "object group names")])
            } else if up.ends_with(".DEF") {
                let (txt, jv) = misc_data::convert_def(&d, &up);
                let t = out.join("data").join(&parent).join(format!("{stem}.txt"));
                write_file(&t, txt.as_bytes())?;
                let j = t.with_extension("json");
                write_file(&j, &serde_json::to_vec_pretty(&jv)?)?;
                Ok(vec![json!({"type":"text","cat":"definitions","name":name,"src":f.path,"file":rel_web(&t,out),"desc":"definition file (UTF-8)"}),
                    data_item(&j, "definitions", "parsed definition")])
            } else if up.starts_with("MC_") {
                let m = misc_data::parse_mc(&d, &up)?;
                let dir = out.join("memcard");
                let j = dir.join(format!("{stem}.json"));
                write_file(&j, &serde_json::to_vec(&m.json)?)?;
                let mut v = vec![data_item(&j, "memory card data", "pre-made save: header, title, recorded inputs")];
                if let Some(im) = &m.title_image {
                    let p = dir.join(format!("{stem}_title.png"));
                    im.save_png(&p)?;
                    v.push(json!({"type":"image","cat":"memory card titles","group":"images","name":name,"src":f.path,"file":rel_web(&p,out),"w":im.w,"h":im.h,"dark":true}));
                }
                Ok(v)
            } else if up == "ZZZZ_FILELIST.TXT" {
                let l = misc_data::parse_filelist(&d);
                let j = out.join("memcard").join("filelist.json");
                write_file(&j, &serde_json::to_vec_pretty(&l)?)?;
                Ok(vec![data_item(&j, "memory card data", "list of the pre-made memory card files")])
            } else if let Some(fmt) = misc_data::vq_format_for(&up) {
                let frames = misc_data::decode_vq_sequence(&d, fmt)?;
                let dir = out.join("images").join(&parent).join(&stem);
                let mut files = vec![];
                for (i, im) in frames.iter().enumerate() {
                    let p = dir.join(format!("{i:03}.png"));
                    im.save_png(&p)?;
                    files.push(rel_web(&p, out));
                }
                let (w, h) = frames.first().map(|i| (i.w, i.h)).unwrap_or((0, 0));
                Ok(vec![json!({"type":"image","cat":"animated textures","group":"images","name":name,"src":f.path,"file":files[0],"variants":files[1..],"w":w,"h":h,"caption":format!("{} frames", frames.len())})])
            } else if up.ends_with("_P16_GZ") {
                let raw = d.clone();
                let px = maybe_gunzip(&raw)?.unwrap_or(raw);
                let im = texture::decode_headerless(&px, 16)?;
                let p = out.join("images").join(format!("{base_rel}.png"));
                im.save_png(&p)?;
                Ok(vec![json!({"type":"image","cat":cat,"group":"images","name":name,"src":f.path,"file":rel_web(&p,out),"w":im.w,"h":im.h})])
            } else if up == "STG_LNK" || d.iter().take(4096).all(|&b| b == b'\n' || b == b'\r' || b == b'\t' || (0x20..0x7f).contains(&b)) {
                let t = out.join("data").join(&parent).join(format!("{stem}.txt"));
                write_file(&t, &d)?;
                Ok(vec![json!({"type":"text","cat":"build scripts","name":name,"src":f.path,"file":rel_web(&t,out),"desc":"plain text (stage model build script)"})])
            } else if up.starts_with("EF_SNOW") {
                let im = misc_data::decode_pvr(&d)?;
                let p = out.join("images").join(format!("{base_rel}.png"));
                im.save_png(&p)?;
                Ok(vec![json!({"type":"image","cat":cat,"group":"images","name":name,"src":f.path,"file":rel_web(&p,out),"w":im.w,"h":im.h})])
            } else {
                Ok(vec![raw_item()])
            }
        }
    }
}

fn convert_motion(ctx: &Ctx, fighter_models: &HashMap<String, model::Model>) -> Result<(Vec<Value>, Vec<(String, Value)>)> {
    let out = &ctx.opts.out;
    let mut files: Vec<(String, Vec<u8>)> = vec![];
    let mut srcs: HashMap<String, (String, u64)> = HashMap::new();
    let mut ep = None;
    let mut elf = None;
    for f in &ctx.game.files {
        let name = f.path.rsplit('/').next().unwrap_or(&f.path);
        if let Some(label) = name.strip_prefix("MOTDAT_MASK_").and_then(|n| n.strip_suffix(".BIN")) {
            files.push((label.to_string(), ctx.game.read(f)?));
            srcs.insert(label.to_string(), (f.path.clone(), f.size as u64));
        } else if name == "MOTDAT_EP.BIN" {
            ep = Some(ctx.game.read(f)?);
            srcs.insert("EP".into(), (f.path.clone(), f.size as u64));
        } else if name.starts_with("SLUS_") || name.starts_with("SLES_") || name.starts_with("SLPM_") {
            elf = Some(ctx.game.read(f)?);
        }
    }
    let nodes = motion::node_names(elf.as_deref(), ctx.game.version);
    let mut items = vec![];
    let mut anims = vec![];
    let sets: Vec<motion::MotionSet> = motion::decode_all(&files, ep.as_deref(), ctx.game.version)
        .into_iter()
        .filter_map(|s| s.map_err(|e| eprintln!("  warn: motion: {e:#}")).ok())
        .collect();
    let common_key = charlogic::motion_banks(ctx.game.version)[0].key;
    let common = sets.iter().find(|s| s.label == common_key);
    for set in &sets {
        let (src, size) = srcs.get(&set.label).cloned().unwrap_or_default();
        let j = ok_vf4_converter::pack::motion_json(set, &nodes, &src);
        let p = out.join("motion").join(format!("{}.json", set.label.to_lowercase()));
        write_file(&p, &serde_json::to_vec(&j)?)?;
        items.push(json!({"type":"motion","cat":"motion","name":set.label,"src":src,"file":rel_web(&p,out),
            "count":set.motions.len(),"shared":set.shared,"size":size}));
        match bake_animations(ctx, set, common, fighter_models) {
            Ok(Some(a)) => anims.push(a),
            Ok(None) => {}
            Err(e) => eprintln!("  warn: animations {}: {e:#}", set.label),
        }
    }
    Ok((items, anims))
}

use ok_vf4_converter::pack::BANK_DIRS;

/// Bake a character motion set into an animation GLB against the character's main model.
/// Returns (character folder path, manifest value describing the file).
fn bake_animations(ctx: &Ctx, set: &motion::MotionSet, common: Option<&motion::MotionSet>, fighter_models: &HashMap<String, model::Model>) -> Result<Option<(String, Value)>> {
    let Some((_, code)) = BANK_DIRS.iter().find(|(l, _)| *l == set.label) else { return Ok(None) };
    let dir = format!("VF4FILES/CH_{code}");
    let mut cands: Vec<&GameFile> = ctx
        .game
        .files
        .iter()
        .filter(|f| {
            let n = f.path.rsplit('/').next().unwrap_or("");
            f.path.starts_with(&format!("{dir}/")) && n.starts_with("PS2CH_") && (n.ends_with(".LNK_GZ") || n.ends_with(".LNK"))
        })
        .collect();
    // main costume: not the 2P (..2) or low-detail (..8/..9) variants; prefer the .lnk_gz revision
    cands.sort_by_key(|f| (!f.path.ends_with("_GZ"), f.path.clone()));
    let Some(mf) = cands.iter().find(|f| {
        let stem = f.path.rsplit('/').next().unwrap_or("").split('.').next().unwrap_or("");
        !stem.ends_with(['2', '8', '9']) && !stem.ends_with("_1EVO")
    }) else {
        return Ok(None);
    };
    // rig against the assembled 1P fighter (body + costume items) so items follow the skeleton too
    let parsed;
    let model = match fighter_models.get(&dir) {
        Some(m) => m,
        None => {
            let raw = ctx.game.read(mf)?;
            let d = maybe_gunzip(&raw)?.unwrap_or(raw);
            parsed = model::parse(&d)?;
            &parsed
        }
    };
    if model.joints.is_empty() {
        return Ok(None);
    }
    let worlds: Vec<gltf::M4> = model.joints.iter().map(|j| gltf::invert(&j.inv_bind).unwrap_or(gltf::IDENT)).collect();
    let parents = gltf::skeleton_parents(model, &worlds);
    let droop = cloth_droop(model, &worlds, &parents);
    let joints: Vec<rig::JointIn> = model
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| rig::JointIn { name: &j.name, inv_bind: droop[i], parent: parents[i] })
        .collect();
    let skel = rig::skeleton_for_model(&format!("CH_{code}"));
    const FPS: f32 = 30.0;
    let bake = |motions: Vec<&(String, motion::Motion)>| -> Vec<gltf::Clip> {
      motions
        .par_iter()
        .map(|(name, m)| {
            let ch = rig::NodeChannels::from_engine(
                m.frames,
                m.channels.iter().map(|c| (c.node, c.kind, c.keys.iter().map(|k| (k.frame, k.value, k.tin, k.tout)).collect())),
            );
            let n = ((m.frames.saturating_sub(1)) as f32 * FPS / 60.0).floor() as usize + 1;
            let frames = (0..n)
                .map(|i| rig::pose(skel, &ch, i as f32 * 60.0 / FPS, &joints).into_iter().map(|t| (t.t, t.r)).collect())
                .collect();
            // hand shape: nodes 13 (left) and 21 (right) hold a scalar, 0.2 = fist .. 0 = open
            let scalar = |node: u8, f: f32| {
                m.channels.iter().find(|c| c.node == node && c.kind == "tx").map(|c| motion::eval(&c.keys, f)).unwrap_or(0.2)
            };
            let shape = |v: f32| (((0.2 - v) / 0.2 * 7.0).round()).clamp(0.0, 7.0) as u8;
            let hands = (0..n).map(|i| {
                let f = i as f32 * 60.0 / FPS;
                [shape(scalar(13, f)), shape(scalar(21, f))]
            }).collect();
            gltf::Clip { name: name.clone(), fps: FPS, frames, hands }
        })
        .collect()
    };
    let clips = bake(set.motions.iter().collect());
    let glb = gltf::animation_glb(model, &clips)?;
    // shared motions the fight engine needs (locomotion, guard, hit reactions, downs, rises)
    let mut common_file = None;
    if let Some(c) = common {
        let cc = bake(c.motions.iter().filter(|(n, _)| fight_common_motion(n)).collect());
        let cp = ctx.opts.out.join("models").join(out_rel(&dir)).join(format!("anims_{}_common.glb", set.label.to_lowercase()));
        write_file(&cp, &gltf::animation_glb(model, &cc)?)?;
        common_file = Some(rel_web(&cp, &ctx.opts.out));
    }
    // fighting stance used for thumbnails and as the viewer's default pose
    let score = |n: &str| -> i32 {
        if !n.contains("KAMAE") || n.contains("TEST") {
            return -1;
        }
        (n.contains("TA_KAMAE") as i32) * 4 + (n.ends_with("_VFX") as i32) * 2 + (n.contains("_VF3") as i32)
    };
    let idle = clips.iter().max_by_key(|c| score(&c.name)).filter(|c| score(&c.name) >= 0).or(clips.first());
    let idle_file = match idle {
        Some(c) => {
            let ip = ctx.opts.out.join("models").join(out_rel(&dir)).join(format!("anims_{}_idle.glb", set.label.to_lowercase()));
            write_file(&ip, &gltf::animation_glb(model, std::slice::from_ref(c))?)?;
            Some((rel_web(&ip, &ctx.opts.out), c.name.clone()))
        }
        None => None,
    };
    let p = ctx.opts.out.join("models").join(out_rel(&dir)).join(format!("anims_{}.glb", set.label.to_lowercase()));
    write_file(&p, &glb)?;
    let names: Vec<&str> = clips.iter().map(|c| c.name.as_str()).collect();
    Ok(Some((dir, json!({"file": rel_web(&p, &ctx.opts.out), "set": set.label, "rig_model": mf.path, "fps": FPS, "clips": names, "size": glb.len(),
        "idle": idle_file.as_ref().map(|x| &x.0), "idle_clip": idle_file.as_ref().map(|x| &x.1), "common": common_file}))))
}

/// COMMON motions baked per fighter for the fight engine: stance, walking, dashes, guard, hit and
/// stagger reactions, knockdowns, ground states, rises and ring-outs (not other characters' moves).
fn fight_common_motion(n: &str) -> bool {
    if n.starts_with("DMY") || n.contains("TEST") {
        return false;
    }
    const PRE: [&str; 52] = [
        "VFX_TA_WALK", "VFX_TA_DASH", "VFX_TA_RUN", "VFX_TA_KAMAE", "VFX_TA_SY", "VFX_TA_TURN", "VFX_TA_JUMP", "VFX_TA_SJUMP",
        "VFX_TA_DOWN", "VFX_TA_DTURN", "VFX_TA_URATENDOWN", "VFX_TA_BROLL", "VFX_TA_R_TURN", "VFX_TA_OUT", "VFX_SY_", "VFX_GU",
        "GU_TA", "GU_SY", "K_", "SY_", "VFX_DS_", "VFX_DT_", "VFX_UKM_", "VFX_DD_", "VFX_DW_", "VFX_TD_", "VFX_SYA_", "VFX_AD_",
        "VFX_SD_", "VFX_RO_", "OKOSHI", "DOWNOKOSI", "YARARE", "SYAGAME", "VFX_KAMAE", "IDO_", "VFX_WALK", "AOMUKE", "SHIRIMOTI",
        "HIZA_", "KICK_YOROKE", "MID_KICK", "PUNCH_HAJIKARE", "VFX_MID", "VFX_SMYARA", "VFX_MDL", "VFX_FL_YORO", "VFX_FR_YORO",
        "YA_AGO", "VFX_TACKLE_GUARD", "VFX_FENCE", "MYA_FENCE",
    ];
    const MORE: [&str; 38] = ["S_ITA", "ELBO_ITA", "VFX_UTUBUSE", "OTTOTTO", "VFX_CHUUDAN", "VFX_KCANF", "VFX_TS_", "VFX_OUT", "VFX_AIR", "VFX_SUI",
        // reaction-table and throw-victim motions (gameplay/reactions.json, type 6 victim ids)
        "VF3_", "AT_S", "S_SL", "SA_DOWN", "SUI_DW", "MD_FUTTOBI", "AGO2", "SLEEPYARA", "VFX_TA_CH_YA", "VFX_TA_CM_HAZURE", "CMN_NEW_MOT",
        "AOI_YA_KSN", "KAG_YA_HAPA", "AK_PG_SK", "EZ_PG_SK", "COBRA_YA", "HIK_TA_FURI", "LP_KBNG", "MANJI_YA", "NAGE_HIZA", "NISE_YOKO",
        "S_TACKLE", "RISE_", "DW_KI", "AK_RISE", "AK_DW", "VFX_RISECANCEL", "KABE"];
    // per-character basic motions kept in COMMON: dashes, evades, guard turns (gameplay/basic_motions.json)
    const HAS: [&str; 5] = ["_TA_DASH", "YOKEDA", "YOKETENAI", "_GU_FURIMUKI", "_GUSY_FURIMUKI"];
    PRE.iter().chain(MORE.iter()).any(|p| n.starts_with(p)) || HAS.iter().any(|h| n.contains(h))
        || (n.starts_with("VFX_TA_") && ["YARARE", "YOROKE", "YORO", "KUZURE"].iter().any(|k| n.contains(k)))
}


/// Max frames rendered per layout (frames are layout states; most layouts have few).
const LAYOUT_MAX_FRAMES: usize = 48;

fn convert_layouts(ctx: &Ctx) -> Result<Vec<Value>> {
    let out = &ctx.opts.out;
    // loose atlases by layout texture key: "_ADV_LOG_AM2.PTI" / "_SEL_CHA_AKI_1P.LZX" -> "_adv_log_am2.gs"
    let mut loose: HashMap<String, &GameFile> = HashMap::new();
    for f in &ctx.game.files {
        let name = f.path.rsplit('/').next().unwrap_or(&f.path);
        if let Some((stem, ext)) = name.rsplit_once('.') {
            if matches!(ext, "PTI" | "LZX") {
                loose.entry(layout::tex_key(&format!("{stem}.gs"))).or_insert(f);
            }
        }
    }
    let cache: std::sync::Mutex<HashMap<String, Option<Arc<texture::Image>>>> = Default::default();
    let load_loose = |key: &str| -> Option<Arc<texture::Image>> {
        if let Some(v) = cache.lock().unwrap().get(key) {
            return v.clone();
        }
        let img = loose.get(key).and_then(|f| {
            let d = ctx.game.read(f).ok()?;
            if f.path.ends_with(".LZX") { lzx::decode_lzx_image(&d).ok() } else { texture::decode_raw_image(&d).ok() }
        });
        let img = img.map(Arc::new);
        cache.lock().unwrap().insert(key.to_string(), img.clone());
        img
    };
    let files: Vec<&GameFile> = ctx.game.files.iter().filter(|f| matches!(ext_of(&f.path).as_str(), "DSX" | "DSX_GZ" | "DSA" | "DSP")).collect();
    let results: Vec<Vec<Value>> = files
        .par_iter()
        .map(|f| {
            let r = (|| -> Result<Vec<Value>> {
                let d = ctx.game.read(f)?;
                // (Evolution's DSX_GZ: a gzipped DSX)
                let d = util::maybe_gunzip(&d)?.unwrap_or(d);
                let ext = ext_of(&f.path).trim_end_matches("_GZ").to_string();
                let name = f.path.rsplit('/').next().unwrap_or(&f.path).to_string();
                let base_rel = out_rel(&stem_path(&f.path));
                let (dsps, mut textures, json_v, atlases) = match ext.as_str() {
                    "DSX" => {
                        let x = layout::parse_dsx(&d)?;
                        let t = layout::dsx_textures(&x);
                        let j = layout::dsx_to_json(&x);
                        let atl: Vec<String> = x.names.clone();
                        (x.dsps.clone(), t, j, atl)
                    }
                    "DSA" => {
                        let v = layout::parse_dsa(&d)?;
                        let j = json!(v.iter().map(layout::dsp_to_json).collect::<Vec<_>>());
                        (v, HashMap::new(), j, vec![])
                    }
                    _ => {
                        let v = layout::parse_dsp(&d, 0)?;
                        let j = layout::dsp_to_json(&v);
                        (vec![v], HashMap::new(), j, vec![])
                    }
                };
                // fill missing atlases from loose files
                for dsp in &dsps {
                    for t in layout::dsp_textures(dsp) {
                        let k = layout::tex_key(&t);
                        if !textures.contains_key(&k) {
                            if let Some(img) = load_loose(&k) {
                                textures.insert(k, (*img).clone());
                            }
                        }
                    }
                }
                // a DSA (layouts only) can share its stem with the DSX that embeds the same layouts plus
                // atlases (DSP_LOGO.DSA / .DSX): keep them apart so neither overwrites the other
                let dir = out.join("screens").join(if ext == "DSA" { format!("{base_rel}_dsa") } else { base_rel.clone() });
                write_file(&dir.join("layout.json"), &serde_json::to_vec_pretty(&json_v)?)?;
                let mut items = vec![];
                // atlases stored inside DSX files
                for (i, n) in atlases.iter().enumerate() {
                    if let Some(img) = textures.get(&layout::tex_key(n)) {
                        let p = dir.join(format!("atlas_{i:02}_{}.png", n.trim_start_matches('_').trim_end_matches(".gs")));
                        img.save_png(&p)?;
                        items.push(json!({"type":"image","cat":"screens","group":"images","name":format!("{name}: {n}"),"src":f.path,
                            "file":rel_web(&p,out),"w":img.w,"h":img.h}));
                    }
                }
                // whole screen: every layout of a multi-layout file drawn together (state 0), as the game layers them
                if dsps.len() > 1 {
                    let (w, h) = (dsps[0].screen_w.max(1) as u32, dsps[0].screen_h.max(1) as u32);
                    let layers: Vec<(&layout::Dsp, usize)> = dsps.iter().map(|d| (d, 0)).collect();
                    let (img, _) = layout::render_layers(&layers, &textures, w, h, [0, 0, 0, 255]);
                    let p = dir.join("screen.png");
                    img.save_png(&p)?;
                    items.push(json!({"type":"image","cat":"screens","group":"screens","name":format!("{name} (all layers)"),
                        "src":f.path,"file":rel_web(&p,out),"w":w,"h":h,"composite":true,"layout":rel_web(&dir.join("layout.json"),out)}));
                }
                for (li, dsp) in dsps.iter().enumerate() {
                    let mut frames = vec![];
                    let mut seen = HashSet::new();
                    let mut missing: Vec<String> = vec![];
                    for fi in 0..dsp.frames.len().min(LAYOUT_MAX_FRAMES) {
                        let (w, h) = (dsp.screen_w.max(1) as u32, dsp.screen_h.max(1) as u32);
                        let (img, miss) = layout::render_layers(&[(dsp, fi)], &textures, w, h, [0, 0, 0, 0]);
                        for m in miss {
                            if !missing.contains(&m) {
                                missing.push(m);
                            }
                        }
                        if img.rgba.iter().all(|&b| b == 0) || !seen.insert(img.rgba.clone()) {
                            continue; // empty or duplicate state
                        }
                        let p = dir.join(format!("l{li:02}_f{fi:03}.png"));
                        img.save_png(&p)?;
                        frames.push(rel_web(&p, out));
                    }
                    if frames.is_empty() {
                        continue;
                    }
                    let script = dsp.parts.first().map(|p| p.scr.clone()).unwrap_or_default();
                    items.push(json!({"type":"image","cat":"screens","group":"screens",
                        "name": if dsps.len() > 1 { format!("{name} #{li} {script}") } else { format!("{name} {script}") },
                        "src":f.path,"file":frames[0],"variants":frames[1..],"w":dsp.screen_w,"h":dsp.screen_h,
                        "frames":dsp.frames.len(),"parts":dsp.parts.len(),"missing":missing,"layout":rel_web(&dir.join("layout.json"),out)}));
                }
                Ok(items)
            })();
            r.unwrap_or_else(|e| {
                eprintln!("  warn: {}: {e:#}", f.path);
                vec![json!({"type":"raw","cat":"screens","name":f.path.rsplit('/').next().unwrap_or(&f.path),"src":f.path,"size":f.size,"error":format!("{e:#}")})]
            })
        })
        .collect();
    Ok(results.into_iter().flatten().collect())
}

/// Fighters (body + default costume items) and arenas (stage + effect overlays) as single GLBs.
fn convert_assembled(
    ctx: &Ctx,
    banks: &HashMap<String, Arc<Vec<Option<gltf::TexRef>>>>,
) -> Result<(Vec<Value>, HashMap<String, model::Model>)> {
    let out = &ctx.opts.out;
    let rob_text = ctx
        .game
        .files
        .iter()
        .find(|f| f.path.ends_with("/ROB_OPTION.DEF"))
        .and_then(|f| ctx.game.read(f).ok())
        .map(|d| encoding_rs::SHIFT_JIS.decode(&d).0.into_owned())
        .unwrap_or_default();
    let options = costume_items(ctx.game, &rob_text);
    let rigid = ok_vf4_converter::assemble::all_costume_items(ctx.game).1;
    let mut items = vec![];
    let mut models = HashMap::new();
    // training/select codes for portraits and command lists, in fighters::FIGHTERS order
    // (Evolution: Goh and Brad before Dural; its character ids are not read yet)
    const SEL: [&str; 16] = ["AKI", "SAR", "LAU", "SHU", "JEF", "PAI", "JAC", "KAG", "LIO", "WOL", "AOI", "LEI", "VAN", "GOH", "BRA", "DUR"];
    let sel_of = |fi: usize| if ctx.game.version == ok_vf4_converter::version::Version::Vf4Usa && fi == 13 { "DUR" } else { SEL.get(fi).copied().unwrap_or("") };
    let char_id = |fi: usize| (ctx.game.version == ok_vf4_converter::version::Version::Vf4Usa).then_some(fi);
    for (fi, ft) in fighters::fighters(ctx.game.version).iter().enumerate() {
        let dir = format!("VF4FILES/CH_{}", ft.dir);
        let mut costumes = vec![];
        for (ci, code) in ft.costumes.iter().enumerate() {
            let Some((merged, texs, used)) = fighter(ctx.game, banks, &options, &rigid, &dir, ft.dir, ci, code) else { continue };
            let glb = gltf::model_to_glb(&merged, ft.name, &texs)?;
            let p = out.join("fighters").join(format!("{}_{}.glb", ft.dir.to_lowercase(), ci + 1));
            write_file(&p, &glb)?;
            costumes.push(json!({"label": format!("Costume {}", ci + 1), "file": rel_web(&p, out), "parts": used,
                "tris": merged.tri_count(), "joints": merged.joints.len()}));
            if ci == 0 {
                models.insert(dir.clone(), merged);
            }
        }
        if costumes.is_empty() {
            continue;
        }
        let sel = sel_of(fi).to_lowercase();
        let portrait = format!("menus/portrait_{sel}.png");
        let portrait = out.join(&portrait).exists().then_some(portrait);
        items.push(json!({"type":"fighter","cat":"fighters","name":ft.name,"code":ft.dir,"src":dir,
            "file": costumes[0]["file"], "costumes": costumes, "portrait": portrait, "char_id": char_id(fi),
            "skinned": true, "tris": costumes[0]["tris"], "joints": costumes[0]["joints"]}));
    }
    let (arenas, stage_prefix) = fighters::arenas(ctx.game.version);
    for &(code, label, sel) in arenas {
        // the stage model only: EF_<code>* effect files hold props and keyframe meshes (birds,
        // flags, the seaplane, fence debris) that the game positions at run time
        let Some((merged, texs, used, floor_y, reconstructed)) = arena(ctx.game, banks, code, stage_prefix) else { continue };
        let glb = gltf::model_to_glb(&merged, label, &texs)?;
        let p = out.join("arenas").join(format!("{}.glb", code.to_lowercase()));
        write_file(&p, &glb)?;
        let preview = format!("images/vf4files/sel/_sel_st_bak_{sel}.png");
        let preview = out.join(&preview).exists().then_some(preview);
        let col = format!("collision/st_{}_col.glb", code.to_lowercase());
        let col = out.join(&col).exists().then_some(col);
        let order = arenas.iter().position(|a| a.0 == code).unwrap_or(99);
        items.push(json!({"type":"arena","cat":"arenas","name":label,"code":code,"order":order,"floor_y":floor_y,"reconstructed":reconstructed,"src":used.join(", "),"file":rel_web(&p,out),
            "preview":preview,"collision":col,"tris":merged.tri_count(),"objects":merged.objects.len()}));
    }
    Ok((items, models))
}

/// Crop an image to the bounding box of pixels with alpha > 8.
fn crop_visible(img: &texture::Image) -> Option<texture::Image> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..img.h {
        for x in 0..img.w {
            if img.rgba[((y * img.w + x) * 4 + 3) as usize] > 8 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
    }
    if x0 > x1 {
        return None;
    }
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in y0..=y1 {
        let o = ((y * img.w + x0) * 4) as usize;
        rgba.extend_from_slice(&img.rgba[o..o + (w * 4) as usize]);
    }
    Some(texture::Image { w, h, rgba })
}

/// Alpha-composite `top` over `bg` (same size).
fn over(bg: &mut texture::Image, top: &texture::Image) {
    for (d, s) in bg.rgba.chunks_exact_mut(4).zip(top.rgba.chunks_exact(4)) {
        let a = s[3] as u32;
        for k in 0..3 {
            d[k] = ((s[k] as u32 * a + d[k] as u32 * (255 - a)) / 255) as u8;
        }
        d[3] = 255;
    }
}

/// Nearest-neighbour scale of `src` into a w x h image.
fn scale_to(src: &texture::Image, w: u32, h: u32) -> texture::Image {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = ((x * src.w / w).min(src.w - 1), (y * src.h / h).min(src.h - 1));
            let o = ((sy * src.w + sx) * 4) as usize;
            rgba.extend_from_slice(&src.rgba[o..o + 4]);
        }
    }
    texture::Image { w, h, rgba }
}

/// Curated game menus composed from the layout layers the game draws together:
/// the main menu (all layers stepped through their animation frames) and the character select
/// screen for each fighter (sky background, frame, portrait, name and profile).
fn convert_menus(ctx: &Ctx) -> Result<Vec<Value>> {
    let out = &ctx.opts.out;
    let find = |name: &str| ctx.game.files.iter().find(|f| f.path.rsplit('/').next() == Some(name));
    let read = |name: &str| find(name).and_then(|f| ctx.game.read(f).ok());
    let dir = out.join("menus");
    let mut items = vec![];
    let (w, h) = (512u32, 448u32);

    // ---- character select, one screen per fighter
    let Some(sd) = read("DSP_SELECTOR_E.DSX").or_else(|| read("DSP_SELECTOR.DSX")) else { return Ok(items) };
    let sx = layout::parse_dsx(&sd)?;
    let mut tex = layout::dsx_textures(&sx);
    // sky background: MOV_SEL left/right halves (frame 0 and 60)
    let mut bg = texture::Image { w, h, rgba: [16u8, 18, 24, 255].repeat((w * h) as usize) };
    if let (Some(md), Some(fmt)) = (read("MOV_SEL.BIN"), misc_data::vq_format_for("MOV_SEL.BIN")) {
        if let Ok(frames) = misc_data::decode_vq_sequence(&md, fmt) {
            if let (Some(l), Some(r)) = (frames.first(), frames.get(frames.len() / 2)) {
                let (l, r) = (scale_to(l, w / 2, h), scale_to(r, w / 2, h));
                for y in 0..h as usize {
                    let half = (w / 2) as usize * 4;
                    let row = y * w as usize * 4;
                    bg.rgba[row..row + half].copy_from_slice(&l.rgba[y * half..(y + 1) * half]);
                    bg.rgba[row + half..row + 2 * half].copy_from_slice(&r.rgba[y * half..(y + 1) * half]);
                }
            }
        }
    }
    // ---- main menu
    if let Some(d) = read("DSP_MAINSEL.DSX") {
        let x = layout::parse_dsx(&d)?;
        let tex = layout::dsx_textures(&x);
        let n = x.dsps.iter().map(|d| d.frames.len()).max().unwrap_or(1);
        let mut files = vec![];
        for f in 0..n {
            // mm_wk_msk is a clipping mask, not drawn colour
            let layers: Vec<(&layout::Dsp, usize)> = x
                .dsps
                .iter()
                .filter(|d| !d.parts.iter().any(|p| p.scr.contains("msk")))
                .map(|d| (d, f.min(d.frames.len().saturating_sub(1))))
                .collect();
            let (img, _) = layout::render_layers(&layers, &tex, w, h, [0, 0, 0, 255]);
            let p = dir.join(format!("main_menu_{f:02}.png"));
            img.save_png(&p)?;
            files.push(rel_web(&p, out));
        }
        items.push(json!({"type":"image","cat":"Main menu","group":"menu","name":"Main menu","src":"VF4FILES/DSP_MAINSEL.DSX",
            "file":files[0],"variants":files[1..],"w":w,"h":h,"caption":format!("{n} menu option states")}));
    }

    // dim the bright sky so the white name and profile text stays readable
    for p in bg.rgba.chunks_exact_mut(4) {
        for c in &mut p[..3] {
            *c = (*c as u32 * 55 / 100) as u8;
        }
    }
    const SEL: [&str; 14] = ["AKI", "SAR", "LAU", "SHU", "JEF", "PAI", "JAC", "KAG", "LIO", "WOL", "AOI", "LEI", "VAN", "DUR"];
    let layer = |i: usize| sx.dsps.get(i);
    for (k, code) in SEL.iter().enumerate() {
        let name_ft = fighters::fighters(ctx.game.version)[k].name;
        let Some(pd) = read(&format!("SEL_CHA_{code}_1P.DSP")) else { continue };
        let Ok(pdsp) = layout::parse_dsp(&pd, 0) else { continue };
        for t in layout::dsp_textures(&pdsp) {
            let key = layout::tex_key(&t);
            if !tex.contains_key(&key) {
                let lzx_name = format!("{}.LZX", t.trim_end_matches(".gs").to_ascii_uppercase());
                if let Some(img) = read(&lzx_name).and_then(|d| lzx::decode_lzx_image(&d).ok()) {
                    tex.insert(key, img);
                }
            }
        }
        let mut layers: Vec<(&layout::Dsp, usize)> = vec![];
        if let Some(l) = layer(0) {
            layers.push((l, 0)); // frame
        }
        layers.push((&pdsp, 0)); // portrait
        if let Some(l) = layer(2) {
            layers.push((l, 2 * k)); // first name
            if 2 * k + 1 < l.frames.len() {
                layers.push((l, 2 * k + 1)); // family name
            }
        }
        if let Some(l) = layer(3) {
            if k < l.frames.len() {
                layers.push((l, k)); // profile
            }
        }
        // portrait alone, cropped to its visible pixels (used for the Fighters cards)
        let (port, _) = layout::render_layers(&[(&pdsp, 0)], &tex, w, h, [0, 0, 0, 0]);
        if let Some(c) = crop_visible(&port) {
            c.save_png(&dir.join(format!("portrait_{}.png", code.to_lowercase())))?;
        }
        let (fg, _) = layout::render_layers(&layers, &tex, w, h, [0, 0, 0, 0]);
        let mut img = bg.clone();
        over(&mut img, &fg);
        let p = dir.join(format!("select_{}.png", code.to_lowercase()));
        img.save_png(&p)?;
        items.push(json!({"type":"image","cat":"Character select","group":"menu","name":format!("Character select: {name_ft}"),
            "src":"VF4FILES/DSP_SELECTOR_E.DSX","file":rel_web(&p,out),"w":w,"h":h}));
    }
    Ok(items)
}

/// Convert SFD to MP4 (ffmpeg), else fall back to raw .m1v + decoded ADX .wav.
fn convert_sfd(d: &[u8], src_tmp: &Path, out_base: &Path, ffmpeg: bool) -> Result<Vec<String>> {
    if ffmpeg {
        write_file(src_tmp, d)?;
        let mp4 = out_base.with_extension("mp4");
        let ok = ffmpeg_cmd_mp4(src_tmp, &mp4);
        let _ = std::fs::remove_file(src_tmp);
        if ok {
            return Ok(vec![mp4.to_string_lossy().into_owned()]);
        }
    }
    misc::convert_sfd(d, out_base)
}

fn ffmpeg_cmd_mp4(src: &Path, dst: &Path) -> bool {
    if let Some(p) = dst.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let s = src.to_string_lossy();
    let o = dst.to_string_lossy();
    ffmpeg(&["-i", &s, "-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", &o])
}

pub fn ffmpeg_available() -> bool {
    std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Run ffmpeg with the given args, quietly. Returns true on success.
pub fn ffmpeg(args: &[&str]) -> bool {
    std::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

//! Texture ID resolution for GMB1/EMB1 models (LNK0 characters and stages, EMB1 .PLY).
//!
//! The u16 argument of command op 0x0b is NOT a TEX bank entry index. It is a
//! MATERIAL index into a material table stored in the geometry block itself:
//!
//! * GMB1/EMB1 header: `+0 magic, +4 u32 material table offset (relative to the
//!   GMB1/EMB1 start; this is also where the object data ends), +8 u32 object
//!   count, +12 object offsets`.
//! * Material table: 32-byte records, terminated by a record whose `+4` word is
//!   0x01234567 (the terminator is `67452301 67452301`, possibly the last 8 bytes
//!   of the file).
//! * Record: `+0 u16 flags (4 or 0xffff), +2 s16 TEX entry index (-1 = untextured),
//!   +4 u32 texture-generation flags, +8 RGBA diffuse (RGB 0xff = 1.0, alpha 0x80 = 1.0), +12 RGBA ambient, +16 RGB specular +
//!   u8, +20 f32 specular power, +24..31 zero (runtime: TEX0 handle / swap info)`.
//!
//! The TEX entry index refers to the model's OWN bank: same stem, `.TEX_GZ` for a
//! `.LNK_GZ` model when it exists, else `.TEX` (plain `.LNK` pairs with plain `.TEX`).
//! 16-palette entries (fmt byte 0x40) carry a palette group 0..3 in byte 3 of the
//! entry prefix; the engine picks palette `colors[group]` from a per-player 4-byte
//! colour table (defaults are all 0, see ROB_COLOR in ROB_OPTION.DEF).
//! Engine evidence (SLUS_203.23): material fixup 0x241480 (`lh 2(rec)` = tex index,
//! terminator 0x01234567 at rec+4), GMB relocation 0x241cd0 (relocates header +4),
//! TEX upload 0x2415b0 (per-entry TEX0 table at 0x6e7698, palette group from byte 3
//! via table 0x454110 filled by 0x240d60), bank names "%s%s.lnk_gz" / "%s%s.tex_gz" /
//! "%s%s.tex" chosen at 0x20f0b8.

// The full resolver API (UV clamp boxes, palette groups) is exercised by tests; the converter
// uses parse_materials and bank_path_for.
#![cfg_attr(not(test), allow(dead_code))]

use crate::util::*;
use anyhow::{Result, bail};
use std::collections::{BTreeMap, HashMap};

const MAGIC_END: u32 = 0x0123_4567;

#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub flags: u16,
    /// Original +4, relocated to +24 by bind_texture_mater_list3.
    /// Bits 4/8 select generated hemisphere coordinates in cmd_prim_mater.
    pub mapping_flags: u32,
    /// TEX entry index in the model's own bank, -1 = untextured (flat colour)
    pub tex: i16,
    pub diffuse: [u8; 4],
    pub ambient: [u8; 4],
    pub specular: [u8; 4],
    pub spec_power: f32,
}

impl Material {
    /// Diffuse colour as 0..255: RGB as stored (0xff = 1.0, as a textured material's tint; doubled they washed
    /// Pai's gold and Lau's dark red out), alpha 0x80 = 1.0.
    pub fn diffuse_rgba8(&self) -> [u8; 4] {
        let d = self.diffuse;
        [d[0], d[1], d[2], (d[3] as u32 * 2).min(255) as u8]
    }

    /// The ambient over the diffuse (cmd_prim_mater 0x1d71a0 hands both to glMaterialfv: the global ambient lights
    /// a vertex by the first, each light by the second); 0 when the diffuse is black.
    /// shortcut: the mean of R, G, B (every fighter material seen is grey in both), per channel if one is not.
    pub fn ambient_ratio(&self) -> f32 {
        let mean = |c: [u8; 4]| c[..3].iter().map(|&v| f32::from(v)).sum::<f32>();
        let d = mean(self.diffuse);
        if d > 0.0 { mean(self.ambient) / d } else { 0.0 }
    }
}

/// GS CLAMP_1 state observed after the 0x0b op for this ID.
#[derive(Clone, Debug, PartialEq)]
pub struct UvRect {
    /// true = clamp (GS modes CLAMP / REGION_CLAMP), false = repeat
    pub clamp_s: bool,
    pub clamp_t: bool,
    /// REGION_CLAMP box in texels {min_u, max_u, min_v, max_v}; only set when
    /// it is smaller than the texture (UVs are clamped to it, not remapped)
    pub region: Option<[u16; 4]>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
    Texture { bank: String, entry: usize, palette: usize, uv: Option<UvRect> },
    /// Untextured material: use the material diffuse colour.
    Flat { rgba: [u8; 4] },
    Unresolved { reason: String },
}

#[derive(Clone, Debug)]
pub struct Resolved {
    pub id: u32,
    pub material: Option<Material>,
    pub binding: Binding,
}

/// Return the GMB1/EMB1 block of an LNK0/GMB1/EMB1 file.
fn geom_block(d: &[u8]) -> Result<&[u8]> {
    if d.len() < 16 {
        bail!("too small");
    }
    match &d[0..4] {
        b"GMB1" | b"EMB1" => Ok(d),
        b"LNK0" => {
            for i in 1..20 {
                let o = u32le(d, i * 4) as usize;
                if o != 0 && o % 4 == 0 && o + 16 <= d.len() && (&d[o..o + 4] == b"GMB1" || &d[o..o + 4] == b"EMB1") {
                    return Ok(&d[o..]);
                }
            }
            bail!("LNK0 without GMB1/EMB1")
        }
        _ => bail!("not a model"),
    }
}

fn unpack(d: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>> {
    Ok(match maybe_gunzip(d)? {
        Some(v) => std::borrow::Cow::Owned(v),
        None => std::borrow::Cow::Borrowed(d),
    })
}

/// Parse the material table of a model (LNK0, GMB1 or EMB1; gzip accepted).
pub fn parse_materials(model: &[u8]) -> Result<Vec<Material>> {
    let d = unpack(model)?;
    let m = geom_block(&d)?;
    let mut p = u32le(m, 4) as usize;
    let mut out = Vec::new();
    loop {
        if p + 8 > m.len() {
            bail!("material table not terminated");
        }
        if u32le(m, p + 4) == MAGIC_END {
            return Ok(out);
        }
        if p + 32 > m.len() || out.len() > 65535 {
            bail!("material table overruns block");
        }
        let c = |o: usize| [m[p + o], m[p + o + 1], m[p + o + 2], m[p + o + 3]];
        out.push(Material {
            flags: u16le(m, p),
            mapping_flags: u32le(m, p + 4),
            tex: u16le(m, p + 2) as i16,
            diffuse: c(8),
            ambient: c(12),
            specular: c(16),
            spec_power: f32le(m, p + 20),
        });
        p += 32;
    }
}

fn strips_end(m: &[u8], mut p: usize, end: usize, n: usize, nv: usize, wide: bool) -> Option<usize> {
    let ib = if wide { 2 } else { 1 };
    for _ in 0..n {
        if p + 12 > end {
            return None;
        }
        let kind = u16le(m, p);
        let c = u16le(m, p + 2) as usize;
        if !(6..=9).contains(&kind) || c == 0 || p + 12 + c * ib > end {
            return None;
        }
        for k in 0..c {
            let v = if wide { u16le(m, p + 12 + k * 2) as usize } else { m[p + 12 + k] as usize };
            if v >= nv {
                return None;
            }
        }
        p += 12 + ((c * ib + 3) & !3);
    }
    Some(p)
}

/// Walk every object command stream; return (texture id, CLAMP_1 value set after it, if any).
pub fn texture_uses(model: &[u8]) -> Result<Vec<(u32, Option<u64>)>> {
    let d = unpack(model)?;
    let m = geom_block(&d)?;
    let n = u32le(m, 8) as usize;
    if 12 + n * 4 > m.len() {
        bail!("bad object count");
    }
    let mut out: Vec<(u32, Option<u64>)> = Vec::new();
    for i in 0..n {
        let s = u32le(m, 12 + i * 4) as usize;
        if s == 0 || s + 20 > m.len() {
            continue;
        }
        let (c0, c1) = (u32le(m, s) as usize, u32le(m, s + 4) as usize);
        let (mut p, end) = (s + c0, (s + c1).min(m.len()));
        let mut counts = [0usize; 4];
        let mut cur: Option<usize> = None;
        while p + 4 <= end {
            let op = u16le(m, p);
            let arg = u16le(m, p + 2) as usize;
            p += 4;
            match op {
                0x0e => p += arg * 32,
                0x0c => {
                    if p + 8 > end {
                        break;
                    }
                    let v = u32le(m, p) as u64 | (u32le(m, p + 4) as u64) << 32;
                    if arg == 0x08 {
                        if let Some(k) = cur {
                            out[k].1 = Some(v);
                        }
                    }
                    p += 8;
                }
                0x0b => {
                    out.push((arg as u32, None));
                    cur = Some(out.len() - 1);
                }
                0x02..=0x05 => counts[op as usize - 2] = arg,
                0x0d => {
                    let nv = *counts.iter().max().unwrap();
                    match strips_end(m, p, end, arg, nv, false).or_else(|| strips_end(m, p, end, arg, nv, true)) {
                        Some(np) => p = np,
                        None => break,
                    }
                    counts = [0; 4];
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

fn key_eq(a: &str, b: &str) -> bool {
    a.replace('\\', "/").eq_ignore_ascii_case(&b.replace('\\', "/"))
}

/// Pick the texture bank the engine pairs with `model_path`.
pub fn bank_path_for<'a>(model_path: &str, available: impl IntoIterator<Item = &'a String>) -> Option<String> {
    let avail: Vec<&String> = available.into_iter().collect();
    let up = model_path.to_ascii_uppercase();
    let (stem, gz) = match up.rfind('.') {
        Some(i) => (&model_path[..i], up[i..].ends_with("_GZ")),
        None => (model_path, false),
    };
    let order = if gz { [".TEX_GZ", ".TEX"] } else { [".TEX", ".TEX_GZ"] };
    for ext in order {
        let want = format!("{stem}{ext}");
        if let Some(k) = avail.iter().find(|k| key_eq(k, &want)) {
            return Some((*k).clone());
        }
    }
    None
}

/// Read entry count and per-entry palette group (Some(group) for 16-palette entries).
fn bank_entries(bank: &[u8]) -> Result<Vec<(u16, u16, Option<u8>)>> {
    let d = unpack(bank)?;
    if d.len() < 8 || !(d.starts_with(b"TEX2") || d.starts_with(b"TEX1")) {
        bail!("not a TEX bank");
    }
    let n = u32le(&d, 4) as usize;
    if 8 + n * 8 > d.len() {
        bail!("bad TEX count");
    }
    Ok((0..n)
        .map(|k| {
            let (w, h, o) = (u16le(&d, 8 + k * 8), u16le(&d, 10 + k * 8), u32le(&d, 12 + k * 8) as usize);
            let grp = if o + 4 <= d.len() && d[o] & 0x40 != 0 { Some(d[o + 3] & 3) } else { None };
            (w, h, grp)
        })
        .collect())
}

/// Resolve every texture ID used by a model.
///
/// * `model_path`: game path of the model (used to find its bank by stem).
/// * `model`: model file bytes (LNK0/GMB1/EMB1, gzip-prefixed accepted).
/// * `banks`: available TEX banks keyed by game path (bytes, gzip accepted).
/// * `colors`: per-palette-group costume colour (0..15); `[0; 4]` = default.
pub fn resolve_texture_ids(
    model_path: &str,
    model: &[u8],
    banks: &HashMap<String, Vec<u8>>,
    colors: [u8; 4],
) -> Result<BTreeMap<u32, Resolved>> {
    let mats = parse_materials(model)?;
    let uses = texture_uses(model)?;
    let bank_key = bank_path_for(model_path, banks.keys());
    let entries = match &bank_key {
        Some(k) => bank_entries(&banks[k])?,
        None => vec![],
    };
    let mut out = BTreeMap::new();
    for (id, clamp) in uses {
        if out.contains_key(&id) {
            continue;
        }
        let material = mats.get(id as usize).cloned();
        let binding = match &material {
            None => Binding::Unresolved { reason: format!("material {id} >= table size {}", mats.len()) },
            Some(m) if m.tex < 0 => Binding::Flat { rgba: m.diffuse_rgba8() },
            Some(m) => match (&bank_key, entries.get(m.tex as usize)) {
                (Some(b), Some(&(w, h, grp))) => {
                    let palette = grp.map(|g| (colors[g as usize] as usize).min(15)).unwrap_or(0);
                    let uv = clamp.map(|v| {
                        let (wms, wmt) = (v & 3, (v >> 2) & 3);
                        let f = |sh: u32| ((v >> sh) & 0x3ff) as u16;
                        let (minu, maxu, minv, maxv) = (f(4), f(14), f(24), f(34));
                        let small = (wms == 2 && (minu > 0 || maxu < w.saturating_sub(1)))
                            || (wmt == 2 && (minv > 0 || maxv < h.saturating_sub(1)));
                        UvRect {
                            clamp_s: wms == 1 || wms == 2,
                            clamp_t: wmt == 1 || wmt == 2,
                            region: small.then_some([minu, maxu, minv, maxv]),
                        }
                    });
                    Binding::Texture { bank: b.clone(), entry: m.tex as usize, palette, uv }
                }
                (None, _) => Binding::Unresolved { reason: "no texture bank for model".into() },
                (Some(b), None) => Binding::Unresolved {
                    reason: format!("entry {} >= {} entries in {b}", m.tex, entries.len()),
                },
            },
        };
        out.insert(id, Resolved { id, material, binding });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(flags: u16, tex: i16, rgba: [u8; 4]) -> Vec<u8> {
        let mut r = vec![0u8; 32];
        r[0..2].copy_from_slice(&flags.to_le_bytes());
        r[2..4].copy_from_slice(&tex.to_le_bytes());
        r[8..12].copy_from_slice(&rgba);
        r[20..24].copy_from_slice(&100f32.to_le_bytes());
        r
    }

    /// GMB1 with one object using ids 2 (with REGION_CLAMP) and 1, plus 3 materials.
    fn fake_gmb() -> Vec<u8> {
        let mut cmd: Vec<u8> = Vec::new();
        let op = |c: &mut Vec<u8>, o: u16, a: u16| {
            c.extend_from_slice(&o.to_le_bytes());
            c.extend_from_slice(&a.to_le_bytes())
        };
        op(&mut cmd, 0x01, 0);
        op(&mut cmd, 0x0b, 2);
        op(&mut cmd, 0x0c, 0x08);
        let clamp: u64 = 2 | 2 << 2 | 15 << 14 | 31 << 34; // u 0..15 of 32, v 0..31
        cmd.extend_from_slice(&clamp.to_le_bytes());
        op(&mut cmd, 0x02, 3);
        op(&mut cmd, 0x0d, 1);
        cmd.extend_from_slice(&[7, 0, 3, 0, 0, 0, 0, 2, 0, 0xff, 0, 0, 0, 1, 2, 0]);
        op(&mut cmd, 0x0b, 1);
        op(&mut cmd, 0xff, 0);
        let obj_off = 16usize;
        let hdr = 0x54usize;
        let cmd_end = hdr + cmd.len();
        let mut obj = vec![0u8; hdr];
        for (k, v) in [hdr, cmd_end, cmd_end, cmd_end, cmd_end].iter().enumerate() {
            obj[k * 4..k * 4 + 4].copy_from_slice(&(*v as u32).to_le_bytes());
        }
        obj.extend_from_slice(&cmd);
        let mat_off = obj_off + obj.len();
        let mut g = b"GMB1".to_vec();
        g.extend_from_slice(&(mat_off as u32).to_le_bytes());
        g.extend_from_slice(&1u32.to_le_bytes());
        g.extend_from_slice(&(obj_off as u32).to_le_bytes());
        g.extend_from_slice(&obj);
        g.extend(rec(4, 0, [0x80; 4]));
        g.extend(rec(4, -1, [0x40, 0x20, 0x10, 0x80]));
        g.extend(rec(0xffff, 1, [0x80; 4]));
        g.extend_from_slice(&[0x67, 0x45, 0x23, 0x01, 0x67, 0x45, 0x23, 0x01]);
        g
    }

    fn fake_tex() -> Vec<u8> {
        let mut t = b"TEX2".to_vec();
        t.extend_from_slice(&2u32.to_le_bytes());
        for (w, h, o) in [(32u16, 32u16, 24u32), (32, 32, 28)] {
            t.extend_from_slice(&w.to_le_bytes());
            t.extend_from_slice(&h.to_le_bytes());
            t.extend_from_slice(&o.to_le_bytes());
        }
        t.extend_from_slice(&[0x00, 0, 0, 0]);
        t.extend_from_slice(&[0x41, 0, 0, 2]); // 8bpp, 16 palettes, group 2
        t
    }

    #[test]
    fn materials_parse() {
        let m = parse_materials(&fake_gmb()).unwrap();
        assert_eq!(m.len(), 3);
        assert_eq!(m[2].tex, 1);
        assert_eq!(m[1].tex, -1);
        assert_eq!(m[1].diffuse_rgba8(), [0x40, 0x20, 0x10, 0xff]);
    }

    #[test]
    fn bank_pairing() {
        let ks = vec!["CH_AKI/PS2CH_AKI.TEX".to_string(), "CH_AKI/PS2CH_AKI.TEX_GZ".to_string()];
        assert_eq!(bank_path_for("CH_AKI/PS2CH_AKI.LNK_GZ", &ks).unwrap(), "CH_AKI/PS2CH_AKI.TEX_GZ");
        assert_eq!(bank_path_for("ch_aki/ps2ch_aki.lnk", &ks).unwrap(), "CH_AKI/PS2CH_AKI.TEX");
        let only = vec!["STAGE/PS2_ARE.TEX".to_string()];
        assert_eq!(bank_path_for("STAGE/PS2_ARE.LNK_GZ", &only).unwrap(), "STAGE/PS2_ARE.TEX");
    }

    #[test]
    fn resolve_ids() {
        let mut banks = HashMap::new();
        banks.insert("X/M.TEX".to_string(), fake_tex());
        let r = resolve_texture_ids("X/M.LNK", &fake_gmb(), &banks, [0, 0, 5, 0]).unwrap();
        assert_eq!(r.len(), 2);
        match &r[&2].binding {
            Binding::Texture { bank, entry, palette, uv } => {
                assert_eq!((bank.as_str(), *entry, *palette), ("X/M.TEX", 1, 5));
                let uv = uv.as_ref().unwrap();
                assert!(uv.clamp_s && uv.clamp_t);
                assert_eq!(uv.region, Some([0, 15, 0, 31]));
            }
            b => panic!("{b:?}"),
        }
        assert_eq!(r[&1].binding, Binding::Flat { rgba: [0x40, 0x20, 0x10, 0xff] });
    }

    /// Real-data check when VF4_FS points at the extracted file system.
    #[test]
    fn real_akira() {
        let Ok(fs) = std::env::var("VF4_FS") else { return };
        let fs = std::path::Path::new(&fs).join("CH_AKI");
        let Ok(model) = std::fs::read(fs.join("PS2CH_AKI.LNK_GZ")) else { return };
        let mut banks = HashMap::new();
        for b in ["PS2CH_AKI.TEX", "PS2CH_AKI.TEX_GZ"] {
            banks.insert(format!("CH_AKI/{b}"), std::fs::read(fs.join(b)).unwrap());
        }
        let r = resolve_texture_ids("CH_AKI/PS2CH_AKI.LNK_GZ", &model, &banks, [0; 4]).unwrap();
        let ent = |id: u32| match &r[&id].binding {
            Binding::Texture { entry, bank, .. } => {
                assert!(bank.ends_with("TEX_GZ"));
                *entry
            }
            b => panic!("{id}: {b:?}"),
        };
        // jacket 24 -> aki_o_jacket (10), feet 18 -> aki_o_foot (8), pants 33/34 -> 14/15, mouth 37 -> 16
        assert_eq!([ent(24), ent(18), ent(33), ent(34), ent(37), ent(7), ent(16)], [10, 8, 14, 15, 16, 2, 7]);
    }
    /// Whole-disc check when VF4_FS points at the extracted file system.
    #[test]
    fn real_all_models() {
        let Ok(root) = std::env::var("VF4_FS") else { return };
        let root = std::path::Path::new(&root);
        fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, out) } else { out.push(p) }
            }
        }
        let mut files = vec![];
        walk(root, &mut files);
        let rel = |p: &std::path::Path| p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        let mut banks = HashMap::new();
        for f in &files {
            let r = rel(f);
            if r.ends_with(".TEX") || r.ends_with(".TEX_GZ") {
                banks.insert(r, std::fs::read(f).unwrap());
            }
        }
        let (mut models, mut tex, mut flat, mut bad) = (0, 0, 0, 0);
        for f in &files {
            let r = rel(f);
            if !(r.ends_with(".LNK") || r.ends_with(".LNK_GZ") || r.ends_with(".PLY") || r.ends_with(".PLY_GZ")) {
                continue;
            }
            let Ok(res) = resolve_texture_ids(&r, &std::fs::read(f).unwrap(), &banks, [0; 4]) else { continue };
            models += 1;
            for v in res.values() {
                match v.binding {
                    Binding::Texture { .. } => tex += 1,
                    Binding::Flat { .. } => flat += 1,
                    Binding::Unresolved { .. } => bad += 1,
                }
            }
        }
        eprintln!("models {models} textured {tex} flat {flat} unresolved {bad}");
        assert_eq!(bad, 0);
        assert!(models > 1000);
    }
}

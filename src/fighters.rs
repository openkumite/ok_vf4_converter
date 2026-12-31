//! Assembled game objects: fighters (body + default costume items on one skeleton) and arenas
//! (stage model + effect overlays), as the game shows them.
//!
//! Costume items come from `ROB_OPTION.DEF` (`ROB_OPTION: CH_AKI { CH_AKI_HAIR_00 ... }`, lines
//! starting with `;` are disabled). Body models carry run-time variant sets (face expressions
//! `t_kao_00`..`03`, eyelashes, hair tails, alternate hands); only the default of each is kept.

use crate::gltf::TexRef;
use crate::model::{Joint, Model, Object};
use std::collections::HashMap;

pub struct Fighter {
    /// character folder code (`VF4FILES/CH_<dir>`)
    pub dir: &'static str,
    pub name: &'static str,
    /// costume model codes (`PS2CH_<code>`), 1P first
    pub costumes: [&'static str; 2],
}

pub const FIGHTERS: [Fighter; 14] = [
    Fighter { dir: "AKI", name: "Akira Yuki", costumes: ["AKI", "AK2"] },
    Fighter { dir: "SAR", name: "Sarah Bryant", costumes: ["SAR", "SA2"] },
    Fighter { dir: "LAU", name: "Lau Chan", costumes: ["LAU", "LA2"] },
    Fighter { dir: "SHN", name: "Shun Di", costumes: ["SH3", "SH4"] },
    Fighter { dir: "JEF", name: "Jeffry McWild", costumes: ["JEF", "JE2"] },
    Fighter { dir: "PAI", name: "Pai Chan", costumes: ["PAI", "PA2"] },
    Fighter { dir: "JAK", name: "Jacky Bryant", costumes: ["JAK", "JA2"] },
    Fighter { dir: "KAG", name: "Kage-Maru", costumes: ["KAG", "KA2"] },
    Fighter { dir: "LIO", name: "Lion Rafale", costumes: ["LIO", "LI2"] },
    Fighter { dir: "WOL", name: "Wolf Hawkfield", costumes: ["WOL", "WO2"] },
    Fighter { dir: "AOI", name: "Aoi Umenokoji", costumes: ["AOI", "AO2"] },
    Fighter { dir: "BOZ", name: "Lei-Fei", costumes: ["BOZ", "BO2"] },
    Fighter { dir: "BLK", name: "Vanessa Lewis", costumes: ["BLK", "BL2"] },
    Fighter { dir: "DUR", name: "Dural", costumes: ["DUR", "DU2"] },
];

/// Evolution's 16: VF4's 14 with Goh Hinogami (`CH_JDK`) and Brad Burns (`CH_MUE`) before Dural.
pub const EVO_FIGHTERS: [Fighter; 16] = [
    Fighter { dir: "AKI", name: "Akira Yuki", costumes: ["AKI", "AK2"] },
    Fighter { dir: "SAR", name: "Sarah Bryant", costumes: ["SAR", "SA2"] },
    Fighter { dir: "LAU", name: "Lau Chan", costumes: ["LAU", "LA2"] },
    Fighter { dir: "SHN", name: "Shun Di", costumes: ["SH3", "SH4"] },
    Fighter { dir: "JEF", name: "Jeffry McWild", costumes: ["JEF", "JE2"] },
    Fighter { dir: "PAI", name: "Pai Chan", costumes: ["PAI", "PA2"] },
    Fighter { dir: "JAK", name: "Jacky Bryant", costumes: ["JAK", "JA2"] },
    Fighter { dir: "KAG", name: "Kage-Maru", costumes: ["KAG", "KA2"] },
    Fighter { dir: "LIO", name: "Lion Rafale", costumes: ["LIO", "LI2"] },
    Fighter { dir: "WOL", name: "Wolf Hawkfield", costumes: ["WOL", "WO2"] },
    Fighter { dir: "AOI", name: "Aoi Umenokoji", costumes: ["AOI", "AO2"] },
    Fighter { dir: "BOZ", name: "Lei-Fei", costumes: ["BOZ", "BO2"] },
    Fighter { dir: "BLK", name: "Vanessa Lewis", costumes: ["BLK", "BL2"] },
    Fighter { dir: "JDK", name: "Goh Hinogami", costumes: ["JDK", "JD2"] },
    Fighter { dir: "MUE", name: "Brad Burns", costumes: ["MUE", "MU2"] },
    Fighter { dir: "DUR", name: "Dural", costumes: ["DUR", "DU2"] },
];

pub fn fighters(v: crate::version::Version) -> &'static [Fighter] {
    match v {
        crate::version::Version::Vf4Usa => &FIGHTERS,
        crate::version::Version::EvoUsa => &EVO_FIGHTERS,
    }
}

/// Default costume items per robot name (`CH_AKI` -> [`CH_AKI_HAIR_00`]) from ROB_OPTION.DEF text.
pub fn rob_options(text: &str) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    let mut cur: Option<String> = None;
    for raw in text.lines() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("ROB_OPTION:") {
            let name = rest.trim().trim_end_matches('{').trim().to_string();
            out.entry(name.clone()).or_default();
            cur = Some(name);
        } else if line.starts_with('}') {
            cur = None;
        } else if line != "{" {
            if let Some(c) = &cur {
                out.get_mut(c).unwrap().push(line.trim_start_matches('{').trim().to_string());
            }
        }
    }
    out
}

/// Evolution's default costume items per robot name (`CH_AKI` -> [`AKI_ATAM_00`]), as `rob_option_load` (0x2bf3f0)
/// takes them for a fighter without a player card: `item_all[char]` +8 / +0xc -> 4 body positions (ATAM, FACE,
/// JOHA, KAHA) of `{s8 kind (< 0: none), ptr item}`; the file number is the item's u16 +0x10 when its +0xc is -1, else +0x14
/// and the file `<costume>_<body position>_<nn>` (`makeOptFname` 0x2be340). Fighters in `fighters(EvoUsa)` order.
pub fn default_items(elf: &[u8], a: &crate::version::Addrs) -> anyhow::Result<HashMap<String, Vec<String>>> {
    Ok(item_lists(elf, a, false)?.0)
}

/// Every item a player can put on per robot name (Quest prizes, the shop: `item_<chr>_add`, `item_all[char]` +4, +0
/// its size: 12-byte entries `{u32 flags (byte 0 the body position; 0xff_ffff an empty slot), ptr 1P item, ptr 2P
/// item}`), sorted, the defaults among them; files as `default_items`' (items without a model file, e.g. JOHA_00, too).
pub fn all_items(elf: &[u8], a: &crate::version::Addrs) -> anyhow::Result<HashMap<String, Vec<String>>> {
    Ok(item_lists(elf, a, true)?.0)
}

/// The rigid items (the record layout with +0xc -1) and the body joint each is drawn on: the record's +8, an index into
/// the joint names (ATAM / FACE j_kubi, JOHA k_mune / STN_MUNE / an arm, KAHA k_kosi / a leg); their models have no
/// skin, their vertices in that joint's own space (PCSX2: Akira with AKI_ATAM_04 and AKI_FACE_03, vf4conv11)
pub fn rigid_items(elf: &[u8], a: &crate::version::Addrs) -> anyhow::Result<HashMap<String, String>> {
    let mut out = item_lists(elf, a, false)?.1;
    out.extend(item_lists(elf, a, true)?.1);
    Ok(out)
}

/// The items whose record names colours (`set_item_color` 0x2b7300): item name -> (body position, record bytes +1, +2,
/// +3; 0xff = none). +1 / +2 pick a colour change for the body (`colchg` position +1, set +2), +3 one for the item's
/// own model (position 4 + body position, `item_colorpos_index`); the defaults have none.
pub fn item_colours(elf: &[u8], a: &crate::version::Addrs) -> anyhow::Result<HashMap<String, (u32, [u8; 3])>> {
    Ok(item_lists(elf, a, true)?.2)
}

/// (items per robot name, the rigid items' joints, the items' colour bytes)
type ItemLists = (HashMap<String, Vec<String>>, HashMap<String, String>, HashMap<String, (u32, [u8; 3])>);

fn item_lists(elf: &[u8], a: &crate::version::Addrs, every: bool) -> anyhow::Result<ItemLists> {
    use anyhow::anyhow;
    let [all, names, pos] = a.items.ok_or_else(|| anyhow!("this release has no item table"))?;
    let at = |va: usize, n: usize| -> anyhow::Result<&[u8]> {
        va.checked_sub(a.base).and_then(|o| elf.get(o..o + n)).ok_or_else(|| anyhow!("va {va:#x} outside the executable"))
    };
    let u32a = |va: usize| -> anyhow::Result<usize> { Ok(u32::from_le_bytes(at(va, 4)?.try_into()?) as usize) };
    let cstr = |va: usize| -> anyhow::Result<String> {
        let s = va.checked_sub(a.base).and_then(|o| elf.get(o..)).ok_or_else(|| anyhow!("va {va:#x} outside the executable"))?;
        Ok(String::from_utf8_lossy(s.split(|&b| b == 0).next().unwrap_or_default()).into_owned())
    };
    let (mut out, mut rigid, mut colours) = (HashMap::new(), HashMap::new(), HashMap::new());
    for c in 0..EVO_FIGHTERS.len() {
        for costume in 0..2 {
            let code = cstr(u32a(names + 4 * (2 * c + costume))?)?;
            // (body position, item record)
            let mut found = vec![];
            if every {
                let add = u32a(all + 16 * c + 4)?;
                for e in 0..u32a(all + 16 * c)? / 12 {
                    let (flags, item) = (u32a(add + 12 * e)?, u32a(add + 12 * e + 4 + 4 * costume)?);
                    if flags != 0xff_ffff && flags & 0xff < 4 && item != 0 {
                        found.push((flags & 0xff, item));
                    }
                }
            } else {
                let list = u32a(all + 16 * c + 8 + 4 * costume)?;
                for p in 0..4 {
                    if list != 0 && (at(list + 8 * p, 1)?[0] as i8) >= 0 {
                        found.push((p, u32a(list + 8 * p + 4)?));
                    }
                }
            }
            let mut items = vec![];
            for (p, item) in found {
                // the record's two layouts: +0xc -1 (rigid: +8 its joint) and the file number at +0x10, or at +0x14
                let is_rigid = u32a(item + 0xc)? == 0xffff_ffff;
                let n = u16::from_le_bytes(at(item + if is_rigid { 0x10 } else { 0x14 }, 2)?.try_into()?);
                let name = format!("{code}_{}_{n:02}", cstr(u32a(pos + 4 * p)?)?);
                let joint = u32a(item + 8)?;
                if is_rigid && joint < a.joint_count {
                    rigid.insert(name.clone(), cstr(u32a(a.joint_names + 4 * joint)?)?);
                }
                let c = at(item + 1, 3)?;
                if c != [0xff; 3] {
                    colours.insert(name.clone(), (p as u32, [c[0], c[1], c[2]]));
                }
                items.push(name);
            }
            if every {
                items.sort();
                items.dedup();
            }
            out.insert(format!("CH_{code}"), items);
        }
    }
    Ok((out, rigid, colours))
}

/// Objects the game swaps or hides at run time, dropped from the assembled fighter:
/// - `t_<name>_0N` variant sets (face expressions `t_kao_*`, eyelashes, hair tails): keep `_00`
/// - `s_te*`: alternate hand shapes (the fist `k_te*` is the default)
/// - `grid*`: authoring helper planes left in a few models
fn is_runtime_variant(name: &str, all: &[String]) -> bool {
    if name.starts_with("s_te") || name.starts_with("grid") {
        return true;
    }
    if let Some((stem, n, _)) = runtime_variant(name) {
        // (Pai's `t_kao_00` stands with `t_kao_01_3`)
        return n != 0 && all.iter().any(|s| runtime_variant(s).is_some_and(|(t, n, _)| t == stem && n == 0));
    }
    false
}

/// Variant index before an optional costume suffix, e.g. Akira's `t_kao_02_1`.
pub fn runtime_variant(name: &str) -> Option<(&str, u8, &str)> {
    if !name.starts_with("t_") { return None; }
    for (i, _) in name.match_indices("_0") {
        let digits = name.get(i + 1..i + 3)?;
        let suffix = name.get(i + 3..)?;
        if digits.bytes().all(|b| b.is_ascii_digit()) && (suffix.is_empty() || suffix.starts_with('_')) {
            return Some((&name[..i], digits.parse().ok()?, suffix));
        }
    }
    None
}

/// Face and eyelash expression sets share the same expression index.
pub fn face_variant(name: &str) -> Option<u8> {
    let (stem, n, _) = runtime_variant(name)?;
    matches!(stem, "t_kao" | "t_matuge").then_some(n)
}

/// Merge several models onto one skeleton. Joints are matched by name (the first model's bind
/// wins), weight-set bone indices are remapped, and each part's texture IDs are offset by
/// `part * 10000` so materials stay distinct.
pub fn merge(parts: Vec<(Model, HashMap<u32, TexRef>)>) -> (Model, HashMap<u32, TexRef>) {
    merge_ex(parts, true)
}

/// `drop_variants`: remove fighter run-time variant objects (see `is_runtime_variant`). Stages keep
/// everything: their `grid*` objects are real scenery.
pub fn merge_ex(parts: Vec<(Model, HashMap<u32, TexRef>)>, drop_variants: bool) -> (Model, HashMap<u32, TexRef>) {
    let mut joints: Vec<Joint> = vec![];
    let mut objects: Vec<Object> = vec![];
    let mut texs = HashMap::new();
    for (k, (m, t)) in parts.into_iter().enumerate() {
        let off = k as u32 * 10_000;
        let map: Vec<u32> = m
            .joints
            .iter()
            .map(|j| match joints.iter().position(|x| x.name == j.name) {
                Some(i) => i as u32,
                None => {
                    joints.push(Joint { name: j.name.clone(), inv_bind: j.inv_bind });
                    (joints.len() - 1) as u32
                }
            })
            .collect();
        let names: Vec<String> = m.objects.iter().map(|o| o.name.clone()).collect();
        for mut o in m.objects {
            if drop_variants && is_runtime_variant(&o.name, &names) {
                continue;
            }
            for ws in &mut o.weight_sets {
                for (b, _) in ws.iter_mut() {
                    if let Some(&nb) = map.get(*b as usize) {
                        *b = nb;
                    }
                }
            }
            for p in &mut o.prims {
                p.texture = p.texture.map(|x| x + off);
            }
            objects.push(o);
        }
        for (id, r) in t {
            texs.insert(id + off, r);
        }
    }
    (Model { objects, joints, ..Default::default() }, texs)
}

/// Arena stage codes (stage model `STAGE/PS2_<code>`, effects `STAGE/EF_<code>*`) with the names the
/// stage-select screen shows. The executable lists the select icons as `sel/_sel_st_bak_<code>`
/// in the same order as the icon labels (new, are, cav, nyc, cas, umi, noh, hbr, sui, yam, djo,
/// rom, ban, gdn); the `new` preview (an Italian palace courtyard) matches the WAV stage model.
/// DUR, TRA and VIP (a library interior) are not on the select screen.
/// Evolution's stages (`STAGE/EVOPS2_ST_<code>`): VF4's codes, the training room in 4 versions and the new ones
/// (names of those not read yet: their codes).
pub const EVO_ARENAS: [(&str, &str, &str); 30] = [
    ("WAV", "Palace", "new"),
    ("ARE", "Arena", "are"),
    ("CAV", "Cave", "cav"),
    ("NYC", "City", "nyc"),
    ("CAS", "Castle", "cas"),
    ("UMI", "Island", "umi"),
    ("NOH", "Shrine", "noh"),
    ("HBR", "Harbor", "hbr"),
    ("SUI", "Aquarium", "sui"),
    ("YAM", "Temple", "yam"),
    ("DJO", "Gymnasium", "djo"),
    ("ROM", "Colosseum", "rom"),
    ("BAN", "Great Wall", "ban"),
    ("GDN", "Garden", "gdn"),
    ("DUR", "Dural's Stage", "dur"),
    ("VIP", "Library", "vip"),
    ("EDT", "EDT", "edt"),
    ("TRA1", "Training Room 1", "tra"),
    ("TRA2", "Training Room 2", "tra"),
    ("TRA3", "Training Room 3", "tra"),
    ("TRA4", "Training Room 4", "tra"),
    ("VF1_01", "VF1 stage 1", "vf1"),
    ("VF1_02", "VF1 stage 2", "vf1"),
    ("VF1_03", "VF1 stage 3", "vf1"),
    ("VF1_04", "VF1 stage 4", "vf1"),
    ("VF1_05", "VF1 stage 5", "vf1"),
    ("VF1_06", "VF1 stage 6", "vf1"),
    ("VF1_07", "VF1 stage 7", "vf1"),
    ("VF1_08", "VF1 stage 8", "vf1"),
    ("VF1_09", "VF1 stage 9", "vf1"),
];

/// A release's stages and the prefix of their model files.
pub fn arenas(v: crate::version::Version) -> (&'static [(&'static str, &'static str, &'static str)], &'static str) {
    match v {
        crate::version::Version::Vf4Usa => (&ARENAS, "PS2_"),
        crate::version::Version::EvoUsa => (&EVO_ARENAS, "EVOPS2_ST_"),
    }
}

pub const ARENAS: [(&str, &str, &str); 17] = [
    ("WAV", "Palace", "new"),
    ("ARE", "Arena", "are"),
    ("CAV", "Cave", "cav"),
    ("NYC", "City", "nyc"),
    ("CAS", "Castle", "cas"),
    ("UMI", "Island", "umi"),
    ("NOH", "Shrine", "noh"),
    ("HBR", "Harbor", "hbr"),
    ("SUI", "Aquarium", "sui"),
    ("YAM", "Temple", "yam"),
    ("DJO", "Gymnasium", "djo"),
    ("ROM", "Colosseum", "rom"),
    ("BAN", "Great Wall", "ban"),
    ("GDN", "Garden", "gdn"),
    ("DUR", "Dural's Stage", "dur"),
    ("TRA", "Training Room", "tra"),
    ("VIP", "Library (not on stage select)", "vip"),
];

/// One colour change of Evolution's `colchg` (the fighter archive's member k, FORMATS.md) with its keys translated to
/// texture ids (`bank_ids`): the texture `key` takes texture `swap`'s pixels (none: -1), then `lum` / `sat` in percent
/// and `hue` in degrees, and its materials the diffuse `colour` (`bind_texture_mater_list2` 0x1d8ff0: bytes @0x11..13
/// when byte @0x14 > 0; ambient half of it, specular @0x15..17).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColourChange {
    pub key: i16,
    pub swap: i16,
    pub lum: i32,
    pub sat: i32,
    pub hue: i16,
    pub colour: Option<[u8; 3]>,
}

/// The colour changes a fighter without a player card wears (colour code 0). `set_rob_color` 0x2b7540: a 0 nibble
/// changes nothing except Brad's (id 15) costume 0 position 0 -> set 0x1a and Vanessa's (12) costume 0 position 1 ->
/// set 0x22; set s, position p is `colchg` entry `p x sets + s - 1` (`rob_color_set_binary` 0x2b6da0), a list of
/// 24-byte records `{u32 key, i32 lum, i32 sat, s16 hue, u16 swap (0xffff none), u32, u32}` ending at key -2.
/// `rob_color_request` 0x2b7c20 turns key and swap into texture ids through the archive's member j (`J_<c>.BIN`:
/// u32 offsets of 5 tables of 32-byte `{s16 texture id, name}`; these records use table 0) and drops a record whose
/// key has none.
pub fn default_colours(dir: &str, costume: usize, colchg: &[u8], j: &[u8]) -> anyhow::Result<Vec<ColourChange>> {
    match (dir, costume) {
        ("MUE", 0) => colour_set(colchg, j, 0, 0x1a - 1),
        ("BLK", 0) => colour_set(colchg, j, 1, 0x22 - 1),
        _ => Ok(vec![]),
    }
}

/// `colchg`'s colour change at `position` (0..3 the body's, 4..7 the items') and `set` (0-based): entry `position x
/// sets + set` (`rob_color_set_binary` 0x2b6da0's list[set][position]), its keys made texture ids (`default_colours`).
pub fn colour_set(colchg: &[u8], j: &[u8], position: usize, set: usize) -> anyhow::Result<Vec<ColourChange>> {
    use anyhow::anyhow;
    let rd = |d: &'_ [u8], o: usize, n: usize| -> anyhow::Result<Vec<u8>> {
        d.get(o..o + n).map(<[u8]>::to_vec).ok_or_else(|| anyhow!("{o:#x} outside the {} bytes", d.len()))
    };
    let u32a = |d: &[u8], o: usize| -> anyhow::Result<u32> { Ok(u32::from_le_bytes(rd(d, o, 4)?.try_into().map_err(|_| anyhow!("u32"))?)) };
    let i16a = |d: &[u8], o: usize| -> anyhow::Result<i16> { Ok(i16::from_le_bytes(rd(d, o, 2)?.try_into().map_err(|_| anyhow!("i16"))?)) };
    let tex_id = |key: usize| -> anyhow::Result<i16> { i16a(j, u32a(j, 0)? as usize + 32 * key) };
    let sets = u32a(colchg, 0)? as usize / 8;
    anyhow::ensure!(set < sets, "colchg: set {set:#x} of {sets}");
    let mut p = (u32a(colchg, 4 + 4 * (position * sets + set))? & !3) as usize;
    let mut out = vec![];
    while u32a(colchg, p)? != 0xffff_fffe {
        let key = tex_id(u32a(colchg, p)? as usize)?;
        let swap = match i16a(colchg, p + 14)? {
            -1 => -1,
            s => tex_id(s as u16 as usize)?,
        };
        if key != -1 {
            let c = rd(colchg, p + 0x11, 4)?;
            out.push(ColourChange {
                key,
                swap,
                lum: u32a(colchg, p + 4)? as i32,
                sat: u32a(colchg, p + 8)? as i32,
                hue: i16a(colchg, p + 12)?,
                colour: (c[3] > 0).then(|| [c[0], c[1], c[2]]),
            });
        }
        p += 24;
    }
    Ok(out)
}

/// Evolution's texture ids of a TEX2 bank's entries (count bit 31 set: after the pixels a name table, then one s16 id
/// per entry ending the bank, -1 = none; `make_texture_list2` 0x1d8690 via `get_tex_name_addr`); None without them.
pub fn bank_ids(tex: &[u8]) -> Option<Vec<i16>> {
    let count = u32::from_le_bytes(tex.get(4..8)?.try_into().ok()?);
    let n = (count & 0x7fff_ffff) as usize;
    if count & 0x8000_0000 == 0 {
        return None;
    }
    let ids = tex.get(tex.len().checked_sub(2 * n)?..)?;
    Some(ids.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect())
}

/// `change_pixel_color` 0x1d9e30 -> `tune_texel_hls` 0x2ae290 on RGBA8 texels (alpha kept), in the EE's float
/// arithmetic (`ee`): luma Y (0.299, 0.587, 0.114), chroma (R - Y, B - Y) as a length and an angle (`dkAtan2`);
/// Y += lum / 100, length x (1 + sat / 100), angle += hue; back to R, B (`dkSin` / `dkCos`) and G, each clamped to
/// 0..1, x 255 truncated.
pub fn tune_texel_hls(rgba: &mut [u8], c: &ColourChange) {
    use ee::{add, mul, sub};
    let f = f32::from_bits;
    let (lum, sat) = (c.lum as f32 / 100.0, c.sat as f32 / 100.0);
    let hue = (((c.hue as i32) << 15) / 180) as i16;
    let unit = |v: f32| if v <= 1.0 { v.max(0.0) } else { 1.0 };
    for p in rgba.chunks_exact_mut(4) {
        let [r, g, b] = [p[0], p[1], p[2]].map(|v| mul(v as f32, f(0x3b80_8081)));
        let y = add(add(mul(f(0x3e99_1687), r), mul(f(0x3f16_45a2), g)), mul(f(0x3de9_78d5), b));
        let (cr, cb) = (sub(r, y), sub(b, y));
        let len = mul(add(mul(cr, cr), mul(cb, cb)).sqrt(), add(1.0, sat));
        let l = add(y, lum);
        let (sin, cos) = ee::sincos(ee::atan2(cr, cb).wrapping_add(hue));
        let r = unit(add(l, mul(len, sin)));
        let b = unit(add(l, mul(len, cos)));
        let g = unit(sub(sub(mul(f(0x3fda_21da), l), mul(f(0x3f02_60f6), r)), mul(f(0x3e47_a28c), b)));
        p[0] = mul(r, 255.0) as u8;
        p[1] = mul(g, 255.0) as u8;
        p[2] = mul(b, 255.0) as u8;
    }
}

/// The PS2's float arithmetic as PCSX2 runs it (the idea of OpenKumite's Tekken 4 `t4ee`): the EE's FPU and VU0
/// round products and sums toward zero; the FPU's sums first cut the smaller operand to one bit below the larger's
/// last; division and square roots to nearest.
mod ee {
    /// `s` (+ its error `e`) rounded toward zero.
    fn chop(s: f64, e: f64) -> f32 {
        let y = s as f32;
        let over = if f64::from(y) == s { e != 0.0 && (e < 0.0) == (s > 0.0) } else { f64::from(y).abs() > s.abs() };
        if over { f32::from_bits(y.to_bits() - 1) } else { y }
    }

    pub fn mul(a: f32, b: f32) -> f32 {
        chop(f64::from(a) * f64::from(b), 0.0)
    }

    /// VU0's sum.
    fn vadd(a: f32, b: f32) -> f32 {
        let (a, b) = (f64::from(a), f64::from(b));
        let s = a + b;
        let v = s - a;
        chop(s, (a - (s - v)) + (b - v))
    }

    /// The FPU's sum (add.s; adda / madd / msub after their product).
    pub fn add(a: f32, b: f32) -> f32 {
        let e = |v: f32| (v.to_bits() >> 23 & 0xff) as i32;
        let cut = |v: f32, d: i32| f32::from_bits(v.to_bits() & if d >= 25 { 0x8000_0000 } else { u32::MAX << (d - 1) });
        match e(a) - e(b) {
            d if d > 0 => vadd(a, cut(b, d)),
            d if d < 0 => vadd(cut(a, -d), b),
            _ => vadd(a, b),
        }
    }

    pub fn sub(a: f32, b: f32) -> f32 {
        add(a, -b)
    }

    /// `dkAtan2` 0x222cd0: the angle of (x, y) in 0x10000ths of a turn, a rational arctangent of the smaller over the
    /// larger coordinate put in its octant (constants 0x43ddc0: pi, pi / 2, 65536 / 2pi), `cvt.w.s` truncated.
    pub fn atan2(y: f32, x: f32) -> i16 {
        let f = f32::from_bits;
        let (pi, half) = (f(0x4049_0fdb), f(0x3fc9_0fdb));
        let poly = |t: f32| {
            let t2 = mul(t, t);
            let num = add(f(0x41a4_1662), mul(t2, add(f(0x41b7_8489), mul(t2, add(f(0x40b7_6488), mul(f(0x3e32_99f2), t2))))));
            let den = add(f(0x41a4_1662), mul(t2, add(f(0x41ee_36a6), mul(t2, add(f(0x4138_df3c), t2)))));
            mul(t, num) / den
        };
        let a = if x >= y {
            if x >= -y {
                if x == 0.0 { half } else { poly(y / x) }
            } else if y == 0.0 {
                -half
            } else {
                sub(-half, poly(x / y))
            }
        } else if x >= -y {
            if y == 0.0 { half } else { sub(half, poly(x / y)) }
        } else if y > 0.0 {
            add(pi, poly(y / x))
        } else {
            add(-pi, poly(y / x))
        };
        mul(a, f(0x4622_f983)) as i32 as i16
    }

    /// `dkSin` / `dkCos` (`nlSin` 0x1c86b0, `nlCos`): the angle x 2pi / 0x10000, then VU0's `ElMath_vu0_sincos`
    /// (micro 0x88 -> 0x0): the Taylor series to x^17 / x^16 from the table `ElMath_FVtbl` 0x59c080 (VU0 qword 0xe0),
    /// summed in the accumulator from (x, 1) in this order.
    pub fn sincos(a: i16) -> (f32, f32) {
        const C: [[u32; 2]; 8] = [
            [0xbe2a_aaab, 0xbf00_0000],
            [0x3c08_8889, 0x3d2a_aaab],
            [0xb950_0d01, 0xbab6_0b61],
            [0x3638_ef1d, 0x37d0_0d01],
            [0xb2d7_322b, 0xb493_f27e],
            [0x2f30_9231, 0x310f_76c7],
            [0xab57_3fa0, 0xad49_cba6],
            [0x274a_963c, 0x2957_3fa0],
        ];
        let x = mul(a as f32, f32::from_bits(0x38c9_0fdb));
        let (x2, x4) = (mul(x, x), mul(mul(x, x), mul(x, x)));
        let x8 = mul(x4, x4);
        // the powers by lane (sin, cos): v4 (x, 1), v5 (x^3, x^2), v8 = v4 x^4, v9 = v5 x^4, then each x^8 again
        let lane = |v: [f32; 2], k: f32| [mul(v[0], k), mul(v[1], k)];
        let v4 = [x, 1.0];
        let v5 = lane(v4, x2);
        let v8 = lane(v4, x4);
        let v9 = lane(v5, x4);
        let v4b = lane(v4, x8);
        let v5b = lane(v5, x8);
        let v8b = lane(v8, x8);
        let v9b = lane(v9, x8);
        let v4c = lane(v4b, x8);
        let mut acc = v4;
        for (v, c) in [v5, v8, v9, v4b, v5b, v8b, v9b, v4c].iter().zip(C) {
            for k in 0..2 {
                acc[k] = vadd(acc[k], mul(v[k], f32::from_bits(c[k])));
            }
        }
        (acc[0], acc[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hls_zero_keeps_colours() {
        let mut px = [178, 143, 108, 128, 0, 0, 0, 255, 255, 255, 255, 0];
        tune_texel_hls(&mut px, &ColourChange { key: 0, swap: -1, lum: 0, sat: 0, hue: 0, colour: None });
        for (a, b) in px.iter().zip([178, 143, 108, 128, 0, 0, 0, 255, 255, 255, 255, 0]) {
            assert!((*a as i32 - b).abs() <= 1, "{px:?}");
        }
        // Y + 0.6, chroma kept: a dark grey becomes a light one
        let mut px = [40, 40, 40, 128];
        tune_texel_hls(&mut px, &ColourChange { key: 0, swap: -1, lum: 60, sat: 0, hue: 0, colour: None });
        assert!(px[..3].iter().all(|&v| (192..=193).contains(&v)) && px[3] == 128, "{px:?}");
    }

    #[test]
    fn hls_as_the_ps2() {
        // Brad's pants CLUT (MUE bank entry 9, colours 0, 3, 6) with his lum +60, as found in PCSX2's GS memory (state
        // 17; all 256 colours equal there, std floats were 1 off on 12)
        let mut px = [25, 24, 22, 255, 24, 23, 22, 255, 27, 26, 25, 255];
        tune_texel_hls(&mut px, &ColourChange { key: 0, swap: -1, lum: 60, sat: 0, hue: 0, colour: None });
        assert_eq!(px, [178, 176, 175, 255, 176, 175, 175, 255, 179, 178, 178, 255]);
    }

    #[test]
    fn runtime_variants_keep_defaults() {
        let all: Vec<String> = ["t_kao_00", "t_kao_01", "t_kao_00_1", "t_kao_02_1", "t_matuge_00", "t_matuge_03", "t_osage_l_00", "t_osage_l_03", "t_kao_03_3", "t_tail", "k_te_r", "s_te_r", "grid1_2", "o_body"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let dropped: Vec<&str> = all.iter().filter(|n| is_runtime_variant(n, &all)).map(|s| s.as_str()).collect();
        assert_eq!(dropped, vec!["t_kao_01", "t_kao_02_1", "t_matuge_03", "t_osage_l_03", "t_kao_03_3", "s_te_r", "grid1_2"]);
    }

    #[test]
    fn rob_options_skip_comments() {
        let text = "ROB_OPTION: CH_AKI\n{\n\t; envelope\n\tCH_AKI_HAIR_00\n;\tCH_AKI_HAIR_01\n}\nROB_OPTION: CH_SAR\n{\n}\n";
        let o = rob_options(text);
        assert_eq!(o["CH_AKI"], vec!["CH_AKI_HAIR_00"]);
        assert!(o["CH_SAR"].is_empty());
    }
}

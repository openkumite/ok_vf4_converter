//! Per-character gameplay data of Virtua Fighter 4 (PS2, SLUS-20323).
//!
//! Decodes:
//! - `MOTDAT_MASK_<CHAR>.BIN` motion name tables (u32 count + NUL-terminated names).
//! - `MOTHEAD_<CHAR>.BIN` per-motion gameplay headers (attack windows, damage, hit level,
//!   throw links, frame-triggered events, branch tables). Layout recovered from the
//!   relocator at ELF 0x184580 and the event dispatchers at 0x18f354 (setup list, jump
//!   table 0x390858) and 0x190328 (frame timeline, jump table 0x3908f0).
//! - `CTRL_<CHAR>.BIN` / `CTTR_<CHAR>.BIN` CPU controller bytecode (relocator 0x197eb8,
//!   size table 0x516060, interpreter 0x19b268 with handler table 0x390b58).
//! - `SMOOTH_<CHAR>.BIN` arrays of 4x4 float matrices.
//! - `TRAINING/CMTR_<CHR>.DEMO` command-training demo input sequences and
//!   `TRAINING/CHECKCOMMAND_<CHR>.BIN` command check tables.
//! - The English training-mode command lists embedded in the executable
//!   (pointer table at VA 0x3e2ad0, one list per character id).
//!
//! Every parse function returns a `serde_json::Value`. Field names prefixed with `u`,
//! `i` or `f` plus a byte offset are undecoded; see NOTES.md for what is verified.

use crate::util::{cstr, f32le, u16le, u32le};
use anyhow::{Result, bail};
use serde_json::{Map, Value, json};

/// Character ids used by the engine (order of the per-character tables in the ELF,
/// e.g. the cttr_*.bin pointers at VA 0x39dd38 and the command lists at VA 0x3e2ad0).
pub const CHAR_IDS: [&str; 17] = [
    "Akira", "Sarah", "Lau", "Shun", "Jeffry", "Pai", "Jacky", "Kage", "Lion", "Wolf", "Aoi", "Lei-Fei", "Vanessa",
    "Dural", "Ayu", "Test", "Sample",
];

/// Motion bank table of the ELF (file 0x416450, VA 0x515450, 16 bytes per entry:
/// mask name ptr, smooth name ptr, mothead name ptr, u16 first global id, u16 end id).
/// Global motion id `g` of a bank maps to name index `g - first`.
pub struct MotionBank {
    pub key: &'static str,
    pub smooth: Option<&'static str>,
    pub first: u32,
    #[allow(dead_code)] // exclusive end id, kept for documentation of the ELF table
    pub end: u32,
}

/// The banks of a release (Evolution: [`EVO_MOTION_BANKS`]).
pub fn motion_banks(v: crate::version::Version) -> &'static [MotionBank] {
    match v {
        crate::version::Version::Vf4Usa => &MOTION_BANKS,
        crate::version::Version::EvoUsa => &EVO_MOTION_BANKS,
    }
}

/// Evolution's motion bank table (SLUS_206.16 VA 0x56b660, 20 bytes per entry: motmrg name ptr, mask name ptr,
/// smooth name ptr, mothead name ptr, u16 first global id, u16 end id); keys are the MOTMRG codes, whose members
/// `crate::mrg` names `MOTDAT_MASK_<key>.BIN`, `MOTHEAD_<key>.BIN`, `SMOOTH_<key>.BIN`. No TEST bank; Goh (JDK)
/// and Brad (MUE) added before Dural.
pub const EVO_MOTION_BANKS: [MotionBank; 20] = [
    MotionBank { key: "CMN", smooth: None, first: 0x1, end: 0x404 },
    MotionBank { key: "AKI", smooth: Some("AKI"), first: 0x404, end: 0x546 },
    MotionBank { key: "AOI", smooth: Some("AOI"), first: 0x546, end: 0x6f7 },
    MotionBank { key: "JAK", smooth: Some("JAK"), first: 0x6f7, end: 0x82c },
    MotionBank { key: "JEF", smooth: Some("JEF"), first: 0x82c, end: 0x9a8 },
    MotionBank { key: "KAG", smooth: Some("KAG"), first: 0x9a8, end: 0xaef },
    MotionBank { key: "LAU", smooth: Some("LAU"), first: 0xaef, end: 0xc18 },
    MotionBank { key: "LIO", smooth: Some("LIO"), first: 0xc18, end: 0xd49 },
    MotionBank { key: "PAI", smooth: Some("PAI"), first: 0xd49, end: 0xee1 },
    MotionBank { key: "SAR", smooth: Some("SAR"), first: 0xee1, end: 0x1016 },
    MotionBank { key: "SHN", smooth: Some("SHN"), first: 0x1016, end: 0x11b5 },
    MotionBank { key: "WLF", smooth: Some("WLF"), first: 0x11b5, end: 0x1353 },
    MotionBank { key: "LEI", smooth: Some("LEI"), first: 0x1353, end: 0x14c3 },
    MotionBank { key: "VAN", smooth: Some("VAN"), first: 0x14c3, end: 0x1682 },
    MotionBank { key: "JDK", smooth: Some("JDK"), first: 0x1682, end: 0x17c6 },
    MotionBank { key: "MUE", smooth: Some("MUE"), first: 0x17c6, end: 0x1890 },
    MotionBank { key: "DUR", smooth: Some("DUR"), first: 0x1890, end: 0x1944 },
    MotionBank { key: "ADV1", smooth: None, first: 0x1944, end: 0x1998 },
    MotionBank { key: "ADV2", smooth: None, first: 0x1998, end: 0x19bf },
    MotionBank { key: "ADV3", smooth: None, first: 0x19bf, end: 0x19c0 },
];

pub const MOTION_BANKS: [MotionBank; 19] = [
    MotionBank { key: "COMMON", smooth: None, first: 0x1, end: 0x395 },
    MotionBank { key: "AKIRA", smooth: Some("AKIRA"), first: 0x395, end: 0x49b },
    MotionBank { key: "AOI", smooth: Some("AOI"), first: 0x49b, end: 0x5f8 },
    MotionBank { key: "JACKY", smooth: Some("JAC"), first: 0x5f8, end: 0x6d9 },
    MotionBank { key: "JEFFRY", smooth: Some("JEF"), first: 0x6d9, end: 0x808 },
    MotionBank { key: "KAGE", smooth: Some("KAGE"), first: 0x808, end: 0x91f },
    MotionBank { key: "LAU", smooth: Some("LAU"), first: 0x91f, end: 0x9f4 },
    MotionBank { key: "LION", smooth: Some("LION"), first: 0x9f4, end: 0xaf8 },
    MotionBank { key: "PAI", smooth: Some("PAI"), first: 0xaf8, end: 0xc44 },
    MotionBank { key: "SARAH", smooth: Some("SARAH"), first: 0xc44, end: 0xd36 },
    MotionBank { key: "SHUN", smooth: Some("SHUN"), first: 0xd36, end: 0xea6 },
    MotionBank { key: "WOLF", smooth: Some("WOLF"), first: 0xea6, end: 0xff1 },
    MotionBank { key: "BOZ", smooth: Some("BOZ"), first: 0xff1, end: 0x110f },
    MotionBank { key: "AYU", smooth: Some("BLK"), first: 0x110f, end: 0x131d },
    MotionBank { key: "TEST", smooth: None, first: 0x131d, end: 0x138b },
    MotionBank { key: "DURAL", smooth: Some("DURAL"), first: 0x138b, end: 0x1431 },
    MotionBank { key: "ADV1", smooth: None, first: 0x1431, end: 0x146a },
    MotionBank { key: "ADV2", smooth: None, first: 0x146a, end: 0x14d1 },
    MotionBank { key: "ADV3", smooth: None, first: 0x14d1, end: 0x1524 },
];

/// First global motion id of a MOTHEAD/MOTDAT_MASK bank (`AKIRA`, `COMMON`, ...).
#[allow(dead_code)] // lookup helper kept for API completeness
pub fn bank_first_id(key: &str) -> Option<u32> {
    MOTION_BANKS.iter().find(|b| b.key.eq_ignore_ascii_case(key)).map(|b| b.first)
}

impl MotionBank {
    /// Global id of name index 0. COMMON's name list starts with an uncounted "NULL" entry, so its
    /// name index equals the global id (checked against id constants in the hit code, e.g. 0x208 =
    /// VFX_TD_NORMAL); the other banks start at `first`. MOTHEAD tables start at `first` (COMMON's
    /// entry 0 is id 1), so MOTHEAD parsing skips the leading NULL name.
    pub fn id_base(&self) -> u32 {
        if self.first == 1 { 0 } else { self.first }
    }
}

fn rd_u8(d: &[u8], o: usize) -> Result<u8> {
    d.get(o).copied().ok_or_else(|| anyhow::anyhow!("read past end at {o:#x}"))
}
fn rd_u16(d: &[u8], o: usize) -> Result<u16> {
    if o + 2 > d.len() {
        bail!("read past end at {o:#x}");
    }
    Ok(u16le(d, o))
}
fn rd_u32(d: &[u8], o: usize) -> Result<u32> {
    if o + 4 > d.len() {
        bail!("read past end at {o:#x}");
    }
    Ok(u32le(d, o))
}
fn fnum(v: f32) -> Value {
    if v.is_finite() { json!((v as f64 * 1e6).round() / 1e6) } else { Value::Null }
}

// ---------------------------------------------------------------------------------
// Motion names
// ---------------------------------------------------------------------------------

/// `MOTDAT_MASK_<CHAR>.BIN`: u32 count followed by NUL-terminated names.
/// COMMON/CMN additionally has an uncounted leading `NULL` name, retained
/// here because its name indices are the global motion IDs.
pub fn parse_motion_names(mask: &[u8]) -> Result<Vec<String>> {
    let n = rd_u32(mask, 0)? as usize;
    if n > 100_000 {
        bail!("implausible motion count {n}");
    }
    let mut o = 4;
    let count = n + usize::from(n != 0 && mask.get(4..9) == Some(b"NULL\0"));
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let end = mask
            .get(o..)
            .and_then(|tail| tail.iter().position(|b| *b == 0))
            .ok_or_else(|| anyhow::anyhow!("motion name table truncated"))?;
        let s = String::from_utf8_lossy(&mask[o..o + end]).into_owned();
        o += end + 1;
        out.push(s);
    }
    Ok(out)
}

/// Global motion id to name lookup built from all loaded banks.
#[derive(Default)]
pub struct GlobalMotionNames {
    banks: Vec<(u32, Vec<String>)>,
}

impl GlobalMotionNames {
    pub fn new() -> Self {
        Self::default()
    }
    /// Register a bank (`first` = first global id, see `MOTION_BANKS`).
    pub fn add(&mut self, first: u32, names: Vec<String>) {
        self.banks.push((first, names));
    }
    pub fn get(&self, id: u32) -> Option<&str> {
        for (first, names) in &self.banks {
            if id >= *first && ((id - first) as usize) < names.len() {
                return Some(names[(id - first) as usize].as_str());
            }
        }
        None
    }
    /// JSON reference `{id, name?}` for a global motion id.
    pub fn ref_json(&self, id: u32) -> Value {
        match self.get(id) {
            Some(n) => json!({"id": id, "name": n}),
            None => json!({"id": id}),
        }
    }
}

// ---------------------------------------------------------------------------------
// MOTHEAD
// ---------------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum F {
    U8,
    I8,
    U16,
    I16,
    U32,
    X32,
    F32,
    Motion16,
    Motion32,
}

type Layout = (&'static str, usize, &'static [(&'static str, usize, F)]);

/// Setup-list ("list A") record types: name, size, fields. Sizes are the minimum
/// spacing observed in all 19 MOTHEAD files and agree with the highest offset read by
/// the handler (jump table VA 0x390858). Player-struct targets are listed in NOTES.md.
/// Evolution (`smd_tbl` 0x3e8800) inserts `smd_sabaki` at 30, so VF4's 30.. are its 31..
fn setup_layout(t: u32, evo: bool) -> Layout {
    use F::*;
    match (t, evo) {
        // smd_kind4 writes all 32 bits to F+0x2c. Keep the old low-word
        // field for existing consumers, alongside the complete flag word.
        (26, true) => ("state_flags_c", 4, &[("flags", 0, X32), ("u16_0", 0, U16)]),
        // smd_next (0x1ffb60): a 32-bit request followed by the rotation
        // counter limit, alternate motion and signed increment. It is not
        // three 16-bit motion ids (which discarded the request flags).
        (0, true) => (
            "next_motion",
            10,
            &[("next", 0, X32), ("limit", 4, U16), ("alternate", 6, Motion16), ("increment", 8, I16)],
        ),
        // read by `rcc_sabaki_check` 0x1f7030 (docs/charlogic.md 2.1.2): the attack classes it catches, the catcher's
        // motion (a type 6 one: a throw) or else the attacker's, by the attack's side, and the catcher's follow request
        (30, true) => (
            "sabaki",
            12,
            &[
                ("mask", 0, X32),
                ("motion_a", 4, Motion16),
                ("motion_b", 6, Motion16),
                ("side", 8, U16),
                ("follow", 10, Motion16),
            ],
        ),
        // `smd_ringout` 0x1ff2e0: F+0x21c = the direction scaled to f32_0, F+0x220 = f32_4 x the global 0x738470
        (31, true) => ("ringout", 8, &[("f32_0", 0, F32), ("f32_4", 4, F32)]),
        (32, true) => ("kao_muke", 2, &[("u8_0", 0, U8)]),
        (33, true) => ("smooth", 2, &[("x16_0", 0, U16)]),
        (34, true) => ("ride_on", 4, &[("f32_0", 0, F32)]),
        // smd_attack_sound retains this list for snd_req_rob_act. These
        // are contact-triggered records, not frame-timed sounds.
        (35, true) => ("attack_sound", 12, &[("sound_kind", 0, I8), ("sound_id", 4, U32), ("result_mask", 8, X32)]),
        // `smd_kabe_damage` 0x1ff200: F+0x300 / 0x302
        (36, true) => ("kabe_damage", 4, &[("i16_0", 0, I16), ("i16_2", 2, I16)]),
        (38, true) => ("mc_kind", 2, &[("u16_0", 0, U16)]),
        (39, true) => ("rot_num", 2, &[("u8_0", 0, I8)]),
        (37, true) => ("evo_no_data", 0, &[]),
        // smd_resist itself is empty, but rcc_resist_check (0x1f6de0)
        // reads this record on contact. Treating it as empty discarded
        // Wolf's hit resistance and the attacker's temporary slowdown.
        (40, true) => (
            "resist",
            16,
            &[
                ("mask", 0, X32),
                ("damage_floor", 4, I8),
                ("damage_limit", 5, I8),
                ("damage_percent", 6, I8),
                ("reject_knockdown", 7, I8),
                ("slow_frames", 8, I8),
                ("slow_rate", 12, F32),
            ],
        ),
        (t, _) => match t {
            0 => ("next_motion", 6, &[("motion_a", 0, Motion16), ("motion_b", 2, Motion16), ("motion_c", 4, Motion16)]),
            1 => ("attack_window", 6, &[("hit_start", 0, U16), ("hit_end", 2, U16), ("recovery_end", 4, I16)]),
            2 => (
                "move_params",
                24,
                &[
                    ("u8_0", 0, U8),
                    ("u16_2", 2, U16),
                    ("u16_4", 4, U16),
                    ("u16_6", 6, U16),
                    ("f32_8", 8, F32),
                    ("f32_12", 12, F32),
                    ("f32_16", 16, F32),
                    ("f32_20", 20, F32),
                ],
            ),
            3 => (
                "attack",
                16,
                &[
                    ("attr", 0, U8),
                    ("reaction", 1, U8),
                    ("hit_level", 2, U8),
                    ("u8_3", 3, U8),
                    ("u8_4", 4, U8),
                    ("u8_5", 5, U8),
                    ("damage", 6, I16),
                    ("u16_8", 8, U16),
                    ("angle", 10, I16),
                    ("flags", 12, X32),
                ],
            ),
            4 => (
                "frame_windows",
                36,
                &[
                    ("u16_0", 0, U16),
                    ("u16_2", 2, U16),
                    ("u16_4", 4, U16),
                    ("u16_6", 6, U16),
                    ("f32_8", 8, F32),
                    ("f32_12", 12, F32),
                    ("w16", 16, I16),
                    ("w18", 18, I16),
                    ("w20", 20, I16),
                    ("w22", 22, I16),
                    ("w24", 24, I16),
                    ("w26", 26, I16),
                    ("w28", 28, I16),
                    ("w30", 30, I16),
                    ("w32", 32, I16),
                ],
            ),
            5 => ("nop5", 8, &[("x32_0", 0, X32), ("x32_4", 4, X32)]),
            6 => (
                "throw",
                14,
                &[
                    ("victim_motion", 0, Motion16),
                    ("damage", 2, I16),
                    ("u16_4", 4, U16),
                    ("i16_6", 6, I16),
                    ("u16_8", 8, U16),
                    ("u16_10", 10, U16),
                    ("i16_12", 12, I16),
                ],
            ),
            7 => ("thrown", 8, &[("u16_0", 0, U16), ("x16_2", 2, U16), ("u16_4", 4, U16), ("u16_6", 6, U16)]),
            // smd_target (Evolution 0x1ff720): airtime, opponent-relative
            // landing offset and gravity adjustment, not a ground push.
            8 => ("jump_target", 16, &[("u16_0", 0, U16), ("f32_4", 4, F32), ("f32_8", 8, F32), ("f32_12", 12, F32)]),
            9 => ("a9", 8, &[("u16_0", 0, U16), ("u16_2", 2, U16), ("f32_4", 4, F32)]),
            10 => ("link", 12, &[("u32_0", 0, U32), ("u32_4", 4, U32), ("motion", 8, Motion32)]),
            11 => (
                "damage_by_distance",
                16,
                &[
                    ("damage_a", 0, U8),
                    ("u8_1", 1, U8),
                    ("damage_b", 2, U8),
                    ("u8_3", 3, U8),
                    ("dist_a", 4, F32),
                    ("dist_b", 8, F32),
                    ("dist_c", 12, F32),
                ],
            ),
            12 => (
                "a12",
                12,
                &[
                    ("u16_0", 0, U16),
                    ("u16_2", 2, U16),
                    ("u16_4", 4, U16),
                    ("u16_6", 6, U16),
                    ("u8_8", 8, U8),
                    ("u16_10", 10, U16),
                ],
            ),
            13 => ("attack_flags", 8, &[("flags_a", 0, X32), ("flags_b", 4, X32)]),
            14 => ("flags14", 4, &[("flags", 0, X32)]),
            15 => ("a15", 2, &[("u16_0", 0, U16)]),
            16 => ("a16", 8, &[("u8_0", 0, U8), ("u16_2", 2, U16), ("u8_4", 4, U8), ("u16_6", 6, U16)]),
            17 => ("a17", 8, &[("x32_0", 0, X32), ("u16_4", 4, U16)]),
            19 => ("a19", 16, &[]),
            20 => ("a20", 48, &[]),
            21 => ("a21", 8, &[("f32_0", 0, F32), ("u16_4", 4, U16)]),
            22 => ("a22", 2, &[("u16_0", 0, U16)]),
            23 => ("a23", 2, &[("u16_0", 0, U16)]),
            24 => ("state_flags_a", 4, &[("flags", 0, X32)]),
            25 => ("state_flags_b", 4, &[("flags", 0, X32)]),
            26 => ("a26", 2, &[("u16_0", 0, U16)]),
            27 => ("a27", 4, &[("u16_0", 0, U16), ("u16_2", 2, U16)]),
            28 => ("a28", 2, &[]),
            29 => ("a29", 12, &[]),
            30 => ("a30", 8, &[("f32_0", 0, F32), ("f32_4", 4, F32)]),
            31 => ("a31", 2, &[("u8_0", 0, U8)]),
            32 => ("a32", 2, &[("x16_0", 0, U16)]),
            33 => ("a33", 4, &[("f32_0", 0, F32)]),
            34 => ("a34", 12, &[]),
            35 => ("a35", 4, &[("u16_0", 0, U16), ("u16_2", 2, U16)]),
            _ => ("unknown", 4, &[]),
        },
    }
}

/// Frame timeline ("list B") record types. Every record starts with i16 `frame`; the
/// handler fires once when the motion's current frame reaches it (loop at 0x1903a8).
fn timeline_layout(t: u32, evo: bool) -> Layout {
    use F::*;
    match (t, evo) {
        // Evolution's `pp_set_mk2` .. `pp_clr_mk4` (pp_tbl 0x3e88b0): set / clear bit `bit` of F+0x24 / 0x28 / 0x2c
        // (F+0x24 bit 23 = the sabaki window, docs/charlogic.md 2.1.2)
        // pp_turn (0x1fe560) accumulates a signed F+0x2e4 angle and
        // enables motion flag 0x100; it is not an unidentified byte field.
        (3, true) => ("turn", 4, &[("value", 2, I16)]),
        // pp_revise controls automatic facing (F+0x33); mode zero locks
        // the current heading, rather than describing an unknown state.
        (10, true) => ("revise", 4, &[("mode", 2, I16)]),
        (25, true) => ("set_bit_24", 4, &[("bit", 2, U16)]),
        (26, true) => ("clear_bit_24", 4, &[("bit", 2, U16)]),
        (27, true) => ("set_bit_28", 4, &[("bit", 2, U16)]),
        (28, true) => ("clear_bit_28", 4, &[("bit", 2, U16)]),
        (29, true) => ("set_bit_2c", 4, &[("bit", 2, U16)]),
        (30, true) => ("clear_bit_2c", 4, &[("bit", 2, U16)]),
        // pp_si_camera (0x1fddc0) reads all eight bytes: truncating this to
        // the generic four-byte record loses the camera bank and end frame.
        (17, true) => ("camera", 8, &[("camera", 2, I16), ("bank", 4, U8), ("end_frame", 6, I16)]),
        (16, true) => ("camera_reset", 2, &[]),
        // `pp_face` 0x1fe090: 1 a 10-frame face (t_kao_01), 2 the face t_kao_02 until a 0 (gameplay/faces.json);
        // `pp_eye` 0x1fce10: F+0x519 = the byte
        (14, true) => ("face", 4, &[("face", 2, I16)]),
        (41, true) => ("eye", 4, &[("eye", 2, U8)]),
        // pp_fall 0x1fd070: lower the anchor until the authored end frame.
        (38, true) => ("fall", 4, &[("end_frame", 2, I16)]),
        // pp_chk_nage (0x1fd650): the tackle's repeated range/eligibility
        // checks are 16 bytes, not opaque 32-byte records.
        (23, true) => (
            "throw_check",
            16,
            &[("alignment", 2, U16), ("motion", 4, Motion16), ("eligibility", 8, X32), ("reach", 12, F32)],
        ),
        // pp_target (0x1fd7c0) reads through +0x1c. The old four-byte
        // fallback discarded wall/opponent targeting and jump velocity.
        (22, true) => (
            "target",
            32,
            &[
                ("end_frame", 2, I16),
                ("flags", 4, U16),
                ("min_distance", 8, F32),
                ("max_distance", 12, F32),
                ("offset_x", 16, F32),
                ("offset_z", 20, F32),
                ("distance_offset", 24, F32),
                ("vertical_speed", 28, F32),
            ],
        ),
        (40, true) => ("reset_speed", 2, &[]),
        // pp_kamae_change (0x1fd220): selects both the basic motion table
        // and CTRL section; this is distinct from pp_mirror's lead leg.
        (34, true) => ("style", 4, &[("style", 2, I16)]),
        // pp_drink / pp_drink_off / pp_en_drink_off (0x1fdb50..0x1fdd1c).
        (19, true) => ("drink", 4, &[("amount", 2, I8)]),
        (20, true) => ("drink_loss", 4, &[("condition", 2, U8), ("amount", 3, I8)]),
        (21, true) => ("opponent_drink_loss", 4, &[("condition", 2, U8), ("amount", 3, I8)]),
        // pp_set_emy_dc / pp_add_emy_dc (0x1fd480 / 0x1fd420): the opponent's stun, when the attack's result has a bit of
        // `mask` (0: always)
        (31, true) => ("opponent_stun", 8, &[("stun", 2, I16), ("mask", 4, X32)]),
        (32, true) => ("opponent_stun_add", 8, &[("stun", 2, I16), ("mask", 4, X32)]),
        // pp_effect_set (0x1fd260): a spark and a flash of light at a node
        (33, true) => ("effect", 8, &[("effect", 2, I16), ("node", 4, I16), ("light", 6, I16)]),
        // pp_coliball (0x1fcdb0): other spheres hit for a while
        (44, true) => ("hit_spheres", 12, &[("end_frame", 2, I16), ("spheres", 4, X32), ("radius", 8, F32)]),
        (t, _) => match t {
            0 => ("random_branch", 8, &[("modulus", 2, I8), ("threshold", 3, I8), ("motion", 4, Motion32)]),
            1 => ("sound", 4, &[("sound_id", 2, I16)]),
            2 => ("sound2", 4, &[("id", 2, I16)]),
            3 => ("add_762", 4, &[("value", 2, U16)]),
            4 => ("set_flag_bit", 4, &[("bit", 2, U16)]),
            5 => ("clear_flag_bit", 4, &[("bit", 2, U16)]),
            6 => ("toggle_side", 2, &[]),
            7 => ("set_flags_c00", 2, &[]),
            8 => ("impulse", 12, &[("angle", 2, I16), ("f32_4", 4, F32), ("f32_8", 8, F32)]),
            9 => ("sound_rumble", 8, &[("sound_id", 2, I16), ("f32_4", 4, F32)]),
            10 => ("state47", 4, &[("mode", 2, I16)]),
            11 => ("b11", 8, &[("u16_2", 2, U16), ("f32_4", 4, F32)]),
            12 => ("b12", 4, &[("u16_2", 2, U16)]),
            13 => ("trail", 12, &[("flags", 2, I16), ("f32_4", 4, F32), ("end_frame", 8, U16)]),
            14 => ("b14", 4, &[("i16_2", 2, I16)]),
            // `pp_ex_damage` (Evolution 0x1fdf50, pp_tbl 0x3e88b0; VF4 0x190a58): the fighter playing the motion takes
            // `damage` x (100 + the opponent's percent) / 100 (F+0x23c, added to F+0x244): a throw's hits in its victim motion
            15 => ("ex_damage", 4, &[("damage", 2, I16)]),
            23 => ("b23", 32, &[]),
            39 => ("b39", 20, &[]),
            24 | 25 => ("b12b", 12, &[]),
            16 | 18 | 19 | 30 | 32 => ("b8b", 8, &[]),
            40 | 42 => ("b2b", 2, &[]),
            _ => ("b4", 4, &[("u16_2", 2, U16)]),
        },
    }
}

fn decode_fields(
    d: &[u8],
    o: usize,
    fields: &[(&str, usize, F)],
    names: &GlobalMotionNames,
) -> Result<Map<String, Value>> {
    let mut m = Map::new();
    for &(name, off, f) in fields {
        let p = o + off;
        let v = match f {
            F::U8 => json!(rd_u8(d, p)?),
            F::I8 => json!(rd_u8(d, p)? as i8),
            F::U16 => json!(rd_u16(d, p)?),
            F::I16 => json!(rd_u16(d, p)? as i16),
            F::U32 => json!(rd_u32(d, p)?),
            F::X32 => json!(format!("{:#010x}", rd_u32(d, p)?)),
            F::F32 => {
                rd_u32(d, p)?;
                fnum(f32le(d, p))
            }
            F::Motion16 => {
                let v = rd_u16(d, p)?;
                if v == 0xffff || v == 0 { json!(v as i16) } else { names.ref_json(v as u32) }
            }
            F::Motion32 => {
                let v = rd_u32(d, p)?;
                let id = v & 0xffff;
                let mut r = names.ref_json(id);
                if v >> 16 != 0 {
                    r["high16"] = json!(format!("{:#06x}", v >> 16));
                }
                r
            }
        };
        m.insert(name.to_string(), v);
    }
    Ok(m)
}

fn raw_hex(d: &[u8], o: usize, n: usize) -> String {
    let e = (o + n).min(d.len());
    d[o.min(e)..e].iter().map(|b| format!("{b:02x}")).collect()
}

/// Hit level byte of setup type 3 (`attack.hit_level`). Names for 1..3 and 11 are
/// consistent with the motion names (PU_00 jab = 1, UNDER/SYO_L = 3, DWN/SEK stomp = 11);
/// the rest are unnamed.
pub fn hit_level_name(v: u8) -> &'static str {
    match v {
        1 => "high",
        2 => "mid",
        3 => "low",
        11 => "down_attack",
        _ => "other",
    }
}

fn read_pair_list(d: &[u8], mut p: usize) -> Result<Vec<(u32, u32)>> {
    let mut out = Vec::new();
    loop {
        let q = rd_u32(d, p)?;
        if q == 0 {
            break;
        }
        out.push((q, rd_u32(d, p + 4)?));
        p += 8;
        if out.len() > 4096 {
            bail!("event list does not terminate at {p:#x}");
        }
    }
    Ok(out)
}

/// Parse `MOTHEAD_<BANK>.BIN`.
///
/// `names` are the bank's motion names (from MOTDAT_MASK), `first_id` its first global
/// motion id (`bank_first_id`). `all_names` resolves global ids that appear in records
/// (pass one that contains at least COMMON and this bank for useful output).
pub fn parse_mothead(data: &[u8], names: &[String], first_id: u32, all_names: &GlobalMotionNames) -> Result<Value> {
    mothead(data, names, first_id, all_names, false)
}

/// [`parse_mothead`] for Evolution's MOTHEAD files (its setup types 30..40, [`setup_layout`]).
pub fn parse_mothead_evo(data: &[u8], names: &[String], first_id: u32, all_names: &GlobalMotionNames) -> Result<Value> {
    mothead(data, names, first_id, all_names, true)
}

fn mothead(data: &[u8], names: &[String], first_id: u32, all_names: &GlobalMotionNames, evo: bool) -> Result<Value> {
    // Offset table terminated by 0xffffffff.
    let mut offs = Vec::new();
    loop {
        let v = rd_u32(data, offs.len() * 4)?;
        if v == 0xffff_ffff {
            break;
        }
        offs.push(v as usize);
        if offs.len() > 20000 {
            bail!("MOTHEAD offset table not terminated");
        }
    }
    let mut motions = Vec::new();
    let mut n_attacks = 0;
    for (i, &o) in offs.iter().enumerate() {
        if o == 0 {
            continue;
        }
        let name = names.get(i).cloned().unwrap_or_default();
        let flags0 = rd_u32(data, o)?;
        let flags1 = rd_u32(data, o + 4)?;
        let pa = rd_u32(data, o + 8)? as usize;
        let pb = rd_u32(data, o + 12)? as usize;
        let pc = rd_u32(data, o + 16)? as usize;
        let mut m = Map::new();
        m.insert("index".into(), json!(i));
        m.insert("global_id".into(), json!(first_id as usize + i));
        m.insert("name".into(), json!(name));
        m.insert("offset".into(), json!(o));
        m.insert("flags".into(), json!(format!("{flags0:#010x}")));
        m.insert("flags2".into(), json!(format!("{flags1:#010x}")));

        // Summary fields (frame data) pulled from the setup list.
        let mut summary = Map::new();
        if pa != 0 {
            let mut setup = Vec::new();
            for (q, t) in read_pair_list(data, pa)? {
                let q = q as usize;
                let (tn, size, fields) = setup_layout(t, evo);
                let mut r = Map::new();
                r.insert("type".into(), json!(t));
                r.insert("kind".into(), json!(tn));
                r.insert("offset".into(), json!(q));
                r.extend(decode_fields(data, q, fields, all_names)?);
                if fields.is_empty() || matches!(t, 5 | 19 | 20 | 29 | 34) {
                    r.insert("raw".into(), json!(raw_hex(data, q, size)));
                }
                match t {
                    10 => {
                        // search_shift_data_adr selects by result bits;
                        // rob_action reads a signed frame at +4, not the
                        // whole packed word. Keep raw fields for old readers.
                        r.insert("result_mask".into(), r["u32_0"].clone());
                        r.insert("frame".into(), json!(rd_u16(data, q + 4)? as i16));
                    }
                    1 => {
                        summary.insert("hit_start".into(), r["hit_start"].clone());
                        summary.insert("hit_end".into(), r["hit_end"].clone());
                        summary.insert("recovery_end".into(), r["recovery_end"].clone());
                    }
                    3 => {
                        let lvl = rd_u8(data, q + 2)?;
                        r.insert("hit_level_name".into(), json!(hit_level_name(lvl)));
                        if !summary.contains_key("damage") {
                            summary.insert("damage".into(), r["damage"].clone());
                            summary.insert("hit_level".into(), json!(hit_level_name(lvl)));
                            summary.insert("hit_level_code".into(), json!(lvl));
                        }
                        n_attacks += 1;
                    }
                    6 => {
                        summary.insert("throw_damage".into(), r["damage"].clone());
                        summary.insert("throw_victim_motion".into(), r["victim_motion"].clone());
                    }
                    _ => {}
                }
                setup.push(Value::Object(r));
            }
            m.insert("setup".into(), Value::Array(setup));
        }
        if pb != 0 {
            let mut tl = Vec::new();
            for (q, t) in read_pair_list(data, pb)? {
                let q = q as usize;
                let (tn, size, fields) = timeline_layout(t, evo);
                if evo && matches!(t, 19..=21) {
                    anyhow::ensure!(
                        q.checked_add(size).is_some_and(|end| end <= data.len()),
                        "truncated Evolution drink record"
                    );
                }
                let mut r = Map::new();
                r.insert("type".into(), json!(t));
                r.insert("kind".into(), json!(tn));
                r.insert("frame".into(), json!(rd_u16(data, q)? as i16));
                r.extend(decode_fields(data, q, fields, all_names)?);
                if fields.is_empty() || t >= 14 {
                    r.insert("raw".into(), json!(raw_hex(data, q, size)));
                }
                if t == 15 {
                    let sum = summary.get("ex_damage").and_then(Value::as_i64).unwrap_or(0);
                    summary.insert("ex_damage".into(), json!(sum + r["damage"].as_i64().unwrap_or(0)));
                }
                tl.push(Value::Object(r));
            }
            m.insert("timeline".into(), Value::Array(tl));
        }
        if pc != 0 {
            let mut br = Vec::new();
            for (q, t) in read_pair_list(data, pc)? {
                let q = q as usize;
                let a = rd_u32(data, q)?;
                let b = rd_u32(data, q + 4)?;
                let c = rd_u32(data, q + 8)?;
                let mut pl = rd_u32(data, q + 12)? as usize;
                let mut refs = Vec::new();
                loop {
                    let r = rd_u32(data, pl)?;
                    if r == 0 {
                        break;
                    }
                    let r = r as usize;
                    // Show the referenced command-pool words; motion-like words resolved.
                    let mut words = Vec::new();
                    for k in 0..6 {
                        if let Ok(w) = rd_u32(data, r + 4 * k) {
                            words.push(json!(format!("{w:#010x}")));
                        }
                    }
                    refs.push(json!({"offset": r, "words": words}));
                    pl += 4;
                    if refs.len() > 1024 {
                        bail!("branch ref list not terminated");
                    }
                }
                br.push(json!({"param": t, "cond": format!("{a:#010x}"), "mask": format!("{b:#010x}"),
                    "value": c, "refs": refs}));
            }
            m.insert("branches".into(), Value::Array(br));
        }
        if !summary.is_empty() {
            m.insert("frame_data".into(), Value::Object(summary));
        }
        motions.push(Value::Object(m));
    }
    Ok(json!({
        "format": "vf4_mothead",
        "first_global_id": first_id,
        "offset_table_len": offs.len(),
        "motion_count": motions.len(),
        "attack_records": n_attacks,
        "motions": motions,
    }))
}

// ---------------------------------------------------------------------------------
// CTRL / CTTR bytecode
// ---------------------------------------------------------------------------------

/// Instruction size and pointer-word indices for opcodes 1..=68, transcribed from the
/// relocator's handler table at VA 0x516060, plus the move-number handlers.
fn ctrl_op_shape(op: i32) -> (usize, &'static [usize]) {
    const A: (usize, &[usize]) = (8, &[1]); // 0x198078
    const B: (usize, &[usize]) = (8, &[]); // 0x19808c
    const C: (usize, &[usize]) = (4, &[]); // 0x198098
    const D: (usize, &[usize]) = (12, &[2]); // 0x198038
    const E: (usize, &[usize]) = (16, &[3]); // 0x198058
    const G: (usize, &[usize]) = (16, &[1, 2, 3]); // 0x197ff8
    const T: [(usize, &[usize]); 68] = [
        A, B, B, C, C, C, C, C, C, A, A, A, C, C, C, B, B, C, A, B, D, B, B, G, C, D, B, B, B, B, B, B, B, B, B, B, C,
        B, C, C, D, D, C, A, B, B, A, C, B, C, C, B, B, B, B, B, B, C, E, B, B, B, C, C, A, C, C, A,
    ];
    match op {
        1..=68 => T[(op - 1) as usize],
        73 | 74 | 76 | 77 => (8, &[]), // Evolution 0x1eeed0 / 0x1eee30 also read u16 at +4
        _ => (4, &[]),
    }
}

/// Mnemonics from the interpreter handlers (table VA 0x390b58), see docs/ctrl_vm.md section 5.
pub fn ctrl_op_name(op: i32) -> Option<&'static str> {
    const N: [&str; 75] = [
        "end",
        "follow",
        "motion",
        "motion_keep",
        "pad_eq",
        "pad_tol",
        "pad_bit",
        "pad_nbit",
        "tap_eq",
        "tap_bit",
        "push",
        "push_pc",
        "set_follow",
        "window",
        "resume_here",
        "resume_clear",
        "wait_frame",
        "req_frame_le",
        "clear_timed",
        "goto",
        "req_acc_eq",
        "if_acc_eq",
        "req_acc_ge",
        "req_acc_le",
        "branch_dir",
        "set_floor",
        "arm_timed",
        "req_bit",
        "req_nbit",
        "req_obit",
        "req_onbit",
        "ld",
        "st",
        "ld_opp",
        "st_opp",
        "req_dist_le",
        "req_dist_ge",
        "req_5a",
        "jump_attack",
        "req_acc_bit",
        "req_acc_nbit",
        "if_acc_any",
        "if_acc_none",
        "req_held_ge",
        "if_held_ge",
        "motion_raw",
        "motion_on_release",
        "set_release_follow",
        "req_throwable",
        "set_330",
        "req_dirhold_ge_frame",
        "req_196_ge",
        "ld_imm",
        "add_imm",
        "req_self_le",
        "req_self_ge",
        "req_opp_le",
        "req_opp_ge",
        "clr_172",
        "motion_alt",
        "motion_if_female",
        "motion_if_male",
        "motion_if_char",
        "escape_count",
        "mode_gate",
        "if_held_le",
        "req_flagsnap",
        "req_flagsnap2",
        "if_motion",
        "req_sticky_bit",
        "req_toward_opp",
        "resume_clear2",
        "cmd_id",
        "cmd_id_if",
        "cmd_id_sel",
    ];
    match op {
        75 => Some("evo_cmd_id"),
        76 => Some("evo_cmd_id_if"),
        77 => Some("evo_cmd_id_sel"),
        _ => usize::try_from(op).ok().and_then(|i| N.get(i)).copied(),
    }
}

/// Parse a `CTRL_*.BIN` / `CTTR_*.BIN` controller script.
pub fn parse_ctrl(data: &[u8], names: &GlobalMotionNames) -> Result<Value> {
    parse_ctrl_version(data, names, false)
}

/// Evolution adds throw-selection and command-clear handlers before its
/// move-number opcodes (SLUS-20616 interpreter table 0x548820).
pub fn parse_ctrl_evo(data: &[u8], names: &GlobalMotionNames) -> Result<Value> {
    parse_ctrl_version(data, names, true)
}

fn parse_ctrl_version(data: &[u8], names: &GlobalMotionNames, evolution: bool) -> Result<Value> {
    let mut bounds = Vec::new();
    loop {
        let v = rd_u32(data, bounds.len() * 4)?;
        if v == 0 {
            break;
        }
        bounds.push(v as usize);
        if bounds.len() > 64 {
            bail!("CTRL section table not terminated");
        }
    }
    let null_slot = bounds.len() * 4 + 4; // entries pointing at the pad word after the terminator are unused
    if bounds.len() < 2 || *bounds.last().unwrap() > data.len() {
        bail!("bad CTRL section table");
    }
    let mut sections = Vec::new();
    let mut total_unresolved = 0usize;
    for si in 0..bounds.len() - 1 {
        let (a, b) = (bounds[si], bounds[si + 1]);
        let mut entries = Vec::new();
        for k in 0..7 {
            let e = rd_u32(data, a + 4 * k)? as usize;
            entries.push(if e == null_slot { Value::Null } else { json!(e) });
        }
        let hdr = rd_u32(data, a + 28)?;
        // the last `hdr` bytes are entry 6: a pointer table for set_follow in list mode, not code
        let code_end = if hdr > 0 && (hdr as usize) < b - a - 32 { b - hdr as usize } else { b };
        let table: Vec<u32> = (code_end..b).step_by(4).map(|o| rd_u32(data, o)).collect::<Result<_>>()?;
        let mut p = a + 32;
        let mut code = Vec::new();
        let mut starts = std::collections::HashSet::new();
        let mut targets = Vec::new();
        while p < code_end {
            let w = rd_u32(data, p)?;
            let op = (w & 0xff) as u8 as i8 as i32;
            let (mut sz, ptrs) = match (evolution, op) {
                (true, 73) => (12, &[2][..]), // rctc_nage_change: throw, continuation
                (true, 74) => (4, &[][..]),   // rctc_com_clear2
                _ => ctrl_op_shape(op),
            };
            sz = sz.min(code_end - p);
            starts.insert(p);
            let mut ins = Map::new();
            ins.insert("off".into(), json!(p));
            ins.insert("op".into(), json!(op));
            let name = match (evolution, op) {
                (true, 72) => Some("clear_jump_follow"),
                (true, 73) => Some("change_throw"),
                (true, 74) => Some("clear_command"),
                _ => ctrl_op_name(op),
            };
            if let Some(n) = name {
                ins.insert("name".into(), json!(n));
            }
            let b1 = (w >> 8) & 0xff;
            let h16 = w >> 16;
            if w >> 8 != 0 {
                ins.insert("imm".into(), json!([b1, (w >> 16) & 0xff, w >> 24]));
            }
            if (4..=9).contains(&op) {
                ins.insert("pad_bits".into(), json!(format!("{h16:#06x}")));
            }
            let mut args = Vec::new();
            for k in 1..sz / 4 {
                let v = rd_u32(data, p + 4 * k)?;
                if ptrs.contains(&k) {
                    if v != 0 {
                        targets.push(v as usize);
                    }
                    args.push(json!({"target": v}));
                } else if (op == 2 || op == 3) && k == 1 {
                    args.push(names.ref_json(v));
                } else {
                    args.push(json!(v));
                }
            }
            if !args.is_empty() {
                ins.insert("args".into(), Value::Array(args));
            }
            code.push(Value::Object(ins));
            p += sz;
        }
        // Targets outside this section are cross-section jumps (seen in extra sections).
        let unresolved = targets.iter().filter(|t| !starts.contains(t) && **t >= a && **t < b).count();
        total_unresolved += unresolved;
        sections.push(json!({
            "start": a, "end": b, "entries": entries, "header_word": hdr, "follow_table": table,
            "instruction_count": code.len(), "unaligned_targets": unresolved, "code": code,
        }));
    }
    Ok(json!({"format": "vf4_ctrl", "size": data.len(), "sections": sections,
        "unaligned_targets": total_unresolved}))
}

// ---------------------------------------------------------------------------------
// SMOOTH
// ---------------------------------------------------------------------------------

/// Evolution recovery poses use 16 records of 23 matrices and two scalars.
/// `mot_calc_ctrl` uses a 0x5c8-byte stride. Some final slots are debug fill.
pub fn parse_smooth_evo(data: &[u8]) -> Result<Value> {
    const STRIDE: usize = 0x5c8;
    const NODES: [u8; 23] = [1, 2, 4, 7, 8, 9, 12, 16, 17, 20, 25, 26, 30, 31, 33, 37, 38, 40, 41, 42, 43, 44, 45];
    anyhow::ensure!(data.len() == 16 * STRIDE, "invalid Evolution SMOOTH length {}", data.len());
    let mut poses = Vec::new();
    for record in data.chunks_exact(STRIDE) {
        let available = !record[..23 * 64].chunks_exact(4).any(|w| w == [0xcd, 0xcd, 0xcd, 0xcd]);
        if !available {
            poses.push(Value::Null);
            continue;
        }
        let matrices: Vec<Vec<f32>> =
            (0..23).map(|i| (0..16).map(|k| f32le(record, i * 64 + k * 4)).collect()).collect();
        let scalars = [f32le(record, 1472), f32le(record, 1476)];
        anyhow::ensure!(
            matrices.iter().flatten().chain(&scalars).all(|v| v.is_finite()),
            "non-finite Evolution recovery pose"
        );
        poses.push(json!({"matrices": matrices, "scalars": scalars}));
    }
    Ok(json!({"format": "vf4_evo_smooth", "nodes": NODES, "blend_frames": 9, "poses": poses}))
}

/// `SMOOTH_<CHAR>.BIN`: flat array of 4x4 f32 matrices (64 bytes each, translation in
/// elements 12..14, element 15 = 1). All 14 files hold 276 matrices.
pub fn parse_smooth(data: &[u8]) -> Result<Value> {
    if data.len() % 64 != 0 {
        bail!("SMOOTH size {} not a multiple of 64", data.len());
    }
    let mut mats = Vec::new();
    let mut affine = true;
    for i in 0..data.len() / 64 {
        let m: Vec<f32> = (0..16).map(|k| f32le(data, i * 64 + k * 4)).collect();
        if m[3] != 0.0 || m[7] != 0.0 || m[11] != 0.0 || m[15] != 1.0 {
            affine = false;
        }
        mats.push(Value::Array(m.into_iter().map(fnum).collect()));
    }
    Ok(json!({"format": "vf4_smooth", "count": mats.len(), "all_affine": affine, "matrices": mats}))
}

// ---------------------------------------------------------------------------------
// Training: DEMO, CHECKCOMMAND, command lists
// ---------------------------------------------------------------------------------

/// Table `{u32 id, u32 offset}` terminated by `{0,0}`; returns (id, offset, end).
fn id_table(data: &[u8]) -> Result<Vec<(u32, usize, usize)>> {
    let mut ents = Vec::new();
    let mut o = 0;
    loop {
        let id = rd_u32(data, o)?;
        let off = rd_u32(data, o + 4)? as usize;
        if id == 0 && off == 0 {
            break;
        }
        if off > data.len() {
            bail!("table offset {off:#x} out of range");
        }
        ents.push((id, off));
        o += 8;
        if ents.len() > 4096 {
            bail!("id table not terminated");
        }
    }
    let mut sorted: Vec<usize> = ents.iter().map(|e| e.1).collect();
    sorted.push(data.len());
    sorted.sort();
    sorted.dedup();
    Ok(ents
        .into_iter()
        .map(|(id, off)| {
            let end = *sorted.iter().find(|&&x| x > off).unwrap_or(&data.len());
            (id, off, end)
        })
        .collect())
}

/// Pad bits of DEMO inputs: G=1, P=2, K=4, 6=0x10, 4=0x20, 2=0x40, 8=0x80
/// (verified against Akira's list: 2P=0x42, 6P=0x12, 3=0x50, K+G=5).
pub fn pad_notation(bits: u32) -> String {
    let dir = ((bits >> 4) & 0xf) | ((bits >> 8) & 3) | ((bits >> 9) & 4) | ((bits >> 7) & 8);
    let (f, b, d, u) = (dir & 1 != 0, dir & 2 != 0, dir & 4 != 0, dir & 8 != 0);
    let mut s = String::new();
    let num = match (u, d, f, b) {
        (false, true, false, true) => "1",
        (false, true, false, false) => "2",
        (false, true, true, false) => "3",
        (false, false, false, true) => "4",
        (false, false, true, false) => "6",
        (true, false, false, true) => "7",
        (true, false, false, false) => "8",
        (true, false, true, false) => "9",
        (false, false, false, false) => "",
        _ => "?",
    };
    s.push_str(num);
    let mut btn = Vec::new();
    if bits & 2 != 0 {
        btn.push("P");
    }
    if bits & 4 != 0 {
        btn.push("K");
    }
    if bits & 1 != 0 {
        btn.push("G");
    }
    s.push_str(&btn.join("+"));
    if bits & 0xffff_f008 != 0 {
        s.push_str(&format!("[{:#x}]", bits & 0xffff_f008));
    }
    if s.is_empty() { "N".into() } else { s }
}

/// `TRAINING/CMTR_<CHR>.DEMO`: id table, each entry a list of `{u32 pad, u32 frames}`
/// steps ending with `{0,0}`. `frames` bit 31 is a flag of unknown meaning. Entry id
/// `0x20 + k` is move `k` of the character's training command list; pass that list
/// (`moves` array from `parse_training_command_lists`) to attach names.
pub fn parse_demo(data: &[u8], moves: Option<&Value>) -> Result<Value> {
    let mut out = Vec::new();
    for (id, off, end) in id_table(data)? {
        let mut steps = Vec::new();
        let mut p = off;
        while p + 8 <= end {
            let pad = rd_u32(data, p)?;
            let fr = rd_u32(data, p + 4)?;
            if pad == 0 && fr == 0 {
                break;
            }
            let mut s = json!({"pad": pad, "input": pad_notation(pad), "frames": fr & 0x7fff_ffff});
            if fr & 0x8000_0000 != 0 {
                s["flag"] = json!(true);
            }
            steps.push(s);
            p += 8;
        }
        let mut e = json!({"id": id, "move_index": id as i64 - 0x20, "steps": steps});
        if let Some(mv) = moves.and_then(|m| m.get((id as usize).wrapping_sub(0x20))) {
            e["move_name"] = mv["name"].clone();
            e["command"] = mv["command"].clone();
        }
        out.push(e);
    }
    Ok(json!({"format": "vf4_cmtr_demo", "entries": out}))
}

/// `TRAINING/CHECKCOMMAND_<CHR>.BIN`: same id table as the DEMO files; each entry is a
/// list of u32 words (command-check bytecode, not decoded).
pub fn parse_checkcommand(data: &[u8]) -> Result<Value> {
    let mut out = Vec::new();
    for (id, off, end) in id_table(data)? {
        let words: Vec<Value> = (off..end).step_by(4).filter(|p| p + 4 <= end).map(|p| json!(u32le(data, p))).collect();
        out.push(json!({"id": id, "move_index": id as i64 - 0x20, "words": words}));
    }
    Ok(json!({"format": "vf4_checkcommand", "entries": out}))
}

const ELF_DATA_FILE: usize = 0x215000;
const ELF_DATA_VA: usize = 0x314000;
/// VA of the 14 per-character command list pointers (followed by 14 end pointers and
/// 13 u32 entry counts including the terminator).
const CMDLIST_TABLE_VA: usize = 0x3e2ad0;

fn va_str(elf: &[u8], va: u32) -> Option<String> {
    let va = va as usize;
    if va < ELF_DATA_VA {
        return None;
    }
    let o = va - ELF_DATA_VA + ELF_DATA_FILE;
    if o >= elf.len() {
        return None;
    }
    Some(cstr(elf, o))
}

/// Strip `<CMD_x>` and other markup: `<CMD_PP6P>` -> `PP6P`, `<KNG_E>` dropped.
pub fn plain_command(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find('>') else { break };
        let tag = &rest[i + 1..i + j];
        if let Some(c) = tag.strip_prefix("CMD_") {
            out.push_str(c.trim());
        } else if tag == "BR" {
            out.push(' ');
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out
}

/// Training-mode command lists from the executable (`SLUS_203.23`): 14 slots indexed by
/// character id (`CHAR_IDS`), each a list of `{name ptr, command ptr}` ending in a null
/// pair. Dural's slot is empty.
pub fn parse_training_command_lists(elf: &[u8]) -> Result<Value> {
    let t = CMDLIST_TABLE_VA - ELF_DATA_VA + ELF_DATA_FILE;
    let mut chars = Vec::new();
    for ci in 0..14 {
        let start = rd_u32(elf, t + 4 * ci)? as usize;
        let mut moves = Vec::new();
        if start >= ELF_DATA_VA {
            let mut o = start - ELF_DATA_VA + ELF_DATA_FILE;
            loop {
                let a = rd_u32(elf, o)?;
                let b = rd_u32(elf, o + 4)?;
                if a == 0 {
                    break;
                }
                let name = va_str(elf, a).unwrap_or_default();
                let cmd = va_str(elf, b).unwrap_or_default();
                moves.push(json!({"index": moves.len(), "demo_id": 0x20 + moves.len(),
                    "name": name, "command": cmd, "command_plain": plain_command(&cmd)}));
                o += 8;
                if moves.len() > 1000 {
                    bail!("command list {ci} not terminated");
                }
            }
        }
        chars.push(json!({"char_id": ci, "character": CHAR_IDS[ci], "moves": moves}));
    }
    Ok(json!({"format": "vf4_training_command_lists", "characters": chars}))
}

/// Hit reaction tables from the executable (docs/fight_rules.md section 5): 67 pointers at VA
/// 0x386fe0 (indexed by attack flags & 0x7f), each table 20 groups x 4 columns of s32 COMMON motion
/// ids. Group order: guard stand/crouch, guard-crush stand/crouch, stagger guard stand/crouch,
/// normal stand/crouch, counter stand/crouch, special stand/crouch, knockdown stand/crouch,
/// knockdown counter stand/crouch, hit while lying, airborne, KO, KO (counter or lying).
/// Columns: side A, side B, back A, back B. Also the special-state sets used by the same code.
pub fn parse_reaction_tables(elf: &[u8], names: &GlobalMotionNames, version: crate::version::Version) -> Result<Value> {
    let a = version.addrs();
    let rd = |va: usize| rd_u32(elf, va.checked_sub(a.base).ok_or_else(|| anyhow::anyhow!("va {va:#x}"))?);
    let mut used = std::collections::BTreeMap::new();
    let mut name = |id: i64| {
        if id >= 0 {
            // Upper bits belong to the reaction request (grounded fall,
            // immediate down), not to the motion ID.
            let motion = id as u32 & 0xffff;
            if let Some(n) = names.get(motion) {
                used.insert(i64::from(motion), n.to_string());
            }
        }
    };
    let mut tables = Vec::new();
    for t in 0..a.reaction_count {
        let p = rd(a.reactions + 4 * t)? as usize;
        let mut groups = Vec::new();
        for g in 0..20 {
            let mut cols = Vec::new();
            for c in 0..4 {
                let id = rd(p + (g * 4 + c) * 4)? as i32 as i64;
                name(id);
                cols.push(id);
            }
            groups.push(cols);
        }
        tables.push(json!({"index": t, "va": format!("{p:#x}"), "groups": groups}));
    }
    let mut set = |va: usize, n: usize, short: bool| -> Result<Vec<i64>> {
        let v: Vec<i64> = (0..n)
            .map(|i| {
                if short {
                    rd_u16(elf, va - a.base + 2 * i).map(i64::from)
                } else {
                    rd(va + 4 * i).map(|x| x as i32 as i64)
                }
            })
            .collect::<Result<_>>()?;
        for &id in &v {
            name(id);
        }
        Ok(v)
    };
    let mut specials = Map::new();
    for &(k, va) in a.reaction_specials {
        // vfx_normal_down_mot is four u16 IDs; the other special sets
        // are four u32 requests. Reading it as words merged pairs of IDs.
        specials.insert(k.to_string(), json!(set(va, 4, k == "td_normal")?));
    }
    let names_v: Map<String, Value> = used.into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
    Ok(json!({"format": "vf4_reaction_tables",
        "groups": ["guard", "guard_crouch", "crush", "crush_crouch", "stagger_guard", "stagger_guard_crouch", "normal", "normal_crouch",
                   "counter", "counter_crouch", "special", "special_crouch", "down", "down_crouch", "down_ch", "down_ch_crouch",
                   "lying", "air", "ko", "ko2"],
        "columns": ["side_a", "side_b", "back_a", "back_b"],
        "tables": tables, "specials": specials, "names": names_v}))
}

/// Per-character basic motion tables (docs/move_input.md): character table VA 0x4c9c30 + id*0xe8,
/// +0x30 = 0-terminated list of pointers to 92-entry u16 tables (one per command set). They resolve
/// class-coded motion requests: stand/crouch, guard, walk in 8 directions, dashes, evades, jumps, rolls.
pub fn parse_basic_motions(elf: &[u8], names: &GlobalMotionNames, version: crate::version::Version) -> Result<Value> {
    let a = version.addrs();
    #[allow(non_snake_case)]
    let VA = a.base;
    const ROLES: [&str; 43] = [
        "stand",
        "crouch",
        "stand->crouch",
        "crouch->stand",
        "guard",
        "guard start",
        "guard end",
        "crouch guard",
        "crouch guard start",
        "crouch guard end",
        "guard stand->crouch",
        "guard crouch->stand",
        "guard turn",
        "crouch guard turn",
        "walk F",
        "walk DF",
        "walk UF",
        "walk D",
        "walk U",
        "walk B",
        "walk DB",
        "walk UB",
        "dash F",
        "dash D",
        "dash U",
        "dash B",
        "evade D",
        "evade U",
        "evade fail D",
        "evade B-D",
        "evade fail U",
        "evade B-U",
        "crouch dash F",
        "crouch dash F alt",
        "crouch dash (from crouch)",
        "crouch dash alt",
        "crouch dash B",
        "crouch dash B (from crouch)",
        "run",
        "jump",
        "small jump",
        "back roll",
        "turn around",
    ];
    let mut chars = Vec::new();
    let mut used = std::collections::BTreeMap::new();
    for (cid, cname) in a.char_ids.iter().enumerate() {
        let mut lp = rd_u32(elf, a.char_records + 0x30 + cid * a.char_record_size - VA)? as usize;
        let mut tables = Vec::new();
        // Evolution's *_mottbl arrays are not all zero-terminated. Sarah,
        // Lau, Kage and Vanessa run straight into the next symbol. Counts
        // match the executable's table boundaries and each CTRL section list.
        let limit = if version == crate::version::Version::EvoUsa {
            match cid {
                1 | 2 | 7 | 12 => 2,
                3 | 11 => 5,
                _ => 1,
            }
        } else {
            8
        };
        while lp >= VA && tables.len() < limit {
            let t = rd_u32(elf, lp - VA)? as usize;
            if t < VA {
                break;
            }
            let ids: Vec<u32> =
                (0..92).map(|i| rd_u16(elf, t - VA + 2 * i).map(|v| v as u32)).collect::<Result<_>>()?;
            for &id in &ids {
                if let Some(n) = names.get(id) {
                    used.insert(id, n.to_string());
                }
            }
            tables.push(ids);
            lp += 4;
        }
        let mut styles = Vec::new();
        if version == crate::version::Version::EvoUsa {
            let list = rd_u32(elf, a.char_records + 0x3c + cid * a.char_record_size - VA)? as usize;
            if list < VA {
                bail!("invalid stance descriptor list for character {cid}");
            }
            for index in 0..tables.len() {
                let desc = rd_u32(elf, list - VA + index * 4)? as usize;
                if desc < VA {
                    bail!("invalid stance descriptor for character {cid}");
                }
                // rct_select_action_guard +5, rct_select_action_lever +7,
                // rob_exec_command / rcc_attack_hit_sub +8.
                styles.push(json!({
                    "guard": rd_u8(elf, desc - VA + 5)? != 0,
                    "movement": rd_u8(elf, desc - VA + 7)?,
                    "reaction": rd_u8(elf, desc - VA + 8)?
                }));
            }
        }
        let mut character = json!({"char_id": cid, "character": cname, "tables": tables, "styles": styles});
        if version == crate::version::Version::EvoUsa {
            // mot_leaf_data_make / mot_recalc_rot_loop read these two
            // independent offsets from the fighter record, not the skeleton.
            let record = a.char_records + cid * a.char_record_size - VA;
            let attack_height = f32::from_bits(rd_u32(elf, record + 0x20)?);
            let hip_offset = f32::from_bits(rd_u32(elf, record + 0x24)?);
            anyhow::ensure!(
                attack_height.is_finite()
                    && hip_offset.is_finite()
                    && attack_height.abs() < 1.0
                    && hip_offset.abs() < 1.0,
                "invalid character height offsets {cid}"
            );
            character["attack_height"] = json!(attack_height);
            character["hip_offset"] = json!(hip_offset);
        }
        chars.push(character);
    }
    let names_v: Map<String, Value> = used.into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
    let mut out =
        json!({"format": "vf4_basic_motions", "roles": ROLES.to_vec(), "characters": chars, "names": names_v});
    if version == crate::version::Version::EvoUsa {
        // mot_leaf_data_make: reaction selects five height-alignment weights
        // (hips, right/left hand, right/left foot) before limb IK.
        let rows = (0..8)
            .map(|row| {
                (0..5)
                    .map(|column| {
                        let value = f32::from_bits(rd_u32(elf, 0x563b50 - VA + (row * 5 + column) * 4)?);
                        anyhow::ensure!(value.is_finite() && value.abs() <= 1.0, "invalid attack alignment weight");
                        Ok(value)
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .collect::<Result<Vec<_>>>()?;
        let reactions = (0..49)
            .map(|index| {
                let row = rd_u8(elf, 0x563bf0 - VA + index)?;
                anyhow::ensure!(row < 8, "invalid attack alignment row");
                Ok(row)
            })
            .collect::<Result<Vec<_>>>()?;
        out["attack_alignment"] = json!({"weights": rows, "reactions": reactions});
    }
    Ok(out)
}

/// Arcade CPU opponent data (the "ENEMY" task, docs/cpu_ai.md): difficulty level table, per-level
/// probabilities and cooldowns, per-character action tables of canned pad sequences, wake-up /
/// ukemi / throw-escape lists and the fixed sequences the state handlers start. Sequences are
/// `[pad, frames]` steps (pad 0x10 = toward the opponent, 0x20 away, 0x40 down, 0x80 up, G 1 P 2 K 4).
pub fn parse_cpu_ai(elf: &[u8]) -> Result<Value> {
    const VA: usize = 0xFF000;
    const SENTINEL: u32 = 0x391758;
    const CH: [&str; 19] = [
        "akira", "sarah", "lau", "shun", "jeffry", "pai", "jacky", "kage", "lion", "wolf", "aoi", "leifei", "vanessa",
        "dural", "id14", "id15", "id16", "id17", "id18",
    ];
    let u32a = |va: usize| rd_u32(elf, va - VA);
    let u8a = |va: usize| -> Result<u8> { elf.get(va - VA).copied().ok_or_else(|| anyhow::anyhow!("va {va:#x}")) };
    let mut seqs: std::collections::BTreeMap<String, Value> = Default::default();
    let seq = |va: usize, seqs: &mut std::collections::BTreeMap<String, Value>| -> Result<String> {
        let key = format!("{va:#08x}");
        if !seqs.contains_key(&key) {
            let mut steps = Vec::new();
            for k in 0..26 {
                let (pad, frames) = (u32a(va + 8 * k)?, u32a(va + 8 * k + 4)?);
                if frames == 0 {
                    break;
                }
                steps.push(json!([pad, frames]));
            }
            seqs.insert(key.clone(), json!({ "steps": steps }));
        }
        Ok(key)
    };
    let tables = [
        (0x398bb0, "T0_attack"),
        (0x398c00, "T1_quick"),
        (0x398c50, "T2_throw"),
        (0x398ca0, "T3_vs_crouch_fast"),
        (0x398cf0, "T4_back_turned"),
        (0x398d40, "T5_down_attack"),
        (0x398d90, "T6_vs_stagger"),
        (0x398de0, "T7_vs_back"),
        (0x398e30, "T8_vs_crouch"),
        (0x398e80, "T9_from_crouch"),
    ];
    let mut char_tables = Map::new();
    for (va, name) in tables {
        let mut per = Map::new();
        for (c, cn) in CH.iter().enumerate() {
            let mut lp = u32a(va + 4 * c)? as usize;
            let mut l = Vec::new();
            while lp >= VA && l.len() < 200 {
                let sp = u32a(lp)?;
                if sp == SENTINEL || (sp as usize) < VA {
                    break;
                }
                l.push(json!(seq(sp as usize, &mut seqs)?));
                lp += 4;
            }
            per.insert(cn.to_string(), Value::Array(l));
        }
        char_tables.insert(name.into(), Value::Object(per));
    }
    let plist = |va: usize, n: usize, seqs: &mut std::collections::BTreeMap<String, Value>| -> Result<Value> {
        let mut v = Vec::new();
        for i in 0..n {
            v.push(json!(seq(u32a(va + 4 * i)? as usize, seqs)?));
        }
        Ok(Value::Array(v))
    };
    let lists = json!({
        "wakeup": plist(0x3997e8, 8, &mut seqs)?, "ukemi": plist(0x399808, 3, &mut seqs)?, "throw_escape": plist(0x399818, 12, &mut seqs)?,
    });
    // fixed sequences started directly by the state handlers
    let fixed_va = [
        ("idle", 0x391758),
        ("guard1", 0x3917b8),
        ("wake_tap", 0x3917c8),
        ("guard10", 0x3917e0),
        ("guard7", 0x3917f0),
        ("kick1", 0x391810),
        ("tap_f", 0x391830),
        ("tap_b", 0x391868),
        ("backdash", 0x3918c0),
        ("evade_up", 0x3918e0),
        ("evade_down", 0x391960),
        ("dP2", 0x391a00),
        ("crouch_guard7", 0x391a30),
        ("approach", 0x391a50),
        ("dash_in", 0x391a70),
        ("rev_bPK", 0x391ae0),
        ("rev_dbPK", 0x391af0),
        ("rev_bPKG_fP", 0x391b10),
        ("rev_bPKG", 0x391b40),
        ("evade_down_PKG", 0x391bf0),
        ("evade_up_PKG", 0x391c18),
        ("rev_dfPK", 0x392590),
        ("ufKG", 0x392e50),
        ("rev_fPK", 0x393db8),
        ("rev_dPK", 0x393de8),
    ];
    let mut fixed = Map::new();
    for (n, va) in fixed_va {
        fixed.insert(n.into(), json!(seq(va, &mut seqs)?));
    }
    const PN: [&str; 11] = [
        "atk_cooldown",
        "throw_cooldown",
        "guard_cooldown",
        "p_attack",
        "p_throw",
        "p_guard",
        "p_evade",
        "p_reversal",
        "evade_counter",
        "p_stagger_escape",
        "p_ukemi",
    ];
    let params = |va: usize| -> Result<Value> {
        let mut m = Map::new();
        for i in 0..3 {
            m.insert(PN[i].into(), json!(rd_u16(elf, va - VA + 2 * i)?));
        }
        for i in 0..8 {
            m.insert(PN[3 + i].into(), json!(u8a(va + 6 + i)?));
        }
        Ok(Value::Object(m))
    };
    let level_params: Vec<Value> = (0..31).map(|i| params(0x3993c0 + 14 * i)).collect::<Result<_>>()?;
    let level_table: Vec<Vec<i8>> = (0..5)
        .map(|r| (0..16).map(|c| u8a(0x51b890 + 16 * r + c).map(|b| b as i8)).collect::<Result<_>>())
        .collect::<Result<_>>()?;
    let mut down = Map::new();
    for (c, cn) in CH.iter().enumerate() {
        let f = |o: usize| -> Result<f64> { Ok(f32::from_bits(u32a(o)?) as f64) };
        down.insert(
            cn.to_string(),
            json!([(f(0x399704 + 12 * c)? * 1e4).round() / 1e4, (f(0x399708 + 12 * c)? * 1e4).round() / 1e4]),
        );
    }
    let b5 = |va: usize| -> Result<Vec<u8>> { (0..5).map(|i| u8a(va + i)).collect() };
    Ok(
        json!({"format": "vf4_cpu_ai", "characters": CH.to_vec(), "level_table": level_table, "level_params": level_params,
        "aggressive_p_attack": b5(0x399848)?, "reversal_base": b5(0x51b8e0)?, "down_attack_window": down,
        "char_tables": char_tables, "lists": lists, "fixed": fixed, "sequences": seqs}),
    )
}

/// The ELF's `.symtab` data and function symbols as (address, size, name), sorted by address (Evolution's
/// SLUS_206.16 is not stripped).
pub fn elf_symbols(elf: &[u8]) -> Result<Vec<(u32, u32, String)>> {
    let (shoff, shnum) = (rd_u32(elf, 0x20)? as usize, rd_u16(elf, 0x30)? as usize);
    let sec = |i: usize, f: usize| rd_u32(elf, shoff + 40 * i + f);
    let mut out = Vec::new();
    for i in 0..shnum {
        if sec(i, 4)? != 2 {
            continue; // SHT_SYMTAB
        }
        let (off, size, link) = (sec(i, 16)? as usize, sec(i, 20)? as usize, sec(i, 24)? as usize);
        let strs = sec(link, 16)? as usize;
        for s in (off..off + size).step_by(16) {
            let (name, value, sz, info) =
                (rd_u32(elf, s)?, rd_u32(elf, s + 4)?, rd_u32(elf, s + 8)?, rd_u8(elf, s + 12)?);
            if name != 0 && matches!(info & 0xf, 1 | 2) {
                out.push((value, sz, cstr(elf, strs + name as usize)));
            }
        }
    }
    if out.is_empty() {
        bail!("no symbol table");
    }
    out.sort();
    Ok(out)
}

/// Evolution's CPU opponent data (rewritten AI: `cpu_*_mode` / `ent*Mode` 0x2d1010..0x2e1e90, RE.md): every data
/// object between `CM_no_act` and `CPU_FORWARD_DIST` (+ `emy_land_time_tbl`) by its symbol name. `CM_*` are pad
/// sequences, VF4's `[pad, frames]` steps ending at frames 0 (G 1, P 2, K 4, toward 0x10, away 0x20, down 0x40,
/// up 0x80); other objects are u32 words, a word pointing at an object's start given as its name. The tables are
/// indexed by character id (`characters`); e.g. `cpu_chara_nrm_tbl` -> `cpu_akira_tbl` -> `CM_P_DP`, ...
pub fn parse_cpu_ai_evo(elf: &[u8]) -> Result<Value> {
    const CH: [&str; 16] = [
        "akira", "sarah", "lau", "shun", "jeffry", "pai", "jacky", "kage", "lion", "wolf", "aoi", "leifei", "vanessa",
        "dural", "goh", "brad",
    ];
    let syms = elf_symbols(elf)?;
    let at = |n: &str| syms.iter().find(|s| s.2 == n).map(|s| s.0).ok_or_else(|| anyhow::anyhow!("no symbol {n}"));
    let (lo, hi) = (at("CM_no_act")?, at("CPU_FORWARD_DIST")? + 8);
    let extra = at("emy_land_time_tbl")?;
    let mut out = Map::new();
    for (a, name, words, w) in named_objects(elf, &syms, |s| (lo..hi).contains(&s.0) || s.0 == extra)? {
        let v = if name.starts_with("CM_") {
            json!({"va": a, "steps": words.chunks_exact(2).take_while(|p| p[1] != 0).map(|p| json!([p[0], p[1]])).collect::<Vec<_>>()})
        } else {
            json!({"va": a, "words": w})
        };
        out.insert(name.to_string(), v);
    }
    // enemy_init_main/enm_rank_set read 31 packed, fourteen-byte rows:
    // three u16 delays and eight byte rates. The generic u32 export above
    // truncates the final two bytes, so it cannot represent the whole table.
    let rates_at = at("cpu_rate_tbl")? as usize - 0xfff80;
    let rates = (0..31)
        .map(|rank| -> Result<Value> {
            let p = rates_at + rank * 14;
            Ok(json!({"delays": [rd_u16(elf, p)?, rd_u16(elf, p + 2)?, rd_u16(elf, p + 4)?],
            "rates": (0..8).map(|i| rd_u8(elf, p + 6 + i)).collect::<Result<Vec<_>>>()?}))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({"format": "vf4evo_cpu_ai", "characters": CH.to_vec(), "objects": out, "rank_parameters": rates}))
}

/// The data objects `pick` takes (a size from the symbol, else up to the next symbol), each as `(va, name, words,
/// words for JSON)`: a word pointing at a picked object's start given as its name.
fn named_objects<'a>(
    elf: &[u8],
    syms: &'a [(u32, u32, String)],
    pick: impl Fn(&(u32, u32, String)) -> bool,
) -> Result<Vec<(u32, &'a str, Vec<u32>, Vec<Value>)>> {
    const VA: usize = 0xfff80;
    let objs: Vec<(u32, u32, &str)> = syms
        .iter()
        .enumerate()
        .filter(|(_, s)| pick(s))
        .map(|(i, s)| {
            let next = syms.get(i + 1).map_or(s.0, |n| n.0);
            (s.0, if s.1 > 0 { s.1 } else { next.saturating_sub(s.0) }, s.2.as_str())
        })
        .filter(|o| o.1 > 0 && !o.2.starts_with('@'))
        .collect();
    let starts: std::collections::BTreeMap<u32, &str> = objs.iter().map(|o| (o.0, o.2)).collect();
    objs.iter()
        .map(|&(a, n, name)| {
            let words: Vec<u32> =
                (0..n as usize / 4).map(|k| rd_u32(elf, a as usize + 4 * k - VA)).collect::<Result<_>>()?;
            let w = words.iter().map(|w| starts.get(w).map_or(json!(w), |s| json!(s))).collect();
            Ok((a, name, words, w))
        })
        .collect()
}

/// Evolution's mode data (docs/modes_evo.md) by symbol name, as `parse_cpu_ai_evo`'s objects: the costume items
/// (`item_all`, `item_<costume>_<position><nn>`, the per-character add lists and Quest prize rates `item_rate_*`,
/// mission prizes), Quest (Kumite) NPCs and tables (`va_npc_*`, `vam_*`, `quest_2_*`, `rank_char_tbl`), Training
/// (`TrnStage`, `trn_*`, `trial*`, `mission*`) and the main menu (`sMainSel_*`). A word pointing at an object's start
/// is its name; one pointing at a C string in the executable, `{"str": ...}`.
pub fn parse_modes_evo(elf: &[u8]) -> Result<Value> {
    const VA: usize = 0xfff80;
    const GROUPS: [(&str, &[&str]); 4] = [
        (
            "items",
            &[
                "item_",
                "itm_",
                "msn_item",
                "mission_item_give_tbl",
                "mission_money_give_tbl",
                "scramble_prize_item",
                "opt_fname_",
            ],
        ),
        (
            "quest",
            &["va_npc_data", "va_npc_go_pattern", "npc_name_tbl", "quest_2_", "vam_", "rank_char_tbl", "mission_one_"],
        ),
        ("training", &["TrnStage", "trn_", "trial", "missionconfig", "mission_title"]),
        ("menu", &["sMainSel_"]),
    ];
    let syms = elf_symbols(elf)?;
    // (SLUS_206.16: every function lies below 0x3b0000, initialised data up to the main section's end 0x59c880)
    let data = |s: &(u32, u32, String)| s.0 >= 0x3b_0000 && s.0.saturating_add(s.1) <= 0x59_c880;
    let string = |w: u32| -> Option<String> {
        let o = (w as usize).checked_sub(VA).filter(|_| (0x10_0000..0x59_c880).contains(&w))?;
        let s = elf.get(o..)?.split(|&b| b == 0).next()?;
        (s.len() >= 2 && s.len() < 64 && s.iter().all(|b| (0x20..0x7f).contains(b)))
            .then(|| String::from_utf8_lossy(s).into_owned())
    };
    let mut out = Map::new();
    for (group, prefixes) in GROUPS {
        let mut objs = Map::new();
        for (a, name, words, mut w) in
            named_objects(elf, &syms, |s| data(s) && prefixes.iter().any(|p| s.2.starts_with(p)))?
        {
            for (v, &x) in w.iter_mut().zip(&words) {
                if v.is_u64() {
                    if let Some(s) = string(x) {
                        *v = json!({"str": s});
                    }
                }
            }
            objs.insert(name.to_string(), json!({"va": a, "words": w}));
        }
        out.insert(group.to_string(), Value::Object(objs));
    }
    Ok(
        json!({"format": "vf4evo_modes", "groups": out, "selector": parse_selector_evo(elf)?, "main_menu": parse_main_menu_evo(elf)?, "free_training": parse_free_training_evo(elf)?}),
    )
}

/// MainSel's direct PS2 sound requests were absent from snd_name_tbl. Resolve
/// the immediate operands here so native menus can use the converted banks.
pub fn parse_main_menu_evo(elf: &[u8]) -> Result<Value> {
    let immediate = |address: usize, register: u32| -> Result<u32> {
        let instruction = rd_u32(elf, address - 0xfff80)?;
        anyhow::ensure!(instruction >> 16 == 0x2400 | register, "unexpected MainSel instruction at {address:x}");
        Ok(instruction & 0xffff)
    };
    let mut cues = Map::new();
    for (name, address) in [
        ("move", 0x25901c),
        ("confirm", 0x259284),
        ("submenu", 0x259454),
        ("open", 0x25c178),
        ("restore", 0x25eac4),
        ("mask", 0x225fdc),
    ] {
        let packed = immediate(address, 4)?;
        let bank = match packed >> 8 {
            8 => "SE_PS2_COMMON",
            9 => "SE_PS2_UNQ_SELECTOR",
            port => anyhow::bail!("unexpected MainSel sound port {port}"),
        };
        cues.insert(name.into(), json!({"request": packed, "bank": bank, "set": 1, "sequence": packed & 0x7f}));
    }
    // vfx_sel_chara_sub: changed character uses sel cursor sound table;
    // deciding requests snd_name_tbl id 0x39d on the system bank (port 0).
    let move_id = u32::from(rd_u16(elf, 0x54c7e8 - 0xfff80)?);
    let confirm_id = immediate(0x23c238, 4)?;
    for (name, id) in [("selector_move", move_id), ("selector_confirm", confirm_id)] {
        let address = 0x5738a0 + id as usize * 16 + 12 - 0xfff80;
        cues.insert(name.into(), json!({"sound_id": id, "bank": "SE_SYSTEM", "set": rd_u16(elf, address)?, "sequence": rd_u16(elf, address + 2)?}));
    }
    anyhow::ensure!(immediate(0x25c154, 4)? == 0x7ffe, "MainSel music is not a stream");
    Ok(json!({
        "source": "SLUS_206.16 Console_MainSel_Update / Init_Second_Req / UpdateList",
        "sounds": cues, "music_stream": immediate(0x25c15c, 5)?,
        "presentation_hz": 60,
        "animation_source": "MoveNearCsr 0x25ac30, DispTitle 0x25a2f0, DispPika 0x259df0, UpdatePosition 0x25f440",
        "additive_images": ["ui/dsp_mainsel/hikari.png"]
    }))
}

/// LibWindow definitions used by frtrCtrlMain. These local symbols do not
/// match the old `trn_` filter, so the raw mode export omitted them entirely.
/// Text ids refer to TRN_FREE.FTS; dimensions exclude the window's frame.
pub fn parse_free_training_evo(elf: &[u8]) -> Result<Value> {
    const VA: usize = 0xfff80;
    let word = |a: usize| rd_u32(elf, a.checked_sub(VA).ok_or_else(|| anyhow::anyhow!("invalid training pointer"))?);
    let mut windows = Map::new();
    for (name, a) in [
        ("root", 0x4c0740),
        ("cpu", 0x4c0800),
        ("actions", 0x4c0830),
        ("counter", 0x4c0860),
        ("details", 0x4c0890),
        ("speed", 0x4c08c0),
        ("display", 0x4c08f0),
        ("position", 0x4c0920),
        ("ring", 0x4c0950),
        ("character_select", 0x4c0980),
        ("main_menu", 0x4c09b0),
        ("record", 0x4c0a00),
        ("record_confirm", 0x4c0a30),
        ("record_save", 0x4c0a60),
        ("playback", 0x4c0ab0),
        ("playback_settings", 0x4c0ae0),
        ("playback_confirm", 0x4c0b10),
        ("record_overwrite", 0x4c0b40),
        ("record_load", 0x4c0b70),
    ] {
        let rows_at = word(a + 24)? as usize;
        let count = word(a + 28)? as usize;
        anyhow::ensure!(count <= 32, "invalid training window row count");
        let mut rows = Vec::new();
        for i in 0..count {
            let (kind, value) = (word(rows_at + i * 8)?, word(rows_at + i * 8 + 4)?);
            if matches!(kind, 3 | 4) {
                let p = value as usize;
                let (choices_at, count) = (word(p + 4)? as usize, (word(p + 12)? & 255) as usize);
                anyhow::ensure!(count <= 32, "invalid training choice count");
                let choices = (0..count).map(|i| word(choices_at + i * 4)).collect::<Result<Vec<_>>>()?;
                rows.push(json!({"kind": "choice", "text": word(p)?, "choices": choices}));
            } else {
                anyhow::ensure!(kind <= 2, "unknown training window row kind {kind}");
                rows.push(json!({"kind": if kind == 1 { "text" } else { "action" }, "text": value}));
            }
        }
        windows.insert(
            name.into(),
            json!({
                "origin": [f32::from_bits(word(a)?), f32::from_bits(word(a+4)?)],
                "size": [f32::from_bits(word(a+12)?), f32::from_bits(word(a+16)?)],
                "centered": word(a+32)? != 0, "rows": rows,
            }),
        );
    }
    let mut states = Vec::new();
    for id in 0..16 {
        let a = 0x4baf70 + id * 12;
        let (p, count) = (word(a)? as usize, word(a + 4)? as usize);
        anyhow::ensure!(count <= 8, "invalid character training state count");
        states.push((0..count).map(|i| word(p + i * 4)).collect::<Result<Vec<_>>>()?);
    }
    let mut edge_positions = Vec::new();
    for side in 0..2 {
        let a = 0x4badc0 + side * 12;
        let p = [f32::from_bits(word(a)?), f32::from_bits(word(a + 4)?), f32::from_bits(word(a + 8)?)];
        anyhow::ensure!(p.iter().all(|v| v.is_finite() && v.abs() < 100.0), "invalid training edge position");
        edge_positions.push(p);
    }
    // lwdDispCommandTex's rectangles in SCROLL/_TRA_COM_PKG. Preserve the
    // command tags in the strings; consumers need these sprites to render
    // commands rather than silently dropping <CMD_P>/<CMD_2P>.
    let mut command_icons = Map::new();
    for (i, key) in ["P", "K", "G", "1", "2", "3", "4", "6", "7", "8", "9", "+"].iter().enumerate() {
        let a = 0x543ac0 + i * 16;
        let r = [
            f32::from_bits(word(a)?),
            f32::from_bits(word(a + 4)?),
            f32::from_bits(word(a + 8)?),
            f32::from_bits(word(a + 12)?),
        ];
        anyhow::ensure!(
            r.iter().all(|v| v.is_finite() && *v >= 0.0)
                && r[2] > 0.0
                && r[3] > 0.0
                && r[0] + r[2] <= 256.0
                && r[1] + r[3] <= 128.0,
            "invalid command icon rectangle"
        );
        command_icons.insert((*key).into(), json!(r));
    }
    let mut sounds = Map::new();
    // LibWindow cursor movement and Free Training's confirm/back calls.
    for (name, address) in [("move", 0x1c0cd8), ("confirm", 0x334264), ("back", 0x334414)] {
        let instruction = word(address)?;
        anyhow::ensure!(instruction >> 16 == 0x2404, "invalid training sound instruction");
        let request = instruction & 0xffff;
        anyhow::ensure!(request >> 8 == 8, "unexpected training sound bank");
        sounds.insert(name.into(), json!({"bank": "SE_PS2_COMMON", "set": 1, "sequence": request & 0x7f}));
    }
    // US LibWindow's alphabetical comment keyboard. Its four sentinel keys
    // are rendered as BS/CLR/SPC/END rather than inserted into the comment.
    let mut keyboard = Vec::new();
    for row in 0..6 {
        let at = (word(0x3e60b0 + row * 4)? as usize)
            .checked_sub(VA)
            .ok_or_else(|| anyhow::anyhow!("invalid keyboard pointer"))?;
        let bytes = elf.get(at..at + 39).ok_or_else(|| anyhow::anyhow!("truncated keyboard row"))?;
        anyhow::ensure!(bytes[38] == 0, "invalid keyboard row terminator");
        let (text, _, errors) = encoding_rs::EUC_JP.decode(&bytes[..38]);
        anyhow::ensure!(!errors && text.chars().count() == 19, "invalid keyboard characters");
        keyboard.push(text.into_owned());
    }
    Ok(
        json!({"windows": windows, "states_by_character": states, "edge_positions": edge_positions, "command_icons": command_icons, "sounds": sounds,
            "action_files": {"keyboard": keyboard, "comment_limit": 15}}),
    )
}

/// Typed selector data. Signed byte offsets are per character and costume,
/// not interchangeable with the roster/profile/name layout ordering.
pub fn parse_selector_evo(elf: &[u8]) -> Result<Value> {
    const VA: usize = 0xfff80;
    let offsets = elf
        .get(0x54cc70 - VA..0x54cc70 - VA + 16 * 8)
        .ok_or_else(|| anyhow::anyhow!("truncated Evolution selector offsets"))?;
    let versus = elf
        .get(0x54cd10 - VA..0x54cd10 - VA + 16 * 16)
        .ok_or_else(|| anyhow::anyhow!("truncated Evolution VS selector offsets"))?;
    let appearances = elf
        .get(0x54c7d0 - VA..0x54c7d0 - VA + 16)
        .ok_or_else(|| anyhow::anyhow!("truncated Evolution selector appearances"))?;
    let mut characters = Vec::new();
    for (id, row) in offsets.chunks_exact(8).enumerate() {
        let profile = rd_u16(elf, 0x4468b0 - VA + id * 2)?;
        let mut names = Vec::new();
        for side in 0..2 {
            let n = rd_u16(elf, 0x446960 - VA + id * 4 + side * 2)?;
            names.push(n.checked_sub(158).filter(|_| n != u16::MAX));
        }
        let costumes: Vec<_> = row
            .chunks_exact(4)
            .map(|c| {
                json!({
                    "portrait": [c[0] as i8, c[1] as i8],
                    "figure": [c[2] as i8, c[3] as i8],
                })
            })
            .collect();
        let sides: Vec<_> = versus[id * 16..id * 16 + 16]
            .chunks_exact(8)
            .map(|side| {
                side.chunks_exact(4)
                    .map(|c| json!({"portrait": [c[0] as i8, c[1] as i8], "figure": [c[2] as i8, c[3] as i8]}))
                    .collect::<Vec<_>>()
            })
            .collect();
        characters.push(json!({"id": id, "profile_frame": profile.checked_sub(88).filter(|_| profile != u16::MAX), "name_frames": names, "costumes": costumes, "versus": sides, "appearance_xor": appearances[id]}));
    }
    // DrawSelTexLoadQueue renders into a 512x320 temporary surface with
    // origin (256,224), then scales that surface about (256,160).
    Ok(json!({"characters": characters, "portrait_base": [300,319], "figure_base": [428,159]}))
}

/// Character id for the 3-letter training file suffix (`AKI`, `SAR`, ...).
pub fn training_char_id(suffix: &str) -> Option<usize> {
    const S: [&str; 13] = ["AKI", "SAR", "LAU", "SHU", "JEF", "PAI", "JAC", "KAG", "LIO", "WOL", "AOI", "LEI", "VAN"];
    S.iter().position(|s| s.eq_ignore_ascii_case(suffix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn le(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn evolution_smoothing_preserves_record_boundaries() {
        let mut bytes = vec![0u8; 16 * 0x5c8];
        for i in 0..16 {
            bytes[i * 0x5c8 + 52..i * 0x5c8 + 56].copy_from_slice(&(i as f32 + 0.5).to_le_bytes());
            bytes[i * 0x5c8 + 1472..i * 0x5c8 + 1476].copy_from_slice(&0.2f32.to_le_bytes());
        }
        bytes[14 * 0x5c8..15 * 0x5c8].fill(0xcd);
        let parsed = parse_smooth_evo(&bytes).unwrap();
        assert_eq!(parsed["poses"].as_array().unwrap().len(), 16);
        assert_eq!(parsed["nodes"][10], 25);
        assert_eq!(parsed["poses"][2]["matrices"][0][13], 2.5);
        assert_eq!(parsed["poses"][15]["matrices"][0][13], 15.5);
        assert!(parsed["poses"][14].is_null());
        assert!(parse_smooth_evo(&bytes[..bytes.len() - 8]).is_err());
        bytes[1472..1476].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(parse_smooth_evo(&bytes).is_err());
    }

    #[test]
    fn names_parse() {
        let mut d = 2u32.to_le_bytes().to_vec();
        d.extend_from_slice(b"AB\0CD_1\0");
        assert_eq!(parse_motion_names(&d).unwrap(), vec!["AB", "CD_1"]);
        assert!(parse_motion_names(&d[..d.len() - 1]).is_err());
    }

    #[test]
    fn common_names_keep_the_uncounted_null_and_final_motion() {
        let mut data = 2u32.to_le_bytes().to_vec();
        data.extend_from_slice(b"NULL\0FIRST\0LAST\0");
        let names = parse_motion_names(&data).unwrap();
        assert_eq!(names, ["NULL", "FIRST", "LAST"]);
        let mut global = GlobalMotionNames::new();
        global.add(0, names);
        assert_eq!(global.get(2), Some("LAST"));
        assert!(parse_motion_names(&data[..data.len() - 1]).is_err());
    }

    #[test]
    fn evolution_resistance_retains_contact_data_and_full_state_flags() {
        let mut words = vec![0u32; 19];
        words[0] = 8;
        words[1] = u32::MAX;
        words[4] = 28;
        words[7] = 56;
        words[8] = 40;
        words[9] = 72;
        words[10] = 26;
        words[14] = 0x0100_0001;
        words[15] = 0x0132_1e05;
        words[16] = 12;
        words[17] = 0.5f32.to_bits();
        words[18] = 0x8000_0008;
        let parsed = parse_mothead_evo(&le(&words), &["RESIST".into()], 1, &GlobalMotionNames::new()).unwrap();
        let setup = &parsed["motions"][0]["setup"];
        assert_eq!(setup[0]["kind"], "resist");
        assert_eq!(setup[0]["mask"], "0x01000001");
        assert_eq!(setup[0]["damage_floor"], 5);
        assert_eq!(setup[0]["damage_limit"], 30);
        assert_eq!(setup[0]["damage_percent"], 50);
        assert_eq!(setup[0]["reject_knockdown"], 1);
        assert_eq!(setup[0]["slow_frames"], 12);
        assert_eq!(setup[0]["slow_rate"], 0.5);
        assert_eq!(setup[1]["flags"], "0x80000008");
        assert_eq!(setup[1]["u16_0"], 8);
    }

    #[test]
    fn motion_link_keeps_signed_transition_frame() {
        let mut words = vec![0u32; 16];
        words[0] = 8;
        words[1] = u32::MAX;
        words[4] = 28;
        words[7] = 40;
        words[8] = 10;
        words[10] = 1;
        words[11] = 0xabcd_ffff;
        words[12] = 5950;
        let parsed = parse_mothead_evo(&le(&words), &["JDK_DWN_ATK".into()], 5948, &GlobalMotionNames::new()).unwrap();
        let link = &parsed["motions"][0]["setup"][0];
        assert_eq!(link["result_mask"], 1);
        assert_eq!(link["frame"], -1);
        assert_eq!(link["u32_4"], 0xabcd_ffffu32);
        assert_eq!(link["motion"]["id"], 5950);
    }

    #[test]
    fn evolution_facing_control_preserves_frame_and_mode() {
        for mode in 0..6u32 {
            let mut words = vec![0u32; 12];
            words[0] = 8;
            words[1] = u32::MAX;
            words[5] = 28;
            words[7] = 44;
            words[8] = 10;
            words[11] = 17 | (mode << 16);
            let parsed = parse_mothead_evo(&le(&words), &["FACING".into()], 1, &GlobalMotionNames::new()).unwrap();
            let event = &parsed["motions"][0]["timeline"][0];
            assert_eq!(event["kind"], "revise");
            assert_eq!(event["frame"], 17);
            assert_eq!(event["mode"], mode);
        }
    }

    #[test]
    fn mothead_minimal() {
        // 1 motion: offsets [0x08], -1; struct at 0x08; setup list at 0x1c; records after.
        let mut w = vec![0u32; 32];
        w[0] = 0x08;
        w[1] = 0xffff_ffff;
        // struct at word 2: flags, flags2, A, B, C
        w[2] = 0x4001;
        w[4] = 0x1c; // A list at byte 0x1c = word 7
        w[5] = 0x30; // B list at word 12
        w[7] = 0x40; // -> attack window at word 16
        w[8] = 1;
        w[9] = 0x48; // -> attack at word 18
        w[10] = 3;
        w[11] = 0;
        w[12] = 0x58; // -> timeline sound at word 22
        w[13] = 1;
        w[14] = 0;
        w[16] = 12 | (14 << 16); // hit 12..14
        w[17] = 24;
        w[18] = 0x02 | (0x05 << 8) | (0x01 << 16); // attr 2, reaction 5, high
        w[19] = 12 << 16; // damage 12
        w[22] = 11 | (733 << 16);
        let d = le(&w);
        let mut g = GlobalMotionNames::new();
        g.add(0x395, vec!["JAB".into()]);
        let v = parse_mothead(&d, &["JAB".into()], 0x395, &g).unwrap();
        let m = &v["motions"][0];
        assert_eq!(m["frame_data"]["hit_start"], 12);
        assert_eq!(m["frame_data"]["hit_end"], 14);
        assert_eq!(m["frame_data"]["damage"], 12);
        assert_eq!(m["frame_data"]["hit_level"], "high");
        assert_eq!(m["timeline"][0]["frame"], 11);
        assert_eq!(m["timeline"][0]["sound_id"], 733);
    }

    #[test]
    fn evolution_attack_sound_keeps_kind_id_and_result_mask() {
        let mut words = vec![0u32; 13];
        words[0] = 8;
        words[1] = u32::MAX;
        words[4] = 28;
        words[7] = 40;
        words[8] = 35;
        words[10] = 2;
        words[11] = 814;
        words[12] = 0x20;
        let data = le(&words);
        let parsed = parse_mothead_evo(&data, &["CONTACT".into()], 1, &GlobalMotionNames::new()).unwrap();
        let event = &parsed["motions"][0]["setup"][0];
        assert_eq!(event["kind"], "attack_sound");
        assert_eq!(event["sound_kind"], 2);
        assert_eq!(event["sound_id"], 814);
        assert_eq!(event["result_mask"], "0x00000020");
        assert!(parse_mothead_evo(&data[..51], &["CONTACT".into()], 1, &GlobalMotionNames::new()).is_err());
    }

    #[test]
    fn evolution_target_exports_full_wall_and_jump_parameters() {
        let mut words = vec![0u32; 18];
        words[0] = 8;
        words[1] = u32::MAX;
        words[5] = 28;
        words[7] = 40;
        words[8] = 22;
        words[10] = 1 | (20 << 16);
        words[11] = 10;
        for (i, value) in [-2.0f32, 3.0, 0.25, -0.5, 0.4, 18.0].into_iter().enumerate() {
            words[12 + i] = value.to_bits();
        }
        let data = le(&words);
        let parsed = parse_mothead_evo(&data, &["WALL_JUMP".into()], 1, &GlobalMotionNames::new()).unwrap();
        let event = &parsed["motions"][0]["timeline"][0];
        assert_eq!(event["kind"], "target");
        assert_eq!(event["frame"], 1);
        assert_eq!(event["end_frame"], 20);
        assert_eq!(event["flags"], 10);
        assert_eq!(event["min_distance"], -2.0);
        assert_eq!(event["max_distance"], 3.0);
        assert_eq!(event["offset_x"], 0.25);
        assert_eq!(event["offset_z"], -0.5);
        assert_eq!(event["distance_offset"], 0.4);
        assert_eq!(event["vertical_speed"], 18.0);
        assert!(parse_mothead_evo(&data[..71], &["WALL_JUMP".into()], 1, &GlobalMotionNames::new()).is_err());
    }

    #[test]
    fn evolution_timed_turn_retains_frame_and_signed_angle() {
        let mut words = vec![0u32; 11];
        words[0] = 8;
        words[1] = u32::MAX;
        words[5] = 28;
        words[7] = 40;
        words[8] = 3;
        words[10] = 40 | (0x8000 << 16);
        let data = le(&words);
        let parsed = parse_mothead_evo(&data, &["TURNING_KICK".into()], 1, &GlobalMotionNames::new()).unwrap();
        let event = &parsed["motions"][0]["timeline"][0];
        assert_eq!(event["kind"], "turn");
        assert_eq!(event["frame"], 40);
        assert_eq!(event["value"], -32768);
        assert!(parse_mothead_evo(&data[..43], &["TURNING_KICK".into()], 1, &GlobalMotionNames::new()).is_err());
    }

    #[test]
    fn evolution_next_motion_preserves_request_and_counter() {
        let mut words = vec![0u32; 13];
        words[0] = 8;
        words[1] = u32::MAX;
        words[4] = 28;
        words[7] = 40;
        words[10] = 0x4000_16d7;
        words[11] = 0x16d8_ffff;
        words[12] = 0xffff;
        let data = le(&words);
        let parsed = parse_mothead_evo(&data, &["CLINCH".into()], 1, &GlobalMotionNames::new()).unwrap();
        let event = &parsed["motions"][0]["setup"][0];
        assert_eq!(event["next"], "0x400016d7");
        assert_eq!(event["limit"], 65535);
        assert_eq!(event["alternate"]["id"], 5848);
        assert_eq!(event["increment"], -1);
        assert!(parse_mothead_evo(&data[..49], &["CLINCH".into()], 1, &GlobalMotionNames::new()).is_err());
        assert_eq!(pad_notation(0x800), "2");
        assert_eq!(pad_notation(0x400), "8");
    }

    #[test]
    fn evolution_reads_the_opponents_stun_and_what_follows_it() {
        let mut words = vec![0u32; 18];
        words[0] = 8;
        words[1] = u32::MAX;
        words[2] = 1;
        words[5] = 28;
        words[7] = 48;
        words[8] = 31;
        // frame 12: 20 frames more when the result has bit 0x40; then the effect 5 at node 9 without a light
        (words[12], words[13]) = (12 | (20 << 16), 0x40);
        let parsed = parse_mothead_evo(&le(&words), &["STUN".into()], 4251, &GlobalMotionNames::new()).unwrap();
        let event = &parsed["motions"][0]["timeline"][0];
        assert_eq!((&event["kind"], &event["frame"], &event["stun"]), (&json!("opponent_stun"), &json!(12), &json!(20)));
        assert!(event["mask"].to_string().contains("40"), "{event}");
        words[8] = 33;
        (words[12], words[13]) = (12 | (5 << 16), 9);
        let parsed = parse_mothead_evo(&le(&words), &["SPARK".into()], 4251, &GlobalMotionNames::new()).unwrap();
        let event = &parsed["motions"][0]["timeline"][0];
        assert_eq!((&event["kind"], &event["effect"], &event["node"]), (&json!("effect"), &json!(5), &json!(9)));
    }

    #[test]
    fn evolution_drink_records_are_four_bytes() {
        for (kind, name, payload) in [
            (19, "drink", 3u32 << 16),
            (20, "drink_loss", (1 << 16) | (2 << 24)),
            (21, "opponent_drink_loss", (2 << 16) | (4 << 24)),
        ] {
            let mut words = vec![0u32; 13];
            words[0] = 8;
            words[1] = u32::MAX;
            words[2] = 1;
            words[5] = 28;
            words[7] = 48;
            words[8] = kind;
            words[12] = 30 | payload;
            let bytes = le(&words);
            let names = GlobalMotionNames::new();
            let parsed = parse_mothead_evo(&bytes, &["DRINK".into()], 4251, &names).unwrap();
            let event = &parsed["motions"][0]["timeline"][0];
            assert_eq!(event["kind"], name);
            assert_eq!(event["frame"], 30);
            assert_eq!(
                event["amount"],
                if kind == 19 {
                    3
                } else if kind == 20 {
                    2
                } else {
                    4
                }
            );
            assert_eq!(event["raw"].as_str().unwrap().len(), 8);
            if kind != 19 {
                assert_eq!(event["condition"], kind - 19);
            }
            assert!(parse_mothead_evo(&bytes[..51], &["DRINK".into()], 4251, &names).is_err());
        }
    }

    #[test]
    fn evolution_timed_throw_record_has_its_own_bounds() {
        let mut w = vec![0u32; 16];
        w[0] = 8;
        w[1] = u32::MAX;
        w[2] = 1;
        w[5] = 28;
        w[7] = 48;
        w[8] = 23;
        w[12] = 21 | (2 << 16);
        w[13] = 5975;
        w[14] = 1;
        w[15] = 1.3f32.to_bits();
        let g = GlobalMotionNames::new();
        let data = le(&w);
        let parsed = parse_mothead_evo(&data, &["TACKLE".into()], 5967, &g).unwrap();
        let event = &parsed["motions"][0]["timeline"][0];
        assert_eq!(event["kind"], "throw_check");
        assert_eq!(event["frame"], 21);
        assert_eq!(event["alignment"], 2);
        assert_eq!(event["motion"]["id"], 5975);
        assert_eq!(event["eligibility"], "0x00000001");
        assert_eq!(event["raw"].as_str().unwrap().len(), 32);
        assert!(parse_mothead_evo(&data[..60], &["TACKLE".into()], 5967, &g).is_err());
    }

    #[test]
    fn ctrl_minimal() {
        // sections [0x10, 0x48], 7 entries, header word, code: case(0x15) + motion(2) + goto(0x13)
        let mut w = vec![0x10, 0x4c, 0, 0];
        w.extend_from_slice(&[0x30, 0x0c, 0x0c, 0x0c, 0x0c, 0x0c, 0x0c, 4]);
        w.extend_from_slice(&[0x15, 2, 0x3c, 2, 0x395, 0x13, 0x30]);
        let d = le(&w);
        let mut g = GlobalMotionNames::new();
        g.add(0x395, vec!["AB_031".into()]);
        let v = parse_ctrl(&d, &g).unwrap();
        let s = &v["sections"][0];
        assert_eq!(s["entries"][0], 0x30);
        assert!(s["entries"][1].is_null());
        assert_eq!(s["code"][1]["args"][0]["name"], "AB_031");
        assert_eq!(v["unaligned_targets"], 0);
    }

    #[test]
    fn evolution_throw_change_keeps_its_continuation_and_clear_is_one_word() {
        let mut w = vec![0x10, 0x4c, 0, 0];
        w.extend_from_slice(&[0x30, 0x0c, 0x0c, 0x0c, 0x0c, 0x0c, 0x0c, 0]);
        w.extend_from_slice(&[73, 0x050006bd, 0x40, 74, 75 | (99 << 16), 0, 0]);
        let v = parse_ctrl_evo(&le(&w), &GlobalMotionNames::new()).unwrap();
        let code = v["sections"][0]["code"].as_array().unwrap();
        assert_eq!(code.iter().map(|i| i["off"].as_u64().unwrap()).collect::<Vec<_>>(), [0x30, 0x3c, 0x40, 0x44, 0x48]);
        assert_eq!(code[0]["name"], "change_throw");
        assert_eq!(code[0]["args"], json!([0x050006bd, {"target":0x40}]));
        assert_eq!(code[1]["name"], "clear_command");
        assert_eq!(code[2]["name"], "evo_cmd_id");
        assert_eq!(v["unaligned_targets"], 0);
        // The original VF4 instruction layout remains available.
        assert_eq!(parse_ctrl(&le(&w), &GlobalMotionNames::new()).unwrap()["sections"][0]["code"][1]["off"], 0x38);
    }

    #[test]
    fn evolution_move_numbers_keep_the_second_operand() {
        // The operands deliberately look like valid opcodes. They are move
        // numbers, not instructions or relocated pointers (SLUS_206.16).
        let mut w = vec![0x10, 0x50, 0, 0];
        w.extend_from_slice(&[0x30, 0x0c, 0x0c, 0x0c, 0x0c, 0x0c, 0x0c, 0]);
        w.extend_from_slice(&[75 | (32 << 16), 76 | (33 << 16), 2, 77 | (34 << 16), 19, 2, 0x395, 0]);
        let v = parse_ctrl(&le(&w), &GlobalMotionNames::new()).unwrap();
        let code = v["sections"][0]["code"].as_array().unwrap();
        assert_eq!(code.iter().map(|i| i["off"].as_u64().unwrap()).collect::<Vec<_>>(), [0x30, 0x34, 0x3c, 0x44, 0x4c]);
        assert_eq!(code[1]["args"], json!([2]));
        assert_eq!(code[2]["args"], json!([19]));
        assert_eq!(code[2]["name"], "evo_cmd_id_sel");
    }

    #[test]
    fn demo_and_pad() {
        assert_eq!(pad_notation(0x42), "2P");
        assert_eq!(pad_notation(0x12), "6P");
        assert_eq!(pad_notation(0x53), "3P+G");
        assert_eq!(pad_notation(5), "K+G");
        let d = le(&[0x20, 0x10, 0, 0, 0x42, 3, 0, 0]);
        let v = parse_demo(&d, None).unwrap();
        assert_eq!(v["entries"][0]["steps"][0]["input"], "2P");
        assert_eq!(v["entries"][0]["steps"][0]["frames"], 3);
    }

    #[test]
    fn plain() {
        assert_eq!(plain_command("<KNG_E>From normal stance <CMD_PK4>"), "From normal stance PK4");
    }

    /// Runs against the extracted game files when VF4_FS (dir with MOTHEAD_*.BIN etc.)
    /// and optionally VF4_ELF are set; writes per-character JSON to VF4_CHARLOGIC_OUT.
    #[test]
    #[ignore]
    fn real_files() {
        let Ok(fs) = std::env::var("VF4_FS") else { return };
        let fs = std::path::PathBuf::from(fs);
        let out = std::env::var("VF4_CHARLOGIC_OUT").ok().map(std::path::PathBuf::from);
        let mut g = GlobalMotionNames::new();
        let mut bank_names = Vec::new();
        for b in MOTION_BANKS.iter() {
            let n = parse_motion_names(&std::fs::read(fs.join(format!("MOTDAT_MASK_{}.BIN", b.key))).unwrap()).unwrap();
            assert_eq!(n.len() as u32, b.end - b.first, "{}", b.key);
            g.add(b.id_base(), n.clone());
            bank_names.push(n);
        }
        let lists =
            std::env::var("VF4_ELF").ok().map(|p| parse_training_command_lists(&std::fs::read(p).unwrap()).unwrap());
        for (b, n) in MOTION_BANKS.iter().zip(&bank_names) {
            let d = std::fs::read(fs.join(format!("MOTHEAD_{}.BIN", b.key))).unwrap();
            let mut v = json!({"bank": b.key});
            v["mothead"] = parse_mothead(&d, &n[(b.first - b.id_base()) as usize..], b.first, &g).unwrap();
            if let Some(s) = b.smooth {
                v["smooth"] = parse_smooth(&std::fs::read(fs.join(format!("SMOOTH_{s}.BIN"))).unwrap()).unwrap();
            }
            if let Some(o) = &out {
                crate::util::write_file(
                    &o.join(format!("mothead_{}.json", b.key.to_lowercase())),
                    serde_json::to_string_pretty(&v).unwrap().as_bytes(),
                )
                .unwrap();
            }
        }
        for e in std::fs::read_dir(&fs).unwrap() {
            let p = e.unwrap().path();
            let f = p.file_name().unwrap().to_string_lossy().to_string();
            if f.starts_with("CTRL_") || f.starts_with("CTTR_") {
                let v = parse_ctrl(&std::fs::read(&p).unwrap(), &g).unwrap();
                if let Some(o) = &out {
                    crate::util::write_file(
                        &o.join(f.to_lowercase().replace(".bin", ".json")),
                        serde_json::to_string_pretty(&v).unwrap().as_bytes(),
                    )
                    .unwrap();
                }
            }
        }
        for e in std::fs::read_dir(fs.join("TRAINING")).unwrap() {
            let p = e.unwrap().path();
            let f = p.file_name().unwrap().to_string_lossy().to_string();
            let v = if let Some(sfx) = f.strip_prefix("CMTR_").and_then(|s| s.strip_suffix(".DEMO")) {
                let moves =
                    training_char_id(sfx).and_then(|c| lists.as_ref().map(|l| l["characters"][c]["moves"].clone()));
                parse_demo(&std::fs::read(&p).unwrap(), moves.as_ref()).unwrap()
            } else if f.starts_with("CHECKCOMMAND_") {
                parse_checkcommand(&std::fs::read(&p).unwrap()).unwrap()
            } else {
                continue;
            };
            if let Some(o) = &out {
                crate::util::write_file(
                    &o.join(f.to_lowercase() + ".json"),
                    serde_json::to_string_pretty(&v).unwrap().as_bytes(),
                )
                .unwrap();
            }
        }
        if let (Some(l), Some(o)) = (&lists, &out) {
            crate::util::write_file(
                &o.join("training_command_lists.json"),
                serde_json::to_string_pretty(l).unwrap().as_bytes(),
            )
            .unwrap();
        }
    }
}

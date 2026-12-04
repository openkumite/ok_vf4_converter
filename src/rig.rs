//! VF4 character rig: turns a decoded motion (47 animated nodes) into joint transforms
//! for the character models, reproducing the engine's libmotion code in `SLUS_203.23`.
//!
//! Evidence (VAs in SLUS_203.23; see NOTES.md for the full walk-through):
//! - `0x185718` per-frame driver: `0x185860` (pass 1: FK + aim + two-bone IK, records angles),
//!   `0x185f70` (pass 2: FK of recorded angles, writes reached target positions),
//!   `0x186468` (final recursive pass over the node tree, stores the 31 slot matrices).
//! - Node tree, flags and bone offsets: 40-byte node definitions, one table of 47 per skeleton
//!   type (13 tables listed at `0x4c8368`, chosen by character info byte 45 at `0x4c9c30 + 232*char`).
//! - Matrix stack at VU0 vf20..vf23 (row-vector); rotation `0x101720` = Rz, then Ry, then Rx
//!   prepended, i.e. `R = Rz * Ry * Rx` in column-vector form; angles are s16 (65536 = 2 pi).
//! - Channel order: the engine reads a node's channels for mask bits 0x40,0x20,0x10 (t.x,t.y,t.z)
//!   then 0x08,0x04,0x02 (r.x,r.y,r.z) (`0x1853d0`). `motion.rs` names stream channels by
//!   ascending bit (bit1 = "rx" .. bit6 = "tz"), so names must be remapped (`NodeChannels::from_named`).
//!
//! All matrices here are column-major `[f32; 16]` (glTF layout, `m[col * 4 + row]`), column vectors,
//! Y up, metres, character facing -Z; they are directly comparable to the MTX1 bind matrices.

#![allow(dead_code)]

use crate::motion::TANGENT_FPS;
use std::f32::consts::FRAC_PI_2;

pub type Mat = [f32; 16];

/// Joint names written by the engine (matrix slot -> name table at 0x515410 / 0x40ad60),
/// with the motion node that produces each one (`None` = derived wrist-twist frame).
pub const DRIVEN: [(&str, Option<usize>); 22] = [
    ("STN_MUNE", Some(3)), ("k_mune", Some(7)), ("j_kubi", Some(5)),
    ("k_waki_l", Some(8)), ("j_kata_l", Some(10)), ("j_ude_l", Some(11)), ("k_te_l", Some(12)), ("tekubi_l", None),
    ("k_waki_r", Some(16)), ("j_kata_r", Some(18)), ("j_ude_r", Some(19)), ("k_te_r", Some(20)), ("tekubi_r", None),
    ("k_kosi", Some(25)), ("j_momo_l", Some(27)), ("j_sune_l", Some(28)), ("k_asi_l", Some(30)), ("k_toe_l", Some(31)),
    ("j_momo_r", Some(34)), ("j_sune_r", Some(35)), ("k_asi_r", Some(37)), ("k_toe_r", Some(38)),
];

/// Undriven skin joints of the models (`j_ex_*`, secondary cloth bones driven by other engine code)
/// rigidly follow these driven joints. This is a GUESS from bind positions, not engine evidence.
pub const EX_ATTACH: [(&str, &str); 12] = [
    ("j_ex_03", "k_waki_l"), ("j_ex_04", "k_waki_r"), ("j_ex_05", "j_sune_l"), ("j_ex_06", "j_sune_r"),
    ("j_ex_07", "j_momo_l"), ("j_ex_09", "j_momo_l"), ("j_ex_10", "j_momo_l"), ("j_ex_13", "j_momo_l"),
    ("j_ex_08", "j_momo_r"), ("j_ex_11", "j_momo_r"), ("j_ex_12", "j_momo_r"), ("j_ex_14", "j_momo_r"),
];

/// Skeleton table index per character (character info byte 45). Names as in `motion::FILE_ORDER`
/// (BOZ = executable's "BOZE", BLACK/AYU have no motion file of their own name).
pub fn skeleton_for(character: &str) -> usize {
    match character.to_ascii_uppercase().as_str() {
        "SARAH" => 4,
        "LAU" => 5,
        "SHUN" => 12,
        "JEFFRY" => 2,
        "PAI" => 3,
        "LION" => 6,
        "WOLF" => 7,
        "AOI" => 9,
        "BLACK" | "BLK" | "AYU" => 10,
        "DURAL" | "DUR" => 1,
        "TEST" => 4,
        _ => 0, // AKIRA, JACKY, KAGE, BOZ, COMMON
    }
}

/// Model folder suffix (fs/CH_xxx) to skeleton table.
pub fn skeleton_for_model(ch_dir: &str) -> usize {
    match ch_dir.trim_start_matches("CH_").to_ascii_uppercase().as_str() {
        "AKI" | "JAK" | "KAG" | "BOZ" => 0,
        "SAR" => 4,
        "LAU" => 5,
        "SHN" => 12,
        "JEF" => 2,
        "PAI" => 3,
        "LIO" => 6,
        "WOL" => 7,
        "AOI" => 9,
        "BLK" => 10,
        "DUR" => 1,
        "MUE" => 13,
        _ => 0,
    }
}

/// Bone offsets (node def +8) of the 13 engine skeleton tables (VA 0x4c8368 list), 47 nodes each, and Evolution's
/// Brad's (13: SLUS_206.16's list 0x56db30 holds VF4's 0..7 and 9..12 as its 0..11, Brad's its 12; the character
/// record 0x56df70 + 0x48 x id, byte 0x2d, picks it).
pub const SKELETON_T: [[[f32; 3]; 47]; 14] = [
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.069, 0.0, -0.067], [-0.015, 0.0, -0.153], [0.0, 1e-06, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.069, 0.0, 0.067], [-0.015, 0.0, 0.153], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, -0.19, -0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [0.0, -0.19, 0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.44, 0.0, 0.0], [0.44, 0.0, 0.0], [0.389, 0.0, 0.0], [0.21, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.069, 0.0, -0.067], [-0.04, 0.015, -0.093], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.069, 0.0, 0.067], [-0.04, 0.015, 0.093], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, -0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, 0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.44, 0.0, 0.0], [0.44, 0.0, 0.0], [0.389, 0.0, 0.0], [0.21, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.07245, 0.0, -0.07035], [-0.01575, 0.0, -0.16065], [0.0, 0.0, 0.0], [0.2856, 0.0, 0.0], [0.2856, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.07245, 0.0, 0.07035], [-0.01575, 0.0, 0.16065], [0.0, 0.0, 0.0], [0.2856, 0.0, 0.0], [0.2856, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.1995, -0.0945], [0.0, 0.0, 0.0], [0.4095, 0.0, 0.0], [0.0, 0.0, 0.0], [0.501926, 0.001113, -0.000193], [0.089688, 0.128334, 0.000185], [0.0, 0.0, 0.0], [-1e-06, -0.1995, 0.0945], [0.0, 0.0, 0.0], [0.4095, 0.0, 0.0], [0.0, 0.0, 0.0], [0.501926, 0.001105, 0.000193], [0.089694, 0.128321, -0.000185], [0.0, 0.0, 0.0], [0.2856, 0.0, 0.0], [0.2856, 0.0, 0.0], [0.462, 0.0, 0.0], [0.462, 0.0, 0.0], [0.40845, 0.0, 0.0], [0.2205, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.04, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.068355, 0.0, -0.052153], [-0.080645, 0.0, -0.092847], [0.0, 0.0, 0.0], [0.26384, 0.0, 0.0], [0.26384, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.068355, 0.0, 0.052153], [-0.080646, 0.0, 0.092847], [0.0, 0.0, 0.0], [0.26384, 0.0, 0.0], [0.26384, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, -0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, 0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126001, 0.0], [0.0, 0.0, 0.0], [0.26384, 0.0, 0.0], [0.26384, 0.0, 0.0], [0.44, 0.0, 0.0], [0.44, 0.0, 0.0], [0.389, 0.0, 0.0], [0.21, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.102928, 0.0, -0.067], [-0.005956, 0.0, -0.078], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.102929, 0.0, 0.067], [-0.005956, 0.0, 0.078], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, -0.19, -0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.473246, 0.000154, 0.0], [0.088313, 0.097283, 0.0], [0.0, 0.0, 0.0], [0.0, -0.19, 0.090002], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.473246, 0.000154, 0.0], [0.088313, 0.097283, 0.0], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.44, 0.0, 0.0], [0.44, 0.0, 0.0], [0.389, 0.0, 0.0], [0.21, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.069, 0.0, -0.067], [-0.015, 0.0, -0.128], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.069, 0.0, 0.067], [-0.015, 0.0, 0.128], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, -0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, 0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.44, 0.0, 0.0], [0.44, 0.0, 0.0], [0.389, 0.0, 0.0], [0.21, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.069, 0.0, -0.067], [-0.025, 0.0, -0.104], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.069, 0.0, 0.067], [-0.025, 0.0, 0.104], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, -0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, 0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.44, 0.0, 0.0], [0.44, 0.0, 0.0], [0.389, 0.0, 0.0], [0.21, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.02, 0.02, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.108, 0.0, -0.159999], [0.019799, 0.0, -0.071], [0.0, 0.0, 0.0], [0.2856, 0.0, 0.0], [0.285599, 0.000891, 0.000718], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.108, 0.0, 0.160001], [0.019801, 0.0, 0.071], [0.0, 0.0, 0.0], [0.2856, 0.0, 0.0], [0.285579, -0.002492, -0.000718], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.1995, -0.0945], [0.0, 0.0, 0.0], [0.4095, 0.0, 0.0], [0.0, 0.0, 0.0], [0.50162, 0.00018, 0.0], [0.089728, 0.127472, 4e-06], [0.0, 0.0, 0.0], [-1e-06, -0.1995, 0.0945], [0.0, 0.0, 0.0], [0.4095, 0.0, 0.0], [0.0, 0.0, 0.0], [0.50162, 0.000183, 0.0], [0.089728, 0.127469, 0.0], [0.0, 0.0, 0.0], [0.2856, 0.0, 0.0], [0.2856, 0.0, 0.0], [0.462, 0.0, 0.0], [0.462, 0.0, 0.0], [0.40845, 0.0, 0.0], [0.2205, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.07, 0.0, -0.06], [-0.01232, 0.0, -0.1164], [0.0, 0.0, 0.0], [0.26656, 0.0, 0.0], [0.26656, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.07, 0.0, 0.06], [-0.01232, 0.0, 0.1164], [0.0, 0.0, 0.0], [0.26656, 0.0, 0.0], [0.26656, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, -0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.479999, 0.000349, 0.0], [0.082001, 0.125651, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, 0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.479999, 0.000349, 0.0], [0.082001, 0.125651, 0.0], [0.0, 0.0, 0.0], [0.26656, 0.0, 0.0], [0.26656, 0.0, 0.0], [0.44, 0.0, 0.0], [0.44, 0.0, 0.0], [0.38122, 0.0, 0.0], [0.2058, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.069, 0.0, -0.067], [-0.045, 0.015, -0.073], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.069, 0.0, 0.067], [-0.045, 0.015, 0.073], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, -0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, 0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.44, 0.0, 0.0], [0.44, 0.0, 0.0], [0.389, 0.0, 0.0], [0.21, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.102928, 0.0, -0.067], [-0.005956, 0.0, -0.078], [0.0, 0.0, 0.0], [0.277439, 0.0, 0.0], [0.27744, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.102929, 0.0, 0.067], [-0.005956, 0.0, 0.078], [0.0, 0.0, 0.0], [0.277439, 0.0, 0.0], [0.27744, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, -0.19, -0.09], [0.0, 0.0, 0.0], [0.397801, 0.0, 0.0], [0.0, 0.0, 0.0], [0.47324, 0.0, 0.0], [0.08876, 0.09687, 0.0], [0.0, 0.0, 0.0], [0.0, -0.19, 0.090002], [0.0, 0.0, 0.0], [0.397797, 0.0, 0.0], [0.0, 0.0, 0.0], [0.47324, 0.0, 0.0], [0.08876, 0.09687, 0.0], [0.0, 0.0, 0.0], [0.27744, 0.0, 0.0], [0.27744, 0.0, 0.0], [0.4488, 0.0, 0.0], [0.448801, 0.0, 0.0], [0.396779, 0.0, 0.0], [0.214196, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.207, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.124, 0.0, -0.117], [-0.071, 0.0, -0.136], [0.0, 0.0, 0.0], [0.2992, 0.0, 0.0], [0.2992, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.124, 0.0, 0.117], [-0.071, 0.0, 0.136], [0.0, 0.0, 0.0], [0.2992, 0.0, 0.0], [0.2992, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, -0.16], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, 0.16], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [0.2992, 0.0, 0.0], [0.2992, 0.0, 0.0], [0.44, 0.0, 0.0], [0.44, 0.0, 0.0], [0.389, 0.0, 0.0], [0.21, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.12322, 0.0, -0.06], [-0.01232, 0.0, -0.1164], [0.0, 0.0, 0.0], [0.26656, 0.0, 0.0], [0.26656, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.12322, 0.0, 0.06], [-0.01232, 0.0, 0.1164], [0.0, 0.0, 0.0], [0.26656, 0.0, 0.0], [0.26656, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, -0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.479999, 0.000349, 0.0], [0.082001, 0.125651, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, 0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.479999, 0.000349, 0.0], [0.082001, 0.125651, 0.0], [0.0, 0.0, 0.0], [0.26656, 0.0, 0.0], [0.26656, 0.0, 0.0], [0.44, 0.0, 0.0], [0.44, 0.0, 0.0], [0.38122, 0.0, 0.0], [0.2058, 0.0, 0.0], [0.0, 0.0, 0.0]],
    [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.032855, -0.001423, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.079, 0.0, -0.117], [-0.025, 0.0, -0.079], [0.0, 0.0, 0.0], [0.252, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-0.079, 0.0, 0.117], [-0.025, 0.0, 0.079], [0.0, 0.0, 0.0], [0.252, 0.0, 0.0], [0.272, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, -0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [-1e-06, -0.19, 0.09], [0.0, 0.0, 0.0], [0.39, 0.0, 0.0], [0.0, 0.0, 0.0], [0.44, 0.0, 0.0], [0.122, 0.126, 0.0], [0.0, 0.0, 0.0], [0.272, 0.0, 0.0], [0.272, 0.0, 0.0], [0.44, 0.0, 0.0], [0.44, 0.0, 0.0], [0.389, 0.0, 0.0], [0.21, 0.0, 0.0], [0.0, 0.0, 0.0]],
];

// ------------------------------------------------------------------ keys and channels

/// One key as decoded by `motion.rs`: (frame, value, in tangent, out tangent); tangents per second.
pub type Key = (u16, f32, f32, f32);

/// Cubic Hermite as Evolution's `calc_spline16` 0x2a9880 (tangents x the key span), clamped to the first/last key.
pub fn eval_keys(keys: &[Key], frame: f32) -> f32 {
    let Some(first) = keys.first() else { return 0.0 };
    if frame <= first.0 as f32 {
        return first.1;
    }
    for w in keys.windows(2) {
        let (a, b) = (w[0], w[1]);
        if frame <= b.0 as f32 {
            let df = (b.0 as f32 - a.0 as f32).max(1.0);
            let t = (frame - a.0 as f32) / df;
            let dt = df / TANGENT_FPS;
            let (t2, t3) = (t * t, t * t * t);
            return (2.0 * t3 - 3.0 * t2 + 1.0) * a.1
                + (3.0 * t2 - 2.0 * t3) * b.1
                + dt * ((t3 - 2.0 * t2 + t) * a.3 + (t3 - t2) * b.2);
        }
    }
    keys[keys.len() - 1].1
}

/// Per motion node, its (translation, rotation) of one frame.
pub type Sampled = [([f32; 3], [f32; 3]); 47];

/// Evolution's `mot_calc_mirror` (SLUS_206.16 0x2aa8b0, the fighter's F+0x306 & 0x10: the other stance): the sampled
/// nodes mirrored across the character's x = 0 plane before the pose is built. In its order: `mirror_trns_unit`
/// 0x45dab0 (`swap_trans`: two nodes' translations swapped, x negated), `mirror_rot_unit` 0x45da50 (`mirror_ang`: per
/// angle 1 negated, 2 pi minus it), `mirror_swap_unit` 0x45da80 (`swap_angle`: left / right swapped, x and y negated).
pub fn mirror(v: &mut Sampled) {
    for (a, b, neg_x) in [(0, 0, true), (46, 46, true), (44, 44, true), (45, 45, true), (40, 41, true), (21, 13, false), (42, 43, true)] {
        let (ta, tb) = (v[a].0, v[b].0);
        let x = if neg_x { -1.0 } else { 1.0 };
        v[a].0 = [tb[0] * x, tb[1], tb[2]];
        v[b].0 = [ta[0] * x, ta[1], ta[2]];
    }
    for (n, ops) in [(0, [0, 1, 1]), (1, [0, 1, 1]), (2, [1, 2, 1]), (3, [0, 1, 0]), (7, [1, 1, 0]), (4, [0, 2, 0]), (5, [0, 0, 2]), (25, [1, 2, 1])] {
        for (k, op) in ops.into_iter().enumerate() {
            let r = &mut v[n].1[k];
            *r = match op {
                1 => -*r,
                2 => core::f32::consts::PI - *r,
                _ => *r,
            };
        }
    }
    for (a, b) in [(16, 8), (17, 9), (18, 10), (19, 11), (20, 12), (33, 26), (34, 27), (35, 28), (37, 30), (38, 31)] {
        let (ra, rb) = (v[a].1, v[b].1);
        v[a].1 = [-rb[0], -rb[1], rb[2]];
        v[b].1 = [-ra[0], -ra[1], ra[2]];
    }
}

/// Per node, engine-semantic channels: index 0..3 = translation x,y,z, 3..6 = rotation x,y,z (radians).
#[derive(Clone, Default)]
pub struct NodeChannels {
    pub nodes: Vec<[Option<Vec<Key>>; 6]>,
    pub frames: u32,
}

impl NodeChannels {
    /// Build from channels named the way `motion.rs` names them (stream order, `kind` in
    /// sx/sy/sz/rx/ry/rz/tx/ty/tz/e*). Names are reinterpreted as mask bits and re-assigned in the
    /// engine's read order. Scale and extra channels are dropped (the body rig never reads them).
    pub fn from_named<'a>(frames: u32, chans: impl IntoIterator<Item = (u8, &'a str, Vec<Key>)>) -> Self {
        let mut per: Vec<Vec<(u32, Vec<Key>)>> = vec![vec![]; 47];
        for (node, kind, keys) in chans {
            let bit = match kind {
                "rx" => 1,
                "ry" => 2,
                "rz" => 3,
                "tx" => 4,
                "ty" => 5,
                "tz" => 6,
                _ => continue,
            };
            if (node as usize) < 47 {
                per[node as usize].push((bit, keys));
            }
        }
        let mut nodes: Vec<[Option<Vec<Key>>; 6]> = (0..47).map(|_| Default::default()).collect();
        for (n, list) in per.into_iter().enumerate() {
            let mut bits: Vec<u32> = list.iter().map(|x| x.0).collect();
            bits.sort_unstable_by(|a, b| b.cmp(a)); // engine reads bit 6 first
            for ((_, keys), bit) in list.into_iter().zip(bits) {
                // bit 6,5,4 -> t.x,t.y,t.z ; bit 3,2,1 -> r.x,r.y,r.z
                let slot = if bit >= 4 { (6 - bit) as usize } else { 3 + (3 - bit) as usize };
                nodes[n][slot] = Some(keys);
            }
        }
        NodeChannels { nodes, frames }
    }

    /// Build from channels named by `motion.rs` (engine semantics: tx/ty/tz, rx/ry/rz).
    /// Scale and extra channels are dropped (the body rig never reads them).
    pub fn from_engine<'a>(frames: u32, chans: impl IntoIterator<Item = (u8, &'a str, Vec<Key>)>) -> Self {
        let mut nodes: Vec<[Option<Vec<Key>>; 6]> = (0..47).map(|_| Default::default()).collect();
        for (node, kind, keys) in chans {
            let slot = match kind {
                "tx" => 0,
                "ty" => 1,
                "tz" => 2,
                "rx" => 3,
                "ry" => 4,
                "rz" => 5,
                _ => continue,
            };
            if (node as usize) < 47 {
                nodes[node as usize][slot] = Some(keys);
            }
        }
        NodeChannels { nodes, frames }
    }

    /// Every node's (translation, rotation) at `frame`.
    pub fn sample(&self, frame: f32) -> Sampled {
        let mut out = [([0.0; 3], [0.0; 3]); 47];
        for (n, ch) in self.nodes.iter().enumerate().take(47) {
            for (i, c) in ch.iter().enumerate() {
                let v = c.as_ref().map(|k| eval_keys(k, frame)).unwrap_or(0.0);
                if i < 3 { out[n].0[i] = v } else { out[n].1[i - 3] = v }
            }
        }
        out
    }
}

// ------------------------------------------------------------------ matrix helpers

pub fn identity() -> Mat {
    let mut m = [0.0; 16];
    m[0] = 1.0;
    m[5] = 1.0;
    m[10] = 1.0;
    m[15] = 1.0;
    m
}
pub fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut m = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            m[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    m
}
fn trans(v: [f32; 3]) -> Mat {
    let mut m = identity();
    m[12] = v[0];
    m[13] = v[1];
    m[14] = v[2];
    m
}
fn rot(axis: usize, a: f32) -> Mat {
    let (s, c) = a.sin_cos();
    let mut m = identity();
    let (i, j) = match axis {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    };
    m[i * 4 + i] = c;
    m[j * 4 + j] = c;
    m[i * 4 + j] = s; // column i, row j
    m[j * 4 + i] = -s;
    m
}
/// Engine Euler rotation (0x101720): R = Rz(z) * Ry(y) * Rx(x).
pub fn euler(r: [f32; 3]) -> Mat {
    mul(&mul(&rot(2, r[2]), &rot(1, r[1])), &rot(0, r[0]))
}
fn point(m: &Mat, p: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|r| m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r])
}
/// Rigid inverse transform of a point (engine 0x219f80).
fn to_local(m: &Mat, p: [f32; 3]) -> [f32; 3] {
    let d = [p[0] - m[12], p[1] - m[13], p[2] - m[14]];
    [0, 1, 2].map(|c| m[c * 4] * d[0] + m[c * 4 + 1] * d[1] + m[c * 4 + 2] * d[2])
}
/// Rigid inverse (rotation transpose).
pub fn rigid_inverse(m: &Mat) -> Mat {
    let mut o = identity();
    for c in 0..3 {
        for r in 0..3 {
            o[c * 4 + r] = m[r * 4 + c];
        }
    }
    let t = [m[12], m[13], m[14]];
    for r in 0..3 {
        o[12 + r] = -(o[r] * t[0] + o[4 + r] * t[1] + o[8 + r] * t[2]);
    }
    o
}
/// General 4x4 inverse (used for bind matrices, which may carry scale).
pub fn inverse(m: &Mat) -> Mat {
    let mut a = [[0f64; 8]; 4];
    for r in 0..4 {
        for c in 0..4 {
            a[r][c] = m[c * 4 + r] as f64;
        }
        a[r][4 + r] = 1.0;
    }
    for c in 0..4 {
        let p = (c..4).max_by(|&x, &y| a[x][c].abs().total_cmp(&a[y][c].abs())).unwrap();
        a.swap(c, p);
        let pv = a[c][c];
        if pv.abs() < 1e-12 {
            return identity();
        }
        for x in a[c].iter_mut() {
            *x /= pv;
        }
        for r in 0..4 {
            if r != c {
                let f = a[r][c];
                for k in 0..8 {
                    a[r][k] -= f * a[c][k];
                }
            }
        }
    }
    let mut o = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            o[c * 4 + r] = a[r][4 + c] as f32;
        }
    }
    o
}
/// Aim (engine 0x186ea0): rotZ(atan2(y, x)) then rotY(atan2(-z, |xy|)); local +X points along v.
fn aim(v: [f32; 3]) -> Mat {
    mul(&rot(2, v[1].atan2(v[0])), &rot(1, (-v[2]).atan2(v[0].hypot(v[1]))))
}
fn cos_rule(a: f32, b: f32, c: f32) -> f32 {
    if a * b <= 1e-12 {
        return 1.0;
    }
    ((a * a + b * b - c * c) / (2.0 * a * b)).clamp(-1.0, 1.0)
}

/// Translation, rotation quaternion (x, y, z, w) and scale of an affine matrix.
pub fn decompose(m: &Mat) -> ([f32; 3], [f32; 4], [f32; 3]) {
    let col = |c: usize| [m[c * 4], m[c * 4 + 1], m[c * 4 + 2]];
    let len = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let s = [len(col(0)), len(col(1)), len(col(2))];
    let r = |row: usize, c: usize| m[c * 4 + row] / if s[c] > 0.0 { s[c] } else { 1.0 };
    let tr = r(0, 0) + r(1, 1) + r(2, 2);
    let q = if tr > 0.0 {
        let k = (tr + 1.0).sqrt() * 2.0;
        [(r(2, 1) - r(1, 2)) / k, (r(0, 2) - r(2, 0)) / k, (r(1, 0) - r(0, 1)) / k, 0.25 * k]
    } else if r(0, 0) > r(1, 1) && r(0, 0) > r(2, 2) {
        let k = (1.0 + r(0, 0) - r(1, 1) - r(2, 2)).sqrt() * 2.0;
        [0.25 * k, (r(0, 1) + r(1, 0)) / k, (r(0, 2) + r(2, 0)) / k, (r(2, 1) - r(1, 2)) / k]
    } else if r(1, 1) > r(2, 2) {
        let k = (1.0 + r(1, 1) - r(0, 0) - r(2, 2)).sqrt() * 2.0;
        [(r(0, 1) + r(1, 0)) / k, 0.25 * k, (r(1, 2) + r(2, 1)) / k, (r(0, 2) - r(2, 0)) / k]
    } else {
        let k = (1.0 + r(2, 2) - r(0, 0) - r(1, 1)).sqrt() * 2.0;
        [(r(0, 2) + r(2, 0)) / k, (r(1, 2) + r(2, 1)) / k, 0.25 * k, (r(1, 0) - r(0, 1)) / k]
    };
    let n = (q.iter().map(|x| x * x).sum::<f32>()).sqrt();
    ([m[12], m[13], m[14]], q.map(|x| x / n), s)
}

// ------------------------------------------------------------------ the rig

/// Node tree of the body rig (node definition links, identical in all 13 tables).
/// Children of each node in evaluation order.
pub const LINKS: [(usize, &[usize]); 25] = [
    (0, &[46]), (46, &[1]), (1, &[2, 25]), (2, &[3]), (3, &[44]), (44, &[4, 7, 8, 16]), (4, &[5]), (5, &[45]),
    (8, &[9]), (9, &[10]), (10, &[11]), (11, &[41, 12, 13]), (16, &[17]), (17, &[18]), (18, &[19]),
    (19, &[40, 20, 21]), (25, &[26, 33]), (26, &[27]), (27, &[28]), (28, &[43, 30]), (30, &[31]),
    (33, &[34]), (34, &[35]), (35, &[42, 37]), (37, &[38]),
];

/// World (character space) matrices of a posed frame.
pub struct Posed {
    /// per motion node (0..47); untouched nodes stay identity
    pub nodes: [Mat; 47],
    pub tekubi_l: Mat,
    pub tekubi_r: Mat,
}

impl Posed {
    /// World matrix of a driven joint name (see `DRIVEN`), or of node 0 for "root".
    pub fn joint(&self, name: &str) -> Option<Mat> {
        match name {
            "tekubi_l" => return Some(self.tekubi_l),
            "tekubi_r" => return Some(self.tekubi_r),
            "root" => return Some(self.nodes[0]),
            _ => {}
        }
        DRIVEN.iter().find(|d| d.0 == name).and_then(|d| d.1).map(|n| self.nodes[n])
    }
}

/// Evaluate one frame (60 fps frame units, fractional allowed) with skeleton table `skel` (0..13).
/// Reproduces the engine's final pass (0x186468) for a single motion with no blending, no
/// head look-at, no ground/height adjustment and no grab overrides.
pub fn pose_world(skel: usize, ch: &NodeChannels, frame: f32) -> Posed {
    pose_sampled(skel, &ch.sample(frame))
}

/// (node, parent, whether the node's bone offset sits between them) in the order `pose_table` builds them
const CHAIN: [(usize, usize, bool); 32] = [
    (2, 1, false), (3, 2, false), (44, 3, true), (4, 44, true), (5, 4, false), (45, 5, true), (7, 44, false),
    (8, 44, true), (9, 8, true), (10, 9, false), (11, 10, true), (41, 11, true), (12, 11, true),
    (16, 44, true), (17, 16, true), (18, 17, false), (19, 18, true), (40, 19, true), (20, 19, true),
    (25, 1, false), (26, 25, true), (27, 26, false), (28, 27, true), (43, 28, true), (30, 28, true), (31, 30, true),
    (33, 25, true), (34, 33, false), (35, 34, true), (42, 35, true), (37, 35, true), (38, 37, true),
];

/// `pose_world` of nodes already sampled (and perhaps mirrored).
/// The PS2 solves the pose with skeleton table 0 always (`mot_calc_ctrl` 0x2ac960 hands `motion_calc_cmn` 0x5597d0,
/// whose node defs the aims and the IK, `mot_calc_joint_gc` / `_l`, take their lengths from); the character's own
/// table (record byte 0x2d, F+0x4d0) only places the bones when drawn: so its nodes keep table 0's local rotations
/// on its own offsets (Brad's arms: table 0's 0.272 upper arm in the IK, his 0.252 drawn).
pub fn pose_sampled(skel: usize, v: &Sampled) -> Posed {
    let posed = pose_table(&SKELETON_T[0], v);
    let d = &SKELETON_T[skel.min(SKELETON_T.len() - 1)];
    if skel == 0 {
        return posed;
    }
    let (w0, mut w) = (posed.nodes, posed.nodes);
    let off = |m: &Mat, d: &[[f32; 3]; 47], n: usize, o: bool| if o { mul(m, &trans(d[n])) } else { *m };
    for &(n, p, o) in &CHAIN {
        let local = mul(&rigid_inverse(&off(&w0[p], &SKELETON_T[0], n, o)), &w0[n]);
        w[n] = mul(&off(&w[p], d, n, o), &local);
    }
    // (the wrist frames hang on the hand nodes' parents as the hands do)
    let tek = [(11, 12, posed.tekubi_l), (19, 20, posed.tekubi_r)].map(|(p, hand, t)| {
        let local = mul(&rigid_inverse(&off(&w0[p], &SKELETON_T[0], hand, true)), &t);
        mul(&off(&w[p], d, hand, true), &local)
    });
    Posed { nodes: w, tekubi_l: tek[0], tekubi_r: tek[1] }
}

/// The pose with skeleton table `d`'s offsets and lengths.
fn pose_table(d: &[[f32; 3]; 47], v: &Sampled) -> Posed {
    let (t, r) = (|n: usize| v[n].0, |n: usize| v[n].1);
    let mut w = [identity(); 47];
    w[0] = mul(&trans(t(0)), &euler(r(0)));
    w[46] = mul(&w[0], &trans(t(46)));
    w[1] = mul(&w[46], &euler(r(1)));
    let root = w[0];
    let target = |n: usize| point(&root, t(n)); // targets 40..46 are in node-0 space
    // FK node: optional bone offset (flag 0x100), then animated rotation (flag 0x800)
    let fk = |w: &mut [Mat; 47], p: usize, n: usize, offset: bool| {
        let mut m = w[p];
        if offset {
            m = mul(&m, &trans(d[n]));
        }
        w[n] = mul(&m, &euler(r(n)));
    };
    let aim_at = |w: &mut [Mat; 47], p: usize, n: usize, tgt: usize| {
        w[n] = mul(&w[p], &aim(to_local(&w[p], target(tgt))));
    };
    // two-bone IK (0x00800000 upper / 0x00200000 lower); side flags from node def +4
    let ik = |w: &mut [Mat; 47], p: usize, up: usize, lo: usize, tgt: usize, s_up: f32, s_lo: f32| {
        let (a, b) = (d[lo][0], d[tgt][0]);
        let lv = to_local(&w[p], target(tgt));
        let dist = (lv[0] * lv[0] + lv[1] * lv[1] + lv[2] * lv[2]).sqrt();
        let ca = cos_rule(a, dist, b);
        let sa = (1.0 - ca * ca).max(0.0).sqrt() * s_up;
        w[up] = mul(&w[p], &mul(&aim(lv), &rot(2, sa.atan2(ca))));
        let cc = cos_rule(a, b, dist);
        let sc = (1.0 - cc * cc).max(0.0).sqrt() * s_lo;
        w[lo] = mul(&mul(&w[up], &trans(d[lo])), &rot(2, sc.atan2(-cc)));
        w[tgt] = mul(&w[lo], &trans(d[tgt]));
    };
    fk(&mut w, 1, 2, false);
    aim_at(&mut w, 2, 3, 44);
    w[44] = mul(&w[3], &trans(d[44]));
    fk(&mut w, 44, 4, true);
    aim_at(&mut w, 4, 5, 45);
    w[45] = mul(&w[5], &trans(d[45]));
    fk(&mut w, 44, 7, false);
    let mut tek = [identity(); 2];
    for (k, (s8, s9, s10, s11, hand, tgt)) in [(8, 9, 10, 11, 12, 41), (16, 17, 18, 19, 20, 40)].into_iter().enumerate() {
        fk(&mut w, 44, s8, true);
        fk(&mut w, s8, s9, true);
        ik(&mut w, s9, s10, s11, tgt, -1.0, 1.0);
        let wrist = mul(&w[s11], &trans(d[hand]));
        let rh = euler(r(hand));
        w[hand] = mul(&wrist, &rh);
        // 0x186c0c: tekubi = wrist frame rolled about X by the hand's roll
        let (vy, vz) = (rh[9], rh[10]);
        tek[k] = mul(&wrist, &rot(0, vz.abs().atan2(vy) - FRAC_PI_2));
    }
    fk(&mut w, 1, 25, false);
    for (s26, s27, s28, s30, s31, tgt) in [(26, 27, 28, 30, 31, 43), (33, 34, 35, 37, 38, 42)] {
        fk(&mut w, 25, s26, true);
        ik(&mut w, s26, s27, s28, tgt, 1.0, -1.0);
        fk(&mut w, s28, s30, true);
        fk(&mut w, s30, s31, true);
    }
    Posed { nodes: w, tekubi_l: tek[0], tekubi_r: tek[1] }
}

/// A model joint as needed for posing: name, glTF-layout inverse bind matrix and parent index
/// (the hierarchy the exported glTF uses; any tree works, local transforms are derived from it).
pub struct JointIn<'a> {
    pub name: &'a str,
    pub inv_bind: Mat,
    pub parent: Option<usize>,
}

/// Local TRS for one joint, relative to its parent in the given hierarchy.
#[derive(Clone, Copy, Debug)]
pub struct Trs {
    pub t: [f32; 3],
    pub r: [f32; 4],
    pub s: [f32; 3],
}

/// World matrices for every model joint at a frame. Driven joints come from the rig; `j_ex_*`
/// listed in `EX_ATTACH` follow their guessed driver; every other joint keeps its bind offset to
/// the nearest posed ancestor (or to node 0 when it has none).
pub fn joint_worlds(joints: &[JointIn], posed: &Posed) -> Vec<Mat> {
    let bind: Vec<Mat> = joints.iter().map(|j| inverse(&j.inv_bind)).collect();
    let index = |n: &str| joints.iter().position(|j| j.name == n);
    let mut out: Vec<Option<Mat>> = joints.iter().map(|j| posed.joint(j.name)).collect();
    // j_ex_* are hair and cloth bones driven by run-time physics; which body part they belong to
    // differs per character (skirt for Akira, braids for Pai, hair for Jacky), so they follow their
    // parent in the model hierarchy rigidly instead of a fixed driver (EX_ATTACH is Akira-only).
    let _ = (index, EX_ATTACH);
    // remaining joints: follow nearest resolved ancestor rigidly (fixed point over the tree)
    for _ in 0..joints.len() {
        let mut changed = false;
        for i in 0..joints.len() {
            if out[i].is_some() {
                continue;
            }
            match joints[i].parent {
                Some(p) if out[p].is_some() => {
                    let pm = out[p].unwrap();
                    out[i] = Some(mul(&mul(&pm, &inverse(&bind[p])), &bind[i]));
                    changed = true;
                }
                None => {
                    out[i] = Some(mul(&posed.nodes[0], &bind[i]));
                    changed = true;
                }
                _ => {}
            }
        }
        if !changed {
            break;
        }
    }
    out.into_iter().map(|m| m.unwrap_or_else(identity)).collect()
}

/// Per-joint local TRS for a motion frame, ready to bake into glTF animation channels
/// (sample at `frame = i * 60 / fps`). Rotation is a unit quaternion (x, y, z, w).
pub fn pose(skel: usize, ch: &NodeChannels, frame: f32, joints: &[JointIn]) -> Vec<Trs> {
    let posed = pose_world(skel, ch, frame);
    let world = joint_worlds(joints, &posed);
    joints
        .iter()
        .enumerate()
        .map(|(i, j)| {
            let local = match j.parent {
                Some(p) => mul(&inverse(&world[p]), &world[i]),
                None => world[i],
            };
            let (t, r, s) = decompose(&local);
            Trs { t, r, s }
        })
        .collect()
}

/// Make consecutive quaternions take the short way (flip sign when the dot product is negative).
pub fn fix_quat_continuity(track: &mut [[f32; 4]]) {
    for i in 1..track.len() {
        let dot: f32 = (0..4).map(|k| track[i - 1][k] * track[i][k]).sum();
        if dot < 0.0 {
            track[i] = track[i].map(|x| -x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Engine-semantic node values (t, r) of AKIRA_TA_WALKF at frame 20, from the Python prototype.
    const WALK20: [(usize, [f32; 3], [f32; 3]); 28] = [(0, [0.000000, 0.000000, 0.010640], [0.000000, 0.000000, 0.000000]), (1, [0.000000, 0.000000, 0.000000], [0.000000, 0.000000, 0.000000]), (2, [0.000000, 0.000000, 0.000000], [0.000000, 2.135846, 0.000000]), (4, [0.000000, 0.000000, 0.000000], [3.140630, -1.578130, 0.000000]), (7, [0.000000, 0.000000, 0.000000], [0.000000, 0.000000, 0.000000]), (8, [0.000000, 0.000000, 0.000000], [0.000000, -0.174440, 0.000000]), (9, [0.000000, 0.000000, 0.000000], [0.123489, -0.404790, -1.570310]), (12, [0.000000, 0.000000, 0.000000], [0.000000, 0.000000, 0.000000]), (13, [0.199950, 0.000000, 0.000000], [0.000000, 0.000000, 0.000000]), (16, [0.000000, 0.000000, 0.000000], [0.000000, 0.111390, 0.000000]), (17, [0.000000, 0.000000, 0.000000], [-0.299560, 0.027010, -1.570310]), (20, [0.000000, 0.000000, 0.000000], [0.000000, 0.000000, 0.000000]), (21, [0.199950, 0.000000, 0.000000], [0.000000, 0.000000, 0.000000]), (24, [0.000000, 0.000000, 0.000000], [0.000000, 0.000000, 0.000000]), (25, [0.000000, 0.000000, 0.000000], [0.000000, 1.626595, 0.000000]), (26, [0.000000, 0.000000, 0.000000], [0.383300, 0.063350, 0.000000]), (30, [0.000000, 0.000000, 0.000000], [-0.053902, -0.244260, -0.124313]), (31, [0.000000, 0.000000, 0.000000], [0.000000, 0.000000, 0.000000]), (33, [0.000000, 0.000000, 0.000000], [-0.099490, -0.311237, 0.000000]), (37, [0.000000, 0.000000, 0.000000], [-0.076949, 0.183347, 0.653351]), (38, [0.000000, 0.000000, 0.000000], [0.000000, 0.000000, 0.000000]), (40, [0.139034, 1.231381, -1.081251], [0.000000, -0.023990, -0.099980]), (41, [-0.238530, 1.225979, -0.821773], [0.000000, -0.023990, -0.099980]), (42, [0.146850, 0.140380, -0.384739], [0.000000, 0.000000, 0.000000]), (43, [-0.269068, 0.159349, -0.756500], [0.000000, 0.000000, 0.000000]), (44, [-0.028350, 1.371969, -0.609673], [0.000000, -0.023990, -0.099980]), (45, [-0.054050, 1.378358, -1.329506], [0.000000, -0.023990, -0.099980]), (46, [-0.039431, 1.026139, -0.536643], [0.000000, -0.023990, -0.099980])];
    /// Expected joint origins from the Python prototype (rig.py) for the same frame.
    const EXPECT: [(&str, [f32; 3]); 22] = [("STN_MUNE", [-0.03943, 1.02614, -0.52600]), ("k_mune", [-0.02724, 1.40656, -0.60634]), ("j_kubi", [-0.02724, 1.40656, -0.60634]), ("k_waki_l", [-0.08624, 1.34814, -0.55778]), ("j_kata_l", [-0.21589, 1.38041, -0.48174]), ("j_ude_l", [-0.28240, 1.12882, -0.56089]), ("k_te_l", [-0.23853, 1.22598, -0.81113]), ("tekubi_l", [-0.23853, 1.22598, -0.81113]), ("k_waki_r", [0.02743, 1.33002, -0.62639]), ("j_kata_r", [0.15789, 1.31127, -0.70553]), ("j_ude_r", [0.23282, 1.09609, -0.85408]), ("k_te_r", [0.13903, 1.23138, -1.07061]), ("tekubi_r", [0.13903, 1.23138, -1.07061]), ("k_kosi", [-0.03943, 1.02614, -0.52600]), ("j_momo_l", [-0.12929, 0.83614, -0.52098]), ("j_sune_l", [-0.19102, 0.58689, -0.81452]), ("k_asi_l", [-0.26907, 0.15935, -0.74586]), ("k_toe_l", [-0.27878, 0.00828, -0.83442]), ("j_momo_r", [0.05043, 0.83614, -0.53102]), ("j_sune_r", [0.14957, 0.47965, -0.65426]), ("k_asi_r", [0.14685, 0.14038, -0.37410]), ("k_toe_r", [0.16747, 0.01647, -0.49649])];

    fn constant_channels() -> NodeChannels {
        let mut ch = NodeChannels { nodes: (0..47).map(|_| Default::default()).collect(), frames: 1 };
        for (n, t, r) in WALK20 {
            for i in 0..3 {
                ch.nodes[n][i] = Some(vec![(0, t[i], 0.0, 0.0)]);
                ch.nodes[n][3 + i] = Some(vec![(0, r[i], 0.0, 0.0)]);
            }
        }
        ch
    }

    #[test]
    fn matches_prototype() {
        let p = pose_world(0, &constant_channels(), 0.0);
        for (name, e) in EXPECT {
            let m = p.joint(name).unwrap();
            for i in 0..3 {
                assert!((m[12 + i] - e[i]).abs() < 2e-3, "{name} axis {i}: {} vs {}", m[12 + i], e[i]);
            }
        }
    }

    #[test]
    fn another_skeleton_keeps_table_0s_rotations() {
        // (Brad's table 12: his arms bend as table 0's solve has them, on his own bones)
        let ch = constant_channels();
        let (a, b) = (pose_world(0, &ch, 0.0), pose_world(12, &ch, 0.0));
        for (n, p) in [(10, 9), (11, 10), (18, 17), (19, 18)] {
            let rot = |w: &[Mat; 47]| mul(&rigid_inverse(&w[p]), &w[n]);
            let (ra, rb) = (rot(&a.nodes), rot(&b.nodes));
            for k in [0, 1, 2, 4, 5, 6, 8, 9, 10] {
                assert!((ra[k] - rb[k]).abs() < 1e-5, "node {n}");
            }
        }
        assert!((b.nodes[11][12] - a.nodes[11][12]).abs() > 0.01, "Brad's elbow on his own bones");
    }

    #[test]
    fn ik_reaches_targets_and_stays_rigid() {
        let ch = constant_channels();
        let p = pose_world(0, &ch, 0.0);
        let root = p.nodes[0];
        for (joint, tgt) in [("k_asi_l", 43), ("k_asi_r", 42)] {
            let want = point(&root, ch.sample(0.0)[tgt].0);
            let m = p.joint(joint).unwrap();
            for i in 0..3 {
                assert!((m[12 + i] - want[i]).abs() < 1e-3);
            }
        }
        for (name, _) in DRIVEN {
            let m = p.joint(name).unwrap();
            let (_, q, s) = decompose(&m);
            assert!(s.iter().all(|x| (x - 1.0).abs() < 1e-3), "{name} not rigid");
            assert!((q.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn channel_order_is_engine_order() {
        // node with only mask bit 4 ("tx" in motion.rs naming) is engine t.z
        let k = |v: f32| vec![(0u16, v, 0.0, 0.0)];
        let ch = NodeChannels::from_named(1, [(0u8, "tx", k(1.0))]);
        assert!(ch.nodes[0][2].is_some() && ch.nodes[0][0].is_none());
        // full mask: stream order rx,ry,rz,tx,ty,tz -> engine t.x,t.y,t.z,r.x,r.y,r.z
        let names = ["rx", "ry", "rz", "tx", "ty", "tz"];
        let ch = NodeChannels::from_named(1, names.iter().enumerate().map(|(i, n)| (46u8, *n, k(i as f32))));
        let s = ch.sample(0.0);
        assert_eq!(s[46].0, [0.0, 1.0, 2.0]);
        assert_eq!(s[46].1, [3.0, 4.0, 5.0]);
        // scale channels are ignored
        let ch = NodeChannels::from_named(1, [(42u8, "sx", k(9.0)), (42, "tx", k(1.0)), (42, "ty", k(2.0)), (42, "tz", k(3.0))]);
        assert_eq!(ch.sample(0.0)[42].0, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn hermite_and_local_trs() {
        let keys = [(0u16, 0.0, 0.0, 0.0), (60, 1.0, 0.0, 0.0)];
        assert!((eval_keys(&keys, 30.0) - 0.5).abs() < 1e-6);
        assert_eq!(eval_keys(&keys, 90.0), 1.0);
        let m = mul(&trans([1.0, 2.0, 3.0]), &euler([0.3, -0.7, 1.1]));
        let (t, q, s) = decompose(&m);
        assert_eq!(t, [1.0, 2.0, 3.0]);
        assert!(s.iter().all(|x| (x - 1.0).abs() < 1e-5));
        // rebuild rotation from quaternion and compare
        let [x, y, z, w] = q;
        let r00 = 1.0 - 2.0 * (y * y + z * z);
        let r10 = 2.0 * (x * y + z * w);
        assert!((r00 - m[0]).abs() < 1e-5 && (r10 - m[1]).abs() < 1e-5);
        // local TRS through a parent chain reproduces the world matrix
        let joints = [
            JointIn { name: "k_kosi", inv_bind: identity(), parent: None },
            JointIn { name: "j_momo_l", inv_bind: identity(), parent: Some(0) },
            JointIn { name: "o_body", inv_bind: identity(), parent: Some(1) },
        ];
        let ch = constant_channels();
        let trs = pose(0, &ch, 0.0, &joints);
        let to_m = |t: &Trs| {
            let [x, y, z, w] = t.r;
            let mut m = identity();
            m[0] = 1.0 - 2.0 * (y * y + z * z);
            m[1] = 2.0 * (x * y + z * w);
            m[2] = 2.0 * (x * z - y * w);
            m[4] = 2.0 * (x * y - z * w);
            m[5] = 1.0 - 2.0 * (x * x + z * z);
            m[6] = 2.0 * (y * z + x * w);
            m[8] = 2.0 * (x * z + y * w);
            m[9] = 2.0 * (y * z - x * w);
            m[10] = 1.0 - 2.0 * (x * x + y * y);
            m[12] = t.t[0];
            m[13] = t.t[1];
            m[14] = t.t[2];
            m
        };
        let w = mul(&to_m(&trs[0]), &to_m(&trs[1]));
        let want = pose_world(0, &ch, 0.0).joint("j_momo_l").unwrap();
        for i in 0..16 {
            assert!((w[i] - want[i]).abs() < 1e-4);
        }
    }
}

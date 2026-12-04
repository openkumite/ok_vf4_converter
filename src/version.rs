//! Which Virtua Fighter 4 the disc holds, from the boot executable `SYSTEM.CNF` names: the converter reads the
//! releases in [`Version`] only, as their executables' addresses differ (an unknown one is refused, never read as
//! garbage).
use anyhow::{Result, bail};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Version {
    /// Virtua Fighter 4, USA (SLUS-20323): loose files (`PS2CH_*.LNK_GZ`, `MOTDAT_MASK_*`, `CTRL_*`)
    Vf4Usa,
    /// Virtua Fighter 4 Evolution, USA (SLUS-20616): MRG archives (`CH_*.MRG_GZ`, `MOTMRG_*.MRG`), Brad and Goh
    EvoUsa,
}

impl Version {
    /// Its boot executable.
    pub fn boot(self) -> &'static str {
        match self {
            Version::Vf4Usa => "SLUS_203.23",
            Version::EvoUsa => "SLUS_206.16",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Version::Vf4Usa => "Virtua Fighter 4 (USA, SLUS-20323)",
            Version::EvoUsa => "Virtua Fighter 4 Evolution (USA, SLUS-20616)",
        }
    }

    /// From `SYSTEM.CNF`'s `BOOT2 = cdrom0:\SLUS_206.16;1`.
    pub fn from_system_cnf(cnf: &[u8]) -> Result<Version> {
        let text = String::from_utf8_lossy(cnf);
        let boot = text
            .lines()
            .find_map(|l| l.split_once("cdrom0:\\").map(|(_, r)| r.split(';').next().unwrap_or_default().trim()));
        Ok(match boot {
            Some("SLUS_203.23") => Version::Vf4Usa,
            Some("SLUS_206.16") => Version::EvoUsa,
            Some(other) => bail!(
                "this disc boots {other}: not a Virtua Fighter 4 release the converter knows \
                 (USA SLUS-20323 or Evolution USA SLUS-20616)"
            ),
            None => bail!("SYSTEM.CNF names no boot file: not a PlayStation 2 game disc"),
        })
    }
}

/// Tables of a release's executable (virtual addresses; RE.md has the evidence for Evolution's).
pub struct Addrs {
    /// joint (matrix slot) names: pointers to strings
    pub joint_names: usize,
    pub joint_count: usize,
    /// matrix slot -> motion node (31 bytes) and matrix slot -> joint name index (31 x s16)
    pub node_slots: usize,
    pub node_slot_joints: usize,
    /// per-character records (+0x10 weight, +0x38 body sphere table), by character id
    pub char_records: usize,
    pub char_record_size: usize,
    pub char_ids: &'static [&'static str],
    /// limb -> body sphere mask (u32) and limb -> mirrored limb (u8)
    pub limb_masks: usize,
    pub limb_mirror: usize,
    pub limbs: usize,
    /// VA - file offset (one for the whole executable)
    pub base: usize,
    /// hit reaction tables: pointer array, count (20 groups x 4 motion ids each)
    pub reactions: usize,
    pub reaction_count: usize,
    /// named sets of 4 reaction motion ids
    pub reaction_specials: &'static [(&'static str, usize)],
    /// body push constants in vf4conv's key order: base, linear, quadratic, per sphere pair, state 0x20, state 0x40,
    /// direction lock distance, maximum separation (f32 each)
    pub push: [usize; 8],
    /// 6 f32 vf4conv calls the leash split weights
    pub leash_weights: usize,
    /// wall hit motions (4 x 2 s16 each): standing, airborne / down, over the fence top
    pub wall_motions: [usize; 3],
    /// stage list (16-byte entries, the first word -> record), its length, the record's ring-out table pointer and
    /// ring centre (3 f32) offsets
    pub stages: usize,
    pub stage_count: usize,
    pub stage_ringout: usize,
    pub stage_centre: usize,
    /// the record's pointer to the way its fighters' shadows fall (`stage_set` 0x290954 -> `set_shadow_vec` 0x2b4200;
    /// null: (1, -1, 0.2) at 0x46cb48); None where not found (VF4)
    pub stage_shadow: Option<usize>,
    /// the lui / ori words that load gravity
    pub gravity: [usize; 2],
    /// knockback speed denominator weight and constant (f32), knockdown damage (s32), juggle same-move angle step
    /// (s16), juggle same-move option (u8), low launch height (f32), homing jump re-aim frames (u8), game speed (f32)
    pub kb_weight: usize,
    pub kb_const: usize,
    pub knockdown_damage: usize,
    pub juggle_angle_step: usize,
    pub juggle_same_move: usize,
    pub low_launch_height: usize,
    pub jump_retarget: usize,
    pub game_speed: usize,
    /// turn rates (9 x s16), knockback classes (14 x 0x30 bytes), launch minimum root height per character (f32),
    /// mirrored motion translation swaps (4-byte entries)
    pub turn_rates: usize,
    pub knockback_classes: usize,
    pub launch_min: usize,
    pub mirror_swaps: usize,
    /// Evolution's default costume items (`item_all`: 16-byte entries per character, +8 / +0xc the 1P / 2P costume's 4
    /// body positions), the `<costume>` and `<body position>` name tables of their files; VF4: `ROB_OPTION.DEF`
    pub items: Option<[usize; 3]>,
    /// the CPU tables and the training command lists vf4conv reads from the executable: located in this release
    pub all_tables: bool,
}

const VF4_CHARS: [&str; 17] = [
    "Akira", "Sarah", "Lau", "Shun", "Jeffry", "Pai", "Jacky", "Kage", "Lion", "Wolf", "Aoi", "Lei-Fei", "Vanessa",
    "Dural", "Ayu", "Test", "Sample",
];
const EVO_CHARS: [&str; 17] = [
    "Akira", "Sarah", "Lau", "Shun", "Jeffry", "Pai", "Jacky", "Kage", "Lion", "Wolf", "Aoi", "Lei-Fei", "Vanessa",
    "Dural", "Goh", "Brad", "Test",
];

impl Version {
    pub fn addrs(self) -> Addrs {
        match self {
            Version::Vf4Usa => Addrs {
                joint_names: 0x40ad60,
                joint_count: 87,
                node_slots: 0x5153f0,
                node_slot_joints: 0x515410,
                char_records: 0x4c9c30,
                char_record_size: 0xe8,
                char_ids: &VF4_CHARS,
                limb_masks: 0x4c8778,
                limb_mirror: 0x4c8748,
                limbs: 43,
                base: 0xff000,
                reactions: 0x386fe0,
                reaction_count: 67,
                reaction_specials: &[
                    ("agr_down", 0x4f4da8),
                    ("sa_down", 0x4f4db8),
                    ("dwzz", 0x4f4dc8),
                    ("td_normal", 0x4f4e68),
                ],
                push: [0x3162fc, 0x316300, 0x316304, 0x316308, 0x31630c, 0x316310, 0x316314, 0x3162f8],
                leash_weights: 0x4c9ac0,
                wall_motions: [0x4e4030, 0x4e4040, 0x4e4050],
                stages: 0x451c50,
                stage_count: 24,
                stage_ringout: 0x4c,
                stage_centre: 0x50,
                stage_shadow: None,
                gravity: [0x100a20, 0x100a24],
                kb_weight: 0x386e10,
                kb_const: 0x386e14,
                knockdown_damage: 0x386d40,
                juggle_angle_step: 0x386e08,
                juggle_same_move: 0x3160df,
                low_launch_height: 0x386d44,
                jump_retarget: 0x390a31,
                game_speed: 0x315d18,
                turn_rates: 0x515c68,
                knockback_classes: 0x4c8860,
                launch_min: 0x390a38,
                mirror_swaps: 0x3904c0,
                items: None,
                all_tables: true,
            },
            Version::EvoUsa => Addrs {
                joint_names: 0x46fcb0,
                joint_count: 127,
                node_slots: 0x56b600,
                node_slot_joints: 0x56b620,
                char_records: 0x56df70,
                char_record_size: 0x48,
                char_ids: &EVO_CHARS,
                limb_masks: 0x56dbe0,
                limb_mirror: 0x56dba0,
                limbs: 49,
                base: 0xfff80,
                reactions: 0x45d850,
                reaction_count: 80,
                // yarare_tbl_agura / _sakadachi / _neri, vfx_normal_down_mot (the executable's symbols)
                reaction_specials: &[
                    ("agr_down", 0x56b530),
                    ("sa_down", 0x56b540),
                    ("dwzz", 0x56b550),
                    ("td_normal", 0x56b5f0),
                ],
                // oidashi_ryou_base, _1_mul, _2_mul, _ball_add, _dash_add, _run_add, oidashi_vec_calc_dist, dist_limit
                push: [0x3e8a40, 0x3e8a48, 0x3e8a50, 0x3e8a58, 0x3e8a60, 0x3e8a68, 0x3e8a70, 0x3e8a38],
                leash_weights: 0x56df50,
                // kabe_yoroke_mot_tbl, kabe_down_mot_tbl, kabe_bound_mot_tbl
                wall_motions: [0x548b50, 0x548b60, 0x548b70],
                stages: 0x45b9e8,
                stage_count: 47,
                stage_ringout: 0x24,
                stage_centre: 0x28,
                stage_shadow: Some(0x3c),
                gravity: [0x23f248, 0x23f250],
                // coli_uki_para_a / _b, down_damage_base, down_same_xang_dec, deb_SSS_on, down_combo_block_ypos,
                // jump_target_recalc, s_coma_step
                kb_weight: 0x3e87f0,
                kb_const: 0x3e87f8,
                knockdown_damage: 0x3e8710,
                juggle_angle_step: 0x3e87e0,
                juggle_same_move: 0x43e1b0,
                low_launch_height: 0x3e8718,
                jump_retarget: 0x3e8a88,
                game_speed: 0x43df38,
                // revise_speed_tbl, down_efc_spd_data_init, char_base_ypos, mirror_trns_unit
                turn_rates: 0x548c10,
                knockback_classes: 0x56dcb0,
                launch_min: 0x3e8aa0,
                mirror_swaps: 0x45dab0,
                // item_all, opt_fname_charname, opt_fname_bodypos
                items: Some([0x48ee40, 0x471770, 0x4717f0]),
                all_tables: false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_names() {
        let cnf = b"BOOT2 = cdrom0:\\SLUS_206.16;1\r\nVER = 1.00\r\nVMODE = NTSC\r\n";
        assert_eq!(Version::from_system_cnf(cnf).ok(), Some(Version::EvoUsa));
        assert_eq!(Version::from_system_cnf(b"BOOT2 = cdrom0:\\SLUS_203.23;1").ok(), Some(Version::Vf4Usa));
        assert!(Version::from_system_cnf(b"BOOT2 = cdrom0:\\SLES_513.33;1").is_err());
        assert!(Version::from_system_cnf(b"VMODE = NTSC").is_err());
    }
}

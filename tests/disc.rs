//! Checks on the player's own discs: `T_VF4EVO` = Virtua Fighter 4 Evolution USA (an image: .iso, .zip, ...),
//! `T_VF4` = Virtua Fighter 4 USA (an image or a folder of its files). Unset: the test says it is skipped. Set:
//! every check must hold, so a missing or wrong disc fails.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use ok_vf4_converter::disc::Game;
use ok_vf4_converter::version::Version;

fn disc(var: &str) -> Option<Game> {
    let Some(p) = std::env::var_os(var) else {
        eprintln!("{var} is not set: skipped");
        return None;
    };
    Some(Game::open(std::path::Path::new(&p)).unwrap_or_else(|e| panic!("{var}={}: {e:#}", p.to_string_lossy())))
}

fn has(g: &Game, path: &str) -> bool {
    g.files.iter().any(|f| f.path == path)
}

#[test]
fn evolution_disc() {
    let Some(g) = disc("T_VF4EVO") else { return };
    assert_eq!(g.version, Version::EvoUsa);
    // the 17 fighters' archives, Brad (MUE) and Goh (JDK) among them, as the files they hold
    for code in
        ["AKI", "AOI", "BLK", "BOZ", "DUR", "JAK", "JDK", "JEF", "KAG", "LAU", "LIO", "MUE", "PAI", "SAR", "WOL"]
    {
        for f in [format!("VF4FILES/CH_{code}/PS2CH_{code}.LNK"), format!("VF4FILES/CH_{code}/PS2CH_{code}.TEX")] {
            assert!(has(&g, &f), "no {f}");
        }
        let m = format!(
            "VF4FILES/MOTDAT_MASK_{}.BIN",
            if code == "BLK" {
                "VAN"
            } else if code == "WOL" {
                "WLF"
            } else if code == "BOZ" {
                "LEI"
            } else if code == "JAK" {
                "JAK"
            } else {
                code
            }
        );
        assert!(has(&g, &m), "no {m}");
    }
    assert!(has(&g, "VF4FILES/CH_SHN/PS2CH_SH3.LNK"));
    let body = g.files.iter().find(|f| f.path == "VF4FILES/CH_MUE/PS2CH_MUE.LNK").unwrap();
    assert!(g.read(body).unwrap().starts_with(b"LNK0"));
    let mh = g.files.iter().find(|f| f.path == "VF4FILES/MOTHEAD_JDK.BIN").unwrap();
    assert!(g.read(mh).unwrap().len() > 1000);

    // every bank's motions through MOTDAT_EP's index, as many as the executable's bank table gives it
    let read = |p: &str| g.read(g.files.iter().find(|f| f.path == p).unwrap_or_else(|| panic!("no {p}"))).unwrap();
    let banks = ok_vf4_converter::charlogic::motion_banks(Version::EvoUsa);
    let common_names = ok_vf4_converter::charlogic::parse_motion_names(&read("VF4FILES/MOTDAT_MASK_CMN.BIN")).unwrap();
    assert_eq!(common_names.len(), 1028);
    assert_eq!(common_names[0], "NULL");
    assert_eq!(common_names[1027], "DMY_DUR_BPK_MISS");
    let files: Vec<(String, Vec<u8>)> =
        banks.iter().map(|b| (b.key.to_string(), read(&format!("VF4FILES/MOTDAT_MASK_{}.BIN", b.key)))).collect();
    let ep = read("VF4FILES/MOTDAT_EP.BIN");
    let sets = ok_vf4_converter::motion::decode_all(&files, Some(&ep), Version::EvoUsa);
    for (b, s) in banks.iter().zip(&sets) {
        let s = s.as_ref().unwrap_or_else(|e| panic!("{}: {e:#}", b.key));
        assert_eq!(s.motions.len() as u32, b.end - b.first, "{}", b.key);
    }
    let frames = |id: u64| {
        let (b, s) = banks.iter().zip(&sets).find(|(b, _)| (b.first..b.end).contains(&(id as u32))).unwrap();
        i64::from(s.as_ref().unwrap().motions[(id as u32 - b.first) as usize].1.frames)
    };
    // moves as PCSX2 played them (tests/evo_ps2_moves.json): the first hit's frame and damage
    let ps2: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_moves.json")).unwrap();
    let all = ok_vf4_converter::charlogic::GlobalMotionNames::new();
    for b in banks.iter().filter(|b| ps2.get(b.key).is_some()) {
        let names =
            ok_vf4_converter::charlogic::parse_motion_names(&read(&format!("VF4FILES/MOTDAT_MASK_{}.BIN", b.key)))
                .unwrap();
        let mh = read(&format!("VF4FILES/MOTHEAD_{}.BIN", b.key));
        let mh = ok_vf4_converter::charlogic::parse_mothead_evo(
            &mh,
            &names[(b.first - b.id_base()) as usize..],
            b.first,
            &all,
        )
        .unwrap();
        for row in ps2[b.key].as_array().unwrap() {
            let m = mh["motions"].as_array().unwrap().iter().find(|m| m["global_id"] == row[0]).unwrap();
            let fd = &m["frame_data"];
            assert_eq!((&fd["hit_start"], &fd["damage"]), (&row[1], &row[2]), "{} {}", b.key, row[3]);
        }
        // the victim's lock is the attack's setup type 4 u16 (guard @0, hit @2, counter @4: set_dc_GUARD /
        // set_dc_HIT 0x1f6650 / 0x1f68b0) and advantage = lock - (recovery_end - the attacker's frame at contact)
        let all_motions = mh["motions"].as_array().unwrap();
        for row in ps2["advantage"].get(b.key).and_then(|r| r.as_array()).into_iter().flatten() {
            let m = mh["motions"].as_array().unwrap().iter().find(|m| m["global_id"] == row[0]).unwrap();
            // no type 4 record (Dural's P and K): set_mot_dat's 0 locks and -1 recoveries
            let t4 = m["setup"].as_array().unwrap().iter().find(|s| s["type"] == 4);
            let t4 = |k: &str| t4.map_or(if k.starts_with('u') { 0 } else { -1 }, |t| t[k].as_i64().unwrap());
            let mode = row[1].as_str().unwrap();
            let (frame, lock) = (row[2].as_i64().unwrap(), row[3].as_i64().unwrap());
            let damage = m["frame_data"]["damage"].as_i64().unwrap();
            // a 0 there: set_dc_GUARD's own lock (damage < 15 ? 6 : 10) + damage x 2 / 3 within 10..=26 (Pai's K 20 ->
            // 23), set_dc_HIT's from the damage taken, x 4 / 5 + 8 (Akira's KOBOKU: 23 -> 26); a counter hit deals
            // x 3 / 2 (Lei-Fei's jab: 12 -> 18 -> 22)
            // a hit that does not knock down (no 0x400) staggers when the type 3 flags have 0x80_0000 (the victim's
            // F+0x18 without 0x10: the standing and the attacking dummy): rcc_attack_hit_sub 0x1f9e10 -> rcc_yoroke,
            // which takes set_dc_GUARD's lock (Shun's 4K: 24 on hit and counter)
            let flags =
                m["setup"].as_array().unwrap().iter().find(|s| s["type"] == 3).map_or(0, |s| {
                    u32::from_str_radix(s["flags"].as_str().unwrap().trim_start_matches("0x"), 16).unwrap()
                });
            let lock_mode = if flags & 0x80_0400 == 0x80_0000 { "guard" } else { mode };
            let data = match (
                lock_mode,
                t4(match lock_mode {
                    "guard" => "u16_0",
                    "hit" => "u16_2",
                    _ => "u16_4",
                }),
            ) {
                ("guard", 0) => ((if damage < 15 { 6 } else { 10 }) + damage * 2 / 3).clamp(10, 26),
                ("hit", 0) => damage * 4 / 5 + 8,
                (_, 0) => damage * 3 / 2 * 4 / 5 + 8,
                (_, l) => l,
            };
            assert_eq!(data, lock, "{} {} {}", b.key, row[5], mode);
            // the attacker's own recovery for the result (rcc_attack_result_follow2 0x1fa3c0): guard @0x10, counter
            // @0x14 or else the hit's @0x12 (Aoi's K: 40), hit @0x12; -1 = recovery_end
            let own = match mode {
                "guard" => t4("w16"),
                "counter" if t4("w20") != -1 => t4("w20"),
                _ => t4("w18"),
            };
            let recovery_end = match own {
                -1 => m["frame_data"]["recovery_end"].as_i64().unwrap(),
                r => r.max(frame + 1),
            };
            // a branch to a follow motion (row[6] = [frame, motion]: Kage's 6P KAG_NEW_HIJI -> KAG_NEW_HIJI_N on its
            // frame 16): free after that motion's recovery_end
            let recovery_end = match row.get(6) {
                Some(f) => {
                    let n = all_motions.iter().find(|m| m["global_id"] == f[1]).unwrap();
                    f[0].as_i64().unwrap() + n["frame_data"]["recovery_end"].as_i64().unwrap()
                }
                None => recovery_end,
            };
            if let Some(adv) = row[4].as_i64() {
                assert_eq!(lock - (recovery_end - frame), adv, "{} {} {}", b.key, row[5], mode);
            }
            // a stagger or crumple (no plain stun): the victim is free when its reaction motion ends, its length
            // (stagger rows: [motion, mode, row, advantage, the victim's motion])
            for s in ps2["advantage_stagger"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|s| s[0] == row[0] && s[1] == row[1] && s[2] == row[5])
            {
                assert_eq!(frames(s[4].as_u64().unwrap()) - (recovery_end - frame), s[3].as_i64().unwrap(), "{s}");
            }
        }
    }
    // a throw's whole damage = its type 6 damage + its victim motion's timeline type 15 (pp_ex_damage) damages; a
    // reversal's (row[3] = the attack it caught) + half that attack's damage (decide_en_command 0x20c314 sets both
    // fighters' F+0x170 = F+0x2aa >> 1, smd_nage adds type 6, act_rc_nagerare_main deals F+0x170)
    let motion = |id: &serde_json::Value| {
        let b = banks.iter().find(|b| (b.first..b.end).contains(&(id.as_u64().unwrap() as u32))).unwrap();
        let names =
            ok_vf4_converter::charlogic::parse_motion_names(&read(&format!("VF4FILES/MOTDAT_MASK_{}.BIN", b.key)))
                .unwrap();
        let mh = read(&format!("VF4FILES/MOTHEAD_{}.BIN", b.key));
        let mh = ok_vf4_converter::charlogic::parse_mothead_evo(
            &mh,
            &names[(b.first - b.id_base()) as usize..],
            b.first,
            &all,
        )
        .unwrap();
        mh["motions"].as_array().unwrap().iter().find(|m| m["global_id"] == *id).unwrap().clone()
    };
    for row in ps2["throws"].as_array().unwrap() {
        let fd = &motion(&row[0])["frame_data"];
        let ex = motion(&fd["throw_victim_motion"]["id"])["frame_data"]["ex_damage"].as_i64().unwrap_or(0);
        let caught = row.get(3).map_or(0, |c| motion(c)["frame_data"]["damage"].as_i64().unwrap() >> 1);
        assert_eq!(fd["throw_damage"].as_i64().unwrap() + ex + caught, row[1].as_i64().unwrap(), "{}", row[2]);
    }
    // a reaction that is a move of its own (KAG_YA_HAPA, setup type 1): the victim is free at its recovery_end + 1, not
    // at its lock's end nor its end ([motion, mode, row, contact frame, advantage, the victim's motion])
    for r in ps2["advantage_reaction"].as_array().unwrap() {
        let rec = |id: &serde_json::Value| motion(id)["frame_data"]["recovery_end"].as_i64().unwrap();
        assert_eq!(rec(&r[5]) - (rec(&r[0]) - r[3].as_i64().unwrap()), r[4].as_i64().unwrap(), "{r}");
    }
    // a throw's lock on its victim's damage frame (the thrown record, setup type 7 u16_0; act_rc_nagerare_main 0x208a10):
    // (type 6 damage + the victim motion's pp_ex_damage before that frame) >> 1 when its flags have 0x400, else 0; a
    // pp_set_down_cnt (timeline type 12) on that frame sets it
    for row in ps2["throw_locks"].as_array().unwrap() {
        let na = motion(&row[0]);
        let t6 = na["setup"].as_array().unwrap().iter().find(|s| s["type"] == 6).unwrap();
        let ya = motion(&t6["victim_motion"]["id"]);
        let at = ya["setup"].as_array().unwrap().iter().find(|s| s["type"] == 7).unwrap()["u16_0"].as_i64().unwrap();
        let tl = ya["timeline"].as_array().cloned().unwrap_or_default();
        let ex: i64 = tl
            .iter()
            .filter(|t| t["type"] == 15 && t["frame"].as_i64().unwrap() < at)
            .map(|t| t["damage"].as_i64().unwrap())
            .sum();
        let flags = u32::from_str_radix(ya["flags"].as_str().unwrap().trim_start_matches("0x"), 16).unwrap();
        let mut lock = if flags & 0x400 != 0 { (t6["damage"].as_i64().unwrap() + ex) >> 1 } else { 0 };
        if let Some(t) = tl.iter().find(|t| t["type"] == 12 && t["frame"] == at) {
            lock = t["u16_2"].as_i64().unwrap();
        }
        assert_eq!(lock, row[1].as_i64().unwrap(), "{}", row[2]);
    }
    // setup type 11, damage by distance (smd_dist_damage 0x1ff580, docs/charlogic.md 2.1.1): f32 ops in its order
    for row in ps2["distance"].as_array().unwrap() {
        let m = motion(&serde_json::json!(row[0].as_u64().unwrap() & 0x7fff));
        let s = m["setup"].as_array().unwrap().iter().find(|s| s["type"] == 11).unwrap();
        let f = |k: &str| s[k].as_f64().unwrap() as f32;
        let (d, da, db) =
            (row[1].as_f64().unwrap() as f32, s["damage_a"].as_i64().unwrap(), s["damage_b"].as_i64().unwrap());
        let ((mut n, mut dn), (mut fr, mut df)) =
            ((f("dist_a"), da), (f("dist_c"), m["frame_data"]["damage"].as_i64().unwrap()));
        if fr < n {
            ((n, dn), (fr, df)) = ((fr, df), (n, dn));
        }
        let dmg = if d < n {
            dn
        } else if d > fr {
            df
        } else {
            if db != 0 {
                if f("dist_b") <= d { (n, dn) = (f("dist_b"), db) } else { (fr, df) = (f("dist_b"), db) }
            }
            (dn as f32 + (df - dn) as f32 * (d - n) / (fr - n)) as i64
        };
        assert_eq!(dmg, row[2].as_i64().unwrap(), "{row}");
    }
    // sabaki (rcc_sabaki_check 0x1f7030, docs/charlogic.md 2.1.2): the first type 30 record taking the attack's class
    // (type 13 flags_a) and level (type 3 hit_level) gives the attacker's motion (a or b by its side), its lock = the
    // motion's length (get_motion_length: its last frame)
    for row in ps2["sabaki"].as_array().unwrap() {
        let a = motion(&serde_json::json!(row[1].as_u64().unwrap() & 0x7fff));
        let x = |t: u64, k: &str| a["setup"].as_array().unwrap().iter().find(|s| s["type"] == t).unwrap()[k].clone();
        let hex = |v: serde_json::Value| u32::from_str_radix(v.as_str().unwrap().trim_start_matches("0x"), 16).unwrap();
        let class = hex(x(13, "flags_a"));
        let level = match x(3, "hit_level").as_u64().unwrap() {
            3 | 5 | 6 | 11 | 12 => 0x400_0000,
            2 | 4 | 13 => 0x200_0000,
            _ => 0x100_0000,
        };
        let m = motion(&serde_json::json!(row[0].as_u64().unwrap() & 0x7fff));
        let rec = m["setup"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["type"] == 30 && hex(s["mask"].clone()) & class != 0 && hex(s["mask"].clone()) & level != 0)
            .unwrap();
        assert!(rec["motion_a"]["id"] == row[2] || rec["motion_b"]["id"] == row[2], "{row}");
        // with the measured mirror bits (F+0x306 & 8 of the attacker, of the sabaki's user): the side rule
        if let (Some(am), Some(vm)) = (row.get(4).and_then(|v| v.as_u64()), row.get(5).and_then(|v| v.as_u64())) {
            let b = (class >> 31 == 1) ^ (am != 0) ^ (rec["side"] == 1 && vm != 0);
            assert_eq!(rec[if b { "motion_b" } else { "motion_a" }]["id"], row[2], "{row}");
        }
        if let Some(lock) = row[3].as_i64() {
            assert_eq!(frames(row[2].as_u64().unwrap() & 0x7fff) - 1, lock, "{row}");
        }
    }
    let props = sets.last().unwrap().as_ref().unwrap();
    assert_eq!((props.label.as_str(), props.motions.len()), ("EP", 0x19f1 - 0x19c0));

    // the executable's tables at Evolution's addresses (RE.md)
    let elf = read("SLUS_206.16");
    // the rewritten CPU's tables by symbol: per character -> Akira's normal table -> its first sequence (P, 2P)
    let cpu = ok_vf4_converter::charlogic::parse_cpu_ai_evo(&elf).unwrap();
    let ranks: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_cpu_ranks.json")).unwrap();
    assert_eq!(cpu["rank_parameters"].as_array().unwrap().len(), 31);
    for row in ranks["rows"].as_array().unwrap() {
        assert_eq!(row["observed_rank"], row["rank"]);
        let rank = row["rank"].as_u64().unwrap() as usize;
        assert_eq!(cpu["rank_parameters"][rank]["delays"], row["delays"]);
        assert_eq!(cpu["rank_parameters"][rank]["rates"], row["rates"]);
    }
    assert_eq!(cpu["rank_parameters"][30]["rates"][7], 240); // previously truncated
    let o = &cpu["objects"];
    assert_eq!(o["cpu_chara_nrm_tbl"]["words"][15], "cpu_mue_tbl");
    assert_eq!(o["cpu_akira_tbl"]["words"][0], "CM_P_DP");
    assert_eq!(o["CM_F_F"]["steps"], serde_json::json!([[0, 1], [0x10, 1], [0, 1], [0x10, 0x32]]));
    assert!(o.as_object().unwrap().len() > 1000);
    // the modes' tables by symbol (docs/modes_evo.md): Akira's item lists, the training rings, the menu's labels
    let modes = ok_vf4_converter::charlogic::parse_modes_evo(&elf).unwrap();
    let mg = &modes["groups"];
    assert_eq!(
        mg["items"]["item_all"]["words"].as_array().unwrap()[..4],
        serde_json::json!([0x5a0, "item_aki_add", "item_aki_def", "item_ak2_def"]).as_array().unwrap()[..]
    );
    assert_eq!(mg["items"]["item_aki_add"]["words"][1], "item_aki_atam01");
    assert_eq!(mg["items"]["item_aki_def"]["words"][1], "item_aki_atam00");
    assert_eq!(mg["training"]["TrnStage"]["words"], serde_json::json!([7, 9, 10, 8]));
    assert_eq!(mg["menu"]["sMainSel_Arcade_Lion"]["words"][8], serde_json::json!({"str": "LION COURSE"}));
    assert_eq!(mg["quest"]["va_npc_data"]["words"].as_array().unwrap().len(), 520 * 10);
    // the sequences CPU Brad played on the PS2 (CPU context *(0x4b5e08) +0x18; RE.md) are in his tables
    fn reach<'a>(o: &'a serde_json::Value, n: &'a str, seen: &mut std::collections::HashSet<&'a str>) {
        if seen.insert(n) {
            for w in o[n]["words"].as_array().into_iter().flatten().filter_map(|w| w.as_str()) {
                reach(o, w, seen);
            }
        }
    }
    let mut brad = std::collections::HashSet::new();
    for t in o.as_object().unwrap().keys().filter(|k| k.starts_with("cpu_chara_")) {
        if let Some(n) = o[t]["words"][15].as_str() {
            reach(o, n, &mut brad);
        }
    }
    for cm in ["CM_FK", "CM_P_P", "CM_BPKG_P", "CM_KG", "CM_BP"] {
        assert!(brad.contains(cm) && o[cm]["steps"].is_array(), "{cm}");
    }
    // frame by frame (tests/evo_ps2_cpu.json): the pad CPU Brad output is each sequence's [pad, frames] steps, then 0
    let cpu_ps2: serde_json::Value = serde_json::from_str(include_str!("evo_ps2_cpu.json")).unwrap();
    let frames = |runs: &serde_json::Value| -> Vec<i64> {
        runs.as_array()
            .unwrap()
            .iter()
            .flat_map(|s| vec![s[0].as_i64().unwrap(); s[1].as_u64().unwrap() as usize])
            .collect()
    };
    for run in cpu_ps2["runs"].as_array().unwrap() {
        let seen = frames(&run[1]);
        let mut want = frames(&o[run[0].as_str().unwrap()]["steps"]);
        want.resize(seen.len(), 0);
        assert_eq!(want, seen, "{}", run[0]);
    }
    let col = ok_vf4_converter::fightdata::parse_collision(&elf, &[], None, Version::EvoUsa).unwrap();
    let who: Vec<(&str, f64)> = col["characters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["name"].as_str().unwrap(), c["weight"].as_f64().unwrap()))
        .collect();
    assert_eq!(who[0], ("Akira", 79.0));
    assert_eq!((who[14], who[15]), (("Goh", 66.0), ("Brad", 65.0)));
    // push constants as VF4's, the stage list's ROME with VF4's ring centre and the low-fence ring-out table
    let k = &col["constants"];
    assert_eq!(
        (k["push_k_base 0x3162fc"].as_f64(), k["max_separation 0x3162f8"].as_f64()),
        (Some(0.05f32 as f64), Some(8.0))
    );
    assert_eq!(col["stages"][0]["name"], "ROME");
    assert_eq!(col["stages"][0]["ring_centre"], serde_json::json!([0.0, 4.0, 0.0]));
    assert_eq!(col["stages"][0]["ringout_table"], "0x45da30");
    // a standing hit against a wall (rcc_set_kabe_yoroke 0x1f89d0, docs/collision.md 9): kabe_yoroke_mot_tbl[q][heavy],
    // heavy by the attack's type 36 (2) or else its damage >= 21; PCSX2 rows [attack, damage, wall motion], q 0
    let standing =
        col["wall_hit_motions"].as_object().unwrap().iter().find(|(k, _)| k.starts_with("standing")).unwrap().1;
    for row in ps2["walls"].as_array().unwrap() {
        let m = motion(&serde_json::json!(row[0].as_u64().unwrap() & 0x7fff));
        assert_eq!(m["frame_data"]["damage"], row[1], "{row}");
        let heavy = match m["setup"].as_array().unwrap().iter().find(|s| s["type"] == 36) {
            Some(s) => s["i16_2"] == 2,
            None => row[1].as_i64().unwrap() >= 21,
        };
        assert_eq!(standing["q0"][usize::from(heavy)]["id"], row[2], "{row}");
    }
    let air = col["wall_hit_motions"].as_object().unwrap().iter().find(|(k, _)| k.starts_with("air")).unwrap().1;
    for row in ps2["walls_air"].as_array().unwrap() {
        assert!(air["q0"].as_array().unwrap().iter().any(|m| m["id"] == row[1]), "{row}");
    }
    // ring-outs (rcc_set_ringout_main 0x2030d0, docs/collision.md 5.2 / 9): the stage record's table, its standing entry
    // 1 when the fighter faces away from the edge, a down entry 4..7
    for row in ps2["ringouts"].as_array().unwrap() {
        let st = &col["stages"][row[0].as_u64().unwrap() as usize];
        let t =
            col["ringout_motion_tables"].as_array().unwrap().iter().find(|t| t["va"] == st["ringout_table"]).unwrap();
        assert_eq!(t["main"][row[3].as_u64().unwrap() as usize]["id"], row[2], "{row}");
    }
    // fence breaks (rcc_attack_hit_sub 0x1f9db8, docs/collision.md 9): a knockdown (0x400 on the standing victim) with
    // the type 3 flag 0x2000_0000
    for row in ps2["fence_breaks"].as_array().unwrap() {
        let m = motion(&row[0]);
        let t3 = m["setup"].as_array().unwrap().iter().find(|s| s["type"] == 3).unwrap();
        let flags = u32::from_str_radix(t3["flags"].as_str().unwrap().trim_start_matches("0x"), 16).unwrap();
        assert_eq!(flags & 0x400 != 0 && flags & 0x2000_0000 != 0, row[1].as_bool().unwrap(), "{row}");
    }
    let p = ok_vf4_converter::fightdata::parse_physics(&elf, &[], Version::EvoUsa).unwrap();
    let c = &p["constants"];
    assert_eq!(c["gravity_per_frame2"]["bits"], "0x3b443e72");
    assert_eq!(c["knockdown_damage_threshold"]["value"], 30);
    assert_eq!(c["juggle_same_move_angle_step"]["value"], 0x600);
    assert_eq!(c["jump_retarget_last_frame"]["value"], 10);
    assert_eq!(p["turn_rates"]["entries"][0]["deg_per_frame"].as_f64().map(f64::round), Some(12.0));
    // default costume items (item_all): Akira's headband, Brad's three, Dural none
    let items = ok_vf4_converter::fighters::default_items(&elf, &Version::EvoUsa.addrs()).unwrap();
    assert_eq!(items["CH_AKI"], ["AKI_ATAM_00"]);
    assert_eq!(items["CH_MUE"], ["MUE_ATAM_00", "MUE_JOHA_00", "MUE_KAHA_00"]);
    assert!(items["CH_DUR"].is_empty());
    for (k, v) in &items {
        for i in v {
            let dir =
                ok_vf4_converter::fighters::EVO_FIGHTERS.iter().find(|f| k[3..].starts_with(&f.dir[..2])).unwrap().dir;
            assert!(has(&g, &format!("VF4FILES/CH_{dir}/{i}.LNK")), "{k}: no {i}");
        }
    }
    // colour changes without a player card: Brad's pants and belt (ch_kic_zubon / _zubonbelt, ids 8 and 0) lightened
    // and tan as on the PS2; Vanessa's woodland camouflage (id 105) swapped for the desert one (100)
    let file = |p: &str| g.read(g.files.iter().find(|f| f.path == p).unwrap()).unwrap();
    let colours = |c: &str| {
        let d = format!("VF4FILES/CH_{c}");
        ok_vf4_converter::fighters::default_colours(
            c,
            0,
            &file(&format!("{d}/K_{c}.BIN")),
            &file(&format!("{d}/J_{c}.BIN")),
        )
        .unwrap()
    };
    use ok_vf4_converter::fighters::ColourChange;
    let brad = |key| ColourChange { key, swap: -1, lum: 60, sat: 0, hue: 0, colour: Some([0xb2, 0x8f, 0x6c]) };
    assert_eq!(colours("MUE"), [brad(8), brad(0)]);
    assert_eq!(colours("BLK"), [ColourChange { key: 105, swap: 100, lum: 0, sat: 0, hue: 0, colour: None }]);
    let ids = ok_vf4_converter::fighters::bank_ids(&file("VF4FILES/CH_MUE/PS2CH_MUE.TEX")).unwrap();
    assert_eq!((ids.len(), ids[0], ids[9], ids[30]), (31, -1, 8, 29));
    let names = ok_vf4_converter::charlogic::GlobalMotionNames::new();
    let r = ok_vf4_converter::charlogic::parse_reaction_tables(&elf, &names, Version::EvoUsa).unwrap();
    assert_eq!(r["tables"].as_array().unwrap().len(), 80);
    assert_eq!(r["specials"]["td_normal"], serde_json::json!([521, 684, 311, 683]));
    // The grounded-lariat flag belongs to the request and must survive export.
    assert_eq!(r["tables"][33]["groups"][12][0], 0x10204);
    let b = ok_vf4_converter::charlogic::parse_basic_motions(&elf, &names, Version::EvoUsa).unwrap();
    // Goh's first basic motion (stand) lies in his bank (0x1682..0x17c6)
    let stand = b["characters"][14]["tables"][0][0].as_u64().unwrap();
    assert!((0x1682..0x17c6).contains(&stand), "{stand:#x}");
    // stages (docs/stages_evo.md): ROME's music and wall sounds, the old versions' VF4 music, training's by character;
    // a collision key per stage, the ring kind from it
    let col = serde_json::json!({"stage_collision": {"ROM": {"summary": {"kind": "breakable", "walls": {"count": 24, "enabled": 24}}},
        "NYC": {"summary": {"kind": "walled", "walls": {"count": 24, "enabled": 16, "top_y": 5.8, "bottom_y": 4.0}}}}});
    let s = ok_vf4_converter::fightdata::parse_stages_evo(&elf, &col).unwrap();
    let st = &s["stages"];
    // four flights over each arena, by the record's row of stg_cam_tbl
    assert_eq!(
        (&st[0]["flights"], &st[22]["flights"]),
        (&serde_json::json!([6, 7, 8, 31]), &serde_json::json!([26, 27, 28, 39]))
    );
    assert_eq!(st[13]["flights"], serde_json::json!([16, 16, 16, 16]));
    // the running game's fog in NOH; none in GDN
    assert_eq!(
        st[21]["fog"],
        serde_json::json!({"colour": [1.0, 0.87451, 0.6902], "start": -80.0, "end": 160.0, "density": 0.25})
    );
    assert!(st[17]["fog"].is_null());
    // disp_stage_fence: TRA1's glass/posts share the alpha-light pass;
    // TRA2 selects group 1. SUI uses group 5 only in Free Training.
    assert_eq!(st[7]["fence_groups"], serde_json::json!({"normal": 0, "free_training": 0}));
    assert_eq!(st[8]["fence_groups"], serde_json::json!({"normal": 1, "free_training": 1}));
    assert_eq!(st[3]["fence_groups"], serde_json::json!({"normal": 0, "free_training": 5}));
    assert!(st[0]["fence_groups"]["normal"].is_null()); // separate breakable-fence effects
    assert_eq!(st[3]["display_groups"], serde_json::json!({"normal": [0, 1, 2], "free_training": [3, 4, 5]}));
    assert_eq!(st[16]["display_groups"], serde_json::json!({"normal": [1, 2], "free_training": [3]}));
    assert_eq!(st[21]["display_groups"], serde_json::json!({"normal": [0], "free_training": [2]}));
    assert_eq!(st[35]["display_groups"], serde_json::json!({"normal": [0, 1, 2], "free_training": [0, 2, 3]}));
    assert!(st[0]["display_groups"].is_null()); // dynamic arena flags are a separate rule
    assert_eq!(
        (&st[0]["code"], &st[0]["light"], &st[0]["bgm"]["file"]),
        (&"ROM".into(), &"SN_ROM".into(), &"adx/vf41b16.adx".into())
    );
    assert_eq!(
        (&st[0]["sound"]["wall_hit"], &st[0]["sound"]["wall_break"], &st[0]["ring"]["kind"]),
        (&899.into(), &900.into(), &"breakable_fence".into())
    );
    assert_eq!((&st[1]["ring"]["kind"], &st[1]["ring"]["open_corners"]), (&"fence".into(), &true.into()));
    assert_eq!((&st[33]["code"], &st[33]["bgm"]["disc"]), (&"ROM_OLD".into(), &"VF4STRMS/ADX/COLOSSEUM.ADX".into()));
    assert_eq!((&st[24]["code"], &st[7]["bgm"]), (&"VF1_01".into(), &serde_json::Value::Null));
    assert_eq!(s["training_bgm_by_character"][0]["file"], "adx/vf41b19.adx");
    assert_eq!((&s["vs_select"][7]["stage"], &s["vs_select"][7]["old"]), (&0.into(), &33.into()));
    // arcade: the Aoi course opens on Aoi at NOH, every course ends on Dural at DURAL
    let a = ok_vf4_converter::fightdata::parse_arcade_evo(&elf, Version::EvoUsa.addrs().char_ids).unwrap();
    assert_eq!(
        (&a["courses"][0]["fights"][0]["name"], &a["courses"][0]["fights"][0]["stage"]),
        (&"Aoi".into(), &21.into())
    );
    for c in a["courses"].as_array().unwrap() {
        assert_eq!(c["fights"][10]["stage_name"], "DURAL STAGE");
    }
    assert_eq!(a["rank_by_difficulty_and_stage"][4][15], 30);
    // the HUD: training's group 4 sprites (frest: COMBO at 0, 88, 48 x 16 of _TRA_FREE), the messages' 8 effects and
    // the GAME OVER delay; the hit sounds' rule
    let h = ok_vf4_converter::fightdata::parse_hud_evo(&elf).unwrap();
    let uv = &h["training"]["uv"]["rects"];
    assert_eq!((uv.as_array().unwrap().len(), &uv[7]), (35, &serde_json::json!([0.0, 88.0, 48.0, 16.0])));
    assert_eq!(h["messages"]["effects"].as_object().unwrap().len(), 9);
    let snd = ok_vf4_converter::fightdata::parse_sounds_evo(&elf).unwrap();
    assert_eq!(snd["hit_sounds"]["rule"].as_array().unwrap().len(), 10);
    // the main menu's 29 items: ARCADE's courses first, RETURN last
    let fl = ok_vf4_converter::fightdata::parse_flow_evo(&elf).unwrap();
    let menu = fl["main_menu"].as_array().unwrap();
    assert_eq!(
        (menu.len(), &menu[0]["init"], &menu[28]["init"]),
        (29, &"mainsel_callback_arcade_init0".into(), &"mainsel_callback_return_init".into())
    );
}

#[test]
fn vf4_disc() {
    let Some(g) = disc("T_VF4") else { return };
    assert_eq!(g.version, Version::Vf4Usa);
    assert!(has(&g, "VF4FILES/CH_AKI/PS2CH_AKI.LNK_GZ"));
    assert!(has(&g, "VF4FILES/MOTHEAD_AKIRA.BIN"));
}

/// OpenKumite's pack of Evolution: the 16 fighters (two costumes and rigs each, their bodies and items), the stages (and the old versions), every motion bank and the
/// gameplay tables; written twice, the same fingerprint (no hash order in it).
#[test]
fn evolution_pack() {
    let Some(p) = std::env::var_os("T_VF4EVO") else {
        eprintln!("T_VF4EVO is not set: skipped");
        return;
    };
    let fingerprint = |n: usize| {
        let out = std::env::temp_dir().join(format!("ok_vf4_pack_{}_{n}", std::process::id()));
        let fs = ok_converter_common::io::StdFs(out.clone());
        ok_vf4_converter::pack::convert(
            &ok_converter_common::io::Ctx { out: &fs, log: &|_| {}, jobs: 1 },
            std::path::Path::new(&p),
        )
        .unwrap();
        let m: serde_json::Value = serde_json::from_slice(&std::fs::read(out.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(
            std::fs::read(out.join("assets/manifest.json")).unwrap(),
            std::fs::read(out.join("manifest.json")).unwrap()
        );
        assert_eq!(m["fighters"].as_array().unwrap().len(), 16);
        // Evolution's 30 and VF4's 14 it keeps for the VS select's old versions (stages.json's `<code>_OLD`)
        assert_eq!(m["stages"].as_array().unwrap().len(), 44);
        assert!(
            m["stages"].as_array().unwrap().iter().any(|s| s["code"] == "ROM_OLD" && s["file"] == "stages/rom_old.glb")
        );
        // the old arenas' own effect objects
        assert!(["cas", "djo", "umi"].iter().all(|s| out.join(format!("assets/stages/effects/ef_{s}.glb")).is_file()));
        let hair: serde_json::Value =
            serde_json::from_slice(&std::fs::read(out.join("assets/gameplay/secondary.json")).unwrap()).unwrap();
        let shun = std::fs::read_to_string(out.join("assets/fighters/shn_1.rig.json")).unwrap();
        assert!(shun.contains("t_hyoutan"), "Shun's gourd");
        for f in m["fighters"].as_array().unwrap() {
            assert_eq!(f["costumes"].as_array().unwrap().len(), 2, "{}", f["name"]);
            assert!(out.join("assets").join(f["ctrl"].as_str().unwrap()).is_file(), "{}", f["ctrl"]);
            assert!(out.join(format!("assets/motion/{}.json", f["bank"].as_str().unwrap().to_lowercase())).is_file());
            // each costume's body alone and every item that goes on it, each with its rig
            for c in f["costumes"].as_array().unwrap() {
                assert!(out.join("assets").join(c["body"].as_str().unwrap()).is_file(), "{}", c["file"]);
                // (the name its hair and cloth are listed under)
                assert!(hair["costumes"][c["code"].as_str().unwrap()].is_array(), "{}", c["code"]);
                for i in c["items"].as_array().unwrap() {
                    for k in ["file", "rig"] {
                        assert!(out.join("assets").join(i[k].as_str().unwrap()).is_file(), "{}", i[k]);
                    }
                }
            }
        }
        // Akira's 1P costume: 51 items (`item_aki_add` and the default AKI_ATAM_00, not in that list)
        let aki = &m["fighters"][0]["costumes"][0]["items"];
        assert_eq!(aki.as_array().unwrap().len(), 51);
        assert!(aki.as_array().unwrap().iter().any(|i| i["name"] == "AKI_ATAM_00" && i["default"] == true));
        for g in [
            "moves_cmn.json",
            "reactions.json",
            "basic_motions.json",
            "collision.json",
            "physics.json",
            "stages.json",
            "arcade.json",
            "hud.json",
        ] {
            assert!(out.join("assets/gameplay").join(g).is_file(), "{g}");
        }
        // the HUD: DSP_INGAME_1EVO's 17 layouts and 28 atlases, every atlas a file; READY (message 33) is layout 8's
        // letters 5..9
        let ui: serde_json::Value =
            serde_json::from_slice(&std::fs::read(out.join("assets/ui/dsp_ingame_1evo.json")).unwrap()).unwrap();
        assert_eq!(ui["layouts"].as_array().unwrap().len(), 17);
        assert_eq!(ui["images"].as_array().unwrap().len(), 28);
        for i in ui["images"].as_array().unwrap() {
            assert!(out.join("assets").join(i["file"].as_str().unwrap()).is_file(), "{}", i["file"]);
        }
        let hud: serde_json::Value =
            serde_json::from_slice(&std::fs::read(out.join("assets/gameplay/hud.json")).unwrap()).unwrap();
        let ready = &hud["messages"]["list"][33];
        assert_eq!(ready["layout"], 8);
        assert_eq!(
            ready["letters"].as_array().unwrap().iter().map(|l| l[2].as_i64().unwrap()).collect::<Vec<_>>(),
            [5, 6, 7, 8, 9]
        );
        assert_eq!(hud["ingame"]["face_ofs"][14], 4, "Goh's name and face: frame 4");
        // sound: every stream (223 ADX), every bank's sequences (se_fd's 10 sets); Akira's first attack shout is
        // vo_akira's set 0 sequence 0 on his voice bank (sound_file 64)
        let json = |p: &str| -> serde_json::Value {
            serde_json::from_slice(&std::fs::read(out.join("assets").join(p)).unwrap()).unwrap()
        };
        assert_eq!(json("audio/music.json")["tracks"].as_object().unwrap().len(), 223);
        let se = json("audio/se.json");
        let fd = se["banks"]["SE_FD"]["sequences"].as_object().unwrap();
        assert_eq!(fd.keys().filter_map(|k| k.split('_').next()).collect::<std::collections::BTreeSet<_>>().len(), 10);
        assert!(fd.values().all(|f| out.join("assets").join(f.as_str().unwrap()).is_file()));
        let snd = json("gameplay/sounds.json");
        let aki = &snd["characters"][0];
        assert_eq!((aki["voice_bank"].as_i64(), aki["voice_1p"]["attack"][0].as_i64()), (Some(64), Some(968)));
        assert_eq!(snd["ids"][968], serde_json::json!([0, 0]));
        assert_eq!(snd["sound_file"][64][0], "other/vo_akira.sp2");
        // the 19 movies with their sound; the select screen's portraits (CRICMP pictures) and the wallpapers
        let movies = m["movies"].as_array().unwrap();
        assert_eq!(movies.len(), 19);
        for v in movies {
            assert!(out.join("assets/video").join(v["file"].as_str().unwrap()).is_file());
            assert!(out.join("assets/video").join(v["audio_file"].as_str().unwrap()).is_file());
        }
        let sel = json("ui/sel_cha/sel_cha_aki_1p.json");
        assert_eq!(sel["images"][0]["size"], serde_json::json!([256, 512]));
        assert!(out.join("assets/ui/wallpaper/wp_001.png").is_file());
        std::fs::remove_dir_all(&out).unwrap();
        m["fingerprint"].clone()
    };
    assert_eq!(fingerprint(1), fingerprint(2));
}

//! Fight engine data tables of Virtua Fighter 4 (PS2, SLUS-20323): body collision spheres,
//! stage collision meshes (`ST_*_COL.BIN`) and movement physics constants.
//!
//! Specs: docs/collision.md and docs/physics.md. VA = file offset + 0xFF000.
//! `parse_collision` writes `gameplay/collision.json`, `parse_physics` writes
//! `gameplay/physics.json`; the per-motion physics records come from the decoded MOTHEAD
//! setup lists (see `charlogic::parse_mothead`).

use anyhow::{Result, anyhow, bail};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// Bounds-checked little-endian reader over the executable, addressed by VA (VA - file offset from its first
/// segment: 0xff000 in SLUS_203.23, 0xfff80 in SLUS_206.16).
struct Elf<'a>(&'a [u8], usize);

/// Authored secondary-bone chains and per-joint tuning, addressed by names so
/// assembled costume/item meshes need not retain the PS2's matrix slot numbers.
pub fn parse_secondary_evo(data: &[u8]) -> Result<Value> {
    let e = elf_of(data);
    let symbols = crate::charlogic::elf_symbols(data)?;
    let names: HashMap<_, _> = symbols.iter().map(|(at, _, name)| (*at as usize, name.as_str())).collect();
    let mut costumes = Map::new();
    for (at, _, name) in &symbols {
        let Some(suffix) = name.strip_prefix("osage3_tbl_CH_") else { continue };
        let Some(code) = suffix.split('_').next() else { continue };
        // Retail extra-costume BSS parameter arrays are not file-backed.
        let params = symbols.iter().find(|(_, _, n)| *n == format!("{}_osage3_param", code.to_lowercase())).map(|s| s.0 as usize).filter(|p| *p < 0x736af0).unwrap_or(0x4957a0);
        let colliders = secondary_colliders(&e, &symbols, &format!("{}_osage3_coli_tbl", code.to_lowercase()))?;
        let mut chains = Vec::new();
        for i in 0..64 {
            let chain = e.u32(*at as usize + i * 4)? as usize;
            if chain == 0 { break; }
            let mut root = Value::Null;
            let mut joints = Vec::new();
            for j in 0..128 {
                let kind = e.u32(chain + j * 8)?;
                let p = e.u32(chain + j * 8 + 4)? as usize;
                anyhow::ensure!(kind <= 4, "invalid secondary chain opcode");
                if kind == 1 {
                    let slot = e.u32(p)? as usize;
                    anyhow::ensure!(slot < 25, "invalid secondary root slot");
                    root = json!({"joint": e.cstr(e.u32(0x46fcb0 + slot * 4)? as usize, 64)?, "position": e.f32s(p + 4, 3)?, "angles": e.i16s(p + 16, 3)?});
                } else if kind != 2 {
                    let symbol = names.get(&p).ok_or_else(|| anyhow!("unnamed secondary joint {p:#x}"))?;
                    let Some((_, joint)) = symbol.rsplit_once("_j_ex_") else { bail!("unknown secondary joint {symbol}") };
                    let index = e.u32(p + 12)? as usize;
                    anyhow::ensure!(index < 100, "secondary parameter index");
                    let param = params + index * 24;
                    joints.push(json!({"joint": format!("j_ex_{joint}"), "length": e.f32(p)?, "link": e.i32(p + 4)?,
                        "pull": e.f32(param + 4)?, "drag": e.f32(param + 8)?, "gravity": e.f32(param + 12)?,
                        "limits": e.i16s(param, 2)?, "rest_angles": e.i16s(param + 16, 2)?,
                        "colliders": colliders.get(&index).cloned().unwrap_or_default()}));
                }
                if kind == 0 || kind == 4 { break; }
            }
            anyhow::ensure!(!root.is_null() && !joints.is_empty() && joints.len() < 128, "invalid secondary chain");
            chains.push(json!({"root": root, "joints": joints}));
        }
        anyhow::ensure!(chains.len() < 64, "unterminated secondary table");
        costumes.insert(code.to_string(), json!(chains));
    }
    Ok(json!({"format": "vf4evo_secondary", "gravity": f32::from_bits(0x3b443e72), "costumes": costumes,
        "source": {"step": 0x2b5920, "init": 0x2b6450}}))
}

/// What each secondary link is kept out of (table `name`: link number, shapes up to a type 0): 1 a ball,
/// 2, 3 and 4 a cylinder along its joint's z, x and y, `from`..`to`.
fn secondary_colliders(e: &Elf<'_>, symbols: &[(u32, u32, String)], name: &str) -> Result<HashMap<usize, Vec<Value>>> {
    let mut out = HashMap::new();
    let Some(at) = symbols.iter().find(|(_, _, n)| n == name).map(|s| s.0 as usize) else { return Ok(out) };
    let addrs = crate::version::Version::EvoUsa.addrs();
    for i in 0..128 {
        let link = e.i32(at + i * 8)?;
        if link < 0 {
            return Ok(out);
        }
        let shapes = e.u32(at + i * 8 + 4)? as usize;
        let mut list = Vec::new();
        for k in 0.. {
            let p = shapes + k * 28;
            let kind = e.i16(p)?;
            if kind == 0 {
                break;
            }
            let slot = e.i16(p + 2)? as usize;
            anyhow::ensure!((1..=4).contains(&kind) && slot < addrs.joint_count && k < 16, "invalid shape in {name}");
            list.push(json!({"shape": (kind != 1).then(|| ["z", "x", "y"][kind as usize - 2]).unwrap_or("ball"),
                "joint": e.cstr(e.u32(addrs.joint_names + slot * 4)? as usize, 64)?, "position": e.f32s(p + 4, 3)?,
                "radius": e.f32(p + 16)?, "from": e.f32(p + 20)?, "to": e.f32(p + 24)?}));
        }
        out.insert(link as usize, list);
    }
    bail!("unterminated {name}")
}

/// Include the default costume accessories' OSGT chains (e.g. Lau's braid).
/// Pointers in OSGT are relative to the payload after its 16-byte header.
pub fn parse_secondary_with_items_evo(data: &[u8], read: impl Fn(&str) -> Option<Vec<u8>>) -> Result<Value> {
    let mut result = parse_secondary_evo(data)?;
    let e = elf_of(data);
    let symbols = crate::charlogic::elf_symbols(data)?;
    let addrs = crate::version::Version::EvoUsa.addrs();
    let defaults = crate::fighters::default_items(data, &addrs)?;
    for (costume, items) in defaults {
        let code = costume.strip_prefix("CH_").unwrap_or(&costume);
        let Some(params) = symbols.iter().find(|(_, _, n)| *n == format!("{}_osage3_param", code.to_lowercase())).map(|s|s.0 as usize) else {continue};
        if params >= 0x736af0 {continue;}
        let mut colliders = secondary_colliders(&e, &symbols, &format!("{}_osage3_coli_tbl", code.to_lowercase()))?;
        // (these default hairs have tables of their own)
        let own = match code {
            "BLK" => "blk_kami00_osage3_coli_tbl",
            "LAU" => "itm_lau_atam00_tbl",
            "PAI" => "itm_pai_atam00_coli_tbl",
            _ => "",
        };
        colliders.extend(secondary_colliders(&e, &symbols, own)?);
        for name in items {
            let Some(bytes) = read(&format!("{name}.ITM")) else {continue};
            if !bytes.starts_with(b"OSGT") || bytes.len() < 24 {continue;}
            let item = Elf(&bytes[16..], 0);
            for n in 0..64 {
                let chain = item.u32(n * 4)? as usize;
                if chain == 0 {break;}
                let mut root = Value::Null;
                let mut links = Vec::new();
                for k in 0..128 {
                    let kind = item.u32(chain + k * 8)?;
                    let p = item.u32(chain + k * 8 + 4)? as usize;
                    anyhow::ensure!(kind <= 4, "invalid OSGT opcode in {name}");
                    if kind == 1 {
                        let slot = item.u32(p)? as usize;
                        anyhow::ensure!(slot < addrs.joint_count, "invalid OSGT root in {name}");
                        root = json!({"joint":e.cstr(e.u32(addrs.joint_names + slot * 4)? as usize,64)?,
                            "position":item.f32s(p+4,3)?, "angles":item.i16s(p+16,3)?});
                    } else if kind != 2 {
                        let slot = item.u32(p+8)? as usize;
                        let index = item.u32(p+12)? as usize;
                        anyhow::ensure!(slot < addrs.joint_count && index < 100, "invalid OSGT link in {name}");
                        let param = params + index * 24;
                        links.push(json!({"joint":e.cstr(e.u32(addrs.joint_names+slot*4)? as usize,64)?,
                            "length":item.f32(p)?,"link":item.i32(p+4)?,"pull":e.f32(param+4)?,
                            "drag":e.f32(param+8)?,"gravity":e.f32(param+12)?,
                            "limits":e.i16s(param,2)?,"rest_angles":e.i16s(param+16,2)?,
                            "colliders":colliders.get(&index).cloned().unwrap_or_default()}));
                    }
                    if kind == 0 || kind == 4 {break;}
                }
                anyhow::ensure!(!root.is_null() && !links.is_empty() && links.len()<128,"invalid OSGT chain in {name}");
                let chains = result["costumes"][code].as_array_mut().ok_or_else(||anyhow!("no body chains for {code}"))?;
                // An accessory can replace body joints as well as add new ones.
                chains.retain(|c| !c["joints"].as_array().is_some_and(|joints|joints.iter().any(|j|links.iter().any(|l|l["joint"]==j["joint"]))));
                chains.push(json!({"root":root,"joints":links,"item":name}));
            }
        }
    }
    Ok(result)
}

/// Evolution's breakable fence placement (efc_fence_def_disp 0x279440).
/// Bank 1 is EVOEF2; object numbers are display groups, not mesh indices.
pub fn parse_fences_evo(data: &[u8]) -> Result<Value> {
    let e = elf_of(data);
    let mut stages = Map::new();
    for (code, roots) in [("ROM", 0x44e208), ("YAM", 0x44eea8)] {
        let mut lists = Vec::new();
        for list in 0..2 {
            let root = e.u32(roots + list * 4)? as usize;
            let mut entries = Vec::new();
            for i in 0..24 {
                let p = root + i * 0x24;
                let position = e.f32s(p, 3)?;
                let object = e.i32(p + 0x10)?;
                let remnant = e.i32(p + 0x14)?;
                if position.iter().any(|v| !v.is_finite() || v.abs() > 100.0)
                    || !(0..4096).contains(&object)
                    || !(-1..4096).contains(&remnant)
                {
                    bail!("invalid {code} fence {i}");
                }
                entries.push(json!({"position": position, "yaw": e.i16(p + 0xc)?,
                    "object": object, "remnant": remnant, "remnant_yaw": e.i16(p + 0x1e)?}));
            }
            lists.push(entries);
        }
        let motion_table = if code == "ROM" { 0x44d548 } else { 0x44e2c8 };
        let animations = (0..2).map(|i| {
            let groups = terminated_groups(&e, e.u32(motion_table + i * 4)? as usize, 64)?;
            let mut skip = Vec::new();
            if i == 0 {
                let at = if code == "ROM" { 0x450390 } else { 0x450370 };
                for k in 0..32 { let node = e.i16(at + k * 2)?; if node < 0 { break; } skip.push(node); }
            }
            Ok(json!({"motion": if code == "ROM" { 37 + i } else { 35 + i }, "groups": groups, "skip": skip}))
        }).collect::<Result<Vec<_>>>()?;
        stages.insert(
            code.into(),
            json!({"file": format!("stages/effects/evoef2_{}.glb", code.to_lowercase()),
            "panels": lists[0], "posts": lists[1], "animations": animations}),
        );
    }
    Ok(
        json!({"format": "vf4evo_fences", "source": "SLUS_206.16 efc_rom_fence_roots / efc_yam_fence_roots", "stages": stages}),
    )
}

fn terminated_groups(e: &Elf<'_>, pointer: usize, limit: usize) -> Result<Vec<i32>> {
    let mut groups = Vec::new();
    for i in 0..limit {
        let group = e.i32(pointer + i * 4)?;
        if group == -1 { return Ok(groups); }
        anyhow::ensure!((-2..4096).contains(&group), "invalid effect group");
        groups.push(group);
    }
    bail!("unterminated effect group list")
}

/// Evolution's motion-branch input tables, read by rct_select_mhsub (0x1ee840).
/// Conditions are [value, mask, kind]: kind 0 rejects held bits, 1 compares newly
/// pressed bits, 2 compares held bits. Holds are [counter, release mask, direction].
/// Kept as data so the engine need not assume the original VF4 executable's tables.
pub fn parse_input_evo(data: &[u8]) -> Result<Value> {
    let elf = elf_of(data);
    let table = |va: usize, count: usize| -> Result<Vec<[u16; 3]>> {
        (0..count)
            .map(|i| {
                let at = va + i * 6;
                Ok([elf.i16(at)? as u16, elf.i16(at + 2)? as u16, elf.i16(at + 4)? as u16])
            })
            .collect()
    };
    let conditions = table(0x548960, 54)?;
    let holds = table(0x3e86b0, 16)?;
    if conditions.iter().any(|r| r[2] > 2) || holds.iter().any(|r| r[0] > 7) {
        bail!("Evolution motion-branch input tables are invalid");
    }
    Ok(json!({"format": "vf4evo_input", "conditions": conditions, "holds": holds,
        "source": {"boot": "SLUS_206.16", "conditions": 0x548960, "holds": 0x3e86b0, "reader": 0x1ee840}}))
}

/// Command Training's two-fighter placements, selected by cmtrResetRobPosition
/// (0x327370). Keep PS2 yaw units; the native engine converts coordinates.
pub fn parse_command_training_evo(data: &[u8]) -> Result<Value> {
    let e = elf_of(data);
    let mut groups = Map::new();
    for (name, base, count) in
        [("special", 0x58a870, 5), ("response", 0x58a910, 2), ("down", 0x58a950, 8), ("side", 0x58aa50, 2)]
    {
        let mut pairs = Vec::new();
        for pair in 0..count {
            let mut fighters = Vec::new();
            for seat in 0..2 {
                let at = base + pair * 32 + seat * 16;
                let position = e.f32s(at + 4, 3)?;
                if position.iter().any(|v| !v.is_finite() || v.abs() > 100.0) {
                    bail!("invalid Command Training position {name}/{pair}/{seat}");
                }
                fighters.push(json!({"yaw": e.i16(at + 2)? as u16, "position": position}));
            }
            pairs.push(fighters);
        }
        groups.insert(name.into(), json!(pairs));
    }
    let mut drinks = Vec::new();
    for i in 0..64 {
        let at = 0x58b610 + i * 4;
        let id = e.i16(at)? as u16;
        if id == 0 {
            break;
        }
        let count = e.i16(at + 2)? as u16;
        if count > 40 {
            bail!("invalid Command Training drink requirement");
        }
        drinks.push([id, count]);
    }
    if drinks.is_empty() || drinks.len() == 64 {
        bail!("unterminated Command Training drink requirements");
    }
    let mut cameras = Vec::new();
    for i in 0..7 {
        let preset = e.f32s(0x58aa90 + i * 48, 12)?;
        if preset.iter().any(|v| !v.is_finite() || v.abs() > 100.0) {
            bail!("invalid Command Training camera");
        }
        cameras.push(preset);
    }
    // entCmdTrnAttackMode's Dural choices. Command Training's enemy table
    // assigns Dural to every playable fighter; these are pad sequences.
    let mut dummy_attacks = Vec::new();
    for (state, address) in [
        0x4a9420, 0x4abcd0, 0x4aaa70, 0x4a9630, 0x4a9410, 0x4abbd0, 0x4a9f90, 0x4a9750, 0x4a9730, 0x4aab00, 0x4abdb0,
        0x4b0430, 0x4a9740, 0x4b0400, 0x4b0410, 0x4b0420, 0x4b0440, 0x4b0450, 0x4b0460, 0x4b0470, 0x4b0480,
    ]
    .into_iter()
    .enumerate()
    .map(|(index, address)| (index + 30, address))
    .chain([(5, 0x4b0460), (6, 0x4b0470)])
    {
        let mut steps = Vec::new();
        let mut ended = false;
        for i in 0..64 {
            let pad = e.u32(address + i * 8)?;
            let frames = e.u32(address + i * 8 + 4)?;
            if pad == 0 && frames == 0 {
                ended = true;
                break;
            }
            if pad > 255 || !(1..=600).contains(&frames) {
                bail!("invalid Command Training dummy input");
            }
            steps.push(json!({"pad": pad, "frames": frames}));
        }
        if !ended || steps.is_empty() {
            bail!("unterminated Command Training dummy input");
        }
        dummy_attacks.push(json!({"state": state, "steps": steps}));
    }
    // entCmdTrnForwardMode approaches before the ground-attack countdown.
    let mut approach_steps = Vec::new();
    for i in 0..4 {
        let at = 0x4a9670 + i * 8;
        approach_steps.push(json!({"pad": e.u32(at)?, "frames": e.u32(at + 4)?}));
    }
    if e.u32(0x4a9690)? != 0 || e.u32(0x4a9694)? != 0 {
        bail!("unterminated training approach");
    }
    let ground_approach = json!({
        "start_distance": f32::from_bits((e.u32(0x2d37a0)? & 0xffff) << 16),
        "stop_distance": f32::from_bits((e.u32(0x2d13a4)? & 0xffff) << 16),
        "steps": approach_steps
    });
    // entCmdTrnCounterYarareMode avoids selected opening strikes before
    // offering a counter-hit on the follow-up. These are ordinary pad inputs.
    let mut counter_guards = Vec::new();
    for (character_at, exercise_at, move_at, script) in [
        (0x2d16b0, 0x2d16d0, 0x2d16e4, 0x4a9640),
        (0x2d17e0, 0x2d17fc, 0x2d1810, 0x4a9640),
        (0x2d17e0, 0x2d1914, 0x2d1928, 0x4a93c0),
        (0x2d17e0, 0x2d1914, 0x2d1a2c, 0x4a93a0),
    ] {
        let immediate = |address| -> Result<u32> { Ok(e.u32(address)? & 0xffff) };
        let pad = e.u32(script)?;
        if pad > 255 || e.u32(script + 4)? != 1 || e.u32(script + 8)? != 0 || e.u32(script + 12)? != 0 {
            bail!("invalid Command Training counter guard");
        }
        counter_guards.push(json!({"character": immediate(character_at)?, "exercise": immediate(exercise_at)?, "move_number": immediate(move_at)?, "pad": pad}));
    }
    // entCmdTrnNoActCheck (0x2d3860) ducks Jeffry's opening high kick in
    // the kick-to-throw exercise, then stands for the second kick.
    let neutral_guards = [json!({
        "character": e.u32(0x2d3720)? & 0xffff,
        "exercise": e.u32(0x2d3880)? & 0xffff,
        "move_number": e.u32(0x2d38a0)? & 0xffff,
        "pad": e.u32(0x4a9640)?
    })];
    // entCmdTrnNoActCheck also approaches Vanessa's early reverse kicks,
    // allowing the authored kick-to-catch continuation to connect.
    let reactive_approaches = [json!({
        "character": e.u32(0x2d39d0)? & 0xffff,
        "exercises": [e.u32(0x2d39e0)? & 0xffff, e.u32(0x2d39e8)? & 0xffff],
        "motions": [e.u32(0x2d3a30)? & 0xffff, e.u32(0x2d3a38)? & 0xffff],
        "before_frame": e.u32(0x2d3a20)? & 0xffff,
        "max_distance": f32::from_bits(((e.u32(0x2d3a00)? & 0xffff) << 16) | (e.u32(0x2d3a04)? & 0xffff))
    })];
    // entCmdTrnPaiVsPaiMode supplies a real reversal input before contact;
    // the player's P+G then counters that paired reversal.
    let counter_reversal = json!({
        "distance": f32::from_bits(((e.u32(0x2d152c)? & 0xffff) << 16) | (e.u32(0x2d1534)? & 0xffff)),
        "lead_frames": -(e.u32(0x2d1564)? as u16 as i16),
        "short_window": e.u32(0x2d1570)? & 0xffff,
        "mask": ((e.u32(0x2d1580)? & 0xffff) << 16) | (e.u32(0x2d1584)? & 0xffff),
        "mid_levels": [e.u32(0x2d1594)? & 0xffff, e.u32(0x2d159c)? & 0xffff],
        "mid": {"pad": e.u32(0x4b04a0)?, "frames": e.u32(0x4b04a4)?},
        "other": {"pad": e.u32(0x4b0490)?, "frames": e.u32(0x4b0494)?}
    });
    // cmtrCpudemoInit starts Kage's stance reversals early so the stance
    // entry finishes before the dummy's independently timed kick.
    let demo_timing = json!({
        "default": e.u32(0x328bfc)? & 0xffff,
        "overrides": [{"character": e.u32(0x328c48)? & 0xffff,
            "exercises": [e.u32(0x328c64)? & 0xffff, e.u32(0x328c6c)? & 0xffff],
            "delay": e.u32(0x328c78)? & 0xffff}]
    });
    // Training's controller and input-strip artwork. Keep sprite rectangles
    // and authored positions in the pack, not approximations in the frontend.
    let rectangles = |base: usize, count: usize, size: f64| -> Result<Vec<Vec<f64>>> {
        (0..count)
            .map(|i| {
                let r = e.f32s(base + i * 16, 4)?;
                if r.iter().any(|v| !v.is_finite() || *v < 0.0)
                    || r[2] <= 0.0
                    || r[3] <= 0.0
                    || r[0] + r[2] > size
                    || r[1] + r[3] > size
                {
                    bail!("invalid training input sprite");
                }
                Ok(r)
            })
            .collect()
    };
    let input_display = json!({
        "controller_atlas": "ui/scroll/_tra_com_lever.png",
        "controller_sprites": rectangles(0x4ba240, 20, 256.0)?,
        "command_sprites": rectangles(0x543ac0, 14, 256.0)?,
        "stick_offsets": (1..10).map(|i| e.f32s(0x4c1008 + i * 8, 2)).collect::<Result<Vec<_>>>()?,
        "stick_centers": (1..10).map(|i| e.f32s(0x4c0fc0 + i * 8, 2)).collect::<Result<Vec<_>>>()?,
        "buttons": (0..3).map(|i| {
            let at = 0x4c1060 + i * 12;
            Ok(json!({"mask": e.i16(at)?, "released": e.u8(at + 2)?, "pressed": e.u8(at + 3)?, "x": e.f32s(at + 4, 1)?[0]}))
        }).collect::<Result<Vec<_>>>()?,
        "pulse_alpha": (0..16).map(|i| e.u8(0x4c0fb0 + i)).collect::<Result<Vec<_>>>()?,
        "direction_effects": (0..9).map(|i| (0..5).map(|j| Ok(e.u8(0x4c0f80 + i * 5 + j)? as i8)).collect::<Result<Vec<_>>>()).collect::<Result<Vec<_>>>()?,
        "source": {"controller": 0x3359e0, "events": 0x32e710, "timeline": 0x32e290}
    });
    Ok(
        json!({"format": "vf4evo_command_training", "placements": groups, "drink_requirements": drinks, "cameras": cameras, "dummy_attacks": dummy_attacks, "counter_guards": counter_guards, "neutral_guards": neutral_guards, "ground_approach": ground_approach, "reactive_approaches": reactive_approaches, "counter_reversal": counter_reversal, "demo_timing": demo_timing, "input_display": input_display,
        "source": {"boot": "SLUS_206.16", "reader": 0x327370, "tables": [0x58a870, 0x58a910, 0x58a950, 0x58aa50]}}),
    )
}

/// Situation-dependent throw fallbacks (rcc_attack_hit_sub_nage, 0x1f9100)
/// and character reach (rob_info_calc_nage_flag, 0x20d8f0).
pub fn parse_throws_evo(data: &[u8]) -> Result<Value> {
    let e = elf_of(data);
    let mut fallback = Vec::new();
    for i in 0..32 {
        let at = 0x3e8720 + i * 16;
        let eligibility = e.u32(at)?;
        if eligibility == 0 {
            break;
        }
        let link = e.u32(at + 4)?;
        let offset = e.u32(at + 8)?;
        let basic = e.u8(at + 12)? as i8;
        if !matches!(offset, 0 | 0x10000) || !(-1..92).contains(&basic) {
            bail!("invalid throw fallback {i}");
        }
        fallback.push(json!({"eligibility": eligibility, "link": link, "offset": offset, "basic": basic}));
    }
    if fallback.is_empty() || fallback.len() == 32 {
        bail!("unterminated throw fallback table");
    }
    let mut ranges = Vec::new();
    for character in 0..17 {
        let at = 0x56df70 + character * 0x48;
        let pair = e.f32s(at + 0x18, 2)?;
        if pair.iter().any(|v| !v.is_finite() || *v <= 0.0 || *v > 4.0) {
            bail!("invalid throw reach {character}");
        }
        ranges.push(pair);
    }
    Ok(json!({"format": "vf4evo_throws", "fallback": fallback, "ranges": ranges,
        "source": {"boot": "SLUS_206.16", "table": 0x3e8720, "characters": 0x56df70,
            "selection": 0x1f9100, "eligibility": 0x20d8f0}}))
}

/// change_pose_camera's pose cameras, in the order of their replacements at 0x43acc0.
const OLD_ARENA_CAMERAS: [usize; 37] = [
    0xc2, 0xc4, 0xc8, 0xca, 0xcb, 0xcc, 0xf6, 0xcd, 0xce, 0xd0, 0xd1, 0xd2, 0xd3, 0xd4, 0xd8, 0xd9, 0xdb, 0xdc, 0xdd, 0xdf,
    0xe0, 0xe2, 0xe3, 0xe4, 0xf7, 0x102, 0x105, 0x106, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xee, 0xef, 0xf2,
];

/// Evolution's authored winner cameras. Eight Hermite channels are eye XYZ,
/// target XYZ, roll and FOV. Keys store frame, incoming/outgoing tangent and
/// value; calc_curve_value16_camera (0x2a9580) evaluates time in seconds.
pub fn parse_cameras_evo(data: &[u8]) -> Result<Value> {
    let e = elf_of(data);
    let half = |at| -> Result<f32> {
        let h = e.i16(at)? as u16 as u32;
        let v = if h == 0 { 0.0 } else { f32::from_bits((((h & 0x7fff) << 13) + 0x3800_0000) | ((h & 0x8000) << 16)) };
        if !v.is_finite() {
            bail!("non-finite camera value at {at:#x}");
        }
        Ok(v)
    };
    let track = |id: usize, at: usize| -> Result<Value> {
        let channels = e.u32(at)? as usize;
        let defaults = e.u32(at + 4)? as usize;
        let timing = e.u32(at + 8)? as usize;
        let start = e.f32(timing)?;
        let end = e.f32(timing + 4)?;
        if !start.is_finite() || !end.is_finite() || start < 0.0 || end < start || end > 120.0 {
            bail!("bad camera timing {id}");
        }
        let mut curves = Vec::new();
        for axis in 0..8 {
            let curve = e.u32(channels + axis * 4)? as usize;
            let mut keys = Vec::new();
            if curve != 0 {
                let count = e.i16(curve)? as u16 as usize;
                if count == 0 || count > 1024 {
                    bail!("bad camera key count {id}/{axis}");
                }
                let keys_at = e.u32(curve + 4)? as usize;
                let mut last = i32::from(i16::MIN) - 1;
                for k in 0..count {
                    let key = keys_at + k * 8;
                    let frame = e.i16(key)?;
                    // (two keys on one frame: a cut)
                    if i32::from(frame) < last {
                        bail!("unordered camera keys {id}/{axis}");
                    }
                    last = i32::from(frame);
                    keys.push(json!([frame, half(key + 2)?, half(key + 4)?, half(key + 6)?]));
                }
            }
            curves.push(json!({"default": half(defaults + axis * 2)?, "keys": keys}));
        }
        Ok(json!({"start": start, "end": end, "flags": e.u32(at + 12)?, "channels": curves}))
    };
    let table = |base: usize, count: usize| -> Result<Vec<Value>> {
        (0..count).map(|id| track(id, e.u32(base + id * 4)? as usize)).collect()
    };
    // pose_sicam_tbl ends at CAMERA_CAS_01_frame (0x4217b0).
    let cameras = table(0x421330, 288)?;
    let throws = table(0x3f9c40, 202)?;
    // stage_sicam_tbl: the flights over the arena before a fight (stages.json `flights`).
    let flights = table(0x435b40, 115)?;
    // change_pose_camera 0x215260: the VF4 arenas (stage 33 on) film these poses with cameras of their own.
    let mut old_cameras = serde_json::Map::new();
    for (i, id) in OLD_ARENA_CAMERAS.into_iter().enumerate() {
        old_cameras.insert(id.to_string(), track(id, 0x43acc0 + i * 16)?);
    }
    // Entrance pairs immediately precede the winner table: three motion/camera
    // alternatives per character (SLUS_206.16 0x5703a0, 12 bytes per fighter).
    let mut intros = Vec::new();
    for character in 0..17 {
        let mut poses = Vec::new();
        for slot in 0..3 {
            let at = 0x5703a0 + character * 12 + slot * 4;
            let motion = e.i16(at)? as u16;
            let camera = e.i16(at + 2)?;
            if camera < -1 || camera >= cameras.len() as i16 {
                bail!("bad entrance camera {camera}");
            }
            poses.push(json!({"motion": motion, "camera": camera}));
        }
        intros.push(poses);
    }
    let mut winners = Vec::new();
    for character in 0..17 {
        let mut poses = Vec::new();
        for slot in 0..10 {
            let at = 0x570490 + character * 40 + slot * 4;
            let motion = e.i16(at)? as u16;
            let camera = e.i16(at + 2)?;
            if camera < -1 || camera >= cameras.len() as i16 {
                bail!("bad winner camera {camera}");
            }
            poses.push(json!({"motion": motion, "camera": camera}));
        }
        winners.push(poses);
    }
    Ok(json!({"format": "vf4evo_cameras", "cameras": cameras, "throws": throws, "winners": winners, "intros": intros, "flights": flights, "old_cameras": old_cameras,
        "source": {"boot": "SLUS_206.16", "curves": 0x421330, "throw_curves": 0x3f9c40, "winners": 0x570490, "intros": 0x5703a0, "flights": 0x435b40, "old_cameras": 0x215260,
            "evaluate": 0x2a9580, "transform": 0x214fa8}}))
}

/// The 33-node celebration rig and per-costume corrections used by
/// mot_calc_kao_loop / apply_face_mesh_mat. Kept separate from the body rig.
pub fn parse_facial_animation_evo(data: &[u8]) -> Result<Value> {
    let e = elf_of(data);
    let names = (0..31).map(|i| e.cstr(e.u32(0x45e000 + i * 4)? as usize, 64)).collect::<Result<Vec<_>>>()?;
    let mut characters = Vec::new();
    for id in 0..17 {
        let model = e.u32(0x56df70 + id * 72 + 0x44)? as usize;
        let table = e.u32(model + 0x88)? as usize;
        let table = if table == 0 { 0x55fd10 } else { table };
        let nodes = (0..33)
            .map(|i| {
                let a = table + i * 40;
                Ok(json!({"flags": e.u32(a)?, "translation": e.f32s(a + 8, 3)?}))
            })
            .collect::<Result<Vec<_>>>()?;
        let costumes = (0..2)
            .map(|c| {
                let table = e.u32(0x46c900 + (id * 2 + c) * 4)? as usize;
                (0..31).map(|i| e.f32s(table + i * 64, 16)).collect::<Result<Vec<_>>>()
            })
            .collect::<Result<Vec<_>>>()?;
        characters.push(json!({"nodes": nodes, "corrections": costumes}));
    }
    Ok(json!({"format": "vf4evo_facial_animation", "names": names, "characters": characters,
        "basis": e.f32s(0x46c9a0, 16)?,
        "source": {"boot": "SLUS_206.16", "pose": 0x2a3be0, "skin": 0x2b33f0}}))
}

/// New York's per-fighter search lights (`efc_nyc_light_init`, `rob_search_lightx2`).
/// Values come from the retail initializer, not a replacement stage preset.
pub fn parse_dynamic_lights_evo(data: &[u8]) -> Result<Value> {
    let e = elf_of(data);
    let constant = |at: usize, low: Option<usize>| -> Result<f32> {
        let hi = e.u32(at)?;
        if hi >> 26 != 15 {
            bail!("expected lighting LUI at {at:#x}");
        }
        let mut bits = (hi & 0xffff) << 16;
        if let Some(low) = low {
            let op = e.u32(low)?;
            if op >> 26 != 13 {
                bail!("expected lighting ORI at {low:#x}");
            }
            bits |= op & 0xffff;
        }
        let v = f32::from_bits(bits);
        if !v.is_finite() {
            bail!("invalid light constant at {at:#x}");
        }
        Ok(v)
    };
    let height = constant(0x27fd0c, None)?;
    Ok(json!({
        "format": "vf4evo_dynamic_lights", "NYC": {
            "positions": [[constant(0x27fd54, None)?, height, constant(0x27fd5c, None)?],
                [constant(0x27fcfc, None)?, height, constant(0x27fd14, None)?]],
            "color": [constant(0x27fc54, None)?, constant(0x27fc7c, Some(0x27fc84))?, constant(0x27fc8c, Some(0x27fc94))?],
            "spread_degrees": constant(0x27da48, None)?,
            "gain": constant(0x27dda0, None)?,
            "back_color_limit": constant(0x27dd3c, None)?,
            "beam_offset": constant(0x27e528, Some(0x27e52c))?,
            "beam_length": e.f32(0x44f698)?,
            "beam_file": "stages/effects/evoef_nyc.glb",
            "beacon_position": [e.f32(0x5520f0)? - 0.1, e.f32(0x5520f4)?, e.f32(0x5520f8)? - 0.1],
            "beacon_switch": constant(0x27f020, Some(0x27f028))?,
            "fighter_beam_groups": [3, 4], "scenery_beam_groups": [74, 75],
            "scenery_beam_positions": [[0.0, constant(0x27fe40, None)?, constant(0x27fe44, None)?],
                [0.0, constant(0x27fe40, None)?, constant(0x27fe4c, None)?]]
        }, "water": {
            "size": e.u32(0x1e1274)? & 0xffff,
            "origin": constant(0x1e1230, None)?,
            "step": constant(0x1e1240, Some(0x1e1248))?,
            "height": constant(0x1e1244, Some(0x1e1254))?,
            "damping": constant(0x1e0890, Some(0x1e0898))?,
            "courant": constant(0x1e0b48, None)?,
            "impulse_radius": constant(0x1e0f80, Some(0x1e0f88))?,
            "impulse_depth": constant(0x1e10cc, Some(0x1e10d8))?,
            "contacts": (0..11).map(|i| {
                let at = 0x5480f0 + i * 12;
                let slot = e.i16(at)? as usize;
                Ok(json!({"joint": e.cstr(e.u32(0x46fcb0 + slot * 4)? as usize, 64)?, "radius": e.f32(at + 4)?}))
            }).collect::<Result<Vec<_>>>()?,
            "source": {"init": 0x1e1220, "step": 0x1e0850, "impulse": 0x1e0f80}
        }, "great_wall": parse_great_wall_flags(&e)?, "rome": parse_rome_thunder(&e)?, "programs": parse_light_programs(&e)?, "source": {"boot": "SLUS_206.16", "init": 0x27fc50, "fighter": 0x27d990, "dispatch": 0x27eed0}
    }))
}

/// efc_ban_flag_init/disp 0x275450: where the Great Wall's flags stand (EVOEF_BAN's 64 waving shapes), VF4's stage
/// from a list of its own; fights show the first `count`, Free Training all 50.
fn parse_great_wall_flags(e: &Elf<'_>) -> Result<Value> {
    let flags = |at: usize| {
        (0..50).map(|i| at + i * 20).map(|p| Ok(json!({"yaw": e.i16(p)?, "scale": e.f32(p + 4)?, "position": e.f32s(p + 8, 3)?}))).collect::<Result<Vec<_>>>()
    };
    Ok(json!({"BAN": {"count": 40, "flags": flags(0x44cc60)?}, "BAN_OLD": {"count": 50, "flags": flags(0x44d050)?}}))
}

/// efc_thunder_ctrl/disp: variant sky, bolt placements and fading afterimages.
fn parse_rome_thunder(e: &Elf<'_>) -> Result<Value> {
    let mut destruction = Vec::new();
    for i in 0..10 {
        let at = 0x459190 + i * 0x50;
        let mut sequences = Vec::new();
        let list = e.u32(at + 4)? as usize;
        for j in 0..128 {
            let p = e.u32(list + j * 4)? as usize;
            if p == 0 { break; }
            let group = e.u32(p + 8)?;
            let half_speed = [521, 511, 481, 430, 416, 395, 344, 273, 243, 203, 168, 138].contains(&group);
            sequences.push(json!({"flags": e.u8(p)?, "start": e.i16(p + 2)?, "length": e.i16(p + 4)?,
                "group": group, "half_speed": half_speed, "angles": e.i16s(p + 12, 3)?,
                "scale": e.f32s(p + 20, 3)?, "position": e.f32s(p + 32, 3)?}));
        }
        anyhow::ensure!(sequences.len() < 128, "unterminated statue sequence");
        destruction.push(json!({"duration": e.i16(at)?, "position": [e.f32(at + 12)?, e.f32(at + 16)?],
            "mask": e.u32(at + 20)?, "intact": e.u32(at + 24)?, "broken": e.u32(at + 28)?, "sequences": sequences}));
    }
    let motions = (0..11).map(|i| {
        let at = 0x44ff80 + i * 28;
        Ok(json!({"motion": e.i16(at)? as i32 - 6592, "mask": e.u32(at + 8)?, "position": e.f32s(at + 12, 3)?,
            "groups": terminated_groups(e, e.u32(at + 4)? as usize, 34)?}))
    }).collect::<Result<Vec<_>>>()?;
    let mut variants = Vec::new();
    for i in 0..8 {
        let at = 0x4532f0 + i * 16;
        let channel = e.u8(at + 4)?;
        anyhow::ensure!(channel < 4, "invalid Rome light channel");
        let ptr = e.u32(at + 12)? as usize;
        let count = if ptr == 0 { 0 } else { usize::from(e.u8(at + 5)?) };
        anyhow::ensure!(count <= 4, "invalid Rome bolt count");
        let bolts = (0..count).map(|i| {
            let b = ptr + i * 36;
            Ok(json!({"group": e.u32(b)?, "angles": e.i16s(b + 4, 3)?, "scale": e.f32s(b + 12, 3)?, "position": e.f32s(b + 24, 3)?}))
        }).collect::<Result<Vec<_>>>()?;
        variants.push(json!({"sky": e.u32(at)?, "channel": channel, "bolts": bolts}));
    }
    let mut afterimages = Vec::new();
    for i in 0..512 {
        let g = e.i32(0x459910 + i * 4)?;
        if g == -1 { break; }
        anyhow::ensure!((0..1024).contains(&g), "invalid Rome afterimage");
        afterimages.push(g);
    }
    anyhow::ensure!(!afterimages.is_empty() && afterimages.len() < 512, "unterminated Rome afterimages");
    Ok(json!({"base_sky": 671, "initial_variant": 4, "variants": variants, "afterimages": afterimages,
        "statues": (0..10).map(|i| e.u32(0x459190 + i * 0x50 + 0x18)).collect::<Result<Vec<_>>>()?,
        "destruction": destruction, "motions": motions,
        "source": {"control": 0x28bea0, "draw": 0x28bca0, "variants": 0x4532f0, "afterimages": 0x459910}}))
}

/// The seven SI light tables consumed by efc_light_ctrl. Empty exported arrays
/// live in BSS, not in the ELF's file image; do not read debug sections as data.
fn parse_light_programs(e: &Elf<'_>) -> Result<Vec<Value>> {
    let bss = |at| (0x736af0..=0x737028).contains(&at);
    let half = |at| -> Result<f32> {
        let h = e.i16(at)? as u16 as u32;
        let v = if h == 0 { 0.0 } else { f32::from_bits((((h & 0x7fff) << 13) + 0x3800_0000) | ((h & 0x8000) << 16)) };
        anyhow::ensure!(v.is_finite(), "invalid light key at {at:#x}");
        Ok(v)
    };
    let mut programs = Vec::new();
    for id in 0..7 {
        let at = e.u32(0x43dda0 + id * 4)? as usize;
        let timing = e.u32(at)? as usize;
        let mut lights = Vec::new();
        for (offset, width, kind) in [(8, 6, "infinite"), (20, 8, "point"), (32, 13, "spot")] {
            let count_at = e.u32(at + offset)? as usize;
            let count = if bss(count_at) { 0 } else { e.i16(count_at)? as u16 as usize };
            anyhow::ensure!(count <= 16, "invalid light count");
            let channels = e.u32(at + offset + 4)? as usize;
            let defaults = e.u32(at + offset + 8)? as usize;
            for light in 0..count {
                let mut curves = Vec::new();
                for axis in 0..width {
                    let default = e.f32(defaults + (light * width + axis) * 4)?;
                    anyhow::ensure!(default.is_finite(), "invalid light default");
                    let curve = if bss(channels) { 0 } else { e.u32(channels + (light * width + axis) * 4)? as usize };
                    let mut keys = Vec::new();
                    if curve != 0 {
                        let count = e.i16(curve)? as u16 as usize;
                        anyhow::ensure!((1..=2048).contains(&count), "invalid light curve count");
                        let ptr = e.u32(curve + 4)? as usize;
                        let mut last = i32::MIN;
                        for k in 0..count {
                            let key = ptr + k * 8;
                            let frame = e.i16(key)?;
                            anyhow::ensure!(i32::from(frame) > last, "unordered light keys");
                            last = i32::from(frame);
                            keys.push(json!([frame, half(key + 2)?, half(key + 4)?, half(key + 6)?]));
                        }
                    }
                    curves.push(json!({"default": default, "keys": keys}));
                }
                lights.push(json!({"kind": kind, "channels": curves}));
            }
        }
        let start = e.f32(timing)?;
        let end = e.f32(timing + 4)?;
        anyhow::ensure!(start.is_finite() && end.is_finite() && end > start && end < 120.0, "invalid light timing");
        programs.push(json!({"start": start, "end": end, "looping": e.u32(at + 4)? & 1 != 0, "lights": lights}));
    }
    Ok(programs)
}

fn elf_of(d: &[u8]) -> Elf<'_> {
    let base = (|| -> Option<usize> {
        let ph = u32::from_le_bytes(d.get(0x1c..0x20)?.try_into().ok()?) as usize;
        let off = u32::from_le_bytes(d.get(ph + 4..ph + 8)?.try_into().ok()?) as usize;
        let va = u32::from_le_bytes(d.get(ph + 8..ph + 12)?.try_into().ok()?) as usize;
        va.checked_sub(off)
    })()
    .unwrap_or(0xff000);
    Elf(d, base)
}

impl Elf<'_> {
    fn bytes(&self, va: usize, n: usize) -> Result<&[u8]> {
        let o = va.checked_sub(self.1).ok_or_else(|| anyhow!("va {va:#x} below base"))?;
        self.0.get(o..o + n).ok_or_else(|| anyhow!("va {va:#x} past end"))
    }
    fn u8(&self, va: usize) -> Result<u8> {
        Ok(self.bytes(va, 1)?[0])
    }
    fn u32(&self, va: usize) -> Result<u32> {
        Ok(u32::from_le_bytes(self.bytes(va, 4)?.try_into()?))
    }
    fn i32(&self, va: usize) -> Result<i32> {
        Ok(self.u32(va)? as i32)
    }
    fn i16(&self, va: usize) -> Result<i16> {
        Ok(i16::from_le_bytes(self.bytes(va, 2)?.try_into()?))
    }
    fn f32(&self, va: usize) -> Result<f64> {
        Ok(f32::from_le_bytes(self.bytes(va, 4)?.try_into()?) as f64)
    }
    fn i16s(&self, va: usize, n: usize) -> Result<Vec<i16>> {
        (0..n).map(|k| self.i16(va + 2 * k)).collect()
    }
    fn f32s(&self, va: usize, n: usize) -> Result<Vec<f64>> {
        (0..n).map(|k| self.f32(va + 4 * k)).collect()
    }
    /// NUL-terminated string at `va`, at most `max` bytes.
    fn cstr(&self, va: usize, max: usize) -> Result<String> {
        let o = va.checked_sub(self.1).ok_or_else(|| anyhow!("va {va:#x} below base"))?;
        let d = self.0.get(o..).ok_or_else(|| anyhow!("va {va:#x} past end"))?;
        let d = &d[..d.len().min(max)];
        let end = d.iter().position(|&b| b == 0).unwrap_or(d.len());
        Ok(d[..end].iter().map(|&b| b as char).collect())
    }
}

/// Round to `n` decimal places like python `round`: the exact binary value is rounded, ties to
/// even (Rust's fixed-precision formatting does the same).
fn rnd(x: f64, n: usize) -> f64 {
    if !x.is_finite() {
        return x;
    }
    format!("{x:.n$}").parse().unwrap_or(x)
}

fn hex(v: impl std::fmt::LowerHex) -> String {
    format!("{v:#x}")
}

fn bits(m: u32) -> Vec<u32> {
    (0..32).filter(|i| m >> i & 1 != 0).collect()
}

// ---------------------------------------------------------------------------------
// Collision
// ---------------------------------------------------------------------------------

/// Collision tables from the executable plus the stage collision files.
/// `stage_files` holds `(file name, bytes)` of every `ST_<code>_COL.BIN`; `common_mothead`
/// is the decoded COMMON MOTHEAD (`charlogic::parse_mothead`), used to name motion ids.
pub fn parse_collision(
    elf: &[u8],
    stage_files: &[(String, Vec<u8>)],
    common_mothead: Option<&Value>,
    version: crate::version::Version,
) -> Result<Value> {
    let e = elf_of(elf);
    let a = version.addrs();
    let gid_name: HashMap<u64, Value> = common_mothead
        .and_then(|m| m["motions"].as_array())
        .map(|a| a.iter().filter_map(|m| Some((m["global_id"].as_u64()?, m["name"].clone()))).collect())
        .unwrap_or_default();
    let mot = |g: i16| -> Value {
        let g = (g as i64 & 0x1fff) as u64;
        json!({"id": g, "name": gid_name.get(&g).cloned().unwrap_or(Value::Null)})
    };

    // names: 87 node/slot names, index = matrix slot in F+0x50
    let node_names: Vec<String> =
        (0..a.joint_count).map(|i| e.cstr(e.u32(a.joint_names + 4 * i)? as usize, 256)).collect::<Result<_>>()?;

    // per-character body spheres: 17 records of 0xe8 bytes, +0x10 weight, +0x38 sphere table
    let mut chars = vec![];
    for (cid, cname) in a.char_ids.iter().enumerate() {
        let rec = a.char_records + a.char_record_size * cid;
        let tab = e.u32(rec + 0x38)? as usize;
        let mut sph = vec![];
        for k in 0..26 {
            let v = e.f32s(tab + 20 * k, 4)?;
            let n = e.i32(tab + 20 * k + 16)?;
            let node = usize::try_from(n)
                .ok()
                .and_then(|n| node_names.get(n))
                .ok_or_else(|| anyhow!("bad sphere slot {n}"))?;
            sph.push(json!({"i": k, "slot": n, "node": node, "offset": [rnd(v[0], 5), rnd(v[1], 5), rnd(v[2], 5)], "radius": rnd(v[3], 5)}));
        }
        chars.push(json!({"char_id": cid, "name": cname, "record_va": hex(rec), "sphere_table_va": hex(tab),
            "weight": rnd(e.f32(rec + 0x10)?, 3), "spheres": sph}));
    }

    // limb masks
    let mirror = e.bytes(a.limb_mirror, a.limbs + 1)?;
    let limbs: Vec<Value> = (0..a.limbs)
        .map(|i| {
            let m = e.u32(a.limb_masks + 4 * i)?;
            Ok(json!({"limb": i, "mask": hex(m), "spheres": bits(m), "mirror_limb": mirror[i]}))
        })
        .collect::<Result<_>>()?;
    let mut sphere_sets = Map::new();
    for (k, v) in [
        ("body_vs_wall (0x11b5c4)", 0x36db18fu32),
        ("floor_probe_in_ring (0x11c3b0)", 0x32ca94f),
        ("floor_probe_after_ringout (0x11c3b0, F+0x18&0x100)", 0x1040009),
        ("col+0x1c while attacking (0x119cd0, unused here)", 0x3fffde0),
    ] {
        sphere_sets.insert(k.into(), json!({"mask": hex(v), "spheres": bits(v)}));
    }

    let consts = json!({
        "push_k_base 0x3162fc": e.f32(a.push[0])?,
        "push_k_lin 0x316300": e.f32(a.push[1])?,
        "push_k_quad 0x316304": e.f32(a.push[2])?,
        "push_k_per_pair 0x316308": rnd(e.f32(a.push[3])?, 5),
        "push_k_state_0x20 0x31630c": rnd(e.f32(a.push[4])?, 5),
        "push_k_state_0x40 0x316310": rnd(e.f32(a.push[5])?, 5),
        "dir_lock_distance 0x316314": rnd(e.f32(a.push[6])?, 5),
        "max_separation 0x3162f8": e.f32(a.push[7])?,
        "leash_split_weights 0x4c9ac0": e.f32s(a.leash_weights, 6)?.into_iter().map(|x| rnd(x, 5)).collect::<Vec<_>>(),
    });

    // wall hit reaction motions (0x145570)
    let quad = |t: &[i16]| -> Value {
        let mut m = Map::new();
        for i in 0..4 {
            m.insert(format!("q{i}"), json!([mot(t[2 * i]), mot(t[2 * i + 1])]));
        }
        Value::Object(m)
    };
    let wall_motions = json!({
        "standing (0x4e4030) [q][light, heavy], request 0x0d01xxxx": quad(&e.i16s(a.wall_motions[0], 8)?),
        "air/down (0x4e4040) [q][F+0x20&0x800000 ? 1 : 0], request 0x0808xxxx": quad(&e.i16s(a.wall_motions[1], 8)?),
        "over the fence top (0x4e4050) [q][F+0x20&0x800000 ? 1 : 0], request 0x0808xxxx": quad(&e.i16s(a.wall_motions[2], 8)?),
    });

    // stage records + ring-out motion tables
    let mut stages = vec![];
    let mut ro_tables: Vec<(u32, Value)> = vec![];
    for i in 0..a.stage_count {
        let rec = e.u32(a.stages + 16 * i)? as usize;
        let name = e.cstr(e.u32(rec)? as usize, 256)?;
        let tp = e.u32(rec + a.stage_ringout)?;
        if !ro_tables.iter().any(|(k, _)| *k == tp) {
            let ptrs: Vec<u32> = (0..6).map(|k| e.u32(tp as usize + 4 * k)).collect::<Result<_>>()?;
            let t0: Vec<Value> = e.i16s(ptrs[0] as usize, 8)?.into_iter().map(mot).collect();
            let t5: Vec<Value> = e.i16s(ptrs[5] as usize, 8)?.into_iter().map(mot).collect();
            ro_tables.push((tp, json!({"va": hex(tp), "ptrs": ptrs.iter().map(|p| hex(*p)).collect::<Vec<_>>(), "main": t0, "corner": t5})));
        }
        let c = e.f32s(rec + a.stage_centre, 3)?;
        let mut st = json!({"index": i, "name": name, "record_va": hex(rec), "ring_centre": [rnd(c[0], 5), rnd(c[1], 5), rnd(c[2], 5)],
            "ringout_table": hex(tp)});
        if let Some(o) = a.stage_shadow {
            let p = e.u32(rec + o)? as usize;
            let v = if p == 0 { vec![1.0, -1.0, 0.2] } else { e.f32s(p, 3)? };
            st["shadow_vec"] = json!([rnd(v[0], 5), rnd(v[1], 5), rnd(v[2], 5)]);
        }
        stages.push(st);
    }

    // stage collision files, sorted by file name
    let mut files: Vec<&(String, Vec<u8>)> = stage_files.iter().collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut cols = Map::new();
    for (name, b) in files {
        let code = name.get(3..name.len().saturating_sub(8)).ok_or_else(|| anyhow!("bad stage file name {name}"))?;
        let mut c = parse_col(b).map_err(|err| anyhow!("{name}: {err:#}"))?;
        c["summary"] = col_summary(&c);
        cols.insert(code.to_string(), c);
    }

    Ok(json!({
        "format": "vf4_collision",
        "source": format!("{} + ST_*_COL.BIN; spec docs/collision.md (keys name VF4's addresses)", version.boot()),
        "units": "metres, engine world = glTF world (Y up, ring floor y=4.0 on most stages, 12.6 on BAN/YAM)",
        "node_names": node_names[..23],
        "characters": chars,
        "limbs": limbs,
        "sphere_sets": sphere_sets,
        "constants": consts,
        "wall_hit_motions": wall_motions,
        "stages": stages,
        "ringout_motion_tables": ro_tables.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
        "stage_collision": cols,
    }))
}

/// One `ST_<code>_COL.BIN`: header of u32 words (+0x0c polygon offset, +0x10 grid offset,
/// +0x30 polygon count), 0x3c-byte polygons with up to 5 vertex pointers.
fn parse_col(b: &[u8]) -> Result<Value> {
    let get =
        |o: usize, n: usize| -> Result<&[u8]> { b.get(o..o + n).ok_or_else(|| anyhow!("read past end at {o:#x}")) };
    let u32a = |o: usize| -> Result<u32> { Ok(u32::from_le_bytes(get(o, 4)?.try_into()?)) };
    let f32a = |o: usize| -> Result<f64> { Ok(f32::from_le_bytes(get(o, 4)?.try_into()?) as f64) };
    let (po, go, npoly) = (u32a(12)? as usize, u32a(16)? as usize, u32a(48)? as usize);
    if npoly > 100_000 {
        bail!("implausible polygon count {npoly}");
    }
    let mut polys = vec![];
    for i in 0..npoly {
        let p = po + 0x3c * i;
        let st = u32a(p)? as i32;
        let fl = u32a(p + 4)?;
        let nv = get(p + 10, 1)?[0] as usize;
        let pitch = i16::from_le_bytes(get(p + 12, 2)?.try_into()?);
        let yaw = u16::from_le_bytes(get(p + 14, 2)?.try_into()?);
        let grp = u32a(p + 16)?;
        let n: Vec<f64> = (0..4).map(|k| f32a(p + 0x18 + 4 * k)).collect::<Result<_>>()?;
        let verts: Vec<Vec<f64>> = (0..nv.min(5))
            .map(|k| {
                let vp = u32a(p + 0x28 + 4 * k)? as usize;
                (0..3).map(|c| Ok(rnd(f32a(vp + 4 * c)?, 4))).collect()
            })
            .collect::<Result<_>>()?;
        polys.push(json!({"i": i, "state": st, "flags": hex(fl), "pitch": pitch, "yaw": yaw,
            "break_group": if grp != 0 { json!(hex(grp)) } else { Value::Null },
            "normal": [rnd(n[0], 5), rnd(n[1], 5), rnd(n[2], 5)], "d": rnd(n[3], 5), "verts": verts}));
    }
    let (gx, gz, inv) = (f32a(go)?, f32a(go + 4)?, f32a(go + 8)?);
    let nx = u16::from_le_bytes(get(go + 12, 2)?.try_into()?);
    let nz = u16::from_le_bytes(get(go + 14, 2)?.try_into()?);
    let cell = if inv != 0.0 { json!(rnd(1.0 / inv, 5)) } else { Value::Null };
    Ok(json!({"grid": {"x0": gx, "z0": gz, "cell": cell, "nx": nx, "nz": nz}, "polys": polys}))
}

/// Ring floor extent, wall statistics and stage kind of a parsed collision file.
fn col_summary(c: &Value) -> Value {
    struct P<'a> {
        state: i64,
        flags: u32,
        flags_s: &'a str,
        pitch: i64,
        normal_x: f64,
        verts: Vec<[f64; 3]>,
    }
    let polys: Vec<P> = c["polys"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| {
                    let fs = p["flags"].as_str().unwrap_or("0x0");
                    P {
                        state: p["state"].as_i64().unwrap_or(0),
                        flags: u32::from_str_radix(fs.trim_start_matches("0x"), 16).unwrap_or(0),
                        flags_s: fs,
                        pitch: p["pitch"].as_i64().unwrap_or(0),
                        normal_x: p["normal"][0].as_f64().unwrap_or(0.0),
                        verts: p["verts"]
                            .as_array()
                            .map(|v| v.iter().map(|v| [0, 1, 2].map(|k| v[k].as_f64().unwrap_or(0.0))).collect())
                            .unwrap_or_default(),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let ring: Vec<&P> = polys.iter().filter(|p| p.flags & 0x100 != 0 && p.pitch == 0).collect();
    let edge = polys.iter().filter(|p| p.flags & 0x100 != 0 && p.pitch != 0).count();
    let walls: Vec<&P> = polys.iter().filter(|p| p.flags & 0x200 != 0 && p.pitch != 0).collect();
    let outf: Vec<&P> = polys.iter().filter(|p| p.flags & 0x400 != 0 && p.pitch == 0).collect();
    let min = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
    let max = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut s = Map::new();
    if !ring.is_empty() {
        let xs: Vec<f64> = ring.iter().flat_map(|p| p.verts.iter().map(|v| v[0])).collect();
        let zs: Vec<f64> = ring.iter().flat_map(|p| p.verts.iter().map(|v| v[2])).collect();
        s.insert(
            "ring_floor".into(),
            json!({"y": ring[0].verts.first().map(|v| v[1]), "x": [min(&xs), max(&xs)], "z": [min(&zs), max(&zs)],
            "width_x": rnd(max(&xs) - min(&xs), 3), "width_z": rnd(max(&zs) - min(&zs), 3)}),
        );
    }
    let mut kind = "open";
    if !walls.is_empty() {
        let enabled = walls.iter().filter(|p| p.state == 0).count();
        let breakable = walls.iter().filter(|p| p.flags & 1 != 0).count();
        let ys: Vec<f64> = walls.iter().flat_map(|p| p.verts.iter().map(|v| v[1])).collect();
        let hor: Vec<f64> = walls
            .iter()
            .flat_map(|p| p.verts.iter().map(move |v| if p.normal_x.abs() > 0.5 { v[0].abs() } else { v[2].abs() }))
            .collect();
        let mut fl: Vec<&str> = walls.iter().map(|p| p.flags_s).collect();
        fl.sort();
        fl.dedup();
        s.insert("walls".into(), json!({"count": walls.len(), "enabled": enabled, "breakable": breakable, "flags": fl,
            "bottom_y": min(&ys), "top_y": max(&ys), "plane_offset_min": rnd(min(&hor), 3), "plane_offset_max": rnd(max(&hor), 3)}));
        if enabled > 0 {
            kind = if breakable > 0 { "breakable" } else { "walled" };
        }
    } else {
        s.insert("walls".into(), Value::Null);
    }
    if edge > 0 {
        s.insert("ring_edge_faces".into(), json!(edge));
    }
    if !outf.is_empty() {
        let mut ys: Vec<f64> = outf.iter().filter_map(|p| p.verts.first().map(|v| v[1])).collect();
        ys.sort_by(|a, b| a.total_cmp(b));
        ys.dedup();
        s.insert("out_floor_y".into(), json!(ys));
    }
    s.insert("kind".into(), json!(kind));
    Value::Object(s)
}

// ---------------------------------------------------------------------------------
// Evolution's stages and arcade courses (docs/stages_evo.md, by the executable's symbols)
// ---------------------------------------------------------------------------------

/// A symbol's address by its name.
fn sym_at(syms: &[(u32, u32, String)], name: &str) -> Result<usize> {
    syms.iter().find(|s| s.2 == name).map(|s| s.0 as usize).ok_or_else(|| anyhow!("no symbol {name}"))
}

/// Per stage of `stage_info` (the stage number the game uses): its collision key, light block, music, wall sounds,
/// effects and ring kind; the VS stage select's list; training's music by character. `collision` is collision.json.
pub fn parse_stages_evo(elf: &[u8], collision: &Value) -> Result<Value> {
    let e = elf_of(elf);
    let syms = crate::charlogic::elf_symbols(elf)?;
    let at = |n: &str| sym_at(&syms, n);
    let (info, keys, snd_name, se_add, adx) = (
        at("stage_info")?,
        at("debug_stage_name")?,
        at("snd_name_tbl")?,
        at("se_ps2_add_list")?,
        at("adx_filename_5060")?,
    );
    // a sound id -> sound_req_ps2's (a0, a1) (flag_sound 0x2cd5c0); a0 0x7ffe streams adx_filename_5060[2 a1] (+1: 50 Hz)
    let bgm = |id: i16| -> Result<Value> {
        if id < 0 {
            return Ok(Value::Null);
        }
        let va = if id >= 0xc81 { se_add + 4 * (id as usize - 0xc81) } else { snd_name + 16 * id as usize + 0xc };
        let (a0, a1) = (e.i16(va)?, e.i16(va + 2)?);
        if a0 != 0x7ffe || a1 < 0 {
            return Ok(json!({"sound": id, "req": [a0, a1]}));
        }
        let file = e.cstr(e.u32(adx + 8 * a1 as usize)? as usize, 64)?;
        let disc = format!("VF4STRMS/ADX/{}", file.rsplit('/').next().unwrap_or(&file).to_ascii_uppercase());
        Ok(
            json!({"sound": id, "adx": a1, "file": file, "file_50hz": e.cstr(e.u32(adx + 8 * a1 as usize + 4)? as usize, 64)?, "disc": disc}),
        )
    };
    let fn_name = |va: u32| syms.iter().find(|s| s.0 == va && s.1 > 0).map(|s| s.2.as_str());
    let mut stages = vec![];
    for i in 0..47 {
        let rec = e.u32(info + 16 * i + 8)? as usize;
        let key = e.cstr(e.u32(keys + 4 * i)? as usize, 32)?;
        let code = key.trim_start_matches("SN_");
        let code = match code.strip_prefix("VF0") {
            Some(n) => format!("VF1_0{n}"),
            None => code.to_string(),
        };
        let col = &collision["stage_collision"][&code]["summary"];
        let walls = &col["walls"];
        let enabled = walls["enabled"].as_u64().unwrap_or(0);
        let low = walls["top_y"].as_f64().zip(walls["bottom_y"].as_f64()).is_some_and(|(t, b)| t - b < 2.5);
        let kind = match (col["kind"].as_str(), low) {
            (None, _) => Value::Null,
            (Some("breakable"), _) => json!("breakable_fence"),
            (Some("walled"), true) => json!("fence"),
            (Some("walled"), false) => json!("wall"),
            (Some(k), _) => json!(k),
        };
        let snd = e.u32(rec + 8)? as usize;
        let se = |o: usize| -> Result<Value> {
            Ok(match e.i16(snd + o)? {
                -1 => Value::Null,
                v => json!(v),
            })
        };
        // the effect table: {1, name, init, ctrl, disp, [dest]} records up to -1 (effps2_* the stage's own)
        let mut effects = vec![];
        let tbl = e.u32(rec + 0xc)? as usize;
        for k in 0..64 {
            let w = e.u32(tbl + 4 * k)?;
            if w == u32::MAX {
                break;
            }
            if let Some(n) = fn_name(w).filter(|n| n.ends_with("_init") || n.ends_with("Init")) {
                effects.push(n.to_string());
            }
        }
        let c = e.f32s(rec + 0x28, 3)?;
        // disp_stage_fence 0x291270..0x2913dc selects a separate
        // camera-distance alpha-light pass. These groups may contain
        // opaque posts as well as glass; texture alpha cannot identify them.
        let fence_group = match i {
            1 | 2 | 3 | 6 | 7 | 19 | 20 | 35 | 36 | 42 | 43 | 45 => Some(0),
            8 | 34 => Some(1),
            _ => None,
        };
        let free_training_fence_group = if i == 3 { Some(5) } else { fence_group };
        // Mode-dependent geometry in disp_stage (jump table 0x557c80).
        // Include the fence pass's group. None leaves stages with additional
        // effect/reflection or runtime flag passes to their existing renderer.
        let display_groups: Option<(&[u32], &[u32])> = match i {
            1 => Some((&[0, 1], &[0, 1, 2])),       // 0x2917b0
            2 => Some((&[0, 1, 2], &[0, 1, 2, 3])), // 0x291860
            3 => Some((&[0, 1, 2], &[3, 4, 5])),    // 0x291960
            6 => Some((&[0, 1, 3, 4], &[0, 3, 4, 5])), // water bottom (capture 3), surface drawn separately
            5 | 38 => Some((&[0], &[0, 1])),        // 0x292188
            16 => Some((&[1, 2], &[3])),            // 0x291d30
            17 => Some((&[0, 1], &[2])),            // 0x2920b8
            23 => Some((&[0, 1, 3], &[3, 4, 5])), // reflection receiver + mode groups, 0x291c40
            21 => Some((&[0], &[2])),               // 0x2916c0
            35 => Some((&[0, 1, 2], &[0, 2, 3])),   // 0x2918d8
            _ => None,
        };
        // game_stage_disp_init 0x222590: the record's row of stg_cam_tbl, four flights (none: the seventeenth)
        let flights = match e.u8(rec + 0x38)? as i8 {
            row if row >= 0 => (0..4).map(|k| e.u8(0x43bd80 + row as usize * 32 + k * 8)).collect::<Result<Vec<_>>>()?,
            _ => vec![16; 4],
        };
        // stage_fog_init 0x290240: {u16 on, r, g, b, f32 start, end, density}
        let fog = match e.u32(rec + 0x14)? as usize {
            f if f != 0 && e.i16(f)? != 0 => {
                let colour = (1..4).map(|k| Ok(json!(rnd(f64::from(e.i16(f + 2 * k)?) / 255.0, 5)))).collect::<Result<Vec<_>>>()?;
                json!({"colour": colour, "start": rnd(e.f32(f + 8)?, 5), "end": rnd(e.f32(f + 12)?, 5), "density": rnd(e.f32(f + 16)?, 5)})
            }
            _ => Value::Null,
        };
        stages.push(json!({
            "index": i, "flights": flights, "fog": fog, "name": e.cstr(e.u32(rec)? as usize, 64)?, "code": code, "light": key, "record_va": hex(rec),
            "collision": if col.is_null() { Value::Null } else { json!(code) },
            "ring": {"kind": kind, "open_corners": enabled > 0 && walls["count"].as_u64().is_some_and(|n| n > enabled),
                "centre": [rnd(c[0], 5), rnd(c[1], 5), rnd(c[2], 5)], "ringout_table": hex(e.u32(rec + 0x24)?)},
            "bgm": bgm(e.i16(snd + 2)?)?,
            "sound": {"bank": se(0)?, "ambient": se(4)?, "wall_hit": se(6)?, "wall_break": se(8)?},
            "effects": effects,
            "fence_groups": {"normal": fence_group, "free_training": free_training_fence_group},
            "display_groups": display_groups.map(|(normal, free)| json!({"normal": normal, "free_training": free})),
        }));
    }
    // select_stage_data_tbl: 8-byte entries {u8 flags, u8 stage, u8 ?, u8 the old version (0xff none), label}
    let sel = at("select_stage_data_tbl")?;
    let mut select = vec![];
    for k in 0..24 {
        let b = e.bytes(sel + 8 * k, 4)?;
        let opt = |v: u8| if v == 0xff { Value::Null } else { json!(v) };
        select.push(json!({"label": e.cstr(e.u32(sel + 8 * k + 4)? as usize, 16)?, "flags": b[0], "stage": b[1], "old": opt(b[3])}));
    }
    let by_char = at("chara_to_stage_bgm")?;
    let training: Vec<Value> = (0..16).map(|k| bgm(e.i16(by_char + 2 * k)?)).collect::<Result<_>>()?;
    Ok(json!({
        "format": "vf4evo_stages",
        "source": "SLUS_206.16 by symbol: stage_info, debug_stage_name (light blocks), current_stgsnd records (+2 music, +6 / +8 the wall hit / break sounds), effect_stg_*_tbl, select_stage_data_tbl, chara_to_stage_bgm; docs/stages_evo.md",
        "stages": stages,
        "vs_select": select,
        "training_bgm_by_character": training,
    }))
}

/// Arcade: the four courses (`cpu_mode_data_tbl`, 11 opponent / stage pairs each, character ids as charlogic.md) and
/// the CPU's rank by difficulty and stage number (`rank_diff_tbl`, read by enm_rank_set 0x2e52b0).
pub fn parse_arcade_evo(elf: &[u8], chars: &[&str]) -> Result<Value> {
    let e = elf_of(elf);
    let syms = crate::charlogic::elf_symbols(elf)?;
    let (courses, ranks, info) =
        (sym_at(&syms, "cpu_mode_data_tbl")?, sym_at(&syms, "rank_diff_tbl")?, sym_at(&syms, "stage_info")?);
    let stage = |s: u8| -> Result<String> { e.cstr(e.u32(e.u32(info + 16 * s as usize + 8)? as usize)? as usize, 64) };
    let mut out = vec![];
    for (c, menu) in ["AOI COURSE", "SARAH COURSE", "PAI COURSE", "LION COURSE"].iter().enumerate() {
        let b = e.bytes(courses + 22 * c, 22)?;
        let fights: Vec<Value> = b
            .chunks(2)
            .map(|p| Ok(json!({"character": p[0], "name": chars.get(p[0] as usize), "stage": p[1], "stage_name": stage(p[1])?})))
            .collect::<Result<_>>()?;
        out.push(json!({"course": c, "menu": menu, "fights": fights}));
    }
    let rank: Vec<Vec<i8>> = (0..5)
        .map(|d| e.bytes(ranks + 16 * d, 16).map(|r| r.iter().map(|&x| x as i8).collect()))
        .collect::<Result<_>>()?;
    Ok(json!({
        "format": "vf4evo_arcade",
        "source": "SLUS_206.16 by symbol: cpu_mode_data_tbl, rank_diff_tbl; docs/modes_evo.md",
        "courses": out,
        "rank_by_difficulty_and_stage": rank,
        "rank_rule": "CPU rank (0..30, the row of cpu_ai.json's cpu_rate_tbl) = rank_by_difficulty_and_stage[difficulty (user_back+8, OPTIONS)][cpu_chapter]; minus 5 (not below 0) when status_flag & 0x40000; 30 once the player has pressed nothing for 480 frames; Quest takes lva_get_enemy_rate, training its CPU level setting",
    }))
}

// ---------------------------------------------------------------------------------
// Evolution's in-game HUD (Console_InGame_*, Console_Message_*)
// ---------------------------------------------------------------------------------

/// The in-game HUD as the game draws DSP_INGAME_1EVO / DSP_MESSAGE's layouts (ui/<dsx>.json): every piece's layout,
/// frame and place on the 512 x 448 screen (a sprite's dst is added to its piece's place, times its scale), the
/// tables by symbol, the places from the code (their addresses). PCSX2-checked: base, lens, bars, timer digits,
/// names, faces, win marks (review/vf4conv12).
pub fn parse_hud_evo(elf: &[u8]) -> Result<Value> {
    let e = elf_of(elf);
    let syms = crate::charlogic::elf_symbols(elf)?;
    let at = |n: &str| sym_at(&syms, n);
    let face_ofs: Vec<i8> = e.bytes(at("face_ofs")?, 16)?.iter().map(|&b| b as i8).collect();
    let rects = |n: &str| -> Result<Vec<Vec<f64>>> { (0..16).map(|k| e.f32s(at(n)? + 16 * k, 4)).collect() };
    // Console_Message_Request_TBL: message id -> DSP_MESSAGE layout (0xff none)
    let tbl = e.bytes(at("Console_Message_Request_TBL")?, 37)?;
    // divide_spr_tbl: 20-byte records {letters, sound id, ...}; letters {f32 x, f32 y, s32 frame} up to frame -1
    let div = at("divide_spr_tbl")?;
    let mut messages = vec![];
    for (id, &layout) in tbl.iter().enumerate() {
        let ptr = e.u32(div + 20 * id)? as usize;
        let mut letters = vec![];
        for k in 0..32 {
            let (x, y, f) = (e.f32(ptr + 12 * k)?, e.f32(ptr + 12 * k + 4)?, e.i32(ptr + 12 * k + 8)?);
            if f == -1 {
                break;
            }
            letters.push(json!([x, y, f]));
        }
        let layout = if layout == 0xff { Value::Null } else { json!(layout) };
        messages.push(json!({"id": id, "layout": layout, "sound": e.i32(div + 20 * id + 4)?, "letters": letters}));
    }
    let judge: Vec<i32> = (0..5).map(|k| e.i32(at("judge_spr_tbl")? + 4 * k)).collect::<Result<_>>()?;
    // frest: training group 4's sprites {f32 x, y, w, h} in _TRA_FREE's texels, to the symbol's end
    let fr = syms.iter().find(|s| s.2 == "frest").ok_or_else(|| anyhow!("no symbol frest"))?;
    let frest: Vec<Vec<f64>> =
        (0..fr.1 as usize / 16).map(|k| e.f32s(fr.0 as usize + 16 * k, 4)).collect::<Result<_>>()?;
    Ok(json!({
        "format": "vf4evo_hud",
        "source": "SLUS_206.16: Console_InGame_Init 0x257430, inGameInitPrioGauge 0x256c40, Console_InGame_Update 0x255430, Console_InGame_DrawEnergy 0x254240, cns_win_mark_disp 0x21df80, Console_InGame_WinEffect 0x254eb0, Console_Message_Request 0x25fb80, console_round_disp 0x21f9e0, console_judge_disp 0x21f920, console_winner_disp 0x21f560; tables by symbol",
        "screen": [512, 448],
        "dsp_rule": "a piece = a layout's frame of ui/<dsx>.json drawn at its place (Dsp +0x24 x, +0x28 y; default (256, 224)): each sprite's dst corners times the piece's scale (+0x40, +0x44; 1) plus the place; alpha +0x2c, rotation +0x3c (radians)",
        "ingame": {
            "file": "ui/dsp_ingame_1evo.json",
            "pieces": [
                {"name": "gauge_base", "layout": 1, "frame": "0 (timer shown), 1 (game_timer >= 5940: no hundredths commas)", "at": null},
                {"name": "gauge_middle_p1", "layout": 1, "frame": 2, "at": [32, 32], "scale": [21, 1]},
                {"name": "gauge_middle_p2", "layout": 1, "frame": 2, "at": [312, 32], "scale": [21, 1]},
                {"name": "timer_lens", "layout": 1, "frame": 3, "at": null, "note": "drawn only with the old (VF4) gauge"},
                {"name": "timer_tens", "layout": 9, "frame": "11 + tens of seconds (game_timer / 60); hidden below 10 s", "at": [235, 27]},
                {"name": "timer_ones", "layout": 9, "frame": "11 + seconds % 10; 22 + seconds (red) when below 4 s", "at": "[248, 27]; [243, 27] below 10 s",
                    "blink": "under 10 s in sub modes < 10: hidden while snInGame_NonStopTimer & 8 is 0 (& 4 for the red digits)"},
                {"name": "timer_hundredths", "layout": 9, "frame": "(game_timer % 60) * 100 / 60: tens, units (frames 0..9)", "at": [[248, 57], [257, 57]]},
                {"name": "timer_infinity", "layout": 9, "frame": 21, "at": [232, 31], "when": "game_timer >= 5940 (99 s): instead of the digits"},
                {"name": "round_bases", "layout": 6, "frame": "min(game_match_max, 5) - 1", "at": null},
                {"name": "win_marks", "at": "P1 (207 - 15 i, 68), P2 (307 + 15 i, 68), i < min(game_match_max, 5)",
                    "won": {"layout": 8, "frame": 0}, "not_won": {"layout": 6, "frame": 5}},
                {"name": "name", "layout": "2 (P1), 3 (P2); Quest: 4 / 5", "frame": "face_ofs[character]", "at": [[8, 54], [392, 54]]},
                {"name": "face", "atlas": "_gam_con_face_1p.gs (P1), _gam_con_face_2p.gs (P2)", "rect": "faces_p1 / faces_p2[face_ofs[character]] (u0, v0, u1, v1)", "at": [[8, 54], [392, 54]], "note": "drawn under the name"},
                {"name": "lever", "layout": 11, "frame": "lever_frames[snInGame_Timer & 7] (+4 when F+0x20 & 0x80000)", "at": "[lever_x[side], 180]", "when": "F+0x20 & 0x80000 or 0x1000000 (a struggle)"},
                {"name": "shun_drink", "layout": 11, "frame": 8, "at": "[16 (P1) or 448 (P2), 92 (+50 Training free, +30 with a card name)]", "when": "character 3 (Shun) or 13; the count F+0x17e printed beside (Ascii)"},
                {"name": "stage_time", "layout": 12, "frame": "1 (chapter < 10), 0 (10: final), 2 (bonus)", "at": "[8, 388]; [392, 388] when entry_flag & 0x10", "when": "game_mode 1 (arcade): the chapter number and the total time printed in it"}
            ],
            "lever_frames": [0, 1, 2, 3, 3, 2, 1, 0],
            "lever_x": [8, 452],
            "win_effect_layouts": [7, 7, 7, 8, 6, 14],
            "life": {
                "max": "F+0xf4 (201), life F+0x10; width w = 200 x life / max (at least 1 while life >= 1)",
                "backs": {"atlas": "_gam_con_black.gs", "u": [0, 1], "v": [0, 13], "rects": [[22, 36, 224, 51], [291, 36, 493, 51]]},
                "bar": {"atlas": "_gam_con_bar.gs", "y": [38, 51], "p1": "[222 - w, 224]", "p2": "[290, 292 + w]"},
                "green_u": [0, 1], "red_u": [8, 9], "white_u": [16, 17], "v": [0, 13],
                "trail": "sInGame_DamageEffect (per side, 0x14 bytes {+0 t, +4 n, +8 last life, +0xc white, +0x10 red}): a hit (life < last) sets t = n = 0, white = the hit's damage, red += it (red = 0 first unless F+0x242 >= 2, a combo); each frame t += 1 up to 30; when red > 0 and (F+0x242 is 0 or sub mode 12): red -= n / 100 (integer), not below 0, white = min(white, red), n += 1. Widths 200 x value / max; red (u 8) then white (u 16, alpha 128 x (1 - 0.7 t / 30)) drawn from the bar's outer end outward (P1 [222 - w - width, 223 - w], P2 [291 + w, 292 + w + width]), then the bar",
                "old_gauge": "cns_is_old_life_gauge: layout 0 frames 3 (white) / 9 at the same places, scaled width / 8"
            },
            "faces_p1": rects("gam_con_face_1p_tbl")?,
            "faces_p2": rects("gam_con_face_2p_tbl")?,
            "face_ofs": face_ofs
        },
        "training": {
            "source": "frtrTrainingDamageInfo 0x32eb20 -> lttsDispComboPlate 0x320460 / lttsDispDamagePlate 0x320310 -> ltdReqTrainingSprite 0x31f440 (group 4) and lttsDispStrNUMBER 0x3205b0; PCSX2 stills review/vf4conv12/ps2/trnhud_*.png",
            "combo_plate": {"at": [8, 26], "values": "the combo now / the best (F+0x242 / F+0x246, kept at +0xd6)"},
            "damage_plate": {"at": "[8, (row + 1) x 16] (row 2: [8, 48])", "values": "the damage now / the best"},
            "pieces": "group 4 sprites at the plate's place: 4 the left end at +2, 5 the middle at +8 stretched x 8.25 (combo) / 8.5625 (damage), 6 the right end at +0x82 / +0x87, 7.. the label at (+14, +5); the numbers at (+0x44, +5), colour 0x80808080",
            "pictures": "ui/scroll/_tra_free.png (COMBO, DAMAGE, the digits; `uv`), ui/scroll/_new_window.png",
            "dummy_life": "only the dummy's bar shows (P2's, as in a fight)",
            "uv": {"atlas": "ui/scroll/_tra_free.png", "size": [256, 128], "rects": frest, "rule": "group 4 sprite k = frest[k] {x, y, w, h} in texels of the 256 x 128 picture (ltdDrawTrainingSprite 0x31ebf0: u0 = x / 256, v0 = y / 128, u1 = (x + w) / 256, v1 = (y + h) / 128); 4 / 5 / 6 the plate's left end, middle, right end, 7 COMBO, 8 DAMAGE, 20.. the digits"}
        },
        "messages": {
            "file": "ui/dsp_message.json",
            "rule": "Console_Message_Request(id, frame, x, y, scale x, scale y, alpha, rotation): the layout's frame (a letter, its sprite centred) at (x, y); ids 5..14 and 18..28 (digits, layout 11 frame id - 5 / id - 18) move by (-88, -4) / (-72, -4). The sprtbl_disp_effect_N functions animate each letter of `letters` ([x, y, frame]) from its place; a layout's last frame is the word assembled.",
            "round": "console_round_disp: ctrl timer < 149: effect_1 on 17 (Round), then effect_7 on 18 + (round + 1) % 10 (the digit; the last round's own flag); timer < 60: effect_4 on 33 (Ready)",
            "judge": "console_judge_disp: effect_3 on judge_messages[game_judge] from judge_disp_time - 3 down to 3",
            "winner": "console_winner_disp: effect_2 on winner_judge (29 WINNER, 30 YOU LOSE, 31 YOU WIN)",
            "effects_source": "sprtbl_disp_effect_1..8 0x21ccd0 / 0x21c9e0 / 0x21c5f0 / 0x21c370 / 0x21be30 / 0x21bb20 / 0x21b790 / 0x21b500, sprtbl_delay_disp 0x21d180; console_continue_disp 0x21f3f0, console_intrude_disp, console_gameover_disp 0x21eb60",
            "effect_rule": "each effect keeps a step (s8 0x7363d0[slot], 0 idle, 1 start) and a timer (s16 0x7363d8[slot]); step 1 zeroes the timer and goes on to 2 in the same frame; the timer counts +1 a frame after the drawing unless the game is paused (0x737910 & 4); a step change zeroes it. Each letter of `letters` ([x, y, frame]) is requested with (x, y, scale x, scale y, alpha, rotation 0) as below; `t` is the timer; an effect returns done (1) once it shows the word still. Ids 5..14 and 18..28 take the frame from the id (the digits), any other the letter's frame (effects 6 and 7: the letter's index)",
            "effects": {
                "1": {"use": "Round (17)", "rule": "steps 1 and 2 pass in the first frame; step 3 (4 frames): every letter at scale 0.6 + 0.2 (1 - t / 4); step 4, letter i at u = t - 4 i: u < 3 scale 0.6, rotation u / 3 x pi / 2; u < 12 scale 0.6 + 1.4 (u - 3) / 9, rotation (1 - (u - 3) / 9) pi / 2; then scale 1, rotation 0; at t = 28 step 5: still (done)"},
                "2": {"use": "WINNER / YOU LOSE / YOU WIN (29..31)", "rule": "step 2: a sweep X = 640 t / 45; letters left to right: a letter with x < X is drawn at its place (alpha 1) and again at ((4 x + X) / 5, y) with alpha max(0, 0.5 - (X - x) / 1280); the first letter with x >= X is drawn at (X, y) and the rest not; at t = 180 step 3: still (done)"},
                "3": {"use": "judge: K.O., TIME OVER, DRAW, RING OUT, EXCELLENT (judge_messages)", "rule": "n letters, h = n / 2 (toward 0); letter i waits d = 4 i (i < h) or 4 (n - i) - 2 (the outer letters first); u = t - d: scale x = 0.6 (u < 0), 0.6 + 0.4 u / 16 (u < 16), else 1; scale y = 6 (u < 0), 6 - 5 u / 16 (u < 16), else 1; x = 256 (u <= 0), x0 + (256 - x0) / u (u < 16), else x0; alpha 1; at t = 40 step 3, then 4: still (done)"},
                "4": {"use": "Ready (33)", "rule": "step 2 (16 frames): x = x0 + 640 (1 - t^2 / 256) - 20, alpha 1, scale 1; step 3 (done) from t = 0 on: x = x0 + 40 t / 60 - 20 (a slow drift right)"},
                "5": {"use": "the continue count (console_continue_disp)", "rule": "steps 3, 5, 7, 9, 11 (60 frames each, the next step at t = 60) shake: per letter i, r = the logistic map r <- 3.66 r (1 - r) from 0.1 iterated step x i + 5 times; two copies, scale 1: at (x0 + (int(100 r) % 3 - 1) (t - 60), y0 + (int(1000 r) % 3 - 1) (t - 60)) alpha t / 60 and at (x0 + (int(10000 r) % 3 - 1) t, y0 + (int(100000 r) % 3 - 1) t) alpha 1 - t / 60; steps 2, 4, 6, 8, 10 (60 frames each): still; step 12: still; always done"},
                "6": {"use": "the continue digits (console_continue_disp, after effect 5)", "rule": "step 2: each letter three times, copy k = 0..2 with u = clamp(t - 8 k, 0, 25): scale 3 - 2 u / 25 (both axes), alpha 0.3 + 0.7 u / 25; at t = 41 step 3: still (done)"},
                "7": {"use": "the round number (18 + (round + 1) % 10), flash flag = the last round", "rule": "step 2: nothing for 23 frames; step 3 (t from 0): each letter at its place at scale 1 + 3 t / 20, alpha 1 - t / 20 (t = 0..20) and again still; after t = 20 step 4 (the timer not zeroed); step 4 (done): still, the texture colour (0x2e66b0 / Console_Message_AddTextureColor 0x25f720) grey g = (t^2 x 255 / 900) & 0xff, added g / 2, while flashing and t < 30, else 0"},
                "8": {"use": "HERE COMES A NEW CHALLENGER (32, console_intrude_disp)", "rule": "step 2: letter i at u = t - 2 i: scale y = 0 (u < 0), sin(-3 pi / 2 x u / 40) (u < 40, nlSinf), else 1; scale x 1, alpha 1; when the last letter's u reaches 41 step 3: still (done)"},
                "delay": {"use": "GAME OVER (15, console_gameover_disp)", "rule": "n letters, a count c = 10 n set at the start and less 1 a frame (0x736488[slot], flag +2) to 0; letters i with (10 n - c) / 2 >= i (or all once that is >= n) show; v = c + 2 i: when v > 10 n - 10, f = (v % 10) / 10 (1 when v % 10 = 0): scale 1 + 2 f, alpha max(0, 1 - f), drawn additively (colour 0xffffff, mode 0x40) and, while alpha <= 0.99, again at alpha 0.3; else scale 1, alpha 1 (done)"}
            },
            "measured": "PCSX2 (vf4conv13 msg13.jsonl: Console_Message's DspMan 0x756360 read every frame through an arcade fight's two round intros, two K.O.s and YOU WIN): effects 1, 2, 3, 4 and 7 equal these rules frame by frame (place, scale, alpha to float precision; a frame's Dsps show the timer before its increment); round intro slots: 0 Round (effect 1), 1 Ready (effect 4, starting after the digit), 2 the digit (effect 7); 5, 6, 8 and the delay (continue, challenger, game over) from the code only",
            "continue": "console_continue_disp 0x21f3f0: effect 5 on the count's message, then effect 6 (0x7364a8 / 0x7364a0 flags)",
            "judge_messages": judge,
            "list": messages
        }
    }))
}

// ---------------------------------------------------------------------------------
// Evolution's sound requests (sound_req 0x2cde90, sound_req_ps2 0x2ce1f0, load_rob_sound 0x2cd960)
// ---------------------------------------------------------------------------------

/// What a sound id plays: sound_req(id) takes snd_name_tbl[id] +0xc (a0, a1) (ids >= 0xc81: se_ps2_add_list[id -
/// 0xc81]); sound_req_ps2 sends the IOP 0x0100_0000 | port << 16 | a0 << 8 | a1, the port (set_sound_port) being the
/// loaded bank: a0 / a1 are that bank's Sesq set / sequence (audio/se/<bank>/<set>_<seq>.flac). a0 0x7ffe streams
/// adx_filename_5060[a1] as the music, 0x7ffd as a voice; -1 nothing. Per character (char_data_tbl's record) its
/// banks, voice lists and hit sound ids.
pub fn parse_sounds_evo(elf: &[u8]) -> Result<Value> {
    let e = elf_of(elf);
    let syms = crate::charlogic::elf_symbols(elf)?;
    let at = |n: &str| sym_at(&syms, n);
    let name_of = |va: usize| syms.iter().find(|s| s.0 as usize == va).map(|s| s.2.clone());
    let (names, add, adx, files) =
        (at("snd_name_tbl")?, at("se_ps2_add_list")?, at("adx_filename_5060")?, at("sound_file")?);
    let ids: Vec<Value> = (0..0xc81).map(|i| Ok(json!(e.i16s(names + 16 * i + 0xc, 2)?))).collect::<Result<_>>()?;
    let n_add = (at("sound_file")? - add) / 4;
    let added: Vec<Value> = (0..n_add).map(|i| Ok(json!(e.i16s(add + 4 * i, 2)?))).collect::<Result<_>>()?;
    let cstr = |va: u32| -> Result<Value> { Ok(if va == 0 { Value::Null } else { json!(e.cstr(va as usize, 64)?) }) };
    let streams: Vec<Value> = (0..0xdf)
        .map(|i| Ok(json!([cstr(e.u32(adx + 8 * i)?)?, cstr(e.u32(adx + 8 * i + 4)?)?])))
        .collect::<Result<_>>()?;
    // (sound_file's 8-byte rows up to the next symbol)
    let n_files = syms.iter().map(|s| s.0 as usize).filter(|&a| a > files).min().map_or(0, |end| (end - files) / 8);
    let banks: Vec<Value> = (0..n_files)
        .map(|i| Ok(json!([cstr(e.u32(files + 8 * i)?)?, cstr(e.u32(files + 8 * i + 4)?)?])))
        .collect::<Result<_>>()?;
    let hit_table = at("efc_hit_sound_tbl")?;
    let mut hit_effects = Vec::new();
    for i in 0..18 {
        let row = e.u32(hit_table + i * 4)? as usize;
        if row == 0 {
            break;
        }
        let ids: Vec<_> = e.i16s(row, 3)?.into_iter().take_while(|id| *id >= 0).collect();
        anyhow::ensure!(ids.iter().all(|id| *id < 3201), "invalid Evolution hit sound id");
        hit_effects.push(ids);
    }
    anyhow::ensure!(hit_effects.len() == 16, "unexpected Evolution hit sound table size");
    // char_data_tbl's 72-byte rows +0x40 -> {s16 voice bank, s16 SE bank (sound_file), voice 1P, 2P, sounds 1P, 2P}
    let rows = at("char_data_tbl")? + 0x40;
    let mut chars = vec![];
    for c in 0..16 {
        let r = e.u32(rows + 72 * c)? as usize;
        let banks = e.i16s(r, 2)?;
        let voices = |va: usize| -> Result<Value> {
            // {u8 counts[10], pad, lists[10]} (voice_<chr>_1p: waza, nage, win, special, damage, lose, vic, fall,
            // enter, continue)
            let counts = e.bytes(va, 10)?;
            let mut o = serde_json::Map::new();
            o.insert("symbol".into(), json!(name_of(va)));
            for (k, key) in
                ["attack", "throw", "win", "special", "damage", "lose", "victory", "fall", "enter", "continue"]
                    .iter()
                    .enumerate()
            {
                let list = e.u32(va + 12 + 4 * k)? as usize;
                let n = counts.get(k).copied().unwrap_or(0) as usize;
                o.insert((*key).into(), if list == 0 { json!([]) } else { json!(e.i16s(list, n)?) });
            }
            Ok(Value::Object(o))
        };
        let sounds = |va: usize| -> Result<Value> { Ok(json!({"symbol": name_of(va), "ids": e.i16s(va, 24)?})) };
        let (v1, v2, s1, s2) =
            (e.u32(r + 4)? as usize, e.u32(r + 8)? as usize, e.u32(r + 12)? as usize, e.u32(r + 16)? as usize);
        // (Dural: no voice bank, voice_dural is not that record)
        let voice = |va: usize| if banks.first() == Some(&-1) { Ok(Value::Null) } else { voices(va) };
        chars.push(json!({"character": c, "record": name_of(r), "voice_bank": banks.first(), "se_bank": banks.get(1),
            "voice_1p": voice(v1)?, "voice_2p": voice(v2)?, "sounds_1p": sounds(s1)?, "sounds_2p": sounds(s2)?}));
    }
    Ok(json!({
        "format": "vf4evo_sounds",
        "source": "SLUS_206.16 by symbol: snd_name_tbl, se_ps2_add_list, adx_filename_5060, sound_file, char_data_tbl, voice_*, chara_sound_*; load_sound_first 0x2cddf0, load_rob_sound 0x2cd960, packreload_request_cue 0x2cfcc0",
        "rule": "id -> [a0, a1] = ids[id] (id < 3201) or added[id - 3201]; a0 -1: nothing; 0x7ffe: music stream streams[a1][0] ([1]: 50 Hz); 0x7ffd: voice stream; 0x7fff: IOP command 0x0300_0000 | a1; else the bank on the current port plays its Sesq set a0, sequence a1",
        "ports": {
            "0": "sound_file 63 (se_system), load_sound_first",
            "1": "sound_file 46 (se_fd, the fight's hits / guards / falls), load_sound_first; snd_req_rob_act sets port 1",
            "2": "the stage's bank (stages.json sound.bank)",
            "3": "P1's character SE bank (se_bank: sound_file 31..45, se_ch_akira / se_ch_dural)",
            "4": "P1's voice bank (voice_bank: sound_file 64..78, vo_<chr>)",
            "5": "P2's character SE bank",
            "6": "P2's voice bank",
            "8": "sound_file 79 (se_ps2_common), load_sound_first",
            "9": "the mode's bank (sound_load_ps2_req: se_ps2_unq_selector / se_ps2_unq_training ...); sound_req_ps2se(id): port id >> 8, set 1, sequence id & 0x7f"
        },
        "sound_file": banks,
        "ids": ids,
        "added": added,
        "streams": streams,
        "characters": chars,
        "hit_effects": hit_effects,
        "measured": {
            "source": "PCSX2 (vf4conv12 snd12.py: the IOP command word sch+0xc and the fighters' sound ring, an arcade fight and training)",
            "command": "0x01PPSSQQ plays port PP's set SS sequence QQ; 0x080000PP stops port PP (before a fighter's next voice)",
            "attack_voice": "the attacker's voice port (4 P1, 6 P2), e.g. Sarah's id 2869 -> port 6 set 0 seq 0",
            "fighter_se": "the fighters' own SE ports (3 P1, 5 P2): sounds_1p / sounds_2p ids (Goh's 363 -> port 3 set 3 seq 0)",
            "impacts": "port 1 (se_fd): ids 763 -> set 7 seq 3, 782 -> set 0 seq 0, ...",
            "stage": "port 2 set 0 / 1 (the stage bank)",
            "ko": "port 0 (se_system) set 1 seq 16 at the first K.O., seq 15 at the second",
            "round_intro": "port 0 set 1 seq 1, then 3, 11, 12 (round 2: about 0.5, 1.5 and 2.5 s apart); training starts with seq 12",
            "pause": "port 8 (se_ps2_common) set 1 seq 0 open, seq 1 close",
            "game_over": "port 0 set 0 seq 2; music adx 27 then 24"
        },
        "hit_sounds": {
            "source": "snd_req_rob_act 0x2cad40 (a0 attacker, a1 victim, a2 kind); its callers: rcc_attack_hit_sub (hit bits), rcc_check_guard_ta / _sy (2 guard, 8), rcc_sabaki_check (0x1000), rcc_set_kabe_yoroke (0x400 wall, 0x2000 wall break), rcc_attack_nage_check (0x40), act_rc_ringout / act_rc_nagerare_main (0x200), act_rc_move (0x800), rcc_yoroke; checked against the PCSX2 fight log of vf4conv12 (snd12.log: Goh P1 vs Sarah P2)",
            "tables": "atk = the attacker's ids (rob_chara_sound 0x8653e8[side] = characters[c].sounds_1p / sounds_2p `ids`), vic = the victim's; side = byte F+0 (0 P1, 1 P2); a fighter's own port 3 (P1) or 5 (P2); stage = the stage's sound record (current_stgsnd 0x8653f0: stages.json sound)",
            "gate": "nothing plays when main_mode_no (0x43de50) is 1 and advertise_sound (0x86afb8) is not 1 (the attract demo with its sound off)",
            "rule": [
                "first the attacker's motion sound event (F+0x370, timeline type 0x23; records {s8 kind, u32 id, u32 result mask}, the mask tested against the attack's result bits *(F+0x3c)+0x3c, 0 = any): kind 1 plays efc_hit_sound_tbl[id - 1] (up to 3 ids, -1 ends) on port 1; kind 2 plays id on port 1; kind 3 cv_req(attacker, id) (a voice) and F+0x518 |= 2; then the function ends",
                "a hit (kind & 0x80, or kind & 4 with the victim's F+0x23c (the hit's damage) not 0): when the attacker's F+0x297 is not 0, efc_hit_sound_tbl[F+0x297 - 1] (up to 3 ids) on port 1 and nothing else; otherwise on the attacker's port atk[i] by the attack's type 3 flags *(F+0x3c)+0x18: & 0x100 -> i = 8 (10 on a counter hit, *(F+0x3c)+0x3c & 2), & 0x2000 -> 9 (11), & 0x40000 -> 12 (14), else 13 (15); then on the victim's port vic[18] when the attacker's hit level F+0x294 is 3, 5, 6, 9 or 12, vic[17] when 2 (mid), else vic[16]",
                "kind & 2 (guarded): on the victim's port vic[7] when the victim's F+0x18 & 0x10 (crouching), else vic[5]",
                "kind & 0x10c (8: guard_ta / guard_sy's other case): id 767 on port 1",
                "kind & 0x200 (ring-out, a thrown landing): vic[22] on port 1; on stage 6 (stage_no 0x79eb60, WAV) and without the victim's F+0x18 & 0x100 also sound id 3202 (added[1], the splash) on port 2",
                "kind & 0x400 (wall hit): the stage record's +6 (stages.json sound.wall_hit) on port 2",
                "kind & 0x2000 (wall break): the stage record's +8 (sound.wall_break) on port 2",
                "kind & 0x800 (act_rc_move): ids 761 and 825 on port 1",
                "kind & 0x1000 (sabaki): id 814 on port 1",
                "the blocks are tried in this order and the first that matches ends the function (kind 0x40, a throw, plays only the motion event)"
            ],
            "measured": "snd12.log rings (id, port) by the tables: Goh's hits atk[10], atk[11], atk[15] with Sarah's vic[16] / vic[17] on port 5; Sarah's hits atk[8], atk[9], atk[12], atk[13] with Goh's vic[16..18] on port 3; Goh guarding: vic[5] (347); the hit sparks 763 / 782 / 786 on port 1 (F+0x297 / motion events)"
        }
    }))
}

// ---------------------------------------------------------------------------------
// Evolution's game flow: the main menu's items, the arcade's progression, continue, the match
// ---------------------------------------------------------------------------------

/// The game flow the engine needs around the fights: the main menu's 29 items and the callbacks each runs
/// (`console_mainsel_all_callback_set` 0x22fa90 calls the setter 0x2589f0 (item, init, ctrl, dest) once per item: read
/// from its code), the arcade's progression, the ending, Dural's stage music, continue and the match rules (from the
/// code, with their addresses). PCSX2-checked: review/vf4conv13 (flow13.jsonl).
pub fn parse_flow_evo(elf: &[u8]) -> Result<Value> {
    let e = elf_of(elf);
    let syms = crate::charlogic::elf_symbols(elf)?;
    let f = syms
        .iter()
        .find(|s| s.2 == "console_mainsel_all_callback_set")
        .ok_or_else(|| anyhow!("no symbol console_mainsel_all_callback_set"))?;
    let name = |va: u32| syms.iter().find(|s| s.0 == va && s.1 > 0).map(|s| s.2.clone());
    // the registers a0..a3 as lui / addiu / move $zero set them; each `jal` takes them (its delay slot first)
    let mut regs = [0u32; 32];
    let mut items = vec![];
    let mut call = None;
    for k in 0..f.1 as usize / 4 {
        let w = e.u32(f.0 as usize + 4 * k)?;
        let (op, rs, rt, imm) = (w >> 26, (w >> 21 & 31) as usize, (w >> 16 & 31) as usize, w & 0xffff);
        match op {
            0x0f => regs[rt] = imm << 16,
            0x09 => regs[rt] = regs[rs].wrapping_add(imm as u16 as i16 as u32),
            0x00 if w & 0x3f == 0x25 && rt == 0 => regs[(w >> 11 & 31) as usize] = regs[rs],
            _ => {}
        }
        regs[0] = 0;
        if let Some(target) = call.take() {
            items.push(json!({"item": regs[4], "init": name(regs[5]), "ctrl": name(regs[6]), "dest": name(regs[7]), "setter": hex(target)}));
        }
        if op == 0x03 {
            call = Some((w & 0x3ff_ffff) << 2);
        }
    }
    Ok(json!({
        "format": "vf4evo_flow",
        "source": "SLUS_206.16: console_mainsel_all_callback_set 0x22fa90 (the items), game_judge_init 0x229ba0 (the match, the arcade's next fight 0x22a4b0..), check_total_time_for_dural 0x223110, load_stage_sound_sub 0x2cdbb0, console_continue_init 0x21f510, check_continue_ok 0x225890; docs/flow_evo.md",
        "main_menu": items,
        "arcade": {
            "fights": "cpu_mode_data_tbl (arcade.json): course = save_enemy_type 0x737078 & 3, 11 fights, the last Dural at DURAL STAGE; no condition for Dural",
            "next": "after every completed Arcade match (game_judge_init 0x22a470): total_time 0x7377b8 += chapter_time 0x7377b0 + round_time 0x737710, including losses; both elapsed counters reset. After a human win (0x22a4b0): chapter 0x737788 += 1; chapter < 11: the next opponent / stage = cpu_mode_data_tbl[course][chapter] (to 0x43e148 / 0x43e150); chapter = 11: status_flag 0x737730 |= 0x20000 (cleared: the ending, ending_init 0x2272e0 / ending_main 0x227410)",
            "dural_music": "load_stage_sound_sub 0x2cdbb0: DURAL STAGE (stage 15) plays sound_stg_dur2's music (sound 57) instead of sound_stg_dur's (161) when total_time >= 32401 frames (9:00); OLD DURAL STAGE (39) plays sound_stg_dur2_old's (3214) unless check_total_time_for_dural: total_time <= (2 x game_match_max + 2) x 3600",
            "lost": "a lost match goes to continue (console_continue_init: the count 0x7364a0 = 9; console_continue_disp: hud.json messages effects 5 / 6); check_continue_ok 0x225890 allows it in main mode 5 with sub mode 0 / 1 and no card-save or demo state"
        },
        "match": {
            "rounds": "game_judge_init: the round's winner's game_match (0x737750 P1, 0x737751 P2) += 1; reaching game_match_max (0x737748, the OPTIONS round count) ends the match: status_flag |= 0x400 (and 0x800 when the winner's F+0x18 & 4: a human won (live Arcade win/loss verified)); game_champion 0x737768 = the winner side",
            "perfect": "status_flag |= 0x80 when the winner's life F+0x10 equals its max F+0xf4",
            "draw": "both lives at 0 (a double K.O.): 0x22afc0, status_flag |= 0x100"
        }
    }))
}

// ---------------------------------------------------------------------------------
// Physics
// ---------------------------------------------------------------------------------

/// s16 binary angle (65536 = 360 deg) to degrees.
fn ang(a: i64) -> f64 {
    rnd(a as f64 * 360.0 / 65536.0, 4)
}

/// Movement physics tables from the executable. `moves` holds `(bank key lowercase,
/// decoded MOTHEAD)` for every bank; their setup records of types 2, 5, 8 and 20 are listed.
pub fn parse_physics(elf: &[u8], moves: &[(String, Value)], version: crate::version::Version) -> Result<Value> {
    let a = version.addrs();
    let e = elf_of(elf);
    let f = |va: usize| -> Result<f64> { Ok(rnd(e.f32(va)?, 7)) };

    // gravity: lui/ori pair stored to 0x564c40 at boot
    let (w0, w1) = (e.u32(a.gravity[0])?, e.u32(a.gravity[1])?);
    let g_bits = ((w0 & 0xFFFF) << 16) | (w1 & 0xFFFF);
    let gravity = rnd(f32::from_bits(g_bits) as f64, 9);
    let constants = json!({
        "gravity_per_frame2": {"value": gravity, "bits": hex(g_bits), "va_runtime": "0x564c40",
            "set_at": "0x100a20..0x100a3c", "note": "= 9.8*1.1/3600 m/frame^2 (10.78 m/s^2)"},
        "ground_velocity_damping": {"normal": 0.4, "down_state_(+0x20&0xc00)": 0.6, "va": "0x18e2d0 / 0x18e2e8",
            "formula": "v *= pow(base, speed) each ground frame"},
        "knockback_energy": {"damage_scale": 1.0 / 30.0, "mul": 30.0 * 0.0025, "va": "0x144750 (apply_hit)",
            "formula": "E = sqrt(dmg/30) * 30 * 0.0025 * class.energy_mult"},
        "knockback_weight_denominator": {"k_weight": f(a.kb_weight)?, "k_const": f(a.kb_const)?,
            "va": [hex(a.kb_weight), hex(a.kb_const)], "formula": "speed = sqrt(E / (weight_kg*0.17 + 20))"},
        "knockdown_damage_threshold": {"value": e.i32(a.knockdown_damage)?, "va": hex(a.knockdown_damage)},
        "juggle_same_move_angle_step": {"value": e.i16(a.juggle_angle_step)?, "va": hex(a.juggle_angle_step)},
        "juggle_same_move_enabled": {"value": e.u8(a.juggle_same_move)?, "va": hex(a.juggle_same_move)},
        "juggle_hits_angle_step": {"value": 0x600, "va": "0x145c5c (immediate)"},
        "launch_angle_clamp": {"value": 0x3E00, "deg": ang(0x3E00), "va": "0x145c48..0x145c78 (immediates)"},
        "low_launch_height": {"value": f(a.low_launch_height)?, "va": hex(a.low_launch_height)},
        "landing_slop": {"value": 0.1, "va": "0x11ca1c area (immediate 0x3dcccccd)"},
        "facing_min_distance": {"update_dist_if_above": 0.05, "update_yaw_if_above": 0.2, "va": "0x11d190..0x11d1c0"},
        "turn_deadzone": {"value": 0x5B, "deg": ang(0x5B), "va": "0x18e920"},
        "turn_backface_threshold": {"value": 0x4800, "deg": ang(0x4800), "va": "0x18e920"},
        "hitstop_extra": 3, "hitstop_cap": 34,
        "jump_neutral_step_speed": {"slow": 0.05, "fast_(+0x5a&0x20)": 0.1, "va": "0x194398 area"},
        "jump_retarget_last_frame": {"value": e.u8(a.jump_retarget)?, "va": hex(a.jump_retarget)},
        "global_game_speed_default": {"value": f(a.game_speed)?, "va": hex(a.game_speed)},
        "anim_time_scale": {"value": 1.0 / 30.0, "note": "motion time = frame * (1/30) (0x183980, 0x193150)"},
    });

    // turn rate table
    const TURN_NAMES: [&str; 9] = [
        "idle",
        "unused?",
        "action(+0x20&2)",
        "guard",
        "mode4 (no back-face flip)",
        "throw/special(+0x20&0x21000200)",
        "+0x2f&4",
        "action(+0x20&4) / +0x2f&8",
        "attack recovery",
    ];
    let turn: Vec<Value> = (0..9)
        .map(|i| {
            let v = e.i16(a.turn_rates + 2 * i)?;
            Ok(json!({"mode": i, "step": v, "deg_per_frame": ang(v as i64), "use": TURN_NAMES[i]}))
        })
        .collect::<Result<_>>()?;

    // knockback class table
    let mut cls = vec![];
    for i in 0..14 {
        let b = a.knockback_classes + 0x30 * i;
        let a = e.i16s(b, 5)?;
        let fl: Vec<f64> = (0..9).map(|k| f(b + 0xC + 4 * k)).collect::<Result<_>>()?;
        cls.push(json!({
            "class": i,
            "angle_down_hit": a[0], "angle_normal": a[1], "angle_airborne": a[2], "angle_counter": a[3], "angle_crouch": a[4],
            "angle_deg": a.iter().map(|&x| ang(x as i64)).collect::<Vec<_>>(),
            "energy_mult": fl[0], "guard_stagger_energy_mult": fl[1], "down_hit_energy": fl[2],
            "launch_mult_normal": fl[3], "launch_mult_airborne": fl[4], "launch_mult_counter": fl[5],
            "launch_mult_crouch": fl[6], "ko_vertical_mult": fl[7], "ko_horizontal_mult": fl[8],
        }));
    }

    // character records
    let (kw, kc) = (f(a.kb_weight)?, f(a.kb_const)?);
    let mut chars = vec![];
    for i in 0..a.char_ids.len() {
        let b = a.char_records + a.char_record_size * i;
        let weight = f(b + 0x10)?;
        chars.push(json!({
            "id": i, "name": e.cstr(e.u32(b)? as usize, 32)?, "va": hex(b),
            "f04": f(b + 4)?, "f08": f(b + 8)?,
            "jump_airtime_frames": e.u8(b + 0xC)?, "small_jump_airtime_frames": e.u8(b + 0xD)?,
            "weight_kg": weight, "jump_max_distance": f(b + 0x14)?,
            "f18": f(b + 0x18)?, "f1c": f(b + 0x1C)?, "f20": f(b + 0x20)?, "f24": f(b + 0x24)?,
            "low_air_height": f(b + 0x28)?,
            "knockback_speed_for_E_1": rnd((1.0 / (weight * kw + kc)).sqrt(), 6),
            "launch_min_root_height": f(a.launch_min + 4 * i)?,
        }));
    }

    // mirror swap table
    let mut mir = vec![];
    for i in 0..8 {
        let r = e.bytes(a.mirror_swaps + 4 * i, 4)?;
        let (a, bb, fl) = (r[0] as i8, r[1] as i8, i16::from_le_bytes([r[2], r[3]]));
        if a < 0 {
            break;
        }
        mir.push(json!({"node_a": a, "node_b": bb, "negate_x": fl & 1 != 0, "negate_y": fl & 2 != 0, "negate_z": fl & 4 != 0}));
    }

    // per-motion setup records, banks in file name order (moves_<bank>.json)
    let mut banks: Vec<&(String, Value)> = moves.iter().collect();
    banks.sort_by(|a, b| format!("moves_{}.json", a.0).cmp(&format!("moves_{}.json", b.0)));
    let (mut t5, mut t20, mut t2, mut t8) = (vec![], vec![], vec![], vec![]);
    for (bank, mh) in banks {
        for m in mh["motions"].as_array().into_iter().flatten() {
            for r in m["setup"].as_array().into_iter().flatten() {
                let raw = || -> Result<Vec<u8>> {
                    let s = r["raw"].as_str().ok_or_else(|| anyhow!("setup record without raw"))?;
                    (0..s.len() / 2).map(|k| Ok(u8::from_str_radix(&s[2 * k..2 * k + 2], 16)?)).collect()
                };
                let f32r = |raw: &[u8], o: usize| -> Result<f64> {
                    Ok(f32::from_le_bytes(raw.get(o..o + 4).ok_or_else(|| anyhow!("short setup record"))?.try_into()?)
                        as f64)
                };
                let i16r = |raw: &[u8], o: usize| -> Result<i16> {
                    Ok(i16::from_le_bytes(raw.get(o..o + 2).ok_or_else(|| anyhow!("short setup record"))?.try_into()?))
                };
                let (name, index) = (&m["name"], &m["index"]);
                match r["type"].as_u64() {
                    Some(5) => {
                        let raw = raw()?;
                        let a = i16r(&raw, 0)?;
                        t5.push(
                            json!({"bank": bank, "motion": name, "index": index, "angle": a, "angle_deg": ang(a as i64),
                            "energy": rnd(f32r(&raw, 4)?, 7)}),
                        );
                    }
                    Some(20) => {
                        let raw = raw()?;
                        let a: Vec<i16> = (0..5).map(|k| i16r(&raw, 2 * k)).collect::<Result<_>>()?;
                        let fl: Vec<f64> =
                            (0..9).map(|k| Ok(rnd(f32r(&raw, 0xC + 4 * k)?, 6))).collect::<Result<_>>()?;
                        t20.push(json!({"bank": bank, "motion": name, "index": index,
                            "angles": a, "floats": fl, "note": "0x8000 / 0.0 = keep class 0 value"}));
                    }
                    Some(2) => t2.push(json!({"bank": bank, "motion": name, "index": index,
                        "keep_anchor_flags": r["u8_0"], "takeoff_frame": r["u16_2"],
                        "land_window_frame": r["u16_4"], "land_frame": r["u16_6"],
                        "land_root_height": r["f32_12"], "extra_gravity": r["f32_16"],
                        "vertical_knock_mult": r["f32_20"]})),
                    Some(8) => t8.push(json!({"bank": bank, "motion": name, "index": index,
                        "airtime_frames": r["u16_0"], "target_x": r["f32_4"],
                        "target_z": r["f32_8"], "extra_gravity": r["f32_12"]})),
                    _ => {}
                }
            }
        }
    }

    Ok(json!({
        "source": format!("{}; VA = file offset + {:#x}; the code addresses in notes are VF4's (SLUS_203.23)", version.boot(), a.base),
        "units": "metres, frames (60 Hz), s16 angles with 65536 = 360 degrees",
        "constants": constants,
        "turn_rates": {"va": hex(a.turn_rates), "entries": turn},
        "knockback_classes": {
            "src_va": hex(a.knockback_classes), "runtime_va": "0x874810",
            "filled_by": "0x143db0 copies 14 x 0x30 bytes from src_va to 0x874810 (called from 0x11984c, collision task init); \
                0x147408 (start of apply_hit) rebuilds class 1 = class 0 overridden by the attacker's type-20 record \
                (A+0x370) when A.class == 1 (s16 0x8000 / f32 0.0 = keep)",
            "layout": "s16 angle[5] (+0 down-hit, +2 normal, +4 airborne, +6 counter, +8 crouch), pad, \
                f32 +0x0c energy_mult, +0x10 guard_stagger_energy_mult, +0x14 down_hit_energy (replaces E), \
                +0x18/+0x1c/+0x20/+0x24 launch energy mult (normal/airborne/counter/crouch), +0x28 KO vy mult, +0x2c KO vx/vz mult",
            "entries": cls,
        },
        "characters": {
            "va": format!("{} + {:#x}*id (fighter +0x34 points here)", hex(a.char_records), a.char_record_size),
            "launch_min_root_height_va": format!("{} + 4*id", hex(a.launch_min)),
            "entries": chars,
        },
        "mirror_translation_swap": {"va": hex(a.mirror_swaps), "applied_by": "0x188fd0 when +0x31a & 0x10 (motion mirrored)", "entries": mir},
        "motion_launch_override_type5": {
            "note": "setup record type 5 of a REACTION motion (looked up by 0x18eae8(motion,0,5) in 0x1458b0): \
                replaces launch angle and energy E",
            "entries": t5},
        "motion_class_override_type20": {
            "note": "setup record type 20 of an ATTACK motion with class 1 (stored at A+0x370; merged by 0x147408)",
            "entries": t20},
        "motion_air_params_type2": {
            "note": "setup type 2 (0x18f4a8): u8@0 -> +0x2e, u16@2 -> +0x2f2 takeoff, u16@4 -> +0x2f4, u16@6 -> +0x2f6 \
                (raised to +0x2f4), f32@12 -> +0x340 landing root height, f32@16: +0x348 += f, +0x230 = -f*g, \
                f32@20 -> +0x344 vertical knockback multiplier",
            "entries": t2},
        "motion_jump_params_type8": {
            "note": "setup type 8 (0x18f750): u16@0 -> +0x2fe airtime, f32@4 -> +0x34c, f32@8 -> +0x350 \
                (landing target relative to opponent), f32@12: +0x230 = -f*g",
            "entries": t8},
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetic collision file: one ring floor quad and one wall.
    #[test]
    fn col_minimal() {
        let mut b = vec![0u8; 0x200];
        let w32 = |b: &mut Vec<u8>, o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
        w32(&mut b, 12, 0x60); // polygons
        w32(&mut b, 16, 0x40); // grid
        w32(&mut b, 48, 2); // count
        w32(&mut b, 0x40, (-10f32).to_bits());
        w32(&mut b, 0x44, (-10f32).to_bits());
        w32(&mut b, 0x48, 0.5f32.to_bits());
        b[0x4c] = 8;
        b[0x4e] = 8;
        let verts = [[-5f32, 4.0, -5.0], [5.0, 4.0, -5.0], [5.0, 4.0, 5.0], [-5.0, 4.0, 5.0], [5.0, 6.0, 5.0]];
        for (k, v) in verts.iter().enumerate() {
            for c in 0..3 {
                w32(&mut b, 0x140 + 12 * k + 4 * c, v[c].to_bits());
            }
        }
        // floor
        w32(&mut b, 0x64, 0x100);
        b[0x6a] = 4;
        for k in 0..4 {
            w32(&mut b, 0x60 + 0x28 + 4 * k, 0x140 + 12 * k as u32);
        }
        // wall, pitch != 0, normal x = 1
        let p = 0x60 + 0x3c;
        w32(&mut b, p + 4, 0x201);
        b[p + 10] = 3;
        b[p + 12] = 1;
        w32(&mut b, p + 0x18, 1f32.to_bits());
        for (k, vi) in [1u32, 2, 4].iter().enumerate() {
            w32(&mut b, p + 0x28 + 4 * k, 0x140 + 12 * vi);
        }
        let c = parse_col(&b).unwrap();
        assert_eq!(c["grid"]["cell"], json!(2.0));
        assert_eq!(c["polys"].as_array().unwrap().len(), 2);
        let s = col_summary(&c);
        assert_eq!(s["ring_floor"]["width_x"], json!(10.0));
        assert_eq!(s["walls"]["breakable"], json!(1));
        assert_eq!(s["walls"]["plane_offset_max"], json!(5.0));
        assert_eq!(s["kind"], json!("breakable"));
    }

    /// Needs VF4_ELF (SLUS_203.23) and VF4_FS (extracted file system with ST_*_COL.BIN).
    #[test]
    #[ignore]
    fn real_files() {
        let (Ok(elf), Ok(fs)) = (std::env::var("VF4_ELF"), std::env::var("VF4_FS")) else { return };
        let elf = std::fs::read(elf).unwrap();
        let mut st = vec![];
        for e in std::fs::read_dir(fs).unwrap() {
            let p = e.unwrap().path();
            let n = p.file_name().unwrap().to_string_lossy().to_string();
            if n.starts_with("ST_") && n.ends_with("_COL.BIN") {
                st.push((n, std::fs::read(&p).unwrap()));
            }
        }
        let c = parse_collision(&elf, &st, None, crate::version::Version::Vf4Usa).unwrap();
        assert_eq!(c["characters"].as_array().unwrap().len(), 17);
        assert_eq!(c["stage_collision"].as_object().unwrap().len(), st.len());
        let p = parse_physics(&elf, &[], crate::version::Version::Vf4Usa).unwrap();
        assert_eq!(p["knockback_classes"]["entries"].as_array().unwrap().len(), 14);
    }
}

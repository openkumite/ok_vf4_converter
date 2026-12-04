//! VF4 motion data: `MOTDAT_MASK_*.BIN` keyframe records, indexed by `MOTDAT_EP.BIN`.
//!
//! Record layout (all little endian, offsets relative to the record start):
//! - `u32 frames` (60 fps)
//! - `(u8 node, u8 mask)` pairs ending with mask 0, then align 4.
//!   mask 0x40/0x20/0x10 = translation x/y/z, 0x08/0x04/0x02 = rotation x/y/z (radians),
//!   0x01 = scale xyz. Channels are ordered by node, then from the highest mask bit down.
//! - `u8 0xff` then `u8` interior-key counts per channel, or `u16 0` then `u16` counts.
//! - interior frame numbers per channel (`u8`, or `u16` when frames >= 256, 2-aligned);
//!   an empty list still occupies 4 bytes.
//! - per channel, 2-bit key codes MSB first (keys = count + 2, first at frame 0, last at frames-1),
//!   each channel padded to a byte; then align 2.
//! - half floats per key: code 0 = value 0, 1 = value, 2 = (tangent, value), 3 = (in, out, value).
//!
//! The game evaluates channels with cubic Hermite interpolation, the tangents scaled by the key span in
//! frames / 30 (`calc_spline16` 0x2a9880; PCSX2: Akira's K root and walk step match only so, not with / 60).
//!
//! `MOTDAT_EP.BIN` starts with `u32 total, u32 own_block_offset` and `total * 6` u32 section
//! offsets (one group per motion name, in the order of `FILE_ORDER`), so several names can share
//! one record and dummy (`DMY_*`) names point at fallback records.

use crate::util::*;
use anyhow::{Result, bail};

/// Order in which `MOTDAT_EP.BIN` lists the per-character files (matches the executable's table).
pub const FILE_ORDER: [&str; 19] = [
    "COMMON", "AKIRA", "AOI", "JACKY", "JEFFRY", "KAGE", "LAU", "LION", "PAI", "SARAH", "SHUN", "WOLF", "BOZ", "AYU", "TEST",
    "DURAL", "ADV1", "ADV2", "ADV3",
];

#[derive(Clone, Copy)]
pub struct Key {
    pub frame: u16,
    pub value: f32,
    pub tin: f32,
    pub tout: f32,
}

pub struct Channel {
    pub node: u8,
    pub kind: &'static str,
    pub keys: Vec<Key>,
}

pub struct Motion {
    pub frames: u32,
    pub channels: Vec<Channel>,
}

/// The game's half-float expansion (exponent rebias, no special cases except zero).
fn half(d: &[u8], o: usize) -> f32 {
    let h = u16le(d, o) as u32;
    if h == 0 {
        return 0.0;
    }
    f32::from_bits((((h & 0x7fff) << 13) + 0x3800_0000) | ((h & 0x8000) << 16))
}

/// Channel names per mask bit. The engine reads a node's channels from the highest bit down
/// (`0x1853d0` in SLUS_203.23): 0x40/0x20/0x10 = translation x/y/z, 0x08/0x04/0x02 = rotation
/// x/y/z, 0x01 = scale xyz (only seen on a few IK targets; ignored by the rig).
const KINDS: [[&str; 3]; 8] = [
    ["sx", "sy", "sz"],
    ["rz", "", ""],
    ["ry", "", ""],
    ["rx", "", ""],
    ["tz", "", ""],
    ["ty", "", ""],
    ["tx", "", ""],
    ["e0", "e1", "e2"],
];

fn need(d: &[u8], end: usize) -> Result<()> {
    if end > d.len() {
        bail!("motion record truncated");
    }
    Ok(())
}

/// Parse one record at `s`; returns the motion and the 4-aligned end offset.
pub fn parse_record(d: &[u8], s: usize) -> Result<(Motion, usize)> {
    let al4 = |p: usize| (p + 3) & !3;
    need(d, s + 8)?;
    let frames = u32le(d, s);
    if frames == 0 || frames > 100_000 {
        bail!("bad frame count {frames}");
    }
    let mut p = s + 4;
    let mut chans: Vec<(u8, &'static str)> = vec![];
    loop {
        need(d, p + 2)?;
        let (node, mask) = (d[p], d[p + 1]);
        p += 2;
        if mask == 0 {
            break;
        }
        for (bit, kinds) in KINDS.iter().enumerate().rev() {
            if mask >> bit & 1 != 0 {
                chans.extend(kinds.iter().filter(|k| !k.is_empty()).map(|k| (node, *k)));
            }
        }
        if chans.len() > 1024 {
            bail!("too many channels");
        }
    }
    let n = chans.len();
    p = al4(p);
    need(d, p + 2)?;
    let counts: Vec<usize> = if d[p] == 0xff {
        p += 1;
        need(d, p + n)?;
        let c = d[p..p + n].iter().map(|&x| x as usize).collect();
        p += n;
        c
    } else {
        p += 2;
        need(d, p + 2 * n)?;
        let c = (0..n).map(|i| u16le(d, p + 2 * i) as usize).collect();
        p += 2 * n;
        c
    };
    let wide = frames >= 256;
    p = if wide { (p + 1) & !1 } else { al4(p) };
    let fstart = p;
    let mut inner: Vec<Vec<u16>> = Vec::with_capacity(n);
    for &c in &counts {
        if wide {
            need(d, p + 2 * c)?;
            inner.push((0..c).map(|i| u16le(d, p + 2 * i)).collect());
            p += 2 * c;
        } else {
            need(d, p + c)?;
            inner.push(d[p..p + c].iter().map(|&x| x as u16).collect());
            p += c;
        }
    }
    p = al4(p);
    if p == fstart {
        p += 4;
    }
    let mut codes: Vec<Vec<u8>> = Vec::with_capacity(n);
    for &c in &counts {
        let k = c + 2;
        let nb = (2 * k).div_ceil(8);
        need(d, p + nb)?;
        codes.push((0..k).map(|i| (d[p + i / 4] >> (6 - 2 * (i % 4))) & 3).collect());
        p += nb;
    }
    p = (p + 1) & !1;
    let last = (frames - 1) as u16;
    let mut channels = Vec::with_capacity(n);
    for (ci, (node, kind)) in chans.into_iter().enumerate() {
        let mut fl = Vec::with_capacity(counts[ci] + 2);
        fl.push(0u16);
        fl.extend(&inner[ci]);
        fl.push(last);
        let mut keys = Vec::with_capacity(fl.len());
        for (ki, &code) in codes[ci].iter().enumerate() {
            let (value, tin, tout) = match code {
                0 => (0.0, 0.0, 0.0),
                1 => {
                    need(d, p + 2)?;
                    p += 2;
                    (half(d, p - 2), 0.0, 0.0)
                }
                2 => {
                    need(d, p + 4)?;
                    p += 4;
                    let t = half(d, p - 4);
                    (half(d, p - 2), t, t)
                }
                _ => {
                    need(d, p + 6)?;
                    p += 6;
                    (half(d, p - 2), half(d, p - 6), half(d, p - 4))
                }
            };
            keys.push(Key { frame: fl[ki], value, tin, tout });
        }
        channels.push(Channel { node, kind, keys });
    }
    Ok((Motion { frames, channels }, al4(p)))
}

/// `count` NUL-terminated names starting at `p`; returns names and the end offset.
fn read_names(d: &[u8], mut p: usize, count: usize) -> Result<(Vec<String>, usize)> {
    let mut names = Vec::with_capacity(count);
    for _ in 0..count {
        let Some(e) = d.get(p..).and_then(|s| s.iter().position(|&b| b == 0)) else { bail!("names truncated") };
        names.push(String::from_utf8_lossy(&d[p..p + e]).into_owned());
        p += e + 1;
    }
    Ok((names, p))
}

pub struct MotionSet {
    /// file label (e.g. "AKIRA", or "EP" for stage props)
    pub label: String,
    pub motions: Vec<(String, Motion)>,
    /// number of names whose record is shared with an earlier name
    pub shared: usize,
}

/// Decode one MOTDAT_MASK file using its slice of the EP index (`groups` = record offsets per name).
fn decode_indexed(label: &str, d: &[u8], groups: &[u32]) -> Result<MotionSet> {
    let n = u32le(d, 0) as usize;
    let (mut names, _) = read_names(d, 4, n + 1)?;
    // COMMON carries an uncounted leading "NULL" entry
    if names.first().map(|s| s == "NULL").unwrap_or(false) {
        names.remove(0);
    } else {
        names.pop();
    }
    if groups.len() != n {
        bail!("index size mismatch");
    }
    let mut seen = std::collections::HashSet::new();
    let mut shared = 0;
    let mut motions = Vec::with_capacity(n);
    for (name, &off) in names.into_iter().zip(groups) {
        if !seen.insert(off) {
            shared += 1;
        }
        let (m, _) = parse_record(d, off as usize)?;
        motions.push((name, m));
    }
    Ok(MotionSet { label: label.to_string(), motions, shared })
}

/// Decode a MOTDAT_MASK file sequentially (fallback when the EP index is unavailable).
/// Names cannot be matched reliably this way, so records are labelled by position.
pub fn decode_sequential(label: &str, d: &[u8]) -> Result<MotionSet> {
    let n = u32le(d, 0) as usize;
    let (_, mut p) = read_names(d, 4, n)?;
    p = (p + 3) & !3;
    while p + 8 <= d.len() && parse_record(d, p).is_err() {
        // skip any extra name entries before the first record
        match d[p..].iter().position(|&b| b == 0) {
            Some(e) => p = (p + e + 4) & !3,
            None => break,
        }
    }
    let mut motions = vec![];
    while p + 8 <= d.len() {
        let (m, e) = parse_record(d, p)?;
        motions.push((format!("record_{:04}", motions.len()), m));
        p = e;
    }
    Ok(MotionSet { label: label.to_string(), motions, shared: 0 })
}

/// Decode all motion files. `files` maps a label from `FILE_ORDER` to file bytes.
pub fn decode_all(files: &[(String, Vec<u8>)], ep: Option<&[u8]>, version: crate::version::Version) -> Vec<Result<MotionSet>> {
    // MOTDAT_EP lists the files in the order of the executable's bank table
    let order: Vec<&str> = match version {
        crate::version::Version::Vf4Usa => FILE_ORDER.to_vec(),
        crate::version::Version::EvoUsa => crate::charlogic::EVO_MOTION_BANKS.iter().map(|b| b.key).collect(),
    };
    let find = |l: &str| files.iter().find(|(k, _)| k == l).map(|(_, d)| d.as_slice());
    let index = ep.and_then(|e| {
        if e.len() < 8 {
            return None;
        }
        let total = u32le(e, 0) as usize;
        if 8 + total * 24 > e.len() {
            return None;
        }
        Some((total, (0..total).map(|i| u32le(e, 8 + i * 24)).collect::<Vec<u32>>()))
    });
    let mut out = vec![];
    let mut g = 0usize;
    let mut index_ok = index.is_some();
    for &label in &order {
        let Some(d) = find(label) else {
            index_ok = false;
            continue;
        };
        let n = u32le(d, 0) as usize;
        let r = match (&index, index_ok) {
            (Some((_, groups)), true) if g + n <= groups.len() => decode_indexed(label, d, &groups[g..g + n]),
            _ => Err(anyhow::anyhow!("no index")),
        };
        g += n;
        out.push(r.or_else(|_| {
            index_ok = false;
            decode_sequential(label, d)
        }));
    }
    for (label, d) in files {
        if !order.contains(&label.as_str()) && label != "EP" {
            out.push(decode_sequential(label, d));
        }
    }
    if let (Some(e), Some((total, groups)), true) = (ep, &index, index_ok) {
        out.push(decode_ep_props(e, &groups[g.min(*total)..]));
    }
    out
}

/// Stage-prop motions stored inside MOTDAT_EP itself (names directly precede the records).
fn decode_ep_props(e: &[u8], groups: &[u32]) -> Result<MotionSet> {
    let Some(&first) = groups.first() else { bail!("no prop motions") };
    let first = first as usize;
    let table_end = 8 + u32le(e, 0) as usize * 24;
    if first > e.len() || first < table_end {
        bail!("bad prop index");
    }
    let strs: Vec<&[u8]> = e[table_end..first].split(|&b| b == 0).filter(|s| s.len() >= 2 && s.iter().all(|c| (0x21..0x7f).contains(c))).collect();
    let names: Vec<String> = strs[strs.len().saturating_sub(groups.len())..].iter().map(|s| String::from_utf8_lossy(s).into_owned()).collect();
    let mut motions = vec![];
    for (i, &off) in groups.iter().enumerate() {
        let (m, _) = parse_record(e, off as usize)?;
        motions.push((names.get(i).cloned().unwrap_or_else(|| format!("prop_{i:03}")), m));
    }
    Ok(MotionSet { label: "EP".into(), motions, shared: 0 })
}

/// Motion node index -> model joint name, read from the game executable:
/// a 31-entry byte table (matrix slot -> motion node) and an s16 table (matrix slot -> entry of
/// the 87-name joint table). Returns 47 labels; unknown nodes get `node_NN`.
pub fn node_names(elf: Option<&[u8]>, version: crate::version::Version) -> Vec<String> {
    let mut names: Vec<String> = (0..47).map(|i| format!("node_{i:02}")).collect();
    names[0] = "root".into();
    for i in 40..47 {
        names[i] = format!("ik_target_{}", i - 40);
    }
    let Some(d) = elf else { return names };
    let Some(v2o) = elf_mapper(d) else { return names };
    let read_ptr_str = |va: u32| -> Option<String> {
        let o = v2o(va)?;
        let e = d.get(o..)?.iter().position(|&b| b == 0)?;
        Some(String::from_utf8_lossy(&d[o..o + e]).into_owned())
    };
    // validated by content before use
    let a = version.addrs();
    let (Some(slot), Some(s16), Some(tab)) = (v2o(a.node_slots as u32), v2o(a.node_slot_joints as u32), v2o(a.joint_names as u32)) else { return names };
    if slot + 31 > d.len() || s16 + 62 > d.len() || d[slot] != 0 || d[slot + 1] != 1 {
        return names;
    }
    for k in 0..31usize {
        let node = d[slot + k] as usize;
        if node >= 47 {
            continue;
        }
        let j = u16le(d, s16 + 2 * k) as i16;
        if j > 0 && (j as usize) < a.joint_count {
            if let Some(s) = read_ptr_str(u32le(d, tab + 4 * j as usize)) {
                if !s.is_empty() && s.is_ascii() {
                    names[node] = s;
                }
            }
        }
    }
    names
}

/// Virtual address -> file offset for an ELF32 little-endian executable.
fn elf_mapper(d: &[u8]) -> Option<impl Fn(u32) -> Option<usize> + '_> {
    if d.len() < 0x34 || &d[..4] != b"\x7fELF" {
        return None;
    }
    let phoff = u32le(d, 0x1c) as usize;
    let n = u16le(d, 0x2c) as usize;
    let segs: Vec<(u32, u32, u32)> = (0..n)
        .filter_map(|i| {
            let o = phoff + i * 32;
            (o + 32 <= d.len()).then(|| (u32le(d, o + 8), u32le(d, o + 4), u32le(d, o + 16)))
        })
        .collect();
    Some(move |va: u32| segs.iter().find(|(v, _, fs)| va >= *v && va < v + fs).map(|(v, off, _)| (va - v + off) as usize))
}

pub const FPS: f32 = 60.0;
/// The tangents' time unit: key span in frames / 30.
pub const TANGENT_FPS: f32 = 30.0;

/// Evaluate a channel at `frame` with the game's Hermite interpolation.
pub fn eval(keys: &[Key], frame: f32) -> f32 {
    let Some(first) = keys.first() else { return 0.0 };
    if frame <= first.frame as f32 {
        return first.value;
    }
    for w in keys.windows(2) {
        let (a, b) = (w[0], w[1]);
        if frame <= b.frame as f32 {
            let df = (b.frame as f32 - a.frame as f32).max(1.0);
            let t = (frame - a.frame as f32) / df;
            let dt = df / TANGENT_FPS;
            let (t2, t3) = (t * t, t * t * t);
            return (2.0 * t3 - 3.0 * t2 + 1.0) * a.value
                + (3.0 * t2 - 2.0 * t3) * b.value
                + dt * ((t3 - 2.0 * t2 + t) * a.tout + (t3 - t2) * b.tin);
        }
    }
    keys.last().map(|k| k.value).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rx channel, 10 frames, keys at 0/5/9 using codes 1, 2 and 3.
    fn record() -> Vec<u8> {
        let mut d = vec![];
        d.extend(10u32.to_le_bytes());
        d.extend([0, 0x02, 0, 0]); // node 0 rx, terminator
        d.extend([0xff, 1, 0, 0]); // u8 counts: one interior key
        d.extend([5, 0, 0, 0]); // interior frame 5
        d.extend([0b01_10_11_00, 0]); // codes 1,2,3 then pad to 2
        for h in [0x3c00u16, 0x3800, 0x4000, 0x3400, 0xb400, 0x4200] {
            d.extend(h.to_le_bytes()); // 1.0 | t=0.5 v=2.0 | in=0.25 out=-0.25 v=3.0
        }
        d
    }

    #[test]
    fn parses_record() {
        let d = record();
        let (m, end) = parse_record(&d, 0).unwrap();
        assert_eq!(end, (d.len() + 3) & !3);
        assert_eq!(m.frames, 10);
        let c = &m.channels[0];
        assert_eq!((c.node, c.kind, c.keys.len()), (0, "rz", 3));
        let k: Vec<_> = c.keys.iter().map(|k| (k.frame, k.value, k.tin, k.tout)).collect();
        assert_eq!(k, vec![(0, 1.0, 0.0, 0.0), (5, 2.0, 0.5, 0.5), (9, 3.0, 0.25, -0.25)]);
    }

    #[test]
    fn hermite_hits_keys_and_uses_second_tangents() {
        let (m, _) = parse_record(&record(), 0).unwrap();
        let keys = &m.channels[0].keys;
        assert_eq!(eval(keys, 0.0), 1.0);
        assert_eq!(eval(keys, 5.0), 2.0);
        assert_eq!(eval(keys, 9.0), 3.0);
        // midpoint of 0..5: (v0+v1)/2 + dt*(out0 - in1)/8 with dt = 5/30
        let want = 1.5 + (5.0 / 30.0) * (0.0 - 0.5) / 8.0;
        assert!((eval(keys, 2.5) - want).abs() < 1e-6);
    }

    #[test]
    fn empty_frame_list_still_takes_four_bytes() {
        let mut d = vec![];
        d.extend(2u32.to_le_bytes());
        d.extend([0, 0x10, 0, 0]); // node 0 tx
        d.extend([0xff, 0, 0, 0]); // no interior keys
        d.extend([0, 0, 0, 0]); // empty frame list placeholder
        d.extend([0b01_01_0000, 0]);
        d.extend(0x3c00u16.to_le_bytes());
        d.extend(0x4000u16.to_le_bytes());
        let (m, end) = parse_record(&d, 0).unwrap();
        assert_eq!(end, (d.len() + 3) & !3);
        assert_eq!(m.channels[0].keys[1].value, 2.0);
    }
}

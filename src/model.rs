//! VF4 PS2 model formats.
//!
//! * `LNK0` - link container: GMB1 geometry + STR1 (object names) + MTX1
//!   (named inverse-bind matrices, row-vector layout) + misc sections.
//! * `GMB1` / `EMB1` - geometry banks: a list of objects. Each object has a
//!   small command stream (VIF/GS-like) followed by separate vertex streams.
//!
//! Object header: u32 offsets {cmd, pos, nrm, uv, col} relative to object start,
//! then a bounding sphere / box. Command stream ops (u16 op, u16 arg):
//!   0x01 begin, 0xff end, 0x00 batch marker
//!   0x0e N  skin weight table: N * 4 x {u32 bone, f32 weight}
//!   0x0c R  set GS register R (8-byte payload)
//!   0x0b T  select texture T
//!   0x02/03/04/05 N  next batch uses N positions / normals / uvs / colours
//!   0x0d N  N primitives follow: {u16 kind, u16 count, 8 bytes, indices (u8|u16, pad 4)}
//!           Word indices: kinds 6/7/8/9 = flat / Gouraud / flat textured / Gouraud textured
//!           polygon outlines. Byte indices: kinds 6/8 are strips, 7/9 are fans.
//! Streams: pos float4 (w = 0xFFFF<<16 | weight-set), nrm float4|float3,
//!          uv float4 (STQ)|float2, colour RGBA8 (0x80 = 1.0).

use crate::util::*;
use anyhow::{Result, bail};

#[derive(Clone, Default)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub nrm: Option<[f32; 3]>,
    pub uv: Option<[f32; 2]>,
    pub col: Option<[u8; 4]>,
    pub wset: Option<u16>,
}

#[derive(Clone)]
pub struct Prim {
    pub texture: Option<u32>,
    /// texture alpha is transparency (GS ALPHA_1 = 0x44 while drawing)
    pub blend: bool,
    /// GS ALPHA_1 = 0x48 (Cs*As + Cd): additive, weighted by texture alpha. Stages use it for lamp
    /// halos and light reflections on water; fighters for gloss passes (ignored there).
    pub additive: bool,
    /// clamp (true) or repeat (false) for s and t
    pub clamp: (bool, bool),
    /// GS REGION_CLAMP texel range for u and v (UVs are clamped into it on export)
    pub region: [Option<(u16, u16)>; 2],
    pub tris: Vec<[u32; 3]>,
}

#[derive(Clone)]
pub struct Object {
    pub name: String,
    pub verts: Vec<Vertex>,
    pub prims: Vec<Prim>,
    /// each set: up to 4 (bone index into MTX1, weight)
    pub weight_sets: Vec<[(u32, f32); 4]>,
    /// the object header's +0x50: a stage object's display group (`put_normal_object` 0x292680 draws one group by the
    /// display record's +0x28; `disp_stage` 0x291420 picks the groups per stage)
    pub group: Option<u32>,
    /// the object header's +0x44: its display flags (0x80_0000 the alpha list, 0x8 mirror-mapped: VU1's
    /// `El3D_list_mirmap_vert_set_command_make` 0x39fe10 path)
    pub flags: u32,
}

pub struct Joint {
    pub name: String,
    /// inverse bind matrix, 16 floats; identical memory layout to glTF column-major
    pub inv_bind: [f32; 16],
}

#[derive(Default)]
pub struct Model {
    pub objects: Vec<Object>,
    pub joints: Vec<Joint>,
    /// rigid mesh groups parented to a joint (vertices in that joint's space), e.g. hand shapes
    pub attachments: Vec<Attachment>,
    /// static scenery (stages): additive passes are exported as additive materials
    pub scenery: bool,
}

/// A named group of meshes riding on a joint. `visible: false` exports it with scale 0
/// (animations switch groups on and off by scale).
pub struct Attachment {
    pub joint: String,
    pub group: String,
    pub visible: bool,
    pub objects: Vec<Object>,
}

impl Model {
    pub fn tri_count(&self) -> usize {
        self.objects.iter().flat_map(|o| &o.prims).map(|p| p.tris.len()).sum()
    }
    pub fn vert_count(&self) -> usize {
        self.objects.iter().map(|o| o.verts.len()).sum()
    }
    pub fn textures_used(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.objects.iter().flat_map(|o| &o.prims).filter_map(|p| p.texture).collect();
        v.sort();
        v.dedup();
        v
    }
}

/// Parse LNK0, GMB1 or EMB1 data.
pub fn parse(d: &[u8]) -> Result<Model> {
    if d.len() < 16 {
        bail!("too small");
    }
    match &d[0..4] {
        b"LNK0" => parse_lnk(d).map(|mut m| {
            place_local_objects(&mut m);
            m
        }),
        b"GMB1" | b"EMB1" => Ok(Model { objects: parse_geom(d, None)?, ..Default::default() }),
        _ => bail!("not a model"),
    }
}

/// Rigid objects named after a joint (e.g. a fighter's `k_te_l` hand) may store their vertices in
/// that joint's local space; the game draws them with the joint matrix. Move such vertices to the
/// bind pose (world) so they skin like every other vertex. Only applied when the geometry sits
/// near the origin while its joint is far from it, so world-space objects are left alone.
fn place_local_objects(m: &mut Model) {
    for o in &mut m.objects {
        if !o.weight_sets.is_empty() || o.verts.is_empty() {
            continue;
        }
        let Some(j) = m.joints.iter().find(|j| j.name == o.name) else { continue };
        let Some(bind) = invert4(&j.inv_bind) else { continue };
        let jpos = [bind[12], bind[13], bind[14]];
        let n = o.verts.len() as f32;
        let c = o.verts.iter().fold([0f32; 3], |a, v| [a[0] + v.pos[0] / n, a[1] + v.pos[1] / n, a[2] + v.pos[2] / n]);
        let dist = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        let (to_origin, to_joint) = (dist(c, [0.0; 3]), dist(c, jpos));
        if !(to_origin < 0.35 && to_joint > 0.5) {
            continue;
        }
        for v in &mut o.verts {
            let p = v.pos;
            v.pos = [0, 1, 2].map(|r| bind[r] * p[0] + bind[4 + r] * p[1] + bind[8 + r] * p[2] + bind[12 + r]);
            if let Some(nm) = v.nrm {
                v.nrm = Some([0, 1, 2].map(|r| bind[r] * nm[0] + bind[4 + r] * nm[1] + bind[8 + r] * nm[2]));
            }
        }
    }
}

/// General 4x4 inverse (column-major).
fn invert4(m: &[f32; 16]) -> Option<[f32; 16]> {
    let a: Vec<f64> = m.iter().map(|&x| x as f64).collect();
    let mut inv = [0f64; 16];
    let idx = |c: usize, r: usize| c * 4 + r;
    let mut aug = [[0f64; 8]; 4];
    for r in 0..4 {
        for c in 0..4 {
            aug[r][c] = a[idx(c, r)];
        }
        aug[r][4 + r] = 1.0;
    }
    for col in 0..4 {
        let piv = (col..4).max_by(|&x, &y| aug[x][col].abs().total_cmp(&aug[y][col].abs()))?;
        if aug[piv][col].abs() < 1e-12 {
            return None;
        }
        aug.swap(col, piv);
        let d = aug[col][col];
        for k in 0..8 {
            aug[col][k] /= d;
        }
        for r in 0..4 {
            if r != col {
                let f = aug[r][col];
                for k in 0..8 {
                    aug[r][k] -= f * aug[col][k];
                }
            }
        }
    }
    for r in 0..4 {
        for c in 0..4 {
            inv[idx(c, r)] = aug[r][4 + c];
        }
    }
    Some(inv.map(|x| x as f32))
}

fn parse_lnk(d: &[u8]) -> Result<Model> {
    // Header holds offsets to tagged sections; locate them by tag.
    let mut gmb = None;
    let mut strs = None;
    let mut mtx = None;
    for i in 1..32 {
        let o = u32le(d, i * 4) as usize;
        if o == 0 || o + 8 > d.len() || o % 4 != 0 {
            continue;
        }
        match &d[o..o + 4] {
            b"GMB1" | b"EMB1" => gmb = gmb.or(Some(o)),
            b"STR1" => strs = strs.or(Some(o)),
            b"MTX1" => mtx = mtx.or(Some(o)),
            _ => {}
        }
        if 16 + i * 4 >= 0x50 {
            break;
        }
    }
    let Some(g) = gmb else { bail!("LNK0 without geometry") };
    let names = strs.map(|s| read_str_table(d, s)).transpose()?.unwrap_or_default();
    let joints = match mtx {
        Some(m) => read_mtx(d, m)?,
        None => vec![],
    };
    let objects = parse_geom(&d[g..], Some(&names))?;
    Ok(Model { objects, joints, ..Default::default() })
}

fn read_str_table(d: &[u8], s: usize) -> Result<Vec<String>> {
    let n = try_u32(d, s + 4)? as usize;
    if n > 10000 {
        bail!("bad STR1 count");
    }
    (0..n)
        .map(|i| {
            let o = s + try_u32(d, s + 8 + i * 4)? as usize;
            if o >= d.len() {
                bail!("STR1 offset out of range");
            }
            Ok(cstr(d, o))
        })
        .collect()
}

fn read_mtx(d: &[u8], m: usize) -> Result<Vec<Joint>> {
    let n = try_u32(d, m + 4)? as usize;
    if n > 4096 {
        bail!("bad MTX1 count");
    }
    let base = m + 8 + n * 4;
    if base + n * 64 > d.len() {
        bail!("MTX1 truncated");
    }
    (0..n)
        .map(|i| {
            let no = m + try_u32(d, m + 8 + i * 4)? as usize;
            let mut inv_bind = [0f32; 16];
            for (k, v) in inv_bind.iter_mut().enumerate() {
                *v = f32le(d, base + i * 64 + k * 4);
            }
            Ok(Joint { name: if no < d.len() { cstr(d, no) } else { format!("joint_{i}") }, inv_bind })
        })
        .collect()
}

fn parse_geom(m: &[u8], names: Option<&[String]>) -> Result<Vec<Object>> {
    let total = (u32le(m, 4) as usize).min(m.len());
    let n = u32le(m, 8) as usize;
    if n > 100_000 || 12 + n * 4 > m.len() {
        bail!("bad object count {n}");
    }
    let offs: Vec<usize> = (0..n).map(|i| u32le(m, 12 + i * 4) as usize).collect();
    let mut sorted: Vec<usize> = offs.iter().copied().filter(|&o| o != 0).collect();
    sorted.sort();
    let mut out = Vec::new();
    for (i, &s) in offs.iter().enumerate() {
        if s == 0 || s + 0x54 > m.len() {
            continue;
        }
        let end = sorted.iter().copied().find(|&o| o > s).unwrap_or(total.max(s));
        let name = names
            .and_then(|nm| nm.get(i).cloned())
            .unwrap_or_else(|| format!("obj_{i:03}"));
        match parse_object(m, s, end.min(m.len()), name.clone()) {
            Ok(o) => out.push(o),
            Err(e) => eprintln!("  warn: object {i} ({name}): {e}"),
        }
    }
    Ok(out)
}

struct Batch {
    counts: [u32; 4], // pos, nrm, uv, col
    texture: Option<u32>,
    /// GS ALPHA_1 = 0x44 ((Cs-Cd)*As+Cd) was in effect: texture alpha is transparency.
    /// Other states (0x48/0x58 additive passes) use alpha as a gloss factor.
    blend: bool,
    additive: bool,
    /// texture addressing (clamp s, clamp t) from GS CLAMP_1
    clamp: (bool, bool),
    region: [Option<(u16, u16)>; 2],
    prims: Vec<(bool, Vec<u32>)>, // (is_strip, indices)
}

fn parse_polygons(m: &[u8], mut p: usize, end: usize, n: usize, nv: u32, wide: bool) -> Option<(usize, Vec<(bool, Vec<u32>)>)> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        if p + 12 > end {
            return None;
        }
        let kind = u16le(m, p);
        let c = u16le(m, p + 2) as usize;
        if !(6..=9).contains(&kind) || c == 0 {
            return None;
        }
        let ib = if wide { 2 } else { 1 };
        let data = p + 12;
        if data + c * ib > end {
            return None;
        }
        let mut idx = Vec::with_capacity(c);
        for k in 0..c {
            let v = if wide { u16le(m, data + k * 2) as u32 } else { m[data + k] as u32 };
            if v >= nv {
                return None;
            }
            idx.push(v);
        }
        out.push((!wide && (kind == 6 || kind == 8), idx));
        p = data + ((c * ib + 3) & !3);
    }
    Some((p, out))
}

/// Non-degenerate triangles in the selected topology.
fn real_tris(prims: &[(bool, Vec<u32>)]) -> usize {
    let ok = |a: u32, b: u32, c: u32| a != b && b != c && a != c;
    prims
        .iter()
        .map(|(strip, idx)| {
            if *strip {
                (0..idx.len().saturating_sub(2)).filter(|&t| ok(idx[t], idx[t + 1], idx[t + 2])).count()
            } else {
                (1..idx.len().saturating_sub(1)).filter(|&t| ok(idx[0], idx[t], idx[t + 1])).count()
            }
        })
        .sum()
}

fn parse_object(m: &[u8], s: usize, end: usize, name: String) -> Result<Object> {
    let h: Vec<usize> = (0..5).map(|k| u32le(m, s + k * 4) as usize).collect();
    let cmd_end = s + h[1];
    if cmd_end > end || h[0] > h[1] {
        bail!("bad object header");
    }
    let mut p = s + h[0];
    let mut weight_sets = Vec::new();
    let mut cur = [0u32; 4];
    let mut tex = None;
    let mut alpha_reg: Option<u32> = None;
    let mut clamp = (false, false);
    let mut region: [Option<(u16, u16)>; 2] = [None, None];
    let mut batches: Vec<Batch> = Vec::new();
    while p + 4 <= cmd_end {
        let op = u16le(m, p);
        let arg = u16le(m, p + 2) as usize;
        p += 4;
        match op {
            0x0e => {
                if p + arg * 32 > cmd_end {
                    bail!("weight table overflow");
                }
                for k in 0..arg {
                    let mut set = [(0u32, 0f32); 4];
                    for (j, e) in set.iter_mut().enumerate() {
                        let o = p + k * 32 + j * 8;
                        let b = u32le(m, o);
                        let w = f32le(m, o + 4);
                        *e = if b == 0xffff_ffff { (0, 0.0) } else { (b, w) };
                    }
                    weight_sets.push(set);
                }
                p += arg * 32;
            }
            0x0c => {
                if arg == 0x42 && p + 8 <= cmd_end {
                    alpha_reg = Some(u32le(m, p) & 0xff);
                }
                if arg == 0x08 && p + 8 <= cmd_end {
                    // GS CLAMP_1: WMS bits 0-1, WMT bits 2-3 (0 repeat, 1 clamp, 2 region clamp, 3 region repeat)
                    let v = u64::from(u32le(m, p)) | u64::from(u32le(m, p + 4)) << 32;
                    clamp = (matches!(v & 3, 1 | 2), matches!((v >> 2) & 3, 1 | 2));
                    let f = |sh: u32| ((v >> sh) & 0x3ff) as u16;
                    // REGION_CLAMP box {min_u, max_u, min_v, max_v} (texels), per axis when mode = 2
                    region = [
                        if v & 3 == 2 { Some((f(4), f(14))) } else { None },
                        if (v >> 2) & 3 == 2 { Some((f(24), f(34))) } else { None },
                    ];
                }
                p += 8
            }
            0x0b => {
                tex = Some(arg as u32);
            }
            0x02..=0x05 => cur[op as usize - 2] = arg as u32,
            0x0d => {
                let nv = *cur.iter().max().unwrap();
                // Index width (u8 or u16) is not flagged. Small u16 indices also read as valid u8
                // ones (`0,1,2,3` -> `0,0,1,0`), which only yields degenerate triangles, so when
                // both widths parse keep the one that produces more real triangles.
                let narrow = parse_polygons(m, p, cmd_end, arg, nv, false);
                let wide = parse_polygons(m, p, cmd_end, arg, nv, true);
                let r = match (narrow, wide) {
                    (Some(a), Some(b)) => Some(if real_tris(&b.1) > real_tris(&a.1) { b } else { a }),
                    (a, b) => a.or(b),
                };
                let Some((np, prims)) = r else { bail!("unparseable primitive block at {p:#x}") };
                p = np;
                batches.push(Batch { counts: cur, texture: tex, blend: alpha_reg == Some(0x44), additive: alpha_reg == Some(0x48), clamp, region, prims });
                cur = [0; 4];
            }
            0x00 | 0x01 | 0x0a | 0x0f | 0x10 | 0x11 | 0xff => {}
            _ => bail!("unknown op {op:#x} at {:#x}", p - 4),
        }
    }

    // Element sizes from stream extents.
    let tot = |k: usize| batches.iter().map(|b| b.counts[k] as usize).sum::<usize>();
    let span = |a: usize, b: usize| if b > a { b - a } else { 0 };
    let streams = [s + h[1], s + h[2], s + h[3], s + h[4]];
    let sizes = [span(h[1], h[2]), span(h[2], h[3]), span(h[3], h[4]), span(s + h[4], end)];
    let esz = |k: usize, opts: &[usize]| -> usize {
        let t = tot(k);
        if t == 0 {
            return 0;
        }
        let e = sizes[k] / t;
        *opts.iter().find(|&&o| o <= e).unwrap_or(&0)
    };
    let pos_sz = 16;
    let nrm_sz = esz(1, &[16, 12]);
    let uv_sz = esz(2, &[16, 8]);
    let col_sz = esz(3, &[4]);
    if tot(0) * 16 > sizes[0] {
        bail!("position stream too small");
    }

    let mut verts = Vec::new();
    let mut prims: Vec<Prim> = Vec::new();
    let mut cursor = [0usize; 4];
    for b in &batches {
        let base = verts.len() as u32;
        let nv = *b.counts.iter().max().unwrap() as usize;
        for i in 0..nv {
            let mut v = Vertex::default();
            if (i as u32) < b.counts[0] {
                let o = streams[0] + (cursor[0] + i) * pos_sz;
                v.pos = [f32le(m, o), f32le(m, o + 4), f32le(m, o + 8)];
                let w = u32le(m, o + 12);
                // (the high half numbers a seam's vertices, which another object shares)
                if w & 0xffff != 0xffff {
                    v.wset = Some((w & 0xffff) as u16);
                }
            }
            if nrm_sz > 0 && (i as u32) < b.counts[1] {
                let o = streams[1] + (cursor[1] + i) * nrm_sz;
                v.nrm = Some([f32le(m, o), f32le(m, o + 4), f32le(m, o + 8)]);
            }
            if uv_sz > 0 && (i as u32) < b.counts[2] {
                let o = streams[2] + (cursor[2] + i) * uv_sz;
                let (sx, tx) = (f32le(m, o), f32le(m, o + 4));
                let q = if uv_sz == 16 { f32le(m, o + 8) } else { 1.0 };
                let q = if q.abs() > 1e-6 { q } else { 1.0 };
                v.uv = Some([sx / q, tx / q]);
            }
            if col_sz > 0 && (i as u32) < b.counts[3] {
                let o = streams[3] + (cursor[3] + i) * col_sz;
                if o + 4 <= m.len() {
                    v.col = Some([m[o], m[o + 1], m[o + 2], m[o + 3]]);
                }
            }
            if !v.pos.iter().all(|f| f.is_finite()) {
                v.pos = [0.0; 3];
            }
            verts.push(v);
        }
        for k in 0..4 {
            cursor[k] += b.counts[k] as usize;
        }
        let prim = match prims.last_mut() {
            Some(p) if p.texture == b.texture && p.blend == b.blend && p.additive == b.additive && p.clamp == b.clamp && p.region == b.region => p,
            _ => {
                prims.push(Prim { texture: b.texture, blend: b.blend, additive: b.additive, clamp: b.clamp, region: b.region, tris: vec![] });
                prims.last_mut().unwrap()
            }
        };
        // Evolution put_dc_poly (0x1e5500) dispatches kinds 6..9 to the
        // flat/Gouraud, untextured/textured polygon readers. All four call
        // El3D_dc_pnt3/4; El3D_draw_prim_any (0x399034) emits GS primitive 5
        // (triangle fan). The byte-indexed GL path uses strips for kinds 6/8.
        for (strip, idx) in &b.prims {
            let mut push = |a: u32, b2: u32, c: u32| {
                if a != b2 && b2 != c && a != c {
                    prim.tris.push([base + a, base + b2, base + c]);
                }
            };
            if *strip {
                for t in 0..idx.len().saturating_sub(2) {
                    let (a, b, c) = (idx[t], idx[t + 1], idx[t + 2]);
                    if t & 1 == 1 { push(b, a, c) } else { push(a, b, c) }
                }
            } else {
                for t in 1..idx.len().saturating_sub(1) {
                    push(idx[0], idx[t], idx[t + 1]);
                }
            }
        }
    }
    // Drop out-of-range weight indices.
    for v in &mut verts {
        if let Some(w) = v.wset {
            if w as usize >= weight_sets.len() {
                v.wset = None;
            }
        }
    }
    prims.retain(|p| !p.tris.is_empty());
    Ok(Object { name, verts, prims, weight_sets, group: Some(u32le(m, s + 0x50)), flags: u32le(m, s + 0x44) })
}

#[cfg(test)]
mod index_width_tests {
    use super::*;

    #[test]
    fn u16_quad_is_not_misread_as_u8() {
        // one fan of 4 u16 indices (0,1,2,3) followed by an 0xff op, as in Harbor's sky3 band
        let mut m = vec![9u8, 0, 4, 0, 0, 8, 0xce, 4, 0xff, 0, 0, 0];
        m.extend_from_slice(&[0, 0, 1, 0, 2, 0, 3, 0, 0xff, 0, 0, 0]);
        let narrow = parse_polygons(&m, 0, m.len(), 1, 4, false).unwrap();
        let wide = parse_polygons(&m, 0, m.len(), 1, 4, true).unwrap();
        assert_eq!(real_tris(&narrow.1), 0);
        assert_eq!(real_tris(&wide.1), 2);
        assert_eq!(wide.1[0], (false, vec![0, 1, 2, 3]));
    }

    #[test]
    fn both_geometry_formats_cover_a_quad_without_overlap() {
        for kind in 6u16..=9 {
            for wide in [false, true] {
                let mut m = vec![0u8; 0x60];
                m.extend_from_slice(&[2, 0, 4, 0, 13, 0, 1, 0]);
                m.extend_from_slice(&kind.to_le_bytes());
                m.extend_from_slice(&[4, 0]);
                m.extend_from_slice(&[0; 8]);
                if wide { m.extend_from_slice(&[0, 0, 1, 0, 2, 0, 3, 0]); }
                else { m.extend_from_slice(&[0, 1, 2, 3]); }
                m.extend_from_slice(&[255, 0, 0, 0]);
                let pos = m.len();
                let strip = !wide && (kind == 6 || kind == 8);
                let mut verts = [[0f32, 0., 0., 1.], [2., 0., 0., 1.], [2., 1., 0., 1.], [0., 1., 0., 1.]];
                if strip { verts.swap(2, 3); }
                for v in verts {
                    for x in v { m.extend_from_slice(&x.to_le_bytes()); }
                }
                for (k, off) in [0x60, pos, m.len(), m.len(), m.len()].into_iter().enumerate() {
                    m[k * 4..k * 4 + 4].copy_from_slice(&(off as u32).to_le_bytes());
                }
                let object = parse_object(&m, 0, m.len(), "quad".into()).unwrap();
                let expected = if strip { [[0, 1, 2], [2, 1, 3]] } else { [[0, 1, 2], [0, 2, 3]] };
                assert_eq!(object.prims[0].tris, expected, "kind {kind}, wide {wide}");
                let area: f32 = object.prims[0].tris.iter().map(|t| {
                    let [a, b, c] = t.map(|i| object.verts[i as usize].pos);
                    let twice_area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                    assert!(twice_area > 0., "reversed triangle: kind {kind}, wide {wide}");
                    twice_area * 0.5
                }).sum();
                assert_eq!(area, 2.);
            }
        }
    }
}

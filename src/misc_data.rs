//! Miscellaneous non-character data files of Virtua Fighter 4 (PS2):
//!
//! - `ST_*_COL.BIN`   stage collision (floor, ring edge, walls, fences, outer bounds) -> JSON + GLB
//! - `STAGE/EF_*_DAT.BIN` "FLK" stage effect data (APS placement points, STB spot/caustic
//!   textures, TTB texture animations, raw images) -> JSON + PNG
//! - `*.GID`          "GID1" object group name lists -> JSON
//! - `*.DEF`          Shift-JIS text definition files (STAGE_LIGHT, ROB_OPTION) -> UTF-8 + JSON;
//!                    binary EUC-JP character tables (all other DEF files) -> UTF-8 + JSON
//! - `MEDIA_CD0/MC_*` pre-made memory-card files (Kumite action, PL/AI data, replays) -> JSON +
//!                    title bitmap PNG, decoded pad input streams
//! - `MOV_SEL.BIN`, `SEF_HOROGRAPH.BIN`: sequences of 256x256 Dreamcast-style VQ frames -> PNG
//! - `EF_SNOW.BIN` / `EF_SNOW.PVR`: Dreamcast PVR texture (GBIX/PVRT) -> PNG
//!
//! Format notes are in NOTES.md next to this file. Every parser here was run over every file of its
//! type on the disc (see the `real_files` test).

#![allow(dead_code)]

use crate::texture::Image;
use crate::util::*;
use anyhow::{Result, bail};
use serde_json::{Value, json};

// =====================================================================================
// Shared helpers
// =====================================================================================

fn rd_u32(d: &[u8], o: usize) -> Result<u32> {
    if o + 4 > d.len() {
        bail!("read past end at {o:#x} (len {:#x})", d.len());
    }
    Ok(u32le(d, o))
}

fn rd_f32(d: &[u8], o: usize) -> Result<f32> {
    Ok(f32::from_bits(rd_u32(d, o)?))
}

/// Round to 6 significant decimals for compact JSON.
fn r6(v: f32) -> f64 {
    let f = v as f64;
    if !f.is_finite() {
        return 0.0;
    }
    (f * 1e6).round() / 1e6
}

fn euc(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    let (s, _, _) = encoding_rs::EUC_JP.decode(&b[..end]);
    s.into_owned()
}

fn sjis(b: &[u8]) -> String {
    let (s, _, _) = encoding_rs::SHIFT_JIS.decode(b);
    s.into_owned()
}


// =====================================================================================
// 1. Stage collision  ST_*_COL.BIN
// =====================================================================================

#[derive(Debug, Clone)]
pub struct ColFace {
    /// u32 at +0x00 of the record: 0 for most faces, 1 marks the low fence ring in some stages.
    pub group: u32,
    /// u32 at +0x04: surface class bits (see `col_category`).
    pub flags: u32,
    /// Two 16-bit angles at +0x0c (0x10000 = 360 degrees): pitch (0 = floor facing up,
    /// 0x4000 = vertical wall, 0x8000 = ceiling) and yaw of the normal.
    pub pitch: u16,
    pub yaw: u16,
    /// Plane: normal (unit, pointing into the play area) and distance, n . p = d.
    pub normal: [f32; 3],
    pub d: f32,
    /// Vertex indices (3 or 4, polygon order).
    pub verts: Vec<usize>,
    /// Index into `Col::fences` for breakable wall faces.
    pub fence: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ColFence {
    /// u32 id field (segment index << 8).
    pub id: u32,
    /// Faces belonging to this breakable segment (two in all retail stages).
    pub faces: Vec<usize>,
    /// Segment centre (world units).
    pub center: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct Col {
    pub verts: Vec<[f32; 3]>,
    pub faces: Vec<ColFace>,
    pub fences: Vec<ColFence>,
    /// Uniform XZ grid used for broad-phase lookup.
    pub grid_min: [f32; 2],
    pub grid_inv_cell: f32,
    pub grid_nx: u32,
    pub grid_nz: u32,
    /// Face indices per cell, row-major (z outer, x inner is a guess; see NOTES).
    pub cells: Vec<Vec<usize>>,
    /// Raw u32 header words 0x00..0x4c.
    pub header: Vec<u32>,
    /// Older layout (ST_TEST0): vertex table at 0x64 and a 4-float grid descriptor.
    pub old_layout: bool,
}

const COL_FACE_SIZE: usize = 0x3c;

/// Surface category derived from the flag bits.
pub fn col_category(f: &ColFace) -> &'static str {
    let fl = f.flags & 0xffff;
    if fl & 0x100 != 0 {
        if f.normal[1] > 0.5 { "floor" } else { "ring_edge" }
    } else if fl & 0x200 != 0 {
        if fl & 0x1000 != 0 {
            "wall"
        } else if fl & 0x001 != 0 {
            "fence_breakable"
        } else {
            "fence"
        }
    } else if fl & 0x400 != 0 {
        "bounds"
    } else {
        "other"
    }
}

pub fn parse_col(d: &[u8]) -> Result<Col> {
    if d.len() < 0x60 || rd_u32(d, 4)? != 0x3f2 {
        bail!("not a VF4 COL file (magic 0x3f2 at +4 missing)");
    }
    let header: Vec<u32> = (0..0x13).map(|i| u32le(d, i * 4)).collect();
    let vo = header[2] as usize;
    let fo = header[3] as usize;
    let go = header[4] as usize;
    let co = header[5] as usize;
    let xo = header[6] as usize;
    let nv = header[11] as usize;
    let nf = header[12] as usize;
    if vo + nv * 12 != fo {
        bail!("vertex table {vo:#x}+{nv}*12 does not end at face table {fo:#x}");
    }
    if fo + nf * COL_FACE_SIZE > d.len() {
        bail!("face table out of range");
    }
    let old_layout = vo == 0x64;
    let (grid_min, grid_inv_cell, grid_nx, grid_nz, ncell) = if old_layout {
        // {f32 minx, f32 ?, f32 minz, f32 inv_cell, u16 nx, u16 nz, u16 ?, u16 ?}
        let (nx, nz) = (u16le(d, go + 16) as u32, u16le(d, go + 18) as u32);
        ([rd_f32(d, go)?, rd_f32(d, go + 8)?], rd_f32(d, go + 12)?, nx, nz, (nx * nz) as usize)
    } else {
        // {f32 minx, f32 minz, f32 inv_cell, u16 nx, u16 nz, u32 ncells}
        (
            [rd_f32(d, go)?, rd_f32(d, go + 4)?],
            rd_f32(d, go + 8)?,
            u16le(d, go + 12) as u32,
            u16le(d, go + 14) as u32,
            rd_u32(d, go + 16)? as usize,
        )
    };
    if ncell != (grid_nx * grid_nz) as usize || ncell != header[13] as usize {
        bail!("grid cell count mismatch");
    }
    let verts: Vec<[f32; 3]> = (0..nv)
        .map(|i| [f32le(d, vo + i * 12), f32le(d, vo + i * 12 + 4), f32le(d, vo + i * 12 + 8)])
        .collect();
    let vidx = |p: u32| -> Result<usize> {
        let p = p as usize;
        if p < vo || p >= fo || (p - vo) % 12 != 0 {
            bail!("bad vertex pointer {p:#x}");
        }
        Ok((p - vo) / 12)
    };
    let fidx = |p: u32| -> Result<usize> {
        let p = p as usize;
        if p < fo || p >= fo + nf * COL_FACE_SIZE || (p - fo) % COL_FACE_SIZE != 0 {
            bail!("bad face pointer {p:#x}");
        }
        Ok((p - fo) / COL_FACE_SIZE)
    };

    let mut faces = Vec::with_capacity(nf);
    let mut fence_ptrs: Vec<u32> = vec![];
    let mut face_fence_ptr = vec![];
    for i in 0..nf {
        let o = fo + i * COL_FACE_SIZE;
        let n = (u32le(d, o + 8) >> 16) as usize;
        if !(3..=4).contains(&n) {
            bail!("face {i}: vertex count {n}");
        }
        let mut vs = vec![];
        for k in 0..n {
            vs.push(vidx(u32le(d, o + 0x28 + k * 4))?);
        }
        if vidx(u32le(d, o + 0x28 + n * 4))? != vs[0] {
            bail!("face {i}: polygon not closed");
        }
        let fp = u32le(d, o + 0x10);
        if fp != 0 && !fence_ptrs.contains(&fp) {
            fence_ptrs.push(fp);
        }
        face_fence_ptr.push(fp);
        faces.push(ColFace {
            group: u32le(d, o),
            flags: u32le(d, o + 4),
            pitch: u16le(d, o + 0xc),
            yaw: u16le(d, o + 0xe),
            normal: [f32le(d, o + 0x18), f32le(d, o + 0x1c), f32le(d, o + 0x20)],
            d: f32le(d, o + 0x24),
            verts: vs,
            fence: None,
        });
    }

    // Breakable fence segments. Header word 6 points at a pointer to a 0-terminated list of
    // segment records R = {u32 id (index << 8), u32 face_list, f32 x, y, z}; face_list is a
    // 0-terminated list of face pointers. Faces of a segment point back at R (face +0x10).
    let mut fences = vec![];
    if xo != 0 {
        let list = rd_u32(d, xo)? as usize;
        let mut k = 0;
        loop {
            let p = rd_u32(d, list + k * 4)?;
            if p == 0 {
                break;
            }
            let r = p as usize;
            let mut fl = rd_u32(d, r + 4)? as usize;
            let mut fs = vec![];
            loop {
                let f = rd_u32(d, fl)?;
                if f == 0 {
                    break;
                }
                fs.push(fidx(f)?);
                fl += 4;
                if fs.len() > nf {
                    bail!("fence {k}: runaway face list");
                }
            }
            fences.push((
                p,
                ColFence { id: rd_u32(d, r)?, faces: fs, center: [rd_f32(d, r + 8)?, rd_f32(d, r + 12)?, rd_f32(d, r + 16)?] },
            ));
            k += 1;
            if k > nf {
                bail!("runaway fence list");
            }
        }
        if fences.len() != header[14] as usize {
            bail!("fence count {} != header {}", fences.len(), header[14]);
        }
    }
    for (i, fp) in face_fence_ptr.iter().enumerate() {
        if *fp != 0 {
            match fences.iter().position(|(p, _)| p == fp) {
                Some(j) => faces[i].fence = Some(j),
                None => bail!("face {i}: fence pointer {fp:#x} not in fence list"),
            }
        }
    }
    let fences: Vec<ColFence> = fences.into_iter().map(|(_, f)| f).collect();

    // Grid: ncell pointers to 0-terminated face pointer lists.
    let mut cells = Vec::with_capacity(ncell);
    for c in 0..ncell {
        let mut p = rd_u32(d, co + c * 4)? as usize;
        let mut v = vec![];
        loop {
            let f = rd_u32(d, p)?;
            if f == 0 {
                break;
            }
            v.push(fidx(f)?);
            p += 4;
            if v.len() > nf {
                bail!("cell {c}: runaway list");
            }
        }
        cells.push(v);
    }
    Ok(Col { verts, faces, fences, grid_min, grid_inv_cell, grid_nx, grid_nz, cells, header, old_layout })
}

pub fn col_to_json(c: &Col, name: &str) -> Value {
    let faces: Vec<Value> = c
        .faces
        .iter()
        .enumerate()
        .map(|(i, f)| {
            json!({
                "index": i,
                "category": col_category(f),
                "flags": format!("{:#x}", f.flags),
                "group": f.group,
                "pitch_deg": r6(f.pitch as f32 * 360.0 / 65536.0),
                "yaw_deg": r6(f.yaw as f32 * 360.0 / 65536.0),
                "normal": f.normal.iter().map(|v| r6(*v)).collect::<Vec<_>>(),
                "d": r6(f.d),
                "verts": f.verts,
                "fence": f.fence,
            })
        })
        .collect();
    let mut counts = serde_json::Map::new();
    for f in &c.faces {
        let e = counts.entry(col_category(f).to_string()).or_insert(json!(0));
        *e = json!(e.as_u64().unwrap_or(0) + 1);
    }
    let floor = c.faces.iter().find(|f| col_category(f) == "floor").map(|f| r6(f.d));
    json!({
        "name": name,
        "format": "VF4 stage collision (magic 0x3f2)",
        "coordinate_system": "same as stage models: Y up, world units, no transform needed",
        "floor_height": floor,
        "old_layout": c.old_layout,
        "header": c.header.iter().map(|v| format!("{v:#x}")).collect::<Vec<_>>(),
        "counts": {"vertices": c.verts.len(), "faces": c.faces.len(), "fences": c.fences.len(), "by_category": counts},
        "grid": {"min_xz": [r6(c.grid_min[0]), r6(c.grid_min[1])], "cell_size": r6(1.0 / c.grid_inv_cell),
                 "nx": c.grid_nx, "nz": c.grid_nz, "cells": c.cells},
        "vertices": c.verts.iter().map(|v| [r6(v[0]), r6(v[1]), r6(v[2])]).collect::<Vec<_>>(),
        "faces": faces,
        "fences": c.fences.iter().map(|f| json!({"id": f.id, "faces": f.faces,
            "center": [r6(f.center[0]), r6(f.center[1]), r6(f.center[2])]})).collect::<Vec<_>>(),
    })
}

/// Category colours (RGBA, linear) for the GLB.
fn col_color(cat: &str) -> [f32; 4] {
    match cat {
        "floor" => [0.2, 0.8, 0.2, 0.45],
        "ring_edge" => [0.9, 0.8, 0.1, 0.55],
        "wall" => [0.9, 0.2, 0.2, 0.45],
        "fence" => [0.95, 0.5, 0.1, 0.5],
        "fence_breakable" => [0.9, 0.2, 0.9, 0.5],
        "bounds" => [0.2, 0.5, 1.0, 0.15],
        _ => [0.6, 0.6, 0.6, 0.4],
    }
}

/// Build a GLB: one node + mesh per surface category (flat-shaded, translucent, double sided)
/// plus an "outlines" node with LINES for every polygon edge. Coordinates are unchanged.
pub fn col_to_glb(c: &Col, name: &str) -> Result<Vec<u8>> {
    let mut g = MiniGlb::default();
    let cats = ["floor", "ring_edge", "wall", "fence", "fence_breakable", "bounds", "other"];
    let mut scene = vec![];
    for cat in cats {
        let mut pos: Vec<f32> = vec![];
        let mut nrm: Vec<f32> = vec![];
        for f in c.faces.iter().filter(|f| col_category(f) == cat) {
            for k in 1..f.verts.len() - 1 {
                for vi in [f.verts[0], f.verts[k], f.verts[k + 1]] {
                    pos.extend_from_slice(&c.verts[vi]);
                    nrm.extend_from_slice(&f.normal);
                }
            }
        }
        if pos.is_empty() {
            continue;
        }
        let col = col_color(cat);
        let mat = g.material(cat, col, col[3] < 1.0);
        let pa = g.floats(&pos, "VEC3", true);
        let na = g.floats(&nrm, "VEC3", false);
        let mesh = g.mesh(cat, json!({"attributes": {"POSITION": pa, "NORMAL": na}, "material": mat, "mode": 4}));
        scene.push(g.node(cat, mesh));
    }
    let mut lines: Vec<f32> = vec![];
    for f in &c.faces {
        for k in 0..f.verts.len() {
            lines.extend_from_slice(&c.verts[f.verts[k]]);
            lines.extend_from_slice(&c.verts[f.verts[(k + 1) % f.verts.len()]]);
        }
    }
    if !lines.is_empty() {
        let mat = g.material("outline", [0.0, 0.0, 0.0, 1.0], false);
        let pa = g.floats(&lines, "VEC3", true);
        let mesh = g.mesh("outlines", json!({"attributes": {"POSITION": pa}, "material": mat, "mode": 1}));
        scene.push(g.node("outlines", mesh));
    }
    g.finish(scene, json!({"source": name, "kind": "vf4_stage_collision"}))
}

/// Tiny GLB writer (positions/normals only, unlit-ish PBR materials).
#[derive(Default)]
struct MiniGlb {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    materials: Vec<Value>,
    meshes: Vec<Value>,
    nodes: Vec<Value>,
}

impl MiniGlb {
    fn floats(&mut self, v: &[f32], ty: &str, bounds: bool) -> usize {
        while self.bin.len() % 4 != 0 {
            self.bin.push(0);
        }
        let off = self.bin.len();
        for f in v {
            self.bin.extend_from_slice(&f.to_le_bytes());
        }
        self.views.push(json!({"buffer": 0, "byteOffset": off, "byteLength": v.len() * 4, "target": 34962}));
        let comps = match ty {
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            _ => 1,
        };
        let mut a = json!({"bufferView": self.views.len() - 1, "componentType": 5126, "count": v.len() / comps, "type": ty});
        if bounds {
            let mut mn = vec![f32::MAX; comps];
            let mut mx = vec![f32::MIN; comps];
            for c in v.chunks_exact(comps) {
                for k in 0..comps {
                    mn[k] = mn[k].min(c[k]);
                    mx[k] = mx[k].max(c[k]);
                }
            }
            a["min"] = json!(mn);
            a["max"] = json!(mx);
        }
        self.accessors.push(a);
        self.accessors.len() - 1
    }
    fn material(&mut self, name: &str, c: [f32; 4], blend: bool) -> usize {
        let mut m = json!({"name": name, "doubleSided": true,
            "pbrMetallicRoughness": {"baseColorFactor": c, "metallicFactor": 0.0, "roughnessFactor": 1.0}});
        if blend {
            m["alphaMode"] = json!("BLEND");
        }
        self.materials.push(m);
        self.materials.len() - 1
    }
    fn mesh(&mut self, name: &str, prim: Value) -> usize {
        self.meshes.push(json!({"name": name, "primitives": [prim]}));
        self.meshes.len() - 1
    }
    fn node(&mut self, name: &str, mesh: usize) -> usize {
        self.nodes.push(json!({"name": name, "mesh": mesh}));
        self.nodes.len() - 1
    }
    fn finish(mut self, scene: Vec<usize>, extras: Value) -> Result<Vec<u8>> {
        while self.bin.len() % 4 != 0 {
            self.bin.push(0);
        }
        let doc = json!({
            "asset": {"version": "2.0", "generator": "vf4conv misc_data"},
            "scene": 0,
            "scenes": [{"nodes": scene, "extras": extras}],
            "nodes": self.nodes, "meshes": self.meshes, "materials": self.materials,
            "accessors": self.accessors, "bufferViews": self.views,
            "buffers": [{"byteLength": self.bin.len()}],
        });
        let mut js = serde_json::to_vec(&doc)?;
        while js.len() % 4 != 0 {
            js.push(b' ');
        }
        let total = 12 + 8 + js.len() + 8 + self.bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(js.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&js);
        out.extend_from_slice(&(self.bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&self.bin);
        Ok(out)
    }
}

// =====================================================================================
// 2. Stage effect data  STAGE/EF_*_DAT.BIN  ("FLK\0")
// =====================================================================================

/// Result of parsing a FLK file: JSON description plus named images to write as PNG.
pub struct Flk {
    pub json: Value,
    pub images: Vec<(String, Image)>,
}

/// Raw PS2 image as used by PTI files: 16-byte header {u32 tag/flags, u32 fmt, ...}.
/// fmt 0 = 4bpp, 1 = 8bpp (u16 ncol, u16 npal at +8, palette RGBA32 at +16, then a 16-byte
/// sub-header {u16 w, h, w, h} and pixels), 2 = 16bpp, 3 = 32bpp (u16 w, h at +8, pixels at +16).
/// Returns the image and the number of bytes consumed.
pub fn decode_raw_image(d: &[u8]) -> Result<(Image, usize)> {
    if d.len() < 16 {
        bail!("raw image too small");
    }
    let fmt = u32le(d, 4);
    let dims = |w: u32, h: u32| -> Result<()> {
        if w == 0 || h == 0 || w > 2048 || h > 2048 {
            bail!("implausible dimensions {w}x{h}");
        }
        Ok(())
    };
    match fmt {
        0 | 1 => {
            let nc = u16le(d, 8) as usize;
            let npal = (u16le(d, 10) as usize).max(1);
            let sub = 16 + nc * npal * 4;
            if sub + 16 > d.len() {
                bail!("palette/sub-header out of range");
            }
            let (w, h) = (u16le(d, sub) as u32, u16le(d, sub + 2) as u32);
            dims(w, h)?;
            let n = (w * h) as usize;
            let bytes = if fmt == 0 { n.div_ceil(2) } else { n };
            let px = sub + 16;
            if px + bytes > d.len() {
                bail!("pixels out of range");
            }
            let pal: Vec<[u8; 4]> = (0..nc).map(|i| [d[16 + i * 4], d[17 + i * 4], d[18 + i * 4], d[19 + i * 4]]).collect();
            let build = |pal: &[[u8; 4]]| -> Image {
                let mut rgba = Vec::with_capacity(n * 4);
                for i in 0..n {
                    let idx = if fmt == 1 { d[px + i] as usize } else { ((d[px + i / 2] >> ((i & 1) * 4)) & 15) as usize };
                    let c = pal.get(idx).copied().unwrap_or([255, 0, 255, 0x80]);
                    rgba.extend_from_slice(&[c[0], c[1], c[2], c[3]]); // PTI alpha is full-range (0..255)
                }
                Image { w, h, rgba }
            };
            let a = build(&pal);
            let img = if fmt == 1 && nc >= 256 {
                // try the CSM1 CLUT layout too, keep the smoother one (same heuristic as texture.rs)
                let sw: Vec<[u8; 4]> = (0..pal.len()).map(|i| pal[(i & !0x18) | ((i & 0x08) << 1) | ((i & 0x10) >> 1)]).collect();
                let b = build(&sw);
                if roughness(&b) < roughness(&a) * 7 / 10 { b } else { a }
            } else {
                a
            };
            Ok((img, px + bytes))
        }
        2 | 3 => {
            let (w, h) = (u16le(d, 8) as u32, u16le(d, 10) as u32);
            dims(w, h)?;
            let n = (w * h) as usize;
            let bpp = if fmt == 3 { 4 } else { 2 };
            if 16 + n * bpp > d.len() {
                bail!("pixels out of range");
            }
            let mut rgba = Vec::with_capacity(n * 4);
            for i in 0..n {
                let o = 16 + i * bpp;
                if fmt == 3 {
                    rgba.extend_from_slice(&[d[o], d[o + 1], d[o + 2], d[o + 3]]);
                } else {
                    let v = u16le(d, o);
                    let e = |c: u16| ((c << 3) | (c >> 2)) as u8;
                    rgba.extend_from_slice(&[e(v & 31), e((v >> 5) & 31), e((v >> 10) & 31), 255]);
                }
            }
            Ok((Image { w, h, rgba }, 16 + n * bpp))
        }
        _ => bail!("unknown raw image format {fmt}"),
    }
}

fn roughness(img: &Image) -> u64 {
    let (w, h) = (img.w as usize, img.h as usize);
    let mut s = 0u64;
    for y in 0..h {
        for x in 0..w.saturating_sub(1) {
            let a = &img.rgba[(y * w + x) * 4..];
            let b = &img.rgba[(y * w + x + 1) * 4..];
            s += (0..3).map(|c| (a[c] as i32 - b[c] as i32).unsigned_abs() as u64).sum::<u64>();
        }
    }
    s
}

fn gray32(d: &[u8]) -> Image {
    let mut rgba = Vec::with_capacity(32 * 32 * 4);
    for &v in &d[..1024] {
        rgba.extend_from_slice(&[v, v, v, 255]);
    }
    Image { w: 32, h: 32, rgba }
}

fn floats_json(d: &[u8], o: usize, n: usize) -> Vec<f64> {
    (0..n).map(|i| r6(f32le(d, o + i * 4))).collect()
}

pub fn parse_flk(d: &[u8], base_name: &str) -> Result<Flk> {
    if d.len() < 0x20 || &d[0..4] != b"FLK\0" {
        bail!("not a FLK file");
    }
    let version = u32le(d, 4);
    let n = u32le(d, 8) as usize;
    if n == 0 || 0x10 + n * 4 > d.len() {
        bail!("bad section count {n}");
    }
    let offs: Vec<usize> = (0..n).map(|i| u32le(d, 0x10 + i * 4) as usize).collect();
    let mut sections = vec![];
    let mut images = vec![];
    for (si, &s) in offs.iter().enumerate() {
        let end = offs.get(si + 1).copied().unwrap_or(d.len());
        if s + 16 > d.len() || end > d.len() || end < s {
            bail!("section {si} out of range");
        }
        let tag = &d[s..s + 4];
        let sec = match tag {
            b"APS\0" => {
                // u32 count, then count x 0x4c: 4x4 matrix (row-major, translation in row 3),
                // f32, f32, u32
                let cnt = u32le(d, s + 4) as usize;
                if s + 8 + cnt * 0x4c > end {
                    bail!("APS section overflows");
                }
                let pts: Vec<Value> = (0..cnt)
                    .map(|i| {
                        let o = s + 8 + i * 0x4c;
                        json!({"matrix": floats_json(d, o, 16), "position": floats_json(d, o + 48, 3),
                               "f0": r6(f32le(d, o + 64)), "f1": r6(f32le(d, o + 68)), "u": u32le(d, o + 72)})
                    })
                    .collect();
                json!({"type": "APS", "count": cnt, "points": pts})
            }
            b"STB\0" => {
                // {tag, u32 0x100, u32 count (0/1), -1}, then offsets (section-relative):
                // [params, gray A, gray B, rgba A, rgba B, -1, -1, -1]
                let cnt = u32le(d, s + 8);
                if cnt == 0 {
                    json!({"type": "STB", "count": 0})
                } else {
                    if cnt != 1 {
                        bail!("STB count {cnt} not supported");
                    }
                    let o: Vec<usize> = (0..5).map(|k| s + u32le(d, s + 0x10 + k * 4) as usize).collect();
                    if o[1] + 1024 > end || o[2] + 1024 > end {
                        bail!("STB data out of range");
                    }
                    let name = cstr(d, o[0] + 0x30);
                    let params: Vec<Value> = (0..12)
                        .map(|k| {
                            let v = u32le(d, o[0] + k * 4);
                            if v < 0x10000 { json!(v) } else { json!(r6(f32::from_bits(v))) }
                        })
                        .collect();
                    let mut files = vec![];
                    for (k, im) in [gray32(&d[o[1]..]), gray32(&d[o[2]..])].into_iter().enumerate() {
                        let nm = format!("{base_name}_s{si}_{name}_gray{k}");
                        files.push(nm.clone());
                        images.push((nm, im));
                    }
                    for k in 0..2 {
                        let (im, used) = decode_raw_image(&d[o[3 + k]..])?;
                        if o[3 + k] + used > end {
                            bail!("STB image overflows section");
                        }
                        let nm = format!("{base_name}_s{si}_{name}_rgba{k}");
                        files.push(nm.clone());
                        images.push((nm, im));
                    }
                    json!({"type": "STB", "count": 1, "name": name, "params": params, "images": files})
                }
            }
            b"TTB\0" => {
                // {tag, u32 0x100, u32 count, -1}, u32 entry offsets (section-relative);
                // entry: {u32 0, u32 nframes, f32 speed, -1, char name[0x100], u32 frame_offsets[n]}
                let cnt = u32le(d, s + 8) as usize;
                let mut entries = vec![];
                for e in 0..cnt {
                    let eo = s + u32le(d, s + 0x10 + e * 4) as usize;
                    let nfr = rd_u32(d, eo + 4)? as usize;
                    let speed = rd_f32(d, eo + 8)?;
                    let name = cstr(d, eo + 0x10);
                    let mut frames = vec![];
                    for f in 0..nfr {
                        let fo = s + rd_u32(d, eo + 0x110 + f * 4)? as usize;
                        if fo >= end {
                            bail!("TTB frame out of range");
                        }
                        let (im, _) = decode_raw_image(&d[fo..end])?;
                        let nm = format!("{base_name}_s{si}_{name}_{f:02}");
                        frames.push(nm.clone());
                        images.push((nm, im));
                    }
                    entries.push(json!({"name": name, "frames": nfr, "speed": r6(speed), "images": frames}));
                }
                json!({"type": "TTB", "count": cnt, "entries": entries})
            }
            _ => {
                let (im, used) = decode_raw_image(&d[s..end])?;
                if s + used > end {
                    bail!("raw image overflows section");
                }
                let nm = format!("{base_name}_s{si}_image");
                let j = json!({"type": "image", "w": im.w, "h": im.h, "images": [nm.clone()]});
                images.push((nm, im));
                j
            }
        };
        sections.push(json!({"offset": format!("{s:#x}"), "section": sec}));
    }
    Ok(Flk { json: json!({"format": "FLK", "version": format!("{version:#x}"), "sections": sections}), images })
}

// =====================================================================================
// 3. GID name lists
// =====================================================================================

/// "GID1", u32 count, u32 offsets[count] -> NUL-terminated ASCII names.
pub fn parse_gid(d: &[u8]) -> Result<Vec<String>> {
    if d.len() < 8 || &d[0..4] != b"GID1" {
        bail!("not GID1");
    }
    let n = u32le(d, 4) as usize;
    if 8 + n * 4 > d.len() {
        bail!("GID table out of range");
    }
    (0..n)
        .map(|i| {
            let o = u32le(d, 8 + i * 4) as usize;
            if o >= d.len() {
                bail!("GID name offset out of range");
            }
            Ok(cstr(d, o))
        })
        .collect()
}

// =====================================================================================
// 4. DEF files
// =====================================================================================

/// Binary character table DEF: u16 count, u16 0xffff, count EUC-JP character codes (2 bytes,
/// big-endian byte order as in EUC). These list the glyphs a screen needs (font subset).
/// Codes in rows 0xAA/0xAB (US_EU*.DEF) are game-defined glyphs (not JIS X 0208); they are
/// rendered as `<aaXX>` in the text. Returns (text, per-glyph code list) or None.
pub fn decode_char_table(d: &[u8]) -> Option<(String, Vec<String>)> {
    if d.len() < 4 || u16le(d, 2) != 0xffff {
        return None;
    }
    let n = u16le(d, 0) as usize;
    if d.len() != 4 + n * 2 {
        return None;
    }
    let mut text = String::new();
    let mut codes = vec![];
    for c in d[4..].chunks_exact(2) {
        if c[0] < 0xa1 || c[1] < 0xa1 {
            return None;
        }
        let (s, _, bad) = encoding_rs::EUC_JP.decode(c);
        let hex = format!("{:02x}{:02x}", c[0], c[1]);
        if bad || s.chars().count() != 1 {
            text.push_str(&format!("<{hex}>"));
        } else {
            text.push_str(&s);
        }
        codes.push(hex);
    }
    Some((text, codes))
}

/// Convert any DEF to (utf8 text, json). Text DEFs are Shift-JIS with `;` comments and
/// `KEY: arg { rows }` blocks; binary ones are EUC-JP character tables.
pub fn convert_def(d: &[u8], name: &str) -> (String, Value) {
    if let Some((chars, codes)) = decode_char_table(d) {
        let j = json!({"name": name, "kind": "char_table", "encoding": "EUC-JP", "count": codes.len(), "chars": chars, "codes": codes});
        return (chars, j);
    }
    let text = sjis(d).replace("\r\n", "\n");
    let j = parse_def_text(&text, name);
    (text, j)
}

fn def_token(t: &str) -> Value {
    if let Ok(i) = t.parse::<i64>() {
        json!(i)
    } else if let Ok(f) = t.parse::<f64>() {
        json!(f)
    } else {
        json!(t)
    }
}

fn is_ident(t: &str) -> bool {
    t.len() > 3 && t.contains('_') && t.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Generic parser: statements `KEY: args` outside blocks, blocks `KEY: arg` + `{ ... }`.
/// Rows inside blocks are `{"key": "LIGHT_INFINITE", "values": [...]}` when the first token ends
/// with ':', else `{"values": [...]}`. Commented-out identifier rows (e.g. disabled ROB items)
/// are kept per block in `disabled`, with their trailing comment.
pub fn parse_def_text(text: &str, name: &str) -> Value {
    let mut items: Vec<Value> = vec![];
    let mut cur: Option<(String, Vec<Value>, Vec<Value>, Vec<Value>)> = None; // (key, args, rows, disabled)
    let mut pending: Option<(String, Vec<Value>)> = None;
    for raw in text.lines() {
        let (code, comment) = match raw.find(';') {
            Some(i) => (&raw[..i], raw[i + 1..].trim()),
            None => (raw, ""),
        };
        let toks: Vec<&str> = code.split_whitespace().collect();
        if toks.is_empty() {
            if let Some(c) = cur.as_mut() {
                let head = comment.split(';').next().unwrap_or("");
                let ct: Vec<&str> = head.split_whitespace().collect();
                if let [first] = ct[..] {
                    if is_ident(first) {
                        let rest = comment.split_once(';').map(|(_, r)| r.trim().to_string()).unwrap_or_default();
                        c.3.push(json!({"item": first, "comment": rest}));
                    }
                }
            }
            continue;
        }
        if toks[0] == "{" {
            if let Some((k, a)) = pending.take() {
                cur = Some((k, a, vec![], vec![]));
            }
            continue;
        }
        if toks[0] == "}" {
            if let Some((k, a, rows, dis)) = cur.take() {
                let mut b = json!({"block": k, "args": a, "rows": rows});
                if !dis.is_empty() {
                    b["disabled"] = json!(dis);
                }
                items.push(b);
            }
            continue;
        }
        if let Some(c) = cur.as_mut() {
            let mut row = serde_json::Map::new();
            let mut vals = &toks[..];
            if toks[0].ends_with(':') {
                row.insert("key".into(), json!(toks[0].trim_end_matches(':')));
                vals = &toks[1..];
            }
            row.insert("values".into(), json!(vals.iter().map(|t| def_token(t)).collect::<Vec<_>>()));
            if !comment.is_empty() {
                row.insert("comment".into(), json!(comment));
            }
            c.2.push(Value::Object(row));
            continue;
        }
        if toks[0].ends_with(':') {
            // statement or block header; decide when we see '{' (pending) or a new line
            if let Some((k, a)) = pending.take() {
                items.push(json!({"statement": k, "args": a}));
            }
            pending = Some((toks[0].trim_end_matches(':').to_string(), toks[1..].iter().map(|t| def_token(t)).collect()));
        }
    }
    if let Some((k, a)) = pending.take() {
        items.push(json!({"statement": k, "args": a}));
    }
    // Fix statements that were left pending and then followed by another statement: handled above.
    json!({"name": name, "kind": "text", "encoding": "Shift-JIS", "items": items})
}

/// ZZZZ_FILELIST.TXT: one memory-card file name per line.
pub fn parse_filelist(d: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(d).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

// =====================================================================================
// 5. Memory-card files  MEDIA_CD0/MC_*
// =====================================================================================

/// Common header size (everything up to the type-specific payload).
pub const MC_HEADER_SIZE: usize = 0xd3c;
const MC_GLYPH_W: usize = 20;
const MC_GLYPH_H: usize = 22;
const MC_GLYPHS: usize = 15;

pub struct McFile {
    pub json: Value,
    /// Title rendered by the game into 4bpp glyph cells (white on black).
    pub title_image: Option<Image>,
}

/// Decode an RLE pad stream: u16 tokens, value < 0x8000 = pad state for one frame,
/// 0x8000|n = previous state held n more frames, 0xffff = end.
/// Returns (runs [(pad, frames)], total frames, bytes consumed).
pub fn decode_pad_stream(d: &[u8], start: usize) -> Result<(Vec<(u16, u32)>, u32, usize)> {
    let mut runs: Vec<(u16, u32)> = vec![];
    let mut total = 0u32;
    let mut p = start;
    loop {
        if p + 2 > d.len() {
            bail!("pad stream not terminated");
        }
        let v = u16le(d, p);
        p += 2;
        if v == 0xffff {
            break;
        }
        if v & 0x8000 != 0 {
            let n = (v & 0x7fff) as u32;
            match runs.last_mut() {
                Some(r) => r.1 += n,
                None => bail!("repeat token before first state"),
            }
            total += n;
        } else {
            runs.push((v, 1));
            total += 1;
        }
    }
    Ok((runs, total, p - start))
}

/// Pad word layout (observed): bits 0-2 = buttons (1 = Guard? 2/4 = Punch/Kick, exact mapping
/// unverified), bits 4-7 and 8-11 = two 4-bit direction masks.
fn pad_json(runs: &[(u16, u32)]) -> Value {
    json!(runs.iter().map(|(v, n)| json!([format!("{v:#05x}"), n])).collect::<Vec<_>>())
}

fn mc_title_image(d: &[u8], widths: &[u8]) -> Option<Image> {
    if widths.is_empty() {
        return None;
    }
    let tw: usize = widths.iter().map(|&w| (w as usize).min(MC_GLYPH_W)).sum();
    if tw == 0 {
        return None;
    }
    let mut rgba = vec![0u8; tw * MC_GLYPH_H * 4];
    let mut x0 = 0;
    for (g, &w) in widths.iter().enumerate().take(MC_GLYPHS) {
        let w = (w as usize).min(MC_GLYPH_W);
        let base = 0x58 + g * (MC_GLYPH_W * MC_GLYPH_H / 2);
        for y in 0..MC_GLYPH_H {
            for x in 0..w {
                let i = y * MC_GLYPH_W + x;
                let b = d[base + i / 2];
                let v = ((b >> ((i & 1) * 4)) & 15) * 17;
                let o = (y * tw + x0 + x) * 4;
                rgba[o..o + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        x0 += w;
    }
    Some(Image { w: tw as u32, h: MC_GLYPH_H as u32, rgba })
}

pub fn parse_mc(d: &[u8], name: &str) -> Result<McFile> {
    if d.len() < MC_HEADER_SIZE + 4 {
        bail!("memory-card file too small");
    }
    let size = u32le(d, 0) as usize;
    if size + 4 != d.len() {
        bail!("size field {size:#x} != file length - 4");
    }
    let kind_id = u32le(d, 4);
    let kind = match kind_id {
        0 => "player_data",
        1 => "ai_data",
        4 => "replay",
        5 => "action",
        _ => "unknown",
    };
    let title = euc(&d[0x19..0x38]);
    let nglyph = d[0x38] as usize;
    if nglyph > MC_GLYPHS {
        bail!("glyph count {nglyph}");
    }
    let widths = d[0x39..0x39 + nglyph].to_vec();
    let title_image = mc_title_image(d, &widths);
    let chars = |b: u8| if b == 0xff { Value::Null } else { json!(b) };

    let p = MC_HEADER_SIZE;
    let payload = match kind_id {
        4 => {
            // 9 u32: stream offsets (relative to payload) for P1/P2, seed?, round time (frames),
            // then misc words; P1 info block at payload+0x18, P2 at payload+0xd58.
            let h: Vec<u32> = (0..9).map(|i| u32le(d, p + i * 4)).collect();
            let mut streams = vec![];
            for (k, off) in [h[0], h[1]].iter().enumerate() {
                let (runs, frames, used) = decode_pad_stream(d, p + *off as usize)?;
                streams.push(json!({"player": k + 1, "offset": format!("{:#x}", p + *off as usize), "bytes": used,
                    "frames": frames, "runs": runs.len(), "pad": pad_json(&runs)}));
            }
            let p2 = p + 0xd58;
            json!({"header_words": h.iter().map(|v| format!("{v:#x}")).collect::<Vec<_>>(),
                   "round_time_frames": h[3],
                   "p1_block": (0..3).map(|i| u32le(d, p + 0x18 + i * 4)).collect::<Vec<_>>(),
                   "p2_block": (0..3).map(|i| u32le(d, p2 + i * 4)).collect::<Vec<_>>(),
                   "streams": streams})
        }
        5 => {
            // u16 x3, EUC title copy (0x20 bytes), 19 floats (start positions etc), u32 id,
            // then (u32 pad, u32 frames) pairs until pad == 0xffff.
            let floats = floats_json(d, p + 0x28, 19);
            let mut runs = vec![];
            // Fixed capacity of 256 (pad, frames) pairs (0x800 bytes, to the end of the file);
            // a pad value of 0xffff ends the list early, unused slots are (0, 0).
            let mut q = p + 0x78;
            let mut total = 0u32;
            let mut terminated = false;
            while q + 8 <= d.len() && runs.len() < 256 {
                let v = rd_u32(d, q)?;
                if v == 0xffff {
                    terminated = true;
                    break;
                }
                let n = rd_u32(d, q + 4)?;
                if v > 0xffff {
                    bail!("action pad value {v:#x} out of range");
                }
                runs.push((v as u16, n));
                total += n;
                q += 8;
            }
            while runs.last() == Some(&(0, 0)) {
                runs.pop();
            }
            json!({"words": [u16le(d, p), u16le(d, p + 2), u16le(d, p + 4)], "title2": euc(&d[p + 6..p + 0x26]),
                   "floats": floats, "id": format!("{:#x}", u32le(d, p + 0x74)),
                   "frames": total, "runs": runs.len(), "terminated": terminated, "pad": pad_json(&runs)})
        }
        _ => {
            // PL / AI data: payload starts with a name block; the rest (learning data) is opaque.
            json!({"payload_bytes": d.len() - p, "name": euc(&d[p + 0x34..p + 0x54])})
        }
    };
    let json = json!({
        "name": name,
        "kind": kind,
        "kind_id": kind_id,
        "size_field": size,
        "version_bytes": format!("{:02x}{:02x}{:02x}{:02x}", d[8], d[9], d[10], d[11]),
        "checksum": format!("{:#x}", u32le(d, 0xc)),
        "char_ids": [chars(d[0x14]), chars(d[0x15])],
        "flags": [d[0x16], d[0x17], d[0x18]],
        "title": title,
        "title_glyph_widths": widths,
        "misc16": d[0x48..0x58].iter().map(|b| format!("{b:02x}")).collect::<String>(),
        "payload": payload,
    });
    Ok(McFile { json, title_image })
}

// =====================================================================================
// 6. VQ frame sequences (MOV_SEL.BIN, SEF_HOROGRAPH.BIN) and PVR (EF_SNOW)
// =====================================================================================

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pix16 {
    Argb1555,
    Rgb565,
    Argb4444,
}

fn pix16(v: u16, f: Pix16) -> [u8; 4] {
    let e5 = |c: u16| ((c << 3) | (c >> 2)) as u8;
    match f {
        Pix16::Argb1555 => [e5((v >> 10) & 31), e5((v >> 5) & 31), e5(v & 31), if v & 0x8000 != 0 { 255 } else { 0 }],
        Pix16::Rgb565 => [e5(v >> 11), (((v >> 5) & 63) << 2 | ((v >> 5) & 63) >> 4) as u8, e5(v & 31), 255],
        Pix16::Argb4444 => [((v >> 8) & 15) as u8 * 17, ((v >> 4) & 15) as u8 * 17, (v & 15) as u8 * 17, (v >> 12) as u8 * 17],
    }
}

/// Morton (Dreamcast twiddle) index: y bits at even positions, x bits at odd positions.
fn twiddle(x: usize, y: usize) -> usize {
    let mut r = 0;
    for i in 0..12 {
        r |= ((y >> i) & 1) << (2 * i) | ((x >> i) & 1) << (2 * i + 1);
    }
    r
}

pub const VQ_FRAME_BYTES: usize = 2048 + 128 * 128;

/// One 256x256 VQ frame: 256-entry codebook of 2x2 texels (16-bit, order TL, BL, TR, BR),
/// then 128x128 twiddled u8 indices.
pub fn decode_vq256(d: &[u8], f: Pix16) -> Result<Image> {
    if d.len() < VQ_FRAME_BYTES {
        bail!("VQ frame truncated");
    }
    let mut rgba = vec![0u8; 256 * 256 * 4];
    for y in 0..128 {
        for x in 0..128 {
            let i = d[2048 + twiddle(x, y)] as usize;
            for (k, (dx, dy)) in [(0, 0), (0, 1), (1, 0), (1, 1)].iter().enumerate() {
                let c = pix16(u16le(d, (i * 4 + k) * 2), f);
                let o = ((y * 2 + dy) * 256 + x * 2 + dx) * 4;
                rgba[o..o + 4].copy_from_slice(&c);
            }
        }
    }
    Ok(Image { w: 256, h: 256, rgba })
}

pub const VQM_FRAME_BYTES: usize = 2048 + 128 * 64;

/// One PS2 `.VQM` frame (SEL_SKY.VQM, the character-select sky): 256-entry codebook of 2x2
/// texels (PS2 RGBA5551, little endian: R bits 0-4, G 5-9, B 10-14; order TL, TR, BL, BR), then
/// 128x64 linear u8 indices -> 256x128 pixels. The game plays 60 of them at 30 fps.
pub fn decode_vqm_frame(d: &[u8]) -> Result<Image> {
    if d.len() < VQM_FRAME_BYTES {
        bail!("VQM frame truncated");
    }
    let e5 = |c: u16| ((c << 3) | (c >> 2)) as u8;
    let mut rgba = vec![0u8; 256 * 128 * 4];
    for by in 0..64 {
        for bx in 0..128 {
            let i = d[2048 + by * 128 + bx] as usize;
            for (k, (dx, dy)) in [(0, 0), (1, 0), (0, 1), (1, 1)].iter().enumerate() {
                let v = u16le(d, (i * 4 + k) * 2);
                let o = ((by * 2 + dy) * 256 + bx * 2 + dx) * 4;
                rgba[o..o + 4].copy_from_slice(&[e5(v & 31), e5((v >> 5) & 31), e5((v >> 10) & 31), 255]);
            }
        }
    }
    Ok(Image { w: 256, h: 128, rgba })
}

/// Pixel format used by each known VQ sequence file (by upper-case base name).
pub fn vq_format_for(name: &str) -> Option<Pix16> {
    match name {
        "MOV_SEL.BIN" => Some(Pix16::Argb1555),
        "SEF_HOROGRAPH.BIN" => Some(Pix16::Rgb565),
        _ => None,
    }
}

/// Decode all frames. MOV_SEL.BIN = 120 frames (ELF names sel_mov_l001..060, sel_mov_r001..060),
/// SEF_HOROGRAPH.BIN = 6 frames.
pub fn decode_vqm_sequence(d: &[u8]) -> Result<Vec<Image>> {
    if d.is_empty() || d.len() % VQM_FRAME_BYTES != 0 {
        bail!("length {} is not a multiple of the VQM frame size", d.len());
    }
    d.chunks_exact(VQM_FRAME_BYTES).map(decode_vqm_frame).collect()
}

pub fn decode_vq_sequence(d: &[u8], f: Pix16) -> Result<Vec<Image>> {
    if d.is_empty() || d.len() % VQ_FRAME_BYTES != 0 {
        bail!("length {} is not a multiple of the VQ frame size", d.len());
    }
    d.chunks_exact(VQ_FRAME_BYTES).map(|c| decode_vq256(c, f)).collect()
}

/// Dreamcast PVR texture: optional "GBIX" chunk, "PVRT" {u32 size, u8 pixfmt, u8 datafmt, u16,
/// u16 w, u16 h}. Supports pixfmt 0/1/2 (1555/565/4444) with datafmt 1 (twiddled square) and
/// 9 (rectangle).
pub fn decode_pvr(d: &[u8]) -> Result<Image> {
    let mut p = 0;
    if d.len() >= 8 && &d[0..4] == b"GBIX" {
        p = 8 + u32le(d, 4) as usize;
    }
    if p + 16 > d.len() || &d[p..p + 4] != b"PVRT" {
        bail!("PVRT chunk missing");
    }
    let pf = match d[p + 8] {
        0 => Pix16::Argb1555,
        1 => Pix16::Rgb565,
        2 => Pix16::Argb4444,
        x => bail!("PVR pixel format {x} unsupported"),
    };
    let df = d[p + 9];
    let (w, h) = (u16le(d, p + 12) as usize, u16le(d, p + 14) as usize);
    let px = p + 16;
    if px + w * h * 2 > d.len() {
        bail!("PVR data truncated");
    }
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = match df {
                1 => twiddle(x, y),
                9 => y * w + x,
                _ => bail!("PVR data format {df} unsupported"),
            };
            let c = pix16(u16le(d, px + i * 2), pf);
            rgba[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&c);
        }
    }
    Ok(Image { w: w as u32, h: h as u32, rgba })
}

// =====================================================================================
// Tests
// =====================================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn put32(v: &mut Vec<u8>, x: u32) {
        v.extend_from_slice(&x.to_le_bytes());
    }

    /// Build a minimal COL: 4 vertices, 1 floor face, 1x1 grid.
    fn tiny_col() -> Vec<u8> {
        let vo = 0x60usize;
        let fo = vo + 4 * 12;
        let lists = fo + COL_FACE_SIZE;
        let co = lists + 8;
        let mut d = vec![0u8; co + 4 + 4 + 16];
        let w32 = |d: &mut Vec<u8>, o: usize, v: u32| d[o..o + 4].copy_from_slice(&v.to_le_bytes());
        w32(&mut d, 4, 0x3f2);
        w32(&mut d, 8, vo as u32);
        w32(&mut d, 0xc, fo as u32);
        w32(&mut d, 0x10, 0x4c);
        w32(&mut d, 0x14, co as u32);
        w32(&mut d, 0x2c, 4);
        w32(&mut d, 0x30, 1);
        w32(&mut d, 0x34, 1);
        w32(&mut d, 0x4c, (-5.0f32).to_bits());
        w32(&mut d, 0x50, (-5.0f32).to_bits());
        w32(&mut d, 0x54, 0.1f32.to_bits());
        w32(&mut d, 0x58, 0x0001_0001);
        w32(&mut d, 0x5c, 1);
        let vs = [[-5.0f32, 4.0, -5.0], [-5.0, 4.0, 5.0], [5.0, 4.0, 5.0], [5.0, 4.0, -5.0]];
        for (i, v) in vs.iter().enumerate() {
            for k in 0..3 {
                w32(&mut d, vo + i * 12 + k * 4, v[k].to_bits());
            }
        }
        w32(&mut d, fo + 4, 0x100);
        w32(&mut d, fo + 8, 4 << 16);
        w32(&mut d, fo + 0x1c, 1.0f32.to_bits());
        w32(&mut d, fo + 0x24, 4.0f32.to_bits());
        for k in 0..5 {
            w32(&mut d, fo + 0x28 + k * 4, (vo + (k % 4) * 12) as u32);
        }
        w32(&mut d, lists, fo as u32);
        w32(&mut d, co, lists as u32);
        d
    }

    #[test]
    fn col_roundtrip() {
        let c = parse_col(&tiny_col()).unwrap();
        assert_eq!(c.verts.len(), 4);
        assert_eq!(c.faces.len(), 1);
        assert_eq!(col_category(&c.faces[0]), "floor");
        assert_eq!(c.cells, vec![vec![0]]);
        let j = col_to_json(&c, "t");
        assert_eq!(j["floor_height"], json!(4.0));
        let g = col_to_glb(&c, "t").unwrap();
        assert_eq!(&g[0..4], b"glTF");
        assert_eq!(u32le(&g, 8) as usize, g.len());
    }

    #[test]
    fn gid_and_chartable() {
        let mut d = b"GID1".to_vec();
        put32(&mut d, 2);
        put32(&mut d, 16);
        put32(&mut d, 20);
        d.extend_from_slice(b"ABC\0DE\0");
        assert_eq!(parse_gid(&d).unwrap(), vec!["ABC", "DE"]);
        let t = [2u8, 0, 0xff, 0xff, 0xa3, 0xc1, 0xa4, 0xa2];
        assert_eq!(decode_char_table(&t).unwrap().0, "\u{ff21}\u{3042}");
        let t2 = [1u8, 0, 0xff, 0xff, 0xaa, 0xa1];
        assert_eq!(decode_char_table(&t2).unwrap().0, "<aaa1>");
    }

    #[test]
    fn def_text_blocks() {
        let txt = "; c\nROB_COLOR:  CH_AKI 0 0\nROB_OPTION: CH_AKI\n{\n\tCH_AKI_HAIR_00\n;\tOPT_AKI_X_00\t\t;note\n}\nSTAGE_FOG: SN_X\n{\n  1.0 0.5 30.0\n}\n";
        let j = parse_def_text(txt, "x");
        let items = j["items"].as_array().unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0]["statement"], "ROB_COLOR");
        assert_eq!(items[1]["block"], "ROB_OPTION");
        assert_eq!(items[1]["rows"][0]["values"][0], "CH_AKI_HAIR_00");
        assert_eq!(items[1]["disabled"][0]["item"], "OPT_AKI_X_00");
        assert_eq!(items[1]["disabled"][0]["comment"], "note");
        assert_eq!(items[2]["rows"][0]["values"][2], json!(30.0));
    }

    #[test]
    fn pad_rle() {
        let d = [0x10u8, 0x01, 0x03, 0x80, 0x00, 0x00, 0xff, 0xff];
        let (runs, total, used) = decode_pad_stream(&d, 0).unwrap();
        assert_eq!(runs, vec![(0x110, 4), (0, 1)]);
        assert_eq!(total, 5);
        assert_eq!(used, 8);
    }

    #[test]
    fn vq_and_twiddle() {
        assert_eq!(twiddle(1, 0), 2);
        assert_eq!(twiddle(0, 1), 1);
        assert_eq!(twiddle(3, 3), 15);
        let mut d = vec![0u8; VQ_FRAME_BYTES];
        // codebook entry 0: four distinct colours
        for (k, v) in [0x801fu16, 0x83e0, 0xfc00, 0xffff].iter().enumerate() {
            d[k * 2..k * 2 + 2].copy_from_slice(&v.to_le_bytes());
        }
        let im = decode_vq256(&d, Pix16::Argb1555).unwrap();
        assert_eq!(&im.rgba[0..4], &[0, 0, 255, 255]); // TL = blue
        assert_eq!(&im.rgba[256 * 4..256 * 4 + 4], &[0, 255, 0, 255]); // BL = green
        assert_eq!(&im.rgba[4..8], &[255, 0, 0, 255]); // TR = red
    }

    #[test]
    fn raw_image_4bpp() {
        let mut d = vec![0u8; 16];
        d[8] = 2; // 2 colours
        d[10] = 1;
        // PTI alpha is full-range: 0x80 is half transparent, 0xff opaque
        d.extend_from_slice(&[0, 0, 0, 0x80, 255, 255, 255, 0xff]);
        let mut sub = vec![0u8; 16];
        sub[0] = 2;
        sub[2] = 1;
        d.extend_from_slice(&sub);
        d.push(0x10); // pixel0 = 0, pixel1 = 1
        let (im, used) = decode_raw_image(&d).unwrap();
        assert_eq!((im.w, im.h, used), (2, 1, d.len()));
        assert_eq!(&im.rgba, &[0, 0, 0, 0x80, 255, 255, 255, 255]);
    }

    /// Runs every parser over the real extracted files when VF4_FS points at the `fs/` folder.
    /// Writes sample outputs to VF4_MISC_OUT if set.
    #[test]
    fn real_files() {
        let Ok(fs) = std::env::var("VF4_FS") else { return };
        let out = std::env::var("VF4_MISC_OUT").ok().map(std::path::PathBuf::from);
        let root = std::path::PathBuf::from(&fs);
        let mut all = vec![];
        fn walk(p: &std::path::Path, v: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(p).unwrap() {
                let e = e.unwrap().path();
                if e.is_dir() { walk(&e, v) } else { v.push(e) }
            }
        }
        walk(&root, &mut all);
        all.sort();
        let mut counts = std::collections::BTreeMap::<&str, usize>::new();
        let save = |rel: &str, data: &[u8]| {
            if let Some(o) = &out {
                write_file(&o.join(rel), data).unwrap();
            }
        };
        for p in &all {
            let fname = p.file_name().unwrap().to_string_lossy().to_string();
            let stem = fname.trim_end_matches('.').to_lowercase();
            let d = std::fs::read(p).unwrap();
            if fname.starts_with("ST_") && fname.ends_with("_COL.BIN") {
                let c = parse_col(&d).unwrap_or_else(|e| panic!("{fname}: {e}"));
                save(&format!("col/{stem}.json"), &serde_json::to_vec_pretty(&col_to_json(&c, &fname)).unwrap());
                save(&format!("col/{stem}.glb"), &col_to_glb(&c, &fname).unwrap());
                *counts.entry("col").or_default() += 1;
            } else if fname.starts_with("EF_") && fname.ends_with("_DAT.BIN") {
                let base = stem.trim_end_matches(".bin");
                let f = parse_flk(&d, base).unwrap_or_else(|e| panic!("{fname}: {e}"));
                save(&format!("flk/{stem}.json"), &serde_json::to_vec_pretty(&f.json).unwrap());
                for (n, im) in &f.images {
                    save(&format!("flk/{n}.png"), &im.to_png().unwrap());
                }
                *counts.entry("flk").or_default() += 1;
            } else if fname.ends_with(".GID") {
                let n = parse_gid(&d).unwrap_or_else(|e| panic!("{fname}: {e}"));
                assert!(!n.is_empty());
                save(&format!("gid/{stem}.json"), &serde_json::to_vec_pretty(&json!({"name": fname, "groups": n})).unwrap());
                *counts.entry("gid").or_default() += 1;
            } else if fname.ends_with(".DEF") {
                let (txt, j) = convert_def(&d, &fname);
                assert!(!txt.is_empty());
                if j["kind"] == "text" {
                    assert!(!j["items"].as_array().unwrap().is_empty(), "{fname}: no items");
                    *counts.entry("def_text").or_default() += 1;
                } else {
                    *counts.entry("def_chars").or_default() += 1;
                }
                save(&format!("def/{stem}.txt"), txt.as_bytes());
                save(&format!("def/{stem}.json"), &serde_json::to_vec_pretty(&j).unwrap());
            } else if fname.starts_with("MC_") {
                let m = parse_mc(&d, &fname).unwrap_or_else(|e| panic!("{fname}: {e}"));
                assert!(m.title_image.is_some(), "{fname}: no title");
                save(&format!("mc/{stem}.json"), &serde_json::to_vec_pretty(&m.json).unwrap());
                if let Some(im) = &m.title_image {
                    save(&format!("mc/{stem}_title.png"), &im.to_png().unwrap());
                }
                *counts.entry("mc").or_default() += 1;
            } else if fname == "ZZZZ_FILELIST.TXT" {
                let l = parse_filelist(&d);
                for n in &l {
                    let dir = p.parent().unwrap();
                    let u = n.to_uppercase();
                    assert!(dir.join(&u).exists() || dir.join(format!("{u}.")).exists(), "listed file missing: {n}");
                }
                save("mc/zzzz_filelist.json", &serde_json::to_vec_pretty(&l).unwrap());
                *counts.entry("filelist").or_default() += 1;
            } else if let Some(fmt) = vq_format_for(&fname) {
                let frames = decode_vq_sequence(&d, fmt).unwrap();
                for (i, im) in frames.iter().enumerate() {
                    save(&format!("vq/{}_{i:03}.png", stem.trim_end_matches(".bin")), &im.to_png().unwrap());
                }
                *counts.entry("vq").or_default() += 1;
            } else if fname.starts_with("EF_SNOW") {
                let im = decode_pvr(&d).unwrap();
                assert_eq!((im.w, im.h), (32, 32));
                save(&format!("pvr/{}.png", stem.replace('.', "_")), &im.to_png().unwrap());
                *counts.entry("pvr").or_default() += 1;
            }
        }
        eprintln!("{counts:?}");
        assert_eq!(counts.get("col"), Some(&22));
        assert_eq!(counts.get("flk"), Some(&17));
        assert_eq!(counts.get("gid"), Some(&29));
        assert_eq!(counts.get("mc"), Some(&136));
        assert_eq!(counts.get("vq"), Some(&2));
        assert_eq!(counts.get("pvr"), Some(&2));
        assert_eq!(counts.get("def_text").copied().unwrap_or(0) + counts.get("def_chars").copied().unwrap_or(0), 38);
    }
}

// =====================================================================================
// Quest's NPC players: VF4FILES/LVA_NPC_<n>.BIN (members of LVA_NPC.MRG)
// =====================================================================================

/// One of Quest's 520 NPC files (3451 bytes; `va_set_npc_player_data` 0x315e10 loads it (`va_load_start_npc_name_texture`
/// 0x315a90) into 0x8f6340 = `lva_get_comment_info`, `trc_dest_record` 0x19e854 copies its first 0xd22 bytes into the
/// player record +0x88 (0xd8c-byte records)): the name as the player entered it, glyph by glyph
/// (`{u8 count, u8 width[15]}`, `u8 offset[16]` at +0x10, from +0x30 `count` glyphs of 20 x 22 4-bit pixels, low
/// nibble first, 220 bytes each, drawn right-aligned in their cell and advancing by their width), the same name as
/// Shift-JIS full-width text at +0xd03, then from +0xd22 s16 values and bytes [G: the player's record]. Returns the
/// JSON and the name picture (white, the 4-bit value as alpha).
pub fn parse_quest_npc(d: &[u8]) -> Result<(Value, Image)> {
    if d.len() < 0xd7b {
        bail!("an NPC file is 3451 bytes, this one {}", d.len());
    }
    let count = (d[0] as usize).min(14);
    let widths: Vec<usize> = d[1..1 + count].iter().map(|&w| (w as usize).min(20)).collect();
    let (w, h) = (widths.iter().sum::<usize>().max(1), 22);
    let mut rgba = vec![0u8; w * h * 4];
    let mut x0 = 0;
    for (g, &gw) in widths.iter().enumerate() {
        let cell = 0x30 + 220 * g;
        for y in 0..h {
            for cx in 20 - gw..20 {
                let Some(&b) = d.get(cell + 10 * y + cx / 2) else { continue };
                let v = if cx % 2 == 0 { b & 15 } else { b >> 4 };
                let o = 4 * (y * w + x0 + cx - (20 - gw));
                rgba[o..o + 4].copy_from_slice(&[255, 255, 255, v * 17]);
            }
        }
        x0 += gw;
    }
    // the text: full-width letters (0x82 0x60.. A-Z, 0x82 0x81.. a-z, 0x82 0x4f.. 0-9, 0x81 0x40 space) made ASCII
    let raw = &d[0xd03..0xd22];
    let raw = &raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())];
    let (text, _, _) = encoding_rs::SHIFT_JIS.decode(raw);
    let name: String = text
        .chars()
        .map(|c| match c as u32 {
            0x3000 => ' ',
            u @ 0xff01..=0xff5e => char::from_u32(u - 0xfee0).unwrap_or(c),
            _ => c,
        })
        .collect();
    let s16 = |o: usize| i16::from_le_bytes([d[o], d[o + 1]]);
    let v = json!({
        "name": name,
        "glyph_widths": widths,
        "glyph_offsets": &d[0x10..0x10 + count],
        "values": (0..38).map(|k| s16(0xd22 + 2 * k)).collect::<Vec<_>>(),
        "bytes": &d[0xd6e..0xd7b],
    });
    Ok((v, Image { w: w as u32, h: h as u32, rgba }))
}

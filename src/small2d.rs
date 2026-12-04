//! Small leftover 2D / misc formats:
//! - NTX  (VA_NAMES_*/VA_NAMEnnn.NTX): pre-rendered 4bpp player-name bitmaps + EUC-JP name text
//! - GSGS (_BETA.GS, _RK_BASE.GS): tiny GS-style image (PSMCT32 or PSMT8 + 256 colour palette)
//! - Softimage PIC (_GAM_CON_BAR.PIC): magic 0x5380F634, mixed-RLE channel packets
//! - PVR  (EF_SNOW.PVR / EF_SNOW.BIN): Dreamcast GBIX/PVRT texture (1555/565/4444, twiddled or linear)
//! - DS   (SMALL_HIT.DS, LARGE_HIT.DS): DualShock vibration envelope (one intensity byte per frame)
//! - GF   (AM220I22.GF etc.): 4bpp bitmap fonts, one cell per JIS X 0208 code point (94x94 grid)
//! - PS2 memory card 3D icon (CARD_ICON/*.ICO) -> glTF (GLB) with embedded 128x128 texture

use crate::gltf::Builder;
use crate::texture::Image;
use crate::util::*;
use anyhow::{Result, bail};
use serde_json::{Value, json};

// ---------------------------------------------------------------- NTX

pub const NTX_SIZE: usize = 3362;
const NTX_CELL_W: usize = 20;
const NTX_CELL_H: usize = 22;
const NTX_BITMAP: usize = 0x20;
const NTX_TEXT: usize = 0xd03;

#[allow(dead_code)] // layout fields kept for completeness of the decoded format
pub struct NtxName {
    /// Name text decoded from EUC-JP (full-width characters).
    pub text: String,
    /// Advance width per glyph (pixels).
    pub advances: Vec<u8>,
    /// Left offset per glyph (pixels).
    pub x_offsets: Vec<u8>,
    /// Rendered name: white text, 4bpp coverage in alpha, height 22.
    pub image: Image,
}

/// Decode one VA_NAME*.NTX player-name bitmap.
pub fn decode_ntx(d: &[u8]) -> Result<NtxName> {
    if d.len() < NTX_SIZE {
        bail!("NTX too small ({} bytes)", d.len());
    }
    let n = d[0] as usize;
    if n == 0 || n > 15 || NTX_BITMAP + n * NTX_CELL_W * NTX_CELL_H / 2 > NTX_TEXT {
        bail!("NTX bad glyph count {n}");
    }
    let advances = d[1..1 + n].to_vec();
    let x_offsets = d[16..16 + n].to_vec();
    let end = d[NTX_TEXT..].iter().position(|&b| b == 0).map(|p| NTX_TEXT + p).unwrap_or(d.len());
    let (text, _, _) = encoding_rs::EUC_JP.decode(&d[NTX_TEXT..end]);

    let pad = 2usize;
    let w = pad * 2 + advances.iter().map(|&a| a as usize).sum::<usize>() + NTX_CELL_W;
    let h = NTX_CELL_H;
    let mut cov = vec![0u16; w * h];
    let mut cx = pad as i32;
    let cell = NTX_CELL_W * NTX_CELL_H;
    for i in 0..n {
        for j in 0..cell {
            let k = i * cell + j;
            let b = d[NTX_BITMAP + k / 2];
            let v = if k % 2 == 0 { b & 15 } else { b >> 4 };
            if v == 0 {
                continue;
            }
            // Rows are stored with a one pixel lead-in: nibble j is cell pixel (j+1).
            let p = j + 1;
            let (x, y) = ((p % NTX_CELL_W) as i32, p / NTX_CELL_W);
            if y >= h {
                continue;
            }
            let px = cx - x_offsets[i] as i32 + x - 1;
            if px >= 0 && (px as usize) < w {
                let c = &mut cov[y * w + px as usize];
                *c = (*c + v as u16).min(15);
            }
        }
        cx += advances[i] as i32;
    }
    let mut rgba = Vec::with_capacity(w * h * 4);
    for c in cov {
        rgba.extend_from_slice(&[255, 255, 255, (c * 17) as u8]);
    }
    Ok(NtxName { text: text.into_owned(), advances, x_offsets, image: Image { w: w as u32, h: h as u32, rgba } })
}

// ---------------------------------------------------------------- GSGS

/// Decode a loose "GSGS" image. Header (12 bytes): "GSGS", u8 1, u8 0, u8 psm (0x00 PSMCT32,
/// 0x13 PSMT8), u8 1, u8 log2(w), u8 log2(h), u16 0. PSMT8 is followed by a linear 256 entry
/// palette (bytes A,R,G,B with full range alpha 0..255) then w*h index bytes; PSMCT32 by w*h
/// pixels in the same A,R,G,B byte order.
pub fn decode_gsgs(d: &[u8]) -> Result<Image> {
    if d.len() < 12 || &d[0..4] != b"GSGS" {
        bail!("not GSGS");
    }
    let psm = d[6];
    let (lw, lh) = (d[8] as u32, d[9] as u32);
    if lw > 12 || lh > 12 {
        bail!("GSGS bad size");
    }
    let (w, h) = (1u32 << lw, 1u32 << lh);
    let np = (w * h) as usize;
    let argb = |p: &[u8]| [p[1], p[2], p[3], p[0]];
    let mut rgba = Vec::with_capacity(np * 4);
    match psm {
        0x00 => {
            if d.len() != 12 + np * 4 {
                bail!("GSGS ct32 size mismatch");
            }
            for p in d[12..].chunks_exact(4) {
                rgba.extend_from_slice(&argb(p));
            }
        }
        0x13 => {
            if d.len() != 12 + 1024 + np {
                bail!("GSGS t8 size mismatch");
            }
            let pal: Vec<[u8; 4]> = d[12..12 + 1024].chunks_exact(4).map(argb).collect();
            for &i in &d[12 + 1024..] {
                rgba.extend_from_slice(&pal[i as usize]);
            }
        }
        _ => bail!("GSGS unsupported psm {psm:#x}"),
    }
    Ok(Image { w, h, rgba })
}

// ---------------------------------------------------------------- Softimage PIC

/// Decode a Softimage PIC (magic 0x5380F634, big endian). Supports uncompressed (0),
/// pure RLE (1) and mixed RLE (2) channel packets.
pub fn decode_softimage_pic(d: &[u8]) -> Result<Image> {
    if d.len() < 104 || u32be(d, 0) != 0x5380_F634 || &d[88..92] != b"PICT" {
        bail!("not a Softimage PIC");
    }
    let w = u16be(d, 92) as usize;
    let h = u16be(d, 94) as usize;
    if w == 0 || h == 0 || w * h > 1 << 24 {
        bail!("PIC bad size");
    }
    let mut o = 104;
    let mut packets = Vec::new();
    loop {
        if o + 4 > d.len() {
            bail!("PIC truncated packet list");
        }
        let (chained, size, typ, mask) = (d[o], d[o + 1], d[o + 2], d[o + 3]);
        o += 4;
        if size != 8 {
            bail!("PIC unsupported channel size {size}");
        }
        packets.push((typ, mask));
        if chained == 0 {
            break;
        }
    }
    let has_alpha = packets.iter().any(|p| p.1 & 0x10 != 0);
    let mut rgba = vec![255u8; w * h * 4];
    let rd = |o: &mut usize| -> Result<u8> {
        let b = *d.get(*o).ok_or_else(|| anyhow::anyhow!("PIC truncated"))?;
        *o += 1;
        Ok(b)
    };
    for y in 0..h {
        for &(typ, mask) in &packets {
            let chans: Vec<usize> = [(0x80, 0), (0x40, 1), (0x20, 2), (0x10, 3)].iter().filter(|c| mask & c.0 != 0).map(|c| c.1).collect();
            let nc = chans.len();
            let mut x = 0;
            let read_px = |o: &mut usize| -> Result<Vec<u8>> { (0..nc).map(|_| rd(o)).collect() };
            let put = |x: usize, px: &[u8], rgba: &mut Vec<u8>| {
                for (k, &c) in chans.iter().enumerate() {
                    rgba[(y * w + x) * 4 + c] = px[k];
                }
            };
            while x < w {
                match typ {
                    0 => {
                        let p = read_px(&mut o)?;
                        put(x, &p, &mut rgba);
                        x += 1;
                    }
                    1 => {
                        let n = rd(&mut o)? as usize;
                        let p = read_px(&mut o)?;
                        for _ in 0..n {
                            if x < w {
                                put(x, &p, &mut rgba);
                            }
                            x += 1;
                        }
                    }
                    2 => {
                        let c = rd(&mut o)? as usize;
                        if c < 128 {
                            for _ in 0..c + 1 {
                                let p = read_px(&mut o)?;
                                if x < w {
                                    put(x, &p, &mut rgba);
                                }
                                x += 1;
                            }
                        } else {
                            let n = if c == 128 {
                                let hi = rd(&mut o)? as usize;
                                (hi << 8) | rd(&mut o)? as usize
                            } else {
                                c - 127
                            };
                            let p = read_px(&mut o)?;
                            for _ in 0..n {
                                if x < w {
                                    put(x, &p, &mut rgba);
                                }
                                x += 1;
                            }
                        }
                    }
                    _ => bail!("PIC unknown packet type {typ}"),
                }
            }
        }
    }
    if !has_alpha {
        for p in rgba.chunks_exact_mut(4) {
            p[3] = 255;
        }
    }
    Ok(Image { w: w as u32, h: h as u32, rgba })
}

// ---------------------------------------------------------------- PVR

fn twiddle(x: usize, y: usize) -> usize {
    let mut r = 0;
    for b in 0..16 {
        r |= ((y >> b) & 1) << (2 * b);
        r |= ((x >> b) & 1) << (2 * b + 1);
    }
    r
}

/// Decode a Dreamcast PVR texture (optional GBIX chunk, then PVRT). Pixel formats
/// 0 ARGB1555, 1 RGB565, 2 ARGB4444; data formats 1 (square twiddled) and 9 (rectangle).
pub fn decode_pvr(d: &[u8]) -> Result<Image> {
    let mut o = 0;
    if d.len() >= 8 && &d[0..4] == b"GBIX" {
        o = 8 + u32le(d, 4) as usize;
    }
    if d.len() < o + 16 || &d[o..o + 4] != b"PVRT" {
        bail!("not PVRT");
    }
    let (pf, df) = (d[o + 8], d[o + 9]);
    let w = u16le(d, o + 12) as usize;
    let h = u16le(d, o + 14) as usize;
    let data = o + 16;
    if d.len() < data + w * h * 2 {
        bail!("PVR truncated");
    }
    let twid = match df {
        1 => {
            if w != h || !w.is_power_of_two() {
                bail!("twiddled PVR must be square power of two");
            }
            true
        }
        9 => false,
        _ => bail!("PVR data format {df} not supported"),
    };
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = if twid { twiddle(x, y) } else { y * w + x };
            let v = u16le(d, data + i * 2) as u32;
            let p = match pf {
                0 => [((v >> 10) & 31) * 255 / 31, ((v >> 5) & 31) * 255 / 31, (v & 31) * 255 / 31, if v & 0x8000 != 0 { 255 } else { 0 }],
                1 => [((v >> 11) & 31) * 255 / 31, ((v >> 5) & 63) * 255 / 63, (v & 31) * 255 / 31, 255],
                2 => [((v >> 8) & 15) * 17, ((v >> 4) & 15) * 17, (v & 15) * 17, ((v >> 12) & 15) * 17],
                _ => bail!("PVR pixel format {pf} not supported"),
            };
            let q = (y * w + x) * 4;
            for k in 0..4 {
                rgba[q + k] = p[k] as u8;
            }
        }
    }
    Ok(Image { w: w as u32, h: h as u32, rgba })
}

// ---------------------------------------------------------------- DS vibration

pub struct DsVibration {
    pub frames: u16,
    pub unknown: u32,
    /// Motor intensity per frame (0..255), `frames` entries.
    pub levels: Vec<u8>,
}

/// Parse SMALL_HIT.DS / LARGE_HIT.DS: "DS\0\0", u16 frame count, u32 (0xFFFFFFFF, unused by
/// the player), then one intensity byte per frame. Played by the pad code at 0x1026b0
/// (data pointer = file + 10, count = u16 at +4).
pub fn parse_ds(d: &[u8]) -> Result<DsVibration> {
    if d.len() < 10 || &d[0..4] != b"DS\0\0" {
        bail!("not a DS vibration file");
    }
    let frames = u16le(d, 4);
    if d.len() < 10 + frames as usize {
        bail!("DS truncated");
    }
    Ok(DsVibration { frames, unknown: u32le(d, 6), levels: d[10..10 + frames as usize].to_vec() })
}

impl DsVibration {
    pub fn to_json(&self) -> Value {
        json!({"format":"DualShock vibration envelope","frames":self.frames,"unknown":self.unknown,"levels":self.levels})
    }
    /// Small bar-graph PNG of the envelope (frames wide, 64 high).
    pub fn graph(&self) -> Image {
        let (w, h) = (self.levels.len().max(1), 64usize);
        let mut rgba = vec![0u8; w * h * 4];
        for (x, &l) in self.levels.iter().enumerate() {
            let top = h - (l as usize * h / 256) - if l > 0 { 1 } else { 0 };
            for y in 0..h {
                let c: [u8; 4] = if y >= top { [255, 160, 40, 255] } else { [24, 24, 24, 255] };
                rgba[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&c);
            }
        }
        Image { w: w as u32, h: h as u32, rgba }
    }
}

// ---------------------------------------------------------------- GF fonts

pub const GF_COLS: usize = 94;

/// Cell size of a .GF font from its file name ("...I<h>.GF") and size. Files hold 94*94 = 8836
/// (SCE fonts) or 8837 (AM2 fonts, one extra trailing cell) 4bpp cells in JIS X 0208 order.
pub fn gf_cell_size(name: &str, len: usize) -> Option<(usize, usize, usize)> {
    let stem = name.rsplit(['/', '\\']).next()?.split('.').next()?.to_ascii_uppercase();
    let h: usize = stem.rsplit('I').next()?.parse().ok()?;
    for count in [8836usize, 8837] {
        if len % count == 0 {
            let cell = len / count;
            if (cell * 2) % h == 0 {
                return Some((cell * 2 / h, h, count));
            }
        }
    }
    None
}

/// Unicode character for a GF cell index (JIS row = i/94+1, cell = i%94+1), if assigned.
pub fn gf_char(i: usize) -> Option<char> {
    if i >= 94 * 94 {
        return None;
    }
    let b = [0xA1 + (i / 94) as u8, 0xA1 + (i % 94) as u8];
    let (s, _, bad) = encoding_rs::EUC_JP.decode(&b);
    if bad { None } else { s.chars().next() }
}

/// Render a GF font as one atlas: 94 cells per row (one JIS row per atlas row), white glyphs
/// with 4bpp coverage in alpha. Low nibble is the left pixel.
pub fn gf_atlas(d: &[u8], cw: usize, ch: usize) -> Result<Image> {
    let cell = cw * ch / 2;
    if cell == 0 || d.len() % cell != 0 {
        bail!("GF size not a multiple of the cell size");
    }
    let count = d.len() / cell;
    let rows = count.div_ceil(GF_COLS);
    let (w, h) = (GF_COLS * cw, rows * ch);
    let mut rgba = vec![0u8; w * h * 4];
    for p in rgba.chunks_exact_mut(4) {
        p[0] = 255;
        p[1] = 255;
        p[2] = 255;
    }
    for g in 0..count {
        let (ox, oy) = ((g % GF_COLS) * cw, (g / GF_COLS) * ch);
        for j in 0..cw * ch {
            let b = d[g * cell + j / 2];
            let v = if j % 2 == 0 { b & 15 } else { b >> 4 };
            rgba[((oy + j / cw) * w + ox + j % cw) * 4 + 3] = v * 17;
        }
    }
    Ok(Image { w: w as u32, h: h as u32, rgba })
}

/// JSON index for a GF atlas: cell size, glyph count and the character of each assigned cell.
pub fn gf_index_json(cw: usize, ch: usize, count: usize) -> Value {
    let chars: String = (0..count.min(94 * 94)).map(|i| gf_char(i).unwrap_or('\u{0}')).collect();
    json!({"cellWidth":cw,"cellHeight":ch,"columns":GF_COLS,"count":count,"encoding":"JIS X 0208 row-major (index = (ku-1)*94 + (ten-1)); NUL = unassigned","chars":chars})
}

// ---------------------------------------------------------------- PS2 memory card icon

#[allow(dead_code)] // texture type flags kept for completeness of the decoded format
pub struct Ps2Icon {
    pub tex_type: u32,
    /// Per animation shape, per vertex position (raw / 4096, PS2 axes: y down).
    pub shapes: Vec<Vec<[f32; 3]>>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colors: Vec<[u8; 4]>,
    pub frame_length: u32,
    pub anim_speed: f32,
    pub play_offset: u32,
    /// (shape id, keys (time, value))
    pub frames: Vec<(u32, Vec<(f32, f32)>)>,
    pub texture: Image,
}

/// Parse a PS2 memory card 3D icon (.ico): u32 0x00010000, u32 shapes, u32 tex type,
/// f32 1.0, u32 vertex count; vertices (shapes x s16[4] pos, s16[4] normal, s16[2] uv, u8[4]
/// rgba); animation header (u32 1, frame length, f32 speed, play offset, frame count); frames
/// (u32 shape, u32 nkeys, nkeys x (f32 time, f32 value)); texture 128x128 RGB5551, RLE
/// compressed when tex type bit 3 is set (u32 size, then u16 codes: c & 0x8000 -> copy
/// 0x10000-c literal u16s, else repeat the next u16 c times).
pub fn parse_ps2_icon(d: &[u8]) -> Result<Ps2Icon> {
    if d.len() < 20 || u32le(d, 0) != 0x0001_0000 {
        bail!("not a PS2 icon");
    }
    let ns = u32le(d, 4) as usize;
    let tex_type = u32le(d, 8);
    let nv = u32le(d, 16) as usize;
    if ns == 0 || ns > 16 || nv > 100_000 {
        bail!("PS2 icon bad header");
    }
    let stride = ns * 8 + 16;
    let mut o = 20;
    if d.len() < o + nv * stride + 20 {
        bail!("PS2 icon truncated");
    }
    let s16 = |o: usize| u16le(d, o) as i16 as f32 / 4096.0;
    let mut shapes = vec![Vec::with_capacity(nv); ns];
    let (mut normals, mut uvs, mut colors) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..nv {
        for s in 0..ns {
            shapes[s].push([s16(o), s16(o + 2), s16(o + 4)]);
            o += 8;
        }
        normals.push([s16(o), s16(o + 2), s16(o + 4)]);
        uvs.push([s16(o + 8), s16(o + 10)]);
        colors.push([d[o + 12], d[o + 13], d[o + 14], d[o + 15]]);
        o += 16;
    }
    if u32le(d, o) != 1 {
        bail!("PS2 icon: animation magic missing");
    }
    let frame_length = u32le(d, o + 4);
    let anim_speed = f32le(d, o + 8);
    let play_offset = u32le(d, o + 12);
    let nf = u32le(d, o + 16) as usize;
    o += 20;
    let mut frames = Vec::new();
    for _ in 0..nf {
        let id = try_u32(d, o)?;
        let nk = try_u32(d, o + 4)? as usize;
        o += 8;
        if d.len() < o + nk * 8 {
            bail!("PS2 icon frame truncated");
        }
        frames.push((id, (0..nk).map(|k| (f32le(d, o + k * 8), f32le(d, o + k * 8 + 4))).collect()));
        o += nk * 8;
    }
    let mut tex: Vec<u16> = Vec::with_capacity(16384);
    if tex_type & 8 != 0 {
        let size = try_u32(d, o)? as usize;
        o += 4;
        let end = o + size;
        if end > d.len() {
            bail!("PS2 icon texture truncated");
        }
        while o + 2 <= end && tex.len() < 16384 {
            let c = u16le(d, o) as usize;
            o += 2;
            if c & 0x8000 != 0 {
                let n = 0x10000 - c;
                if o + n * 2 > end {
                    bail!("PS2 icon RLE overrun");
                }
                tex.extend((0..n).map(|k| u16le(d, o + k * 2)));
                o += n * 2;
            } else {
                if o + 2 > end {
                    bail!("PS2 icon RLE overrun");
                }
                let v = u16le(d, o);
                o += 2;
                tex.extend(std::iter::repeat_n(v, c));
            }
        }
    } else {
        if d.len() < o + 32768 {
            bail!("PS2 icon texture truncated");
        }
        tex.extend((0..16384).map(|k| u16le(d, o + k * 2)));
    }
    if tex.len() < 16384 {
        bail!("PS2 icon texture short ({} texels)", tex.len());
    }
    let mut rgba = Vec::with_capacity(16384 * 4);
    for &v in &tex[..16384] {
        let c = |s: u16| (((v >> s) & 31) as u32 * 255 / 31) as u8;
        rgba.extend_from_slice(&[c(0), c(5), c(10), 255]);
    }
    Ok(Ps2Icon { tex_type, shapes, normals, uvs, colors, frame_length, anim_speed, play_offset, frames, texture: Image { w: 128, h: 128, rgba } })
}

/// Convert an icon to GLB: shape 0 is the base mesh, further shapes become morph targets.
/// Axes are converted from PS2 (y down) by rotating 180 degrees about X (y, z negated), which
/// keeps triangle winding. Non-indexed triangle list, vertex colours as COLOR_0.
pub fn ps2_icon_to_glb(ic: &Ps2Icon, name: &str) -> Result<Vec<u8>> {
    let mut b = Builder::default();
    let conv = |p: &[f32; 3]| [p[0], -p[1], -p[2]];
    let base: Vec<f32> = ic.shapes[0].iter().flat_map(|p| conv(p)).collect();
    let n = ic.shapes[0].len();
    let pos = b.f32s(&base, "VEC3", n, Some(34962), true);
    let nrm: Vec<f32> = ic
        .normals
        .iter()
        .flat_map(|p| {
            let q = conv(p);
            let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
            if l > 1e-6 { [q[0] / l, q[1] / l, q[2] / l] } else { [0.0, 0.0, 1.0] }
        })
        .collect();
    let nrm = b.f32s(&nrm, "VEC3", n, Some(34962), false);
    let uv: Vec<f32> = ic.uvs.iter().flat_map(|u| [u[0], u[1]]).collect();
    let uv = b.f32s(&uv, "VEC2", n, Some(34962), false);
    let col: Vec<f32> = ic.colors.iter().flat_map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0]).collect();
    let col = b.f32s(&col, "VEC4", n, Some(34962), false);
    let mut targets = Vec::new();
    for s in ic.shapes.iter().skip(1) {
        let delta: Vec<f32> = s.iter().zip(&ic.shapes[0]).flat_map(|(p, q)| {
            let (a, c) = (conv(p), conv(q));
            [a[0] - c[0], a[1] - c[1], a[2] - c[2]]
        }).collect();
        let t = b.f32s(&delta, "VEC3", n, Some(34962), true);
        targets.push(json!({"POSITION": t}));
    }
    let tex = b.image_png(&ic.texture.to_png()?, &format!("{name}_tex"));
    b.materials.push(json!({"name":name,"pbrMetallicRoughness":{"baseColorTexture":{"index":tex},"metallicFactor":0.0,"roughnessFactor":1.0},"doubleSided":true}));
    let mut prim = json!({"attributes":{"POSITION":pos,"NORMAL":nrm,"TEXCOORD_0":uv,"COLOR_0":col},"material":0,"mode":4});
    let mut mesh = json!({"name":name,"primitives":[]});
    if !targets.is_empty() {
        prim["targets"] = json!(targets);
        mesh["weights"] = json!(vec![0.0f32; targets.len()]);
    }
    mesh["primitives"] = json!([prim]);
    b.meshes.push(mesh);
    b.nodes.push(json!({"name":name,"mesh":0}));
    let frames: Vec<Value> = ic.frames.iter().map(|(s, k)| json!({"shape":s,"keys":k})).collect();
    b.glb(vec![0], json!({"source":"PS2 memory card icon","shapes":ic.shapes.len(),"frameLength":ic.frame_length,"animSpeed":ic.anim_speed,"playOffset":ic.play_offset,"frames":frames}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twiddle_order() {
        assert_eq!(twiddle(0, 0), 0);
        assert_eq!(twiddle(0, 1), 1);
        assert_eq!(twiddle(1, 0), 2);
        assert_eq!(twiddle(1, 1), 3);
        assert_eq!(twiddle(2, 0), 8);
    }

    #[test]
    fn gsgs_ct32() {
        let mut d = b"GSGS\x01\x00\x00\x01\x01\x01\x00\x00".to_vec();
        for i in 0..4u8 {
            d.extend_from_slice(&[0x80, i, 2, 3]);
        }
        let im = decode_gsgs(&d).unwrap();
        assert_eq!((im.w, im.h), (2, 2));
        assert_eq!(&im.rgba[4..8], &[1, 2, 3, 0x80]);
    }

    #[test]
    fn ds_parse() {
        let mut d = b"DS\0\0\x03\x00\xff\xff\xff\xff".to_vec();
        d.extend_from_slice(&[255, 128, 0]);
        let v = parse_ds(&d).unwrap();
        assert_eq!(v.levels, vec![255, 128, 0]);
        assert_eq!(v.graph().w, 3);
    }

    #[test]
    fn gf_sizes() {
        assert_eq!(gf_cell_size("AM220I22.GF", 1749726), Some((18, 22, 8837)));
        assert_eq!(gf_cell_size("AM226I32.GF", 3676192), Some((26, 32, 8837)));
        assert_eq!(gf_cell_size("SCE20I22.GF", 2138312), Some((22, 22, 8836)));
        assert_eq!(gf_cell_size("SCE24I26.GF", 2986568), Some((26, 26, 8836)));
        assert_eq!(gf_char(94 * 2 + 15), Some('\u{FF10}')); // row 3 cell 16 = fullwidth 0
        assert_eq!(gf_char(94 * 15), Some('\u{4E9C}')); // row 16 cell 1 = first kanji
    }

    #[test]
    fn pic_mixed_rle() {
        let mut d = vec![0u8; 104];
        d[0..4].copy_from_slice(&0x5380_F634u32.to_be_bytes());
        d[88..92].copy_from_slice(b"PICT");
        d[92..94].copy_from_slice(&3u16.to_be_bytes());
        d[94..96].copy_from_slice(&1u16.to_be_bytes());
        d.extend_from_slice(&[0, 8, 2, 0xe0]);
        d.extend_from_slice(&[0x81, 1, 2, 3, 0x00, 9, 8, 7]);
        let im = decode_softimage_pic(&d).unwrap();
        assert_eq!(im.rgba, vec![1, 2, 3, 255, 1, 2, 3, 255, 9, 8, 7, 255]);
    }

    #[test]
    fn icon_rle_tiny() {
        // 1 shape, 3 vertices, compressed texture: repeat 0x7fff 16384 times.
        let mut d = Vec::new();
        for v in [0x10000u32, 1, 0x0f, 0x3f80_0000, 3] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend(std::iter::repeat_n(0u8, 3 * 24));
        for v in [1u32, 1, 0x3f80_0000, 0, 1, 0, 1, 0, 0x3f80_0000] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&8u32.to_le_bytes());
        d.extend_from_slice(&0x2000u16.to_le_bytes());
        d.extend_from_slice(&0x7fffu16.to_le_bytes());
        d.extend_from_slice(&0x2000u16.to_le_bytes());
        d.extend_from_slice(&0x001fu16.to_le_bytes());
        let ic = parse_ps2_icon(&d).unwrap();
        assert_eq!(&ic.texture.rgba[0..4], &[255, 255, 255, 255]);
        assert_eq!(&ic.texture.rgba[16383 * 4..16384 * 4], &[255, 0, 0, 255]);
        assert!(ps2_icon_to_glb(&ic, "t").unwrap().starts_with(b"glTF"));
    }

    /// Runs on the real files when VF4_FS points at the extracted file system.
    #[test]
    fn real_files() {
        let Ok(fs) = std::env::var("VF4_FS") else { return };
        let fs = std::path::Path::new(&fs);
        let out = std::env::var("VF4_OUT").ok().map(std::path::PathBuf::from);
        let rd = |p: &str| std::fs::read(fs.join(p)).unwrap();
        let save = |n: &str, im: &Image| {
            if let Some(o) = &out {
                im.save_png(&o.join(n)).unwrap();
            }
        };
        let mut n_ntx = 0;
        for dir in ["VA_NAMES_JP", "VA_NAMES_US"] {
            let mut names: Vec<_> = std::fs::read_dir(fs.join(dir)).unwrap().map(|e| e.unwrap().path()).collect();
            names.sort();
            for p in names {
                let r = decode_ntx(&std::fs::read(&p).unwrap()).unwrap();
                assert_eq!(r.text.chars().count(), r.advances.len(), "{p:?}");
                let stem = p.file_stem().unwrap().to_string_lossy().to_string();
                if stem.ends_with("00") {
                    save(&format!("ntx_{dir}_{stem}.png"), &r.image);
                }
                n_ntx += 1;
            }
        }
        assert_eq!(n_ntx, 510);
        for f in ["_BETA.GS", "_RK_BASE.GS"] {
            save(&format!("{f}.png"), &decode_gsgs(&rd(f)).unwrap());
        }
        save("_GAM_CON_BAR.png", &decode_softimage_pic(&rd("_GAM_CON_BAR.PIC")).unwrap());
        let a = decode_pvr(&rd("EF_SNOW.PVR")).unwrap();
        assert_eq!(a.rgba, decode_pvr(&rd("EF_SNOW.BIN")).unwrap().rgba);
        save("EF_SNOW.png", &a);
        for f in ["SMALL_HIT.DS", "LARGE_HIT.DS"] {
            let v = parse_ds(&rd(f)).unwrap();
            assert_eq!(v.frames, 128);
            save(&format!("{f}.png"), &v.graph());
        }
        for f in ["AM220I22.GF", "AM226I32.GF", "SCE20I22.GF", "SCE24I26.GF"] {
            let d = rd(f);
            let (w, h, _) = gf_cell_size(f, d.len()).unwrap();
            save(&format!("{f}.png"), &gf_atlas(&d, w, h).unwrap());
        }
        for f in ["ACTION", "AI", "HDD", "PLAYER", "REPLAY", "SYSTEM"] {
            let ic = parse_ps2_icon(&rd(&format!("CARD_ICON/{f}.ICO"))).unwrap();
            assert_eq!(ic.shapes[0].len() % 3, 0);
            let glb = ps2_icon_to_glb(&ic, f).unwrap();
            if let Some(o) = &out {
                write_file(&o.join(format!("{f}.glb")), &glb).unwrap();
                save(&format!("{f}_ico.png"), &ic.texture);
            }
        }
    }
}

//! 2D UI layout files: DSP (one sprite sheet layout with frames), DSA (array of DSPs),
//! DSX (DSA plus the PTI atlases it references, the form the game loads).
//!
//! DSP layout (all little endian):
//!   0x00 "DSP\0"
//!   0x04 u16 version   0x0100 / 0x0113 / 0x0120; bit 15 (0x8000) = "compiled" frame records
//!   0x06 u16 nparts
//!   0x08 u16 nframes
//!   0x0a u16 screen width (512)   0x0c u16 screen height (448)   0x0e u16 unknown
//!   0x10 nparts * 0x70 part records:
//!        char scr[32]   source script name ("*.scr")
//!        char name[32]  part (cel) name ("*.gs" or "*.pic")
//!        char tex[32]   atlas image name ("_*.gs"), resolved against DSX names or loose "_*.PTI"
//!        u16 u, v, w, h  source rectangle in texels in the atlas
//!        i16 extra[4]    unknown, constant per file (editor data)
//!   then nframes * (0x10 + nparts * 0x20) frame records:
//!        frame header: u16 1, u16 80, u32 unk, u16 count, u16 512, u16 448, u16 unk
//!          (count is the number of compiled draw records at the start of the slot list in
//!          compiled files; other header fields look like editor leftovers)
//!        nparts slots of 32 bytes. Two layouts:
//!        "slot" (uncompiled, and slots >= count in compiled files), one per part:
//!          u32 flags (bit0 visible, bit2 h-flip, bit3 v-flip), i16 x, i16 y (top-left of the
//!          part relative to the screen centre), i16 pivot_x-512, i16 pivot_y-512 (pivot in
//!          part-local texels, stored minus 512), f32 scale_x, f32 scale_y, 12 bytes unknown
//!        "draw" (compiled, slots < count), in draw order, visible sprites only:
//!          u32 flags, i16 x0, x1, y0, y1 (destination rect relative to screen centre; x0 > x1 or
//!          y0 > y1 means mirrored), u16 u0, u1, v0, v1 (texels * 16), i16 pivot_x-512,
//!          i16 pivot_y-512, u16 part index, u16 unk (18), u32 unk
//! DSA: u32 n, n * u32 offsets (relative to DSA start) to DSPs, 0xFF padding to 16 bytes.
//! DSX: "DSX\0", u32 0x100, u32 n, u32 -1, n * u32 offsets to char[32] image names,
//!      (n+1) * u32 data offsets: data[0] = DSA block, data[1..=n] = PTI images for names[0..n].

#![allow(dead_code)]

use crate::texture::{Image, decode_raw_image};
use crate::util::*;
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::collections::HashMap;

pub const SLOT_SIZE: usize = 0x20;
pub const PART_SIZE: usize = 0x70;

#[derive(Clone, Debug)]
pub struct Part {
    pub scr: String,
    pub name: String,
    pub tex: String,
    pub u: u16,
    pub v: u16,
    pub w: u16,
    pub h: u16,
    pub extra: [i16; 4],
}

/// A normalised draw command. Coordinates are relative to the screen centre.
/// x0 > x1 (or y0 > y1) means the sprite is mirrored in that axis.
#[derive(Clone, Debug, PartialEq)]
pub struct Sprite {
    pub part: usize,
    pub flags: u32,
    pub x0: i32,
    pub x1: i32,
    pub y0: i32,
    pub y1: i32,
    /// Source rect in texels (u0,v0)-(u1,v1).
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub pivot: (i32, i32),
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub header: [u16; 8],
    /// Sprites to draw, in draw order (first = back).
    pub sprites: Vec<Sprite>,
}

#[derive(Clone, Debug)]
pub struct Dsp {
    pub version: u16,
    pub compiled: bool,
    pub screen_w: u16,
    pub screen_h: u16,
    pub unk_hdr: u16,
    pub parts: Vec<Part>,
    pub frames: Vec<Frame>,
    /// Bytes consumed from the DSP start.
    pub size: usize,
}

pub struct Dsx<'a> {
    pub names: Vec<String>,
    pub dsps: Vec<Dsp>,
    /// Raw PTI bytes per name (decode with `decode_raw_image`).
    pub images: Vec<&'a [u8]>,
}

fn need(d: &[u8], end: usize) -> Result<()> {
    if end > d.len() {
        bail!("truncated: need {end:#x} bytes, have {:#x}", d.len());
    }
    Ok(())
}

fn i16le(d: &[u8], o: usize) -> i32 {
    u16le(d, o) as i16 as i32
}

/// Parse one DSP starting at `off` in `d`.
pub fn parse_dsp(d: &[u8], off: usize) -> Result<Dsp> {
    need(d, off + 16)?;
    if &d[off..off + 4] != b"DSP\0" {
        bail!("not a DSP block at {off:#x}");
    }
    let version = u16le(d, off + 4);
    let np = u16le(d, off + 6) as usize;
    let nf = u16le(d, off + 8) as usize;
    let compiled = version & 0x8000 != 0;
    let end = off + 16 + np * PART_SIZE + nf * (16 + np * SLOT_SIZE);
    need(d, end)?;
    let mut parts = Vec::with_capacity(np);
    let mut p = off + 16;
    for _ in 0..np {
        let r = p + 96;
        parts.push(Part {
            scr: cstr(&d[p..p + 32], 0),
            name: cstr(&d[p + 32..p + 64], 0),
            tex: cstr(&d[p + 64..p + 96], 0),
            u: u16le(d, r),
            v: u16le(d, r + 2),
            w: u16le(d, r + 4),
            h: u16le(d, r + 6),
            extra: [
                u16le(d, r + 8) as i16,
                u16le(d, r + 10) as i16,
                u16le(d, r + 12) as i16,
                u16le(d, r + 14) as i16,
            ],
        });
        p += PART_SIZE;
    }
    let mut frames = Vec::with_capacity(nf);
    for _ in 0..nf {
        let mut header = [0u16; 8];
        for (i, h) in header.iter_mut().enumerate() {
            *h = u16le(d, p + i * 2);
        }
        let count = if compiled { (header[4] as usize).min(np) } else { 0 };
        let mut sprites = Vec::new();
        for i in 0..np {
            let q = p + 16 + i * SLOT_SIZE;
            let flags = u32le(d, q);
            if i < count {
                let part = u16le(d, q + 24) as usize;
                if part >= np {
                    bail!("draw record part index {part} out of range");
                }
                sprites.push(Sprite {
                    part,
                    flags,
                    x0: i16le(d, q + 4),
                    x1: i16le(d, q + 6),
                    y0: i16le(d, q + 8),
                    y1: i16le(d, q + 10),
                    u0: u16le(d, q + 12) as f32 / 16.0,
                    u1: u16le(d, q + 14) as f32 / 16.0,
                    v0: u16le(d, q + 16) as f32 / 16.0,
                    v1: u16le(d, q + 18) as f32 / 16.0,
                    pivot: (i16le(d, q + 20) + 512, i16le(d, q + 22) + 512),
                });
            } else if !compiled && flags & 1 != 0 {
                let pt = &parts[i];
                let (x, y) = (i16le(d, q + 4), i16le(d, q + 6));
                let (sx, sy) = (f32le(d, q + 12), f32le(d, q + 16));
                let sx = if sx.is_finite() && sx.abs() < 64.0 { sx } else { 1.0 };
                let sy = if sy.is_finite() && sy.abs() < 64.0 { sy } else { 1.0 };
                let w = (pt.w as f32 * sx).round() as i32;
                let h = (pt.h as f32 * sy).round() as i32;
                let (mut x0, mut x1, mut y0, mut y1) = (x, x + w, y, y + h);
                if flags & 4 != 0 {
                    std::mem::swap(&mut x0, &mut x1);
                }
                if flags & 8 != 0 {
                    std::mem::swap(&mut y0, &mut y1);
                }
                sprites.push(Sprite {
                    part: i,
                    flags,
                    x0,
                    x1,
                    y0,
                    y1,
                    u0: pt.u as f32,
                    v0: pt.v as f32,
                    u1: (pt.u + pt.w) as f32,
                    v1: (pt.v + pt.h) as f32,
                    pivot: (i16le(d, q + 8) + 512, i16le(d, q + 10) + 512),
                });
            }
        }
        frames.push(Frame { header, sprites });
        p += 16 + np * SLOT_SIZE;
    }
    Ok(Dsp {
        version,
        compiled,
        screen_w: u16le(d, off + 10),
        screen_h: u16le(d, off + 12),
        unk_hdr: u16le(d, off + 14),
        parts,
        frames,
        size: end - off,
    })
}

/// Parse a DSA block (u32 count + offsets + DSPs) starting at `off`.
/// Returns the DSPs and the end offset of the last one.
pub fn parse_dsa_at(d: &[u8], off: usize) -> Result<(Vec<Dsp>, usize)> {
    need(d, off + 4)?;
    let n = u32le(d, off) as usize;
    if n == 0 || n > 4096 {
        bail!("implausible DSA count {n}");
    }
    need(d, off + 4 + n * 4)?;
    let mut out = Vec::with_capacity(n);
    let mut end = off;
    for i in 0..n {
        let o = off + u32le(d, off + 4 + i * 4) as usize;
        let dsp = parse_dsp(d, o)?;
        end = end.max(o + dsp.size);
        out.push(dsp);
    }
    Ok((out, end))
}

pub fn parse_dsa(d: &[u8]) -> Result<Vec<Dsp>> {
    Ok(parse_dsa_at(d, 0)?.0)
}

pub fn parse_dsx(d: &[u8]) -> Result<Dsx<'_>> {
    need(d, 16)?;
    if &d[0..4] != b"DSX\0" {
        bail!("not a DSX file");
    }
    let n = u32le(d, 8) as usize;
    if n > 4096 {
        bail!("implausible DSX count {n}");
    }
    need(d, 16 + n * 8 + 4)?;
    let mut names = Vec::with_capacity(n);
    for i in 0..n {
        let o = u32le(d, 16 + i * 4) as usize;
        need(d, o + 1)?;
        names.push(cstr(&d[o..(o + 32).min(d.len())], 0));
    }
    let db = 16 + n * 4;
    let data: Vec<usize> = (0..=n).map(|i| u32le(d, db + i * 4) as usize).collect();
    let (dsps, _) = parse_dsa_at(d, data[0])?;
    let mut images = Vec::with_capacity(n);
    for i in 1..=n {
        let s = data[i];
        let e = if i < n { data[i + 1] } else { d.len() };
        if s > e || e > d.len() {
            bail!("bad DSX image range {s:#x}..{e:#x}");
        }
        images.push(&d[s..e]);
    }
    Ok(Dsx { names, dsps, images })
}

/// Lower-case key used to match part texture names with DSX names / loose files.
pub fn tex_key(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

/// Loose file name for a texture reference: "_adv_log_am2.gs" -> "_ADV_LOG_AM2.PTI".
pub fn loose_pti_name(tex: &str) -> String {
    let stem = tex.rsplit_once('.').map(|(s, _)| s).unwrap_or(tex);
    format!("{}.PTI", stem.to_ascii_uppercase())
}

/// Decode all DSX images into a texture map keyed by `tex_key(name)`.
/// Images that fail to decode are skipped.
pub fn dsx_textures(dsx: &Dsx) -> HashMap<String, Image> {
    let mut m = HashMap::new();
    for (n, raw) in dsx.names.iter().zip(&dsx.images) {
        if let Ok(img) = decode_raw_image(raw) {
            m.insert(tex_key(n), img);
        }
    }
    m
}

/// Distinct texture names referenced by a DSP.
pub fn dsp_textures(dsp: &Dsp) -> Vec<String> {
    let mut v: Vec<String> = dsp.parts.iter().map(|p| p.tex.clone()).collect();
    v.sort();
    v.dedup();
    v
}

pub fn dsp_to_json(dsp: &Dsp) -> Value {
    let parts: Vec<Value> = dsp
        .parts
        .iter()
        .map(|p| {
            json!({"scr": p.scr, "name": p.name, "tex": p.tex,
                   "rect": [p.u, p.v, p.w, p.h], "extra": p.extra})
        })
        .collect();
    let frames: Vec<Value> = dsp
        .frames
        .iter()
        .map(|f| {
            let s: Vec<Value> = f
                .sprites
                .iter()
                .map(|s| {
                    json!({"part": s.part, "flags": s.flags,
                           "dst": [s.x0, s.y0, s.x1, s.y1],
                           "src": [s.u0, s.v0, s.u1, s.v1],
                           "hflip": s.x0 > s.x1, "vflip": s.y0 > s.y1,
                           "pivot": [s.pivot.0, s.pivot.1]})
                })
                .collect();
            json!({"header": f.header, "sprites": s})
        })
        .collect();
    json!({
        "version": dsp.version, "compiled": dsp.compiled,
        "screen": [dsp.screen_w, dsp.screen_h], "unk": dsp.unk_hdr,
        "script": dsp.parts.first().map(|p| p.scr.clone()).unwrap_or_default(),
        "textures": dsp_textures(dsp),
        "parts": parts, "frames": frames,
    })
}

pub fn dsx_to_json(dsx: &Dsx) -> Value {
    json!({
        "images": dsx.names,
        "layouts": dsx.dsps.iter().map(dsp_to_json).collect::<Vec<_>>(),
    })
}

/// Draw one sprite onto `canvas` (straight alpha "over", nearest sampling).
/// Screen origin (0,0) of the sprite coordinates is the canvas centre.
pub fn draw_sprite(canvas: &mut Image, tex: &Image, s: &Sprite) {
    draw_sprite_mode(canvas, tex, s, false)
}

/// Like `draw_sprite`; `additive` adds src * src_alpha to the destination instead.
pub fn draw_sprite_mode(canvas: &mut Image, tex: &Image, s: &Sprite, additive: bool) {
    let (cx, cy) = (canvas.w as i32 / 2, canvas.h as i32 / 2);
    let (dx0, dx1) = (s.x0.min(s.x1), s.x0.max(s.x1));
    let (dy0, dy1) = (s.y0.min(s.y1), s.y0.max(s.y1));
    let (dw, dh) = (dx1 - dx0, dy1 - dy0);
    if dw <= 0 || dh <= 0 {
        return;
    }
    let (hf, vf) = (s.x0 > s.x1, s.y0 > s.y1);
    let (su, sv) = (s.u1 - s.u0, s.v1 - s.v0);
    for py in dy0..dy1 {
        let ty = py + cy;
        if ty < 0 || ty >= canvas.h as i32 {
            continue;
        }
        let mut fy = (py - dy0) as f32 + 0.5;
        if vf {
            fy = dh as f32 - fy;
        }
        let v = (s.v0 + fy * sv / dh as f32).floor() as i32;
        if v < 0 || v >= tex.h as i32 {
            continue;
        }
        for px in dx0..dx1 {
            let tx = px + cx;
            if tx < 0 || tx >= canvas.w as i32 {
                continue;
            }
            let mut fx = (px - dx0) as f32 + 0.5;
            if hf {
                fx = dw as f32 - fx;
            }
            let u = (s.u0 + fx * su / dw as f32).floor() as i32;
            if u < 0 || u >= tex.w as i32 {
                continue;
            }
            let si = (v as usize * tex.w as usize + u as usize) * 4;
            let di = (ty as usize * canvas.w as usize + tx as usize) * 4;
            if additive {
                blend_add(&mut canvas.rgba[di..di + 4], &tex.rgba[si..si + 4]);
            } else {
                blend_over(&mut canvas.rgba[di..di + 4], &tex.rgba[si..si + 4]);
            }
        }
    }
}

fn blend_add(dst: &mut [u8], src: &[u8]) {
    let a = src[3] as u32;
    for c in 0..3 {
        dst[c] = (dst[c] as u32 + src[c] as u32 * a / 255).min(255) as u8;
    }
    dst[3] = dst[3].max(src[3]);
}

fn blend_over(dst: &mut [u8], src: &[u8]) {
    let sa = src[3] as u32;
    if sa == 0 {
        return;
    }
    let da = dst[3] as u32;
    let oa = sa * 255 + da * (255 - sa); // scaled by 255
    if oa == 0 {
        return;
    }
    for c in 0..3 {
        let v = (src[c] as u32 * sa * 255 + dst[c] as u32 * da * (255 - sa)) / oa;
        dst[c] = v.min(255) as u8;
    }
    dst[3] = (oa / 255).min(255) as u8;
}

/// One layer of a composited screen. Many UI cels are authored at the screen centre and moved
/// by game code at run time; `offset` (pixels) emulates that. `additive` selects additive
/// blending (used by glow cels such as gam_con_light / sel_hikari whose textures have an
/// opaque black background); the blend mode is not stored in the layout files.
#[derive(Clone, Copy)]
pub struct Layer<'a> {
    pub dsp: &'a Dsp,
    pub frame: usize,
    pub offset: (i32, i32),
    pub additive: bool,
}

impl<'a> Layer<'a> {
    pub fn new(dsp: &'a Dsp, frame: usize) -> Self {
        Layer { dsp, frame, offset: (0, 0), additive: false }
    }
}

/// Composite several (dsp, frame) layers in order onto one canvas of `w` x `h`
/// filled with `bg`. Missing textures are drawn as magenta outlines.
/// Returns the image and the list of texture names that were missing.
pub fn render_layers(
    layers: &[(&Dsp, usize)],
    textures: &HashMap<String, Image>,
    w: u32,
    h: u32,
    bg: [u8; 4],
) -> (Image, Vec<String>) {
    let l: Vec<Layer> = layers.iter().map(|&(d, f)| Layer::new(d, f)).collect();
    render_layers_ex(&l, textures, w, h, bg)
}

pub fn render_layers_ex(
    layers: &[Layer],
    textures: &HashMap<String, Image>,
    w: u32,
    h: u32,
    bg: [u8; 4],
) -> (Image, Vec<String>) {
    let mut canvas = Image { w, h, rgba: bg.repeat((w * h) as usize) };
    let mut missing = Vec::new();
    for layer in layers {
        let dsp = layer.dsp;
        let Some(frame) = dsp.frames.get(layer.frame) else { continue };
        for s in &frame.sprites {
            let mut s = s.clone();
            s.x0 += layer.offset.0;
            s.x1 += layer.offset.0;
            s.y0 += layer.offset.1;
            s.y1 += layer.offset.1;
            let tex = &dsp.parts[s.part].tex;
            match textures.get(&tex_key(tex)) {
                Some(img) => draw_sprite_mode(&mut canvas, img, &s, layer.additive),
                None => {
                    if !missing.contains(tex) {
                        missing.push(tex.clone());
                    }
                    outline(&mut canvas, &s);
                }
            }
        }
    }
    (canvas, missing)
}

/// Composite one frame of one DSP at its header screen size on a transparent canvas.
pub fn render_frame(dsp: &Dsp, frame: usize, textures: &HashMap<String, Image>) -> Image {
    let (w, h) = (dsp.screen_w.max(1) as u32, dsp.screen_h.max(1) as u32);
    render_layers(&[(dsp, frame)], textures, w, h, [0, 0, 0, 0]).0
}

fn outline(canvas: &mut Image, s: &Sprite) {
    let (cx, cy) = (canvas.w as i32 / 2, canvas.h as i32 / 2);
    let (x0, x1) = (s.x0.min(s.x1) + cx, s.x0.max(s.x1) + cx - 1);
    let (y0, y1) = (s.y0.min(s.y1) + cy, s.y0.max(s.y1) + cy - 1);
    let mut put = |x: i32, y: i32| {
        if x >= 0 && y >= 0 && x < canvas.w as i32 && y < canvas.h as i32 {
            let i = (y as usize * canvas.w as usize + x as usize) * 4;
            canvas.rgba[i..i + 4].copy_from_slice(&[255, 0, 255, 255]);
        }
    };
    for x in x0..=x1 {
        put(x, y0);
        put(x, y1);
    }
    for y in y0..=y1 {
        put(x0, y);
        put(x1, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name32(s: &str) -> [u8; 32] {
        let mut b = [0u8; 32];
        b[..s.len()].copy_from_slice(s.as_bytes());
        b
    }

    /// Build a 1-part, 1-frame DSP in either layout.
    fn build(compiled: bool) -> Vec<u8> {
        let mut d = b"DSP\0".to_vec();
        let ver: u16 = if compiled { 0x8120 } else { 0x0120 };
        for v in [ver, 1, 1, 512, 448, 18] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&name32("a.scr"));
        d.extend_from_slice(&name32("a.gs"));
        d.extend_from_slice(&name32("_a.gs"));
        for v in [2u16, 1, 4, 2, 0, 0, 0, 0] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        for v in [1u16, 80, 0, 0, if compiled { 1 } else { 0 }, 512, 448, 18] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&5u32.to_le_bytes()); // visible + hflip
        if compiled {
            for v in [-252i16, -256, -224, -222] {
                d.extend_from_slice(&v.to_le_bytes());
            }
            for v in [32u16, 96, 16, 48] {
                d.extend_from_slice(&v.to_le_bytes());
            }
            for v in [-510i16, -511, 0, 18] {
                d.extend_from_slice(&v.to_le_bytes());
            }
            d.extend_from_slice(&0u32.to_le_bytes());
        } else {
            for v in [-256i16, -224, -510, -511] {
                d.extend_from_slice(&v.to_le_bytes());
            }
            d.extend_from_slice(&1f32.to_le_bytes());
            d.extend_from_slice(&1f32.to_le_bytes());
            d.extend_from_slice(&[0u8; 12]);
        }
        d
    }

    #[test]
    fn both_layouts_normalise_identically() {
        let a = parse_dsp(&build(false), 0).unwrap();
        let b = parse_dsp(&build(true), 0).unwrap();
        assert_eq!(a.size, build(false).len());
        assert!(!a.compiled && b.compiled);
        assert_eq!(a.parts[0].tex, "_a.gs");
        assert_eq!(a.frames[0].sprites, b.frames[0].sprites);
        let s = &a.frames[0].sprites[0];
        assert_eq!((s.x0, s.x1, s.y0, s.y1), (-252, -256, -224, -222));
        assert_eq!(s.pivot, (2, 1));
    }

    #[test]
    fn render_flipped_sprite() {
        let dsp = parse_dsp(&build(true), 0).unwrap();
        // 8x4 texture, texel (u,v) red = u*10, green = v*10
        let mut rgba = Vec::new();
        for v in 0..4u8 {
            for u in 0..8u8 {
                rgba.extend_from_slice(&[u * 10, v * 10, 0, 255]);
            }
        }
        let mut tex = HashMap::new();
        tex.insert(tex_key("_A.gs"), Image { w: 8, h: 4, rgba });
        let img = render_frame(&dsp, 0, &tex);
        assert_eq!((img.w, img.h), (512, 448));
        let px = |x: usize, y: usize| &img.rgba[(y * 512 + x) * 4..(y * 512 + x) * 4 + 4];
        // dst x 0..4 (canvas), mirrored: leftmost pixel samples u=5
        assert_eq!(px(0, 0), &[50, 10, 0, 255]);
        assert_eq!(px(3, 1), &[20, 20, 0, 255]);
        assert_eq!(px(4, 0)[3], 0);
    }

    #[test]
    fn dsa_and_names() {
        let dsp = build(false);
        let mut d = vec![];
        d.extend_from_slice(&1u32.to_le_bytes());
        d.extend_from_slice(&16u32.to_le_bytes());
        d.extend_from_slice(&[0xff; 8]);
        d.extend_from_slice(&dsp);
        let v = parse_dsa(&d).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(loose_pti_name("_adv_log_am2.gs"), "_ADV_LOG_AM2.PTI");
        let j = dsp_to_json(&v[0]);
        assert_eq!(j["frames"][0]["sprites"][0]["hflip"], true);
    }

    /// Renders real game files when VF4_FS (extracted fs dir) and LAYOUT_OUT are set:
    /// `VF4_FS=... LAYOUT_OUT=... cargo test render_real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn render_real() {
        let fs = std::path::PathBuf::from(std::env::var("VF4_FS").unwrap());
        let out = std::path::PathBuf::from(std::env::var("LAYOUT_OUT").unwrap());
        std::fs::create_dir_all(&out).unwrap();
        let load_loose = |m: &mut HashMap<String, Image>, dsp: &Dsp| {
            for t in dsp_textures(dsp) {
                if m.contains_key(&tex_key(&t)) {
                    continue;
                }
                if let Ok(b) = std::fs::read(fs.join(loose_pti_name(&t))) {
                    if let Ok(img) = decode_raw_image(&b) {
                        m.insert(tex_key(&t), img);
                    }
                }
            }
        };
        let mut all = Vec::new();
        for e in std::fs::read_dir(&fs).unwrap().chain(std::fs::read_dir(fs.join("SEL")).unwrap()) {
            let p = e.unwrap().path();
            let ext = p.extension().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            if ["DSX", "DSA", "DSP"].contains(&ext.as_str()) {
                all.push(p);
            }
        }
        all.sort();
        for p in all {
            let b = std::fs::read(&p).unwrap();
            let stem = p.file_name().unwrap().to_string_lossy().replace('.', "_");
            let (dsps, mut tex, json) = match p.extension().unwrap().to_str().unwrap() {
                "DSX" => {
                    let x = parse_dsx(&b).unwrap();
                    let t = dsx_textures(&x);
                    assert_eq!(t.len(), x.names.len(), "{stem}: undecodable image");
                    for (k, img) in &t {
                        img.save_png(&out.join(format!("{stem}__img_{k}.png"))).unwrap();
                    }
                    (x.dsps.clone(), t, dsx_to_json(&x))
                }
                "DSA" => {
                    let v = parse_dsa(&b).unwrap();
                    let j = Value::Array(v.iter().map(dsp_to_json).collect());
                    (v, HashMap::new(), j)
                }
                _ => {
                    let v = parse_dsp(&b, 0).unwrap();
                    assert_eq!(v.size, b.len());
                    let j = dsp_to_json(&v);
                    (vec![v], HashMap::new(), j)
                }
            };
            std::fs::write(out.join(format!("{stem}.json")), serde_json::to_vec_pretty(&json).unwrap())
                .unwrap();
            let mut nmiss = 0;
            for (i, d) in dsps.iter().enumerate() {
                load_loose(&mut tex, d);
                for f in 0..d.frames.len() {
                    let (img, miss) = render_layers(&[(d, f)], &tex, 512, 448, [24, 24, 32, 255]);
                    nmiss += miss.len();
                    img.save_png(&out.join(format!("{stem}_{i:02}_f{f:03}.png"))).unwrap();
                }
            }
            println!("{stem}: {} layouts, missing textures {nmiss}", dsps.len());
        }
    }

    /// Composite multi-layer screens (in-game HUD) from DSP_INGAME_E.DSX.
    #[test]
    #[ignore]
    fn render_hud() {
        let fs = std::path::PathBuf::from(std::env::var("VF4_FS").unwrap());
        let out = std::path::PathBuf::from(std::env::var("LAYOUT_OUT").unwrap());
        let b = std::fs::read(fs.join("DSP_INGAME_E.DSX")).unwrap();
        let x = parse_dsx(&b).unwrap();
        let t = dsx_textures(&x);
        let l = &x.dsps;
        // Absolutely positioned console parts; the lens glow is additive. Cels authored at the
        // origin (faces, digits, win marks, bars) need run-time anchors and are left out.
        let mut glow = Layer::new(&l[5], 0);
        glow.additive = true;
        let layers = [Layer::new(&l[1], 0), Layer::new(&l[4], 4), Layer::new(&l[3], 0)];
        let (img, miss) = render_layers_ex(&layers, &t, 512, 448, [40, 60, 90, 255]);
        assert!(miss.is_empty());
        img.save_png(&out.join("hud_console.png")).unwrap();
        let (img, miss) = render_layers_ex(&[glow], &t, 512, 448, [40, 60, 90, 255]);
        assert!(miss.is_empty());
        img.save_png(&out.join("hud_light_additive.png")).unwrap();
    }
}

//! Texture decoding: TEX2/TEX1 texture banks, raw single-image TEX/PTI,
//! 16-bit VQM/P16 screens. Output is straight RGBA8.

use crate::util::*;
use anyhow::{Result, bail};
use std::path::Path;

#[derive(Clone)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    /// 0 = opaque, 1 = on/off alpha (cutout), 2 = smooth alpha (blend or gloss factor).
    pub fn alpha_kind(&self) -> u8 {
        let (mut soft, mut any, mut n) = (0usize, false, 0usize);
        for p in self.rgba.chunks_exact(4) {
            n += 1;
            if p[3] < 250 {
                any = true;
                if p[3] > 16 {
                    soft += 1;
                }
            }
        }
        if !any {
            0
        } else if soft * 50 < n {
            1
        } else {
            2
        }
    }

    pub fn to_png(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.w, self.h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(png::Compression::Fast);
            let mut w = enc.write_header()?;
            w.write_image_data(&self.rgba)?;
        }
        Ok(out)
    }

    pub fn save_png(&self, path: &Path) -> Result<()> {
        write_file(path, &self.to_png()?)
    }
}

/// PS2 GS alpha: 0x80 == opaque. Values above 0x80 are treated as opaque too.
#[inline]
/// UI images (PTI files, DSX atlases, LZX portraits) store alpha on the full 0..255 scale (every one
/// of them has values above 0x80); the game draws them so that 255 is opaque. `full = true` keeps it.
fn conv_alpha(a: u8, full: bool) -> u8 {
    if full { a } else { ps2_alpha(a) }
}

fn ps2_alpha(a: u8) -> u8 {
    if a >= 0x80 { 255 } else { a * 2 }
}

/// Undo the PS2 CSM1 CLUT layout (swap entries 8..15 and 16..23 in each 32 block).
fn unswizzle_clut(p: &[[u8; 4]]) -> Vec<[u8; 4]> {
    (0..p.len())
        .map(|i| {
            let j = (i & !0x18) | ((i & 0x08) << 1) | ((i & 0x10) >> 1);
            p[j]
        })
        .collect()
}

fn read_palette(d: &[u8], off: usize, n: usize) -> Result<Vec<[u8; 4]>> {
    if off + n * 4 > d.len() {
        bail!("palette out of range");
    }
    Ok((0..n).map(|i| [d[off + i * 4], d[off + i * 4 + 1], d[off + i * 4 + 2], d[off + i * 4 + 3]]).collect())
}

fn index_image(w: u32, h: u32, bpp: u32, pal: &[[u8; 4]], pix: &[u8], full: bool) -> Result<Image> {
    let n = (w * h) as usize;
    let need = if bpp == 4 { n.div_ceil(2) } else { n };
    if pix.len() < need {
        bail!("pixel data truncated ({} < {need})", pix.len());
    }
    let mut rgba = Vec::with_capacity(n * 4);
    for i in 0..n {
        let idx = if bpp == 8 { pix[i] as usize } else { ((pix[i >> 1] >> ((i & 1) * 4)) & 15) as usize };
        let c = pal.get(idx).copied().unwrap_or([255, 0, 255, 0x80]);
        rgba.extend_from_slice(&[c[0], c[1], c[2], conv_alpha(c[3], full)]);
    }
    Ok(Image { w, h, rgba })
}

/// Neighbour differences in both axes and all four channels. UI atlases can
/// encode their shape mostly in alpha. GS rows can also have nearly constant
/// RGB horizontally while alternating wildly vertically (SELECTOR's borders);
/// a horizontal RGB-only score mistakes those scrambled rows for smooth art.
fn roughness(img: &Image) -> u64 {
    let (w, h) = (img.w as usize, img.h as usize);
    let mut s = 0u64;
    for y in 0..h {
        for x in 0..w {
            let a = &img.rgba[(y * w + x) * 4..];
            for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                if nx < w && ny < h {
                    let b = &img.rgba[(ny * w + nx) * 4..];
                    s += (0..4).map(|c| (a[c] as i32 - b[c] as i32).unsigned_abs() as u64).sum::<u64>();
                }
            }
        }
    }
    s
}

/// Decode 8bpp, trying both linear and CSM1-swizzled CLUT; keep the smoother result.
fn index_image_auto(w: u32, h: u32, bpp: u32, pal: &[[u8; 4]], pix: &[u8], full: bool) -> Result<Image> {
    let a = index_image(w, h, bpp, pal, pix, full)?;
    if bpp == 4 {
        // (Evolution's 4-bit UI atlases, DSP_MESSAGE's letters, keep their pixels in the GS's PSMT4 order)
        let Some(lin) = unswizzle(w, h, 4, pix) else { return Ok(a) };
        let c = index_image(w, h, bpp, pal, &lin, full)?;
        return Ok(if roughness(&c) < roughness(&a) * 7 / 10 { c } else { a });
    }
    if bpp != 8 || pal.len() < 256 {
        return Ok(a);
    }
    let b = index_image(w, h, bpp, &unswizzle_clut(pal), pix, full)?;
    let a = if roughness(&b) < roughness(&a) * 7 / 10 { b } else { a };
    // (Evolution's UI images, EVOLOGO.PTI and the DSX atlases, keep their pixels in the GS's PSMT8 order)
    let Some(lin) = unswizzle8(w, h, pix) else { return Ok(a) };
    let c = index_image(w, h, bpp, pal, &lin, full)?;
    Ok(if roughness(&c) < roughness(&a) * 7 / 10 { c } else { a })
}

/// 8-bit pixels stored as the GS keeps PSMT8 (a 16 x 16 block's columns interleaved, uploaded as PSMCT32) back in
/// rows; None when the size is not whole blocks.
fn unswizzle8(w: u32, h: u32, pix: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = (w as usize, h as usize);
    if w % 16 != 0 || h % 4 != 0 || pix.len() < w * h {
        return None;
    }
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let block = (y & !0xf) * w + (x & !0xf) * 2;
            let swap = ((y + 2) >> 2 & 1) * 4;
            let row = (((y & !3) >> 1) + (y & 1)) & 7;
            let column = row * w * 2 + ((x + swap) & 7) * 4;
            let byte = ((y >> 1) & 1) + ((x >> 2) & 2);
            out[y * w + x] = *pix.get(block + column + byte)?;
        }
    }
    Some(out)
}

/// GS memory: a page's blocks (PSMCT32: 8 x 4 blocks of 8 x 8, PSMT8 the same of 16 x 16; PSMT4: 4 x 8 of 32 x 16)
const BLOCKS32: [[usize; 8]; 4] = [
    [0, 1, 4, 5, 16, 17, 20, 21],
    [2, 3, 6, 7, 18, 19, 22, 23],
    [8, 9, 12, 13, 24, 25, 28, 29],
    [10, 11, 14, 15, 26, 27, 30, 31],
];
const BLOCKS4: [[usize; 4]; 8] = [
    [0, 2, 8, 10],
    [1, 3, 9, 11],
    [4, 6, 12, 14],
    [5, 7, 13, 15],
    [16, 18, 24, 26],
    [17, 19, 25, 27],
    [20, 22, 28, 30],
    [21, 23, 29, 31],
];
/// A PSMCT32 column's 8 x 2 pixels' words
const COLUMN32: [[usize; 8]; 2] = [[0, 1, 4, 5, 8, 9, 12, 13], [2, 3, 6, 7, 10, 11, 14, 15]];

/// Indexed pixels (bpp 8 or 4, unpacked to a byte each) uploaded as a PSMCT32 picture (8-bit: w/2 x h/2, 4-bit:
/// w/2 x h/4) and read as PSMT8 / PSMT4, back in rows (4-bit: two to a byte, low nibble first, as stored); None when
/// the size is not whole blocks.
fn unswizzle(w: u32, h: u32, bpp: u32, pix: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = (w as usize, h as usize);
    let (page_w, page_h, sy) = if bpp == 8 { (128, 64, 2) } else { (128, 128, 4) };
    let (w32, h32) = (w / 2, h / sy);
    if w32 % 8 != 0 || h32 % 8 != 0 || pix.len() < w * h * bpp as usize / 8 {
        return None;
    }
    let per_row = w.div_ceil(page_w);
    let mut mem = vec![0u32; per_row * h.div_ceil(page_h) * 2048];
    for y in 0..h32 {
        for x in 0..w32 {
            let page = (y / 32) * per_row + x / 64;
            let a = page * 2048 + BLOCKS32[(y % 32) / 8][(x % 64) / 8] * 64 + (y % 8) / 2 * 16 + COLUMN32[y % 2][x % 8];
            let o = (y * w32 + x) * 4;
            *mem.get_mut(a)? = u32::from_le_bytes(pix.get(o..o + 4)?.try_into().ok()?);
        }
    }
    // a PSMT8 / PSMT4 column (16 x 4 / 32 x 4) is a PSMCT32 column's words, 8-pixel groups in their bytes / nibbles,
    // rows 2-3 in the odd ones and shifted 4 pixels (the shift on rows 0-1 in a block's odd columns)
    let (block_w, block_h, per_word) = if bpp == 8 { (16, 16, 4) } else { (32, 16, 8) };
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x % page_w, y % page_h);
            let block =
                if bpp == 8 { BLOCKS32[py / block_h][px / block_w] } else { BLOCKS4[py / block_h][px / block_w] };
            let (column, row, i) = ((py % block_h) / 4, y % 4, x % 8);
            let shift = if (row >= 2) != (column % 2 == 1) { 4 } else { 0 };
            let page = (y / page_h) * per_row + x / page_w;
            let word = mem.get(page * 2048 + block * 64 + column * 16 + COLUMN32[row % 2][(i + shift) % 8])?;
            let part = 2 * ((x % block_w) / 8) + usize::from(row >= 2);
            out[y * w + x] = (word >> (part * (32 / per_word)) & if bpp == 8 { 0xff } else { 0xf }) as u8;
        }
    }
    if bpp == 4 {
        out = out.chunks(2).map(|p| p[0] | p.get(1).map_or(0, |b| b << 4)).collect();
    }
    Some(out)
}

fn rgba32(w: u32, h: u32, pix: &[u8], full: bool) -> Result<Image> {
    let n = (w * h) as usize;
    if pix.len() < n * 4 {
        bail!("32bpp data truncated");
    }
    let mut rgba = pix[..n * 4].to_vec();
    for p in rgba.chunks_exact_mut(4) {
        p[3] = conv_alpha(p[3], full);
    }
    Ok(Image { w, h, rgba })
}

fn rgba5551(w: u32, h: u32, pix: &[u8], ps2_order: bool) -> Result<Image> {
    let n = (w * h) as usize;
    if pix.len() < n * 2 {
        bail!("16bpp data truncated");
    }
    let mut rgba = Vec::with_capacity(n * 4);
    for i in 0..n {
        let v = u16le(pix, i * 2);
        let (r, g, b) =
            if ps2_order { (v & 31, (v >> 5) & 31, (v >> 10) & 31) } else { ((v >> 10) & 31, (v >> 5) & 31, v & 31) };
        let e = |c: u16| ((c << 3) | (c >> 2)) as u8;
        rgba.extend_from_slice(&[e(r), e(g), e(b), 255]);
    }
    Ok(Image { w, h, rgba })
}

pub struct TexEntry {
    pub image: Image,
    /// number of colour-variant palettes in this entry (1 normally, 16 for costume textures)
    pub palettes: usize,
    pub variants: Vec<Image>,
}

/// Decode a "TEX2"/"TEX1" texture bank. Entries that fail to decode are None.
pub fn decode_tex_bank(d: &[u8], all_palettes: bool) -> Result<Vec<Option<TexEntry>>> {
    if d.len() < 8 || !(d.starts_with(b"TEX2") || d.starts_with(b"TEX1")) {
        bail!("not a TEX bank");
    }
    // Evolution sets bit 31 of the count (meaning not known; the entries are laid out as in VF4)
    let n = (u32le(d, 4) & 0x7fff_ffff) as usize;
    if 8 + n * 8 > d.len() || n > 4096 {
        bail!("bad TEX entry count {n}");
    }
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let w = u16le(d, 8 + k * 8) as u32;
        let h = u16le(d, 10 + k * 8) as u32;
        let o = u32le(d, 12 + k * 8) as usize;
        out.push(decode_tex_entry(d, w, h, o, all_palettes).ok());
    }
    Ok(out)
}

fn decode_tex_entry(d: &[u8], w: u32, h: u32, o: usize, all_palettes: bool) -> Result<TexEntry> {
    if w == 0 || h == 0 || w > 4096 || h > 4096 || o + 4 > d.len() {
        bail!("bad entry");
    }
    let fmt = d[o];
    let multi = fmt & 0x40 != 0;
    let body = o + 4;
    // a {u16 w, u16 h} pair precedes the pixels (after the palette for indexed formats)
    let dims_at = |p: usize| p + 4 <= d.len() && u16le(d, p) as u32 == w && u16le(d, p + 2) as u32 == h;
    let skip = |p: usize| if dims_at(p) { p + 4 } else { p };
    // Evolution cnv_image_4 (0x1d9c90) and cnv_image_8 (0x1d9a50)
    // upload palette alpha / 2 (truncated),
    // except 255 -> 128. Bank bytes are full-range, not GS alpha.
    // Preserve that quantization in the exported 0..255 representation.
    let bank_alpha = |mut image: Image| {
        for a in image.rgba.iter_mut().skip(3).step_by(4) {
            if *a != 255 {
                *a &= !1;
            }
        }
        image
    };
    match fmt & 3 {
        3 => Ok(TexEntry { image: rgba32(w, h, &d[skip(body)..], false)?, palettes: 1, variants: vec![] }),
        2 => Ok(TexEntry { image: rgba5551(w, h, &d[skip(body)..], true)?, palettes: 1, variants: vec![] }),
        b => {
            let bpp = if b == 0 { 4 } else { 8 };
            let nc = if bpp == 4 { 16 } else { 256 };
            let npal = if multi { 16 } else { 1 };
            let pal_all = read_palette(d, body, nc * npal)?;
            let pix = &d[skip(body + nc * npal * 4)..];
            let image = bank_alpha(index_image(w, h, bpp, &pal_all[..nc], pix, true)?);
            let mut variants = vec![];
            if multi && all_palettes {
                for p in 1..npal {
                    variants.push(bank_alpha(index_image(w, h, bpp, &pal_all[p * nc..(p + 1) * nc], pix, true)?));
                }
            }
            Ok(TexEntry { image, palettes: npal, variants })
        }
    }
}

/// Raw single image (non-bank .TEX, .PTI): 16-byte header {flags, fmt, ncol:u16, npal:u16 | w,h,w,h},
/// palette, 16-byte sub-header {w,h,w,h}, pixels.
pub fn decode_raw_image(d: &[u8]) -> Result<Image> {
    if d.len() < 16 {
        bail!("too small");
    }
    let fmt = u32le(d, 4);
    match fmt {
        3 => {
            let (w, h) = (u16le(d, 8) as u32, u16le(d, 10) as u32);
            check_dims(w, h)?;
            rgba32(w, h, &d[16..], true)
        }
        2 => {
            let (w, h) = (u16le(d, 8) as u32, u16le(d, 10) as u32);
            check_dims(w, h)?;
            rgba5551(w, h, &d[16..], true)
        }
        0 | 1 => {
            let nc = u16le(d, 8) as usize;
            let npal = (u16le(d, 10) as usize).max(1);
            let pal = read_palette(d, 16, nc * npal)?;
            let sub = 16 + nc * npal * 4;
            if sub + 16 > d.len() {
                bail!("missing sub-header");
            }
            let (w, h) = (u16le(d, sub) as u32, u16le(d, sub + 2) as u32);
            check_dims(w, h)?;
            let bpp = if fmt == 0 { 4 } else { 8 };
            index_image_auto(w, h, bpp, &pal[..nc.min(pal.len())], &d[sub + 16..], true)
        }
        _ => bail!("unknown raw image format {fmt}"),
    }
}

fn check_dims(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        bail!("implausible dimensions {w}x{h}");
    }
    Ok(())
}

/// Headerless 16bpp screen (VQM etc). Width is guessed from common sizes.
pub fn decode_raw16(d: &[u8]) -> Result<Image> {
    let px = d.len() / 2;
    for w in [640u32, 512, 256, 1024, 320] {
        if px % w as usize == 0 {
            let h = (px / w as usize) as u32;
            if h > 0 && h <= 1024 {
                return rgba5551(w, h, d, true);
            }
        }
    }
    bail!("cannot infer 16bpp dimensions for {} bytes", d.len())
}

/// Headerless 512-wide scroll images (credits): 16bpp (PS2 RGBA5551) or 32bpp (RGBA, PS2 alpha).
pub fn decode_headerless(d: &[u8], bpp: u32) -> Result<Image> {
    let bytes = (bpp / 8) as usize;
    let w = 512u32;
    let h = (d.len() / bytes / w as usize) as u32;
    if h == 0 || h > 16384 {
        bail!("cannot infer headerless dimensions");
    }
    if bpp == 32 { rgba32(w, h, d, false) } else { rgba5551(w, h, d, true) }
}

/// Headerless VQM's independent 16-bit frames. Each has a 256-entry codebook
/// of four row-major RGB555 texels followed by one index per 2x2 block.
/// Evolution decode_vq 0x1ecbf0; ts_sel_sky_start uses 256x128, 60 frames.
pub fn decode_vqm_frame(d: &[u8], w: u32, h: u32, frame: usize) -> Result<Image> {
    check_dims(w, h)?;
    if w % 2 != 0 || h % 2 != 0 {
        bail!("VQM dimensions must be even");
    }
    let frame_bytes = 2048 + (w * h / 4) as usize;
    let start = frame.checked_mul(frame_bytes).ok_or_else(|| anyhow::anyhow!("VQM frame offset overflow"))?;
    let end = start.checked_add(frame_bytes).ok_or_else(|| anyhow::anyhow!("VQM frame end overflow"))?;
    let src = d.get(start..end).ok_or_else(|| anyhow::anyhow!("VQM frame truncated"))?;
    let mut pixels = vec![0; (w * h * 2) as usize];
    for y in 0..h as usize / 2 {
        for x in 0..w as usize / 2 {
            let code = usize::from(src[2048 + y * w as usize / 2 + x]) * 8;
            for i in 0..4 {
                let out = ((y * 2 + i / 2) * w as usize + x * 2 + i % 2) * 2;
                pixels[out..out + 2].copy_from_slice(&src[code + i * 2..code + i * 2 + 2]);
            }
        }
    }
    rgba5551(w, h, &pixels, true)
}

#[cfg(test)]
mod tests {
    #[test]
    fn single_colour_alpha_masks_are_unswizzled() {
        // One GS page: encode an opaque disc with a constant white
        // palette. The shape exists only in coverage, as MAINSEL's ring does.
        let (w, h) = (64u32, 32u32);
        // PSMT8 addressing below is independent of the decoder's layout choice.
        let mut packed = vec![0u8; (w * h) as usize];
        let covered = |x: usize, y: usize| (x as i32 - 31).pow(2) + (y as i32 - 15).pow(2) < 12 * 12;
        for y in 0..h as usize {
            for x in 0..w as usize {
                let block = (y & !15) * w as usize + (x & !15) * 2;
                let swap = ((y + 2) >> 2 & 1) * 4;
                let row = (((y & !3) >> 1) + (y & 1)) & 7;
                let address = block + row * w as usize * 2 + ((x + swap) & 7) * 4 + ((y >> 1) & 1) + ((x >> 2) & 2);
                packed[address] = u8::from(covered(x, y));
            }
        }
        let mut pal = vec![[255, 255, 255, 0]; 256];
        pal[1][3] = 255;
        let image = super::index_image_auto(w, h, 8, &pal, &packed, true).unwrap();
        for y in 0..h as usize {
            for x in 0..w as usize {
                assert_eq!(image.rgba[(y * w as usize + x) * 4 + 3], if covered(x, y) { 255 } else { 0 });
            }
        }
        // The linear variant must remain linear too.
        for (i, value) in packed.iter_mut().enumerate() {
            *value = u8::from(covered(i % w as usize, i / w as usize));
        }
        assert_eq!(super::index_image_auto(w, h, 8, &pal, &packed, true).unwrap().rgba, image.rgba);
    }

    #[test]
    fn bank_palettes_follow_upload_alpha_quantization() {
        for (fmt, colors, pixels) in [(0u8, 16, 8), (1, 256, 16)] {
            for (source, expected) in
                [(0, 0), (1, 0), (2, 2), (127, 126), (128, 128), (140, 140), (254, 254), (255, 255)]
            {
                let mut data = vec![fmt | 0x40, 0, 0, 0];
                // All sixteen costume palettes take the same conversion.
                for _ in 0..colors * 16 {
                    data.extend_from_slice(&[11, 22, 33, source]);
                }
                data.extend_from_slice(&[4, 0, 4, 0]);
                data.resize(data.len() + pixels, 0);
                let entry = super::decode_tex_entry(&data, 4, 4, 0, true).unwrap();
                assert_eq!(entry.variants.len(), 15);
                for image in std::iter::once(&entry.image).chain(&entry.variants) {
                    assert!(image.rgba.chunks_exact(4).all(|p| p == [11, 22, 33, expected]));
                }
            }
        }
        // cnv_image_32 copies its pixels directly; only palettes are halved.
        let mut data = vec![3, 0, 0, 0, 4, 0, 4, 0];
        data.extend([11, 22, 33, 128].repeat(16));
        let entry = super::decode_tex_entry(&data, 4, 4, 0, false).unwrap();
        assert!(entry.image.rgba.chunks_exact(4).all(|p| p == [11, 22, 33, 255]));
    }

    /// PSMT8's order is a permutation of a 32 x 16 picture's bytes: every pixel read once, the size kept; a size of
    /// broken blocks is left alone.
    #[test]
    fn psmt8_pixels_are_a_permutation() {
        let pix: Vec<u8> = (0..32 * 16).map(|i| (i % 251) as u8).collect();
        let out = super::unswizzle8(32, 16, &pix).unwrap();
        let mut a = out.clone();
        let mut b = pix.clone();
        a.sort();
        b.sort();
        assert_eq!(a, b);
        assert_ne!(out, pix);
        assert!(super::unswizzle8(30, 16, &pix).is_none());
    }

    /// The GS tables' PSMT8 read equals unswizzle8's formula; PSMT4 reads every nibble once.
    #[test]
    fn gs_tables_match_psmt8_and_permute_psmt4() {
        let pix: Vec<u8> = (0..128 * 64).map(|i| (i * 7 % 251) as u8).collect();
        assert_eq!(super::unswizzle(128, 64, 8, &pix), super::unswizzle8(128, 64, &pix));
        let pix: Vec<u8> = (0..64 * 64 / 2).map(|i| (i * 13 % 256) as u8).collect();
        let out = super::unswizzle(64, 64, 4, &pix).unwrap();
        let nib = |v: &[u8]| {
            let mut n: Vec<u8> = v.iter().flat_map(|b| [b & 15, b >> 4]).collect();
            n.sort();
            n
        };
        assert_eq!(nib(&out), nib(&pix));
        assert_ne!(out, pix);
    }
}

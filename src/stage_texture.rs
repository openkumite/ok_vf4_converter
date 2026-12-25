//! Named stage texture replacement: frames (TTB, effps2_ctrl_trans_texture 0x26d1d0) and sliding alpha (STB,
//! effps2_disp_slide_texture 0x26cca0). The bank holds only a placeholder picture under those names.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

fn u32_at(d: &[u8], p: usize) -> Result<u32> {
    let b: [u8; 4] = d.get(p..p + 4).context("truncated texture table")?.try_into()?;
    Ok(u32::from_le_bytes(b))
}

fn name_at(d: &[u8], p: usize, limit: usize) -> Result<String> {
    let bytes = d.get(p..limit).context("texture name outside table")?;
    let end = bytes.iter().position(|&b| b == 0).context("unterminated texture name")?;
    Ok(std::str::from_utf8(bytes.get(..end).context("texture name")?)?.to_string())
}

/// get_tex_name_addr (0x1d93b0): the names follow the last texture's padded
/// image data. Each offset is relative to the start of the name-offset table.
pub fn bank_names(d: &[u8]) -> Result<Vec<String>> {
    if !d.starts_with(b"TEX2") && !d.starts_with(b"TEX1") {
        bail!("not a texture bank");
    }
    let count = (u32_at(d, 4)? & 0x7fff_ffff) as usize;
    if count == 0 || count > 4096 {
        bail!("invalid texture count");
    }
    let last = 8 + (count - 1) * 8;
    let wh = u32_at(d, last)?;
    let (w, h) = (wh & 65535, wh >> 16);
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        bail!("invalid texture dimensions");
    }
    let offset = u32_at(d, last + 4)? as usize;
    let flags = u32_at(d, offset)?;
    let pixels = w.max(2).next_power_of_two() as usize * h.max(2).next_power_of_two() as usize;
    let multi = flags & 0x40 != 0;
    let size = match flags & 0x3f {
        0 => (pixels / 2).div_ceil(4) * 4 + if multi { 0x408 } else { 0x48 },
        1 => pixels + if multi { 0x4008 } else { 0x408 },
        2 => pixels * 2 + 8,
        3 => pixels * 4 + 8,
        _ => bail!("unsupported texture format"),
    };
    let base = offset.checked_add(size).context("texture size overflow")?;
    let mut names = Vec::with_capacity(count);
    for i in 0..count {
        let relative = u32_at(d, base + i * 4)? as usize;
        if relative < count * 4 {
            bail!("texture name overlaps offsets");
        }
        let p = base.checked_add(relative).context("texture name overflow")?;
        names.push(name_at(d, p, d.len())?);
    }
    Ok(names)
}

pub struct Sequence {
    pub name: String,
    pub speed: f32,
    pub frames: Vec<crate::texture::Image>,
}

pub fn parse(d: &[u8]) -> Result<Vec<Sequence>> {
    if !d.starts_with(b"TTB\0") || u32_at(d, 4)? != 0x100 {
        bail!("not a TTB texture animation");
    }
    let count = u32_at(d, 8)? as usize;
    if count > 1024 {
        bail!("too many texture animations");
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let entry = u32_at(d, 16 + i * 4)? as usize;
        let count = u32_at(d, entry + 4)? as usize;
        let speed = f32::from_bits(u32_at(d, entry + 8)?);
        if count == 0 || count > 4096 || !speed.is_finite() || speed < 0.0 || speed > count as f32 {
            bail!("invalid texture animation timing");
        }
        let name = name_at(d, entry + 16, entry + 0x110)?;
        let mut frames = Vec::with_capacity(count);
        for f in 0..count {
            let offset = u32_at(d, entry + 0x110 + f * 4)? as usize;
            let (image, _) = crate::misc_data::decode_raw_image(d.get(offset..).context("texture frame outside TTB")?)?;
            frames.push(image);
        }
        out.push(Sequence { name, speed, frames });
    }
    Ok(out)
}

/// STB: each tick the game slides `tile` under the fixed `mask` and writes `mask * tile >> 9` (0x80 = opaque) as the
/// picture's alpha. The slides of one period are the frames, one per texel of the faster axis.
pub fn parse_slides(d: &[u8]) -> Result<Vec<Sequence>> {
    if !d.starts_with(b"STB\0") || u32_at(d, 4)? != 0x100 {
        bail!("not an STB sliding texture");
    }
    let count = u32_at(d, 8)? as usize;
    if count > 1024 {
        bail!("too many sliding textures");
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let at = |k: usize| Ok::<_, anyhow::Error>(u32_at(d, 16 + i * 32 + k * 4)? as usize);
        let info = at(0)?;
        let size = match u32_at(d, info)? {
            0 => 128usize,
            1 => 64,
            2 => 32,
            n => bail!("unknown sliding texture size {n}"),
        };
        let speed = |p: usize| Ok::<_, anyhow::Error>(f64::from(f32::from_bits(u32_at(d, info + p)?)));
        let (u, v) = (speed(0x10)?, speed(0x20)?);
        let fast = u.abs().max(v.abs());
        if !fast.is_finite() || fast > 1.0 {
            bail!("invalid texture slide");
        }
        let name = name_at(d, info + 0x30, info + 0x50)?;
        let grey = |p: usize| d.get(p..p + size * size).context("sliding texture outside STB");
        let (tile, mask) = (grey(at(1)?)?, grey(at(2)?)?);
        let (image, _) = crate::misc_data::decode_raw_image(d.get(at(3)?..).context("sliding picture outside STB")?)?;
        if (image.w as usize, image.h as usize) != (size, size) {
            bail!("sliding picture and mask differ in size");
        }
        let (du, dv) = if fast == 0.0 { (0.0, 0.0) } else { (u / fast, v / fast) };
        let whole = |x: f64| (x / size as f64 - (x / size as f64).round()).abs() < 1e-4;
        let period = (1..=4096)
            .find(|&n| whole(du * n as f64) && whole(dv * n as f64))
            .context("texture slide never repeats")?;
        let offset = |x: f64| (x + x.signum() * 1e-4).trunc().rem_euclid(size as f64) as usize;
        let frames = (0..period)
            .map(|n| {
                let (x0, y0) = (offset(du * n as f64), offset(dv * n as f64));
                let mut frame = image.clone();
                for (i, (pixel, &m)) in frame.rgba.as_chunks_mut::<4>().0.iter_mut().zip(mask).enumerate() {
                    let texel = (i / size + y0) % size * size + (i % size + x0) % size;
                    let t = tile.get(texel).copied().unwrap_or_default();
                    if let Some(alpha) = pixel.last_mut() {
                        *alpha = ((u32::from(m) * u32::from(t)) >> 9) as u8 * 2;
                    }
                }
                frame
            })
            .collect();
        out.push(Sequence { name, speed: fast as f32, frames });
    }
    Ok(out)
}

pub struct Export {
    pub table: Value,
    pub files: Vec<(String, Vec<u8>)>,
}

/// Bind the names to stage material IDs, preserving the IDs in the stage GLB. `old`: Virtua Fighter 4's version of
/// the stage, the pack's `<code>_OLD`.
pub fn export(game: &crate::disc::Game, code: &str, old: bool) -> Result<Option<Export>> {
    let (table, model) = if old { ("ST_", "PS2_") } else { ("EVOST_", "EVOPS2_ST_") };
    let find = |path: String| game.files.iter().find(|f| f.path == path);
    let source = format!("VF4FILES/STAGE/{table}{code}");
    let mut sequences = Vec::new();
    if let Some(file) = find(format!("{source}.TTB")) {
        sequences.extend(parse(&game.read(file)?).with_context(|| format!("{source}.TTB"))?);
    }
    if let Some(file) = find(format!("{source}.STB")) {
        sequences.extend(parse_slides(&game.read(file)?).with_context(|| format!("{source}.STB"))?);
    }
    if sequences.is_empty() {
        return Ok(None);
    }
    let read = |suffix: &str| -> Result<Vec<u8>> {
        let path = format!("VF4FILES/STAGE/{model}{code}.{suffix}");
        game.read(find(path.clone()).with_context(|| format!("missing {path}"))?)
    };
    let names = bank_names(&read("TEX")?)?;
    let materials = crate::texid::parse_materials(&read("PLY")?)?;
    let folder = format!("{}{}", code.to_lowercase(), if old { "_old" } else { "" });
    let mut tracks = Vec::new();
    let mut files = Vec::new();
    for (i, seq) in sequences.into_iter().enumerate() {
        let tex = names.iter().position(|n| n.eq_ignore_ascii_case(&seq.name));
        let ids: Vec<usize> = materials
            .iter()
            .enumerate()
            .filter_map(|(i, m)| (m.tex >= 0 && Some(m.tex as usize) == tex).then_some(i))
            .collect();
        // A name in the effects' own bank (DUR's fog) has no stage material to bind.
        if ids.is_empty() {
            continue;
        }
        let mut frames = Vec::new();
        for (f, image) in seq.frames.into_iter().enumerate() {
            let path = format!("stages/animated/{folder}/{i}/{f:03}.png");
            files.push((path.clone(), image.to_png()?));
            frames.push(path);
        }
        tracks.push(json!({"name": seq.name, "speed": seq.speed, "materials": ids, "frames": frames}));
    }
    if tracks.is_empty() {
        return Ok(None);
    }
    Ok(Some(Export { table: json!({"format": "vf4evo_stage_textures", "source": source, "tracks": tracks}), files }))
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used)]
mod tests {
    #[test]
    fn malformed_tables_fail() {
        for d in [&[][..], &b"TTB\0\0\x01\0\0"[..], &b"TEX2\xff\xff\xff\xff"[..]] {
            assert!(super::parse(d).is_err());
            assert!(super::bank_names(d).is_err());
            assert!(super::parse_slides(d).is_err());
        }
    }

    #[test]
    fn a_slide_moves_the_tile_under_the_mask() {
        const N: usize = 32;
        let mut d = vec![0u8; 0x80];
        d[..12].copy_from_slice(b"STB\0\0\x01\0\0\x01\0\0\0");
        let image = 0x80 + 2 * N * N;
        for (k, v) in [0x30, 0x80, 0x80 + N * N, image].into_iter().enumerate() {
            d[16 + k * 4..20 + k * 4].copy_from_slice(&(v as u32).to_le_bytes());
        }
        d[0x30] = 2; // 32 x 32
        d[0x40..0x44].copy_from_slice(&0.5f32.to_le_bytes());
        d[0x60..0x64].copy_from_slice(b"fog\0");
        let mut tile = vec![0u8; N * N];
        tile[3] = 200; // one bright texel at x 3, y 0
        d.extend(tile);
        d.extend(vec![255u8; N * N]);
        d.extend([0, 0, 0, 0, 3, 0, 0, 0, 32, 0, 32, 0, 32, 0, 32, 0]);
        d.extend([10, 20, 30, 255].repeat(N * N));

        let tracks = super::parse_slides(&d).unwrap();
        assert_eq!((tracks[0].name.as_str(), tracks[0].speed, tracks[0].frames.len()), ("fog", 0.5, N));
        let pixel = |frame: usize, x: usize| tracks[0].frames[frame].rgba[x * 4..x * 4 + 4].to_vec();
        assert_eq!(pixel(0, 3), [10, 20, 30, 198]);
        assert_eq!((pixel(0, 2)[3], pixel(1, 2)[3], pixel(1, 3)[3], pixel(4, 31)[3]), (0, 198, 0, 198));

        // up at a slower rate too: (0.5, -0.2) repeats after 160 half steps
        d[0x50..0x54].copy_from_slice(&(-0.2f32).to_le_bytes());
        assert_eq!(super::parse_slides(&d).unwrap()[0].frames.len(), 160);
    }
}

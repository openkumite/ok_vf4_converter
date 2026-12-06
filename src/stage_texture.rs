//! Named stage texture replacement (Evolution TTB, effps2_ctrl_trans_texture 0x26d1d0).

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

pub struct Export {
    pub table: Value,
    pub files: Vec<(String, Vec<u8>)>,
}

/// Bind TTB names to stage material IDs, preserving the IDs in the stage GLB.
pub fn export(game: &crate::disc::Game, code: &str) -> Result<Option<Export>> {
    let ttb = format!("VF4FILES/STAGE/EVOST_{code}.TTB");
    let Some(file) = game.files.iter().find(|f| f.path == ttb) else { return Ok(None) };
    let sequences = parse(&game.read(file)?).with_context(|| ttb.clone())?;
    if sequences.is_empty() {
        return Ok(None);
    }
    let read = |suffix: &str| -> Result<Vec<u8>> {
        let path = format!("VF4FILES/STAGE/EVOPS2_ST_{code}.{suffix}");
        let file = game.files.iter().find(|f| f.path == path).with_context(|| format!("missing {path}"))?;
        game.read(file)
    };
    let names = bank_names(&read("TEX")?)?;
    let materials = crate::texid::parse_materials(&read("PLY")?)?;
    let mut tracks = Vec::new();
    let mut files = Vec::new();
    for (i, seq) in sequences.into_iter().enumerate() {
        let tex = names.iter().position(|n| n.eq_ignore_ascii_case(&seq.name));
        let ids: Vec<usize> = materials
            .iter()
            .enumerate()
            .filter_map(|(i, m)| (m.tex >= 0 && Some(m.tex as usize) == tex).then_some(i))
            .collect();
        let mut frames = Vec::new();
        for (f, image) in seq.frames.into_iter().enumerate() {
            let path = format!("stages/animated/{}/{i}/{f:03}.png", code.to_lowercase());
            files.push((path.clone(), image.to_png()?));
            frames.push(path);
        }
        tracks.push(json!({"name": seq.name, "speed": seq.speed, "materials": ids, "frames": frames}));
    }
    Ok(Some(Export { table: json!({"format": "vf4evo_stage_textures", "source": ttb, "tracks": tracks}), files }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn malformed_tables_fail() {
        for d in [&[][..], &b"TTB\0\0\x01\0\0"[..], &b"TEX2\xff\xff\xff\xff"[..]] {
            assert!(super::parse(d).is_err());
            assert!(super::bank_names(d).is_err());
        }
    }
}

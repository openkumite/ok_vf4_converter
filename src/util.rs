//! Small binary-reading helpers and shared utilities.

use anyhow::{Context, Result, bail};
use std::io::Read;
use std::path::Path;

#[inline]
pub fn u16le(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}
#[inline]
pub fn u32le(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}
#[inline]
pub fn u16be(d: &[u8], o: usize) -> u16 {
    u16::from_be_bytes([d[o], d[o + 1]])
}
#[inline]
pub fn u32be(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}
#[inline]
pub fn f32le(d: &[u8], o: usize) -> f32 {
    f32::from_bits(u32le(d, o))
}

/// Bounds-checked u32 read.
pub fn try_u32(d: &[u8], o: usize) -> Result<u32> {
    if o + 4 > d.len() {
        bail!("read past end at {o:#x} (len {:#x})", d.len());
    }
    Ok(u32le(d, o))
}

/// Read a NUL-terminated string starting at `o`.
pub fn cstr(d: &[u8], o: usize) -> String {
    let end = d[o..].iter().position(|&b| b == 0).map(|p| o + p).unwrap_or(d.len());
    String::from_utf8_lossy(&d[o..end]).into_owned()
}

/// Decompress game gzip payloads. VF4 uses two flavours:
/// a plain gzip stream, or a text line `gzip  <size> <name>\n` followed by gzip.
pub fn maybe_gunzip(d: &[u8]) -> Result<Option<Vec<u8>>> {
    let start = if d.starts_with(b"gzip ") {
        match d.iter().position(|&b| b == b'\n') {
            Some(p) => p + 1,
            None => return Ok(None),
        }
    } else if d.starts_with(&[0x1f, 0x8b]) {
        0
    } else {
        return Ok(None);
    };
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(&d[start..])
        .read_to_end(&mut out)
        .context("gzip decode")?;
    Ok(Some(out))
}

pub fn write_file(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(path, data).with_context(|| format!("write {}", path.display()))
}

/// Sanitise a game path into a lowercase relative output path.
pub fn out_rel(game_path: &str) -> String {
    game_path.trim_start_matches('/').to_ascii_lowercase()
}

/// Strip one extension (and a trailing `_gz` marker) from a path.
pub fn stem_path(rel: &str) -> String {
    let base = match rel.rfind('.') {
        Some(i) if !rel[i..].contains('/') => &rel[..i],
        _ => rel,
    };
    base.to_string()
}

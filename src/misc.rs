//! Video (Sofdec .SFD) and font atlases (.FTX).

use crate::audio;
use crate::texture::{self, Image};
use crate::util::*;
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::path::Path;

// ------------------------------------------------------------------ SFD

/// Demultiplex an MPEG-PS Sofdec stream into (mpeg video elementary stream, adx audio).
pub fn demux_sfd(d: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut video = Vec::new();
    let mut audio = Vec::new();
    let mut p = 0usize;
    while p + 6 <= d.len() {
        if d[p] != 0 || d[p + 1] != 0 || d[p + 2] != 1 {
            p += 1;
            continue;
        }
        let id = d[p + 3];
        match id {
            0xba => {
                // pack header: MPEG-1 = 12 bytes, MPEG-2 = 14 + stuffing
                if d[p + 4] & 0xc0 == 0x40 {
                    let stuff = (d.get(p + 13).copied().unwrap_or(0) & 7) as usize;
                    p += 14 + stuff;
                } else {
                    p += 12;
                }
            }
            0xb9 => p += 4,
            0xbb..=0xff => {
                let len = u16be(d, p + 4) as usize;
                let body = p + 6;
                let end = (body + len).min(d.len());
                if id == 0xe0 || id == 0xc0 {
                    // skip MPEG-1 packet header fields
                    let mut q = body;
                    while q < end && d[q] == 0xff {
                        q += 1;
                    }
                    if q < end && d[q] & 0xc0 == 0x40 {
                        q += 2;
                    }
                    if q < end {
                        match d[q] & 0xf0 {
                            0x20 => q += 5,
                            0x30 => q += 10,
                            _ => q += 1,
                        }
                    }
                    if q <= end {
                        if id == 0xe0 { video.extend_from_slice(&d[q..end]) } else { audio.extend_from_slice(&d[q..end]) }
                    }
                }
                p = end;
            }
            _ => p += 4,
        }
    }
    (video, audio)
}

/// Convert SFD to raw .m1v + decoded ADX .wav (vf4conv's command line tries ffmpeg first).
pub fn convert_sfd(d: &[u8], out_base: &Path) -> Result<Vec<String>> {
    let mut files = vec![];
    let (v, a) = demux_sfd(d);
    if !v.is_empty() {
        let p = out_base.with_extension("m1v");
        write_file(&p, &v)?;
        files.push(p.to_string_lossy().into_owned());
    }
    if let Ok((pcm, _)) = audio::decode_adx(&a) {
        let p = out_base.with_extension("wav");
        write_file(&p, &pcm.to_wav())?;
        files.push(p.to_string_lossy().into_owned());
    }
    if files.is_empty() {
        bail!("could not demux SFD");
    }
    Ok(files)
}

// ------------------------------------------------------------------ FTX

pub struct Font {
    pub chars: String,
    pub atlas: Option<Image>,
    pub glyphs: Vec<Value>,
}

/// FTX: "ftx\0", u32 glyph count, u32, u32, u32 table offset, u32 image offset,
/// glyph table of {EUC-JP code (2 bytes), 2 metric bytes}, then a raw PTI-style image.
pub fn decode_ftx(d: &[u8]) -> Result<Font> {
    if d.len() < 0x20 || &d[0..4] != b"ftx\0" {
        bail!("not FTX");
    }
    let n = u32le(d, 4) as usize;
    let tbl = u32le(d, 0x10) as usize;
    let img = u32le(d, 0x14) as usize;
    if tbl + n * 4 > d.len() {
        bail!("glyph table out of range");
    }
    let mut chars = String::new();
    let mut glyphs = vec![];
    for i in 0..n {
        let e = &d[tbl + i * 4..tbl + i * 4 + 4];
        let (s, _, _) = encoding_rs::EUC_JP.decode(&e[0..2]);
        let ch = s.chars().next().unwrap_or('?');
        chars.push(ch);
        glyphs.push(json!({"char": ch.to_string(), "code": format!("{:02x}{:02x}", e[0], e[1]), "m": [e[2], e[3]]}));
    }
    let atlas = if img > 0 && img < d.len() { texture::decode_raw_image(&d[img..]).ok() } else { None };
    Ok(Font { chars, atlas, glyphs })
}

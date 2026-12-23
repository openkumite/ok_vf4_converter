//! The Sofdec movies (VF4STRMS/*.SFD: an MPEG-1 system stream, the video on stream 0xE0, CRI ADX audio on 0xC0)
//! as OpenKumite plays movies (the Tekken converters' format): the pictures decoded (filmcraft-mpeg2v, pure Rust)
//! and each made a JPEG in a Motion-JPEG AVI at the movie's own size and rate, the sound decoded to PCM.

use crate::audio;
use anyhow::{Result, bail};
use ok_converter_common::psx;

/// The JPEGs' quality (the Tekken converters' movies').
const QUALITY: u8 = 85;

/// The payloads of a system stream's packets of stream `id`, in order (MPEG-1 or MPEG-2 packs and packet headers).
fn stream(ps: &[u8], id: u8) -> Vec<u8> {
    let (mut o, mut es) = (0, Vec::new());
    while let Some(&[a, b, c, sid, l0, l1]) = ps.get(o..o + 6) {
        if [a, b, c] != [0, 0, 1] {
            // not a start code: on to the next pack
            match ps.get(o + 1..).and_then(|r| r.windows(4).position(|w| w == [0, 0, 1, 0xba])) {
                Some(k) => o += 1 + k,
                None => break,
            }
            continue;
        }
        if sid == 0xba {
            // MPEG-2 packs ('01' after the start code): 14 bytes and their stuffing; MPEG-1: 12
            o += match ps.get(o + 4) {
                Some(m) if m >> 6 == 1 => 14 + usize::from(ps.get(o + 13).map_or(0, |b| b & 7)),
                _ => 12,
            };
            continue;
        }
        if sid == 0xb9 {
            o += 4;
            continue;
        }
        let end = (o + 6 + usize::from(u16::from_be_bytes([l0, l1]))).min(ps.len());
        if sid == id {
            let mut p = o + 6;
            if ps.get(p).is_some_and(|b| b >> 6 == 2) {
                // an MPEG-2 packet header: its length at +2
                p += 3 + usize::from(ps.get(p + 2).copied().unwrap_or(0));
            } else {
                // MPEG-1: stuffing, the buffer size, then the time stamps (or 0x0f)
                while ps.get(p) == Some(&0xff) {
                    p += 1;
                }
                if ps.get(p).is_some_and(|b| b >> 6 == 1) {
                    p += 2;
                }
                p += match ps.get(p).map(|b| b >> 4) {
                    Some(2) => 5,
                    Some(3) => 10,
                    _ => 1,
                };
            }
            es.extend(ps.get(p..end).unwrap_or_default());
        }
        o = end;
    }
    es
}

/// BT.601 limited-range YCbCr 4:2:0 to RGB, as the PS2's IPU converts it.
fn rgb(p: &filmcraft_mpeg2v::Picture) -> Vec<u8> {
    let (w, h, cw) = (p.width as usize, p.height as usize, p.chroma_width() as usize);
    let mut out = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            let c = y / 2 * cw + x / 2;
            let (l, cb, cr) = (
                298 * (i32::from(p.y.get(y * w + x).copied().unwrap_or(16)) - 16),
                i32::from(p.cb.get(c).copied().unwrap_or(128)) - 128,
                i32::from(p.cr.get(c).copied().unwrap_or(128)) - 128,
            );
            for v in [l + 409 * cr, l - 100 * cb - 208 * cr, l + 516 * cb] {
                out.push(((v + 128) >> 8).clamp(0, 255) as u8);
            }
        }
    }
    out
}

/// A movie: the Motion-JPEG AVI, its pictures, frame rate and decoder errors (concealed pictures: 0 on a good copy
/// of the disc), and its sound (None when it has none).
pub struct Movie {
    pub avi: Vec<u8>,
    pub frames: usize,
    pub fps: u32,
    pub errors: usize,
    pub sound: Option<psx::Pcm>,
}

/// Converts an SFD file.
pub fn convert(sfd: &[u8]) -> Result<Movie> {
    let es = stream(sfd, 0xe0);
    let mut dec = filmcraft_mpeg2v::Decoder::new();
    let (mut jpegs, mut size, mut fps) = (Vec::new(), (0, 0), 30);
    let mut encode = |pictures: Vec<filmcraft_mpeg2v::Picture>| -> Result<()> {
        for p in pictures {
            if p.chroma != filmcraft_mpeg2v::ChromaFormat::Yuv420 {
                bail!("a movie picture is not 4:2:0");
            }
            size = (p.width, p.height);
            fps = p.info.frame_rate.map_or(30, |(n, d)| (n + d / 2) / d.max(1)).max(1);
            let mut j = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut j, QUALITY).encode(
                &rgb(&p),
                p.width,
                p.height,
                image::ExtendedColorType::Rgb8,
            )?;
            // (thousands of them: no room to grow is kept)
            j.shrink_to_fit();
            jpegs.push(j);
        }
        Ok(())
    };
    for (k, au) in filmcraft_mpeg2v::access_units(&es).into_iter().enumerate() {
        encode(dec.decode(es.get(au).unwrap_or_default(), k as i64).unwrap_or_default())?;
    }
    encode(dec.flush())?;
    drop(es);
    if jpegs.is_empty() {
        bail!("the movie has no pictures");
    }
    let adx = stream(sfd, 0xc0);
    let sound = if adx.is_empty() {
        None
    } else {
        let (p, _) = audio::decode_adx(&adx)?;
        Some(psx::Pcm { rate: p.rate, channels: p.channels, samples: p.samples })
    };
    Ok(Movie { avi: psx::avi(&jpegs, size.0, size.1, fps), frames: jpegs.len(), fps, errors: dec.errors(), sound })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn streams_come_out_of_mpeg1_and_mpeg2_packs() {
        // an MPEG-1 pack, a system header, video with stuffing + buffer size + PTS, audio with no stamps (0x0f),
        // video with PTS + DTS; an MPEG-2 pack and an MPEG-2 video packet; junk skipped to the next pack
        let mut ps = vec![0, 0, 1, 0xba, 0x21, 0, 1, 0, 3, 0x80, 0x7f, 0x83];
        ps.extend([0, 0, 1, 0xbb, 0, 2, 9, 9]);
        let pes = |id: u8, head: &[u8], body: &[u8]| {
            let n = (head.len() + body.len()) as u8;
            [&[0, 0, 1, id, 0, n][..], head, body].concat()
        };
        ps.extend(pes(0xe0, &[0xff, 0xff, 0x60, 0x2e, 0x21, 0, 1, 0, 1], b"ab"));
        ps.extend(pes(0xc0, &[0x0f], b"xy"));
        ps.extend(pes(0xe0, &[0x31, 0, 1, 0, 1, 0x11, 0, 1, 0, 1], b"c"));
        ps.extend([7, 7]);
        ps.extend([0, 0, 1, 0xba, 0x44, 0, 4, 0, 4, 1, 1, 0x89, 0xc3, 0xf8]);
        ps.extend(pes(0xe0, &[0x81, 0x80, 5, 0x21, 0, 1, 0, 1], b"de"));
        assert_eq!(stream(&ps, 0xe0), b"abcde");
        assert_eq!(stream(&ps, 0xc0), b"xy");
        assert!(convert(&ps).is_err());
    }
}

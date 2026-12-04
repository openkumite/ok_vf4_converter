//! `.LZX` files (fs/SEL/_SEL_CHA_*_{1P,2P}.LZX): simple byte-oriented LZ77 used for the
//! character select-screen portraits. Decompressor reimplemented from the game routine at
//! VA 0x22ffa0 in SLUS_203.23 (called from VA 0x22fab4 after the async load at 0x22f7d4).
//!
//! Layout:
//!   u32 le  token_count_minus_1   (the routine runs this value + 1 tokens)
//!   tokens, each exactly 2 bytes:
//!     dist == 0   -> literal: second byte is copied to output
//!     dist  > 0   -> match: copy (second byte + 1) bytes from out[pos - dist], byte by byte
//!                    (overlap allowed, so runs work like classic LZ77)
//! There is no stored output size. All 28 retail files consume their input exactly and expand to
//! 132128 bytes, which is an 8bpp PTI image (256-color RGBA palette, 256x512 pixels).

use crate::texture::Image;
use anyhow::{Result, bail};

/// Decompress an LZX file to its raw bytes (for the retail files: a PTI image).
pub fn decode_lzx(d: &[u8]) -> Result<Vec<u8>> {
    if d.len() < 4 {
        bail!("LZX too small");
    }
    let count = u32::from_le_bytes([d[0], d[1], d[2], d[3]]) as u64 + 1;
    let mut out: Vec<u8> = Vec::with_capacity(d.len() * 2);
    let mut p = 4usize;
    for _ in 0..count {
        if p >= d.len() {
            break; // tolerate a header that over-counts by one token
        }
        let dist = d[p] as usize;
        if dist == 0 {
            let Some(&b) = d.get(p + 1) else { bail!("LZX truncated literal at {p}") };
            out.push(b);
        } else {
            let Some(&l) = d.get(p + 1) else { bail!("LZX truncated match at {p}") };
            let len = l as usize + 1;
            if dist > out.len() {
                bail!("LZX match distance {dist} beyond output start at {p}");
            }
            let mut s = out.len() - dist;
            for _ in 0..len {
                let b = out[s];
                out.push(b);
                s += 1;
            }
        }
        p += 2;
    }
    Ok(out)
}

/// Decompress an LZX file and decode the contained PTI image.
pub fn decode_lzx_image(d: &[u8]) -> Result<Image> {
    let raw = decode_lzx(d)?;
    crate::texture::decode_raw_image(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc_lit(v: &[u8]) -> Vec<u8> {
        let mut t = Vec::new();
        for &b in v {
            t.push(0);
            t.push(b);
        }
        t
    }

    fn with_header(tokens: &[u8]) -> Vec<u8> {
        let n = (tokens.len() / 2) as u32 - 1;
        let mut d = n.to_le_bytes().to_vec();
        d.extend_from_slice(tokens);
        d
    }

    #[test]
    fn literals_and_overlapping_match() {
        let mut t = enc_lit(b"ab");
        t.extend_from_slice(&[2, 4]); // copy 5 bytes from 2 back: "ababa"
        t.extend_from_slice(&[1, 0]); // copy 1 byte from 1 back: "a"
        assert_eq!(decode_lzx(&with_header(&t)).unwrap(), b"abababaa");
    }

    #[test]
    fn rejects_bad_distance() {
        let t = [0u8, b'x', 5, 0];
        assert!(decode_lzx(&with_header(&t)).is_err());
    }

    #[test]
    fn pti_roundtrip_through_image_decoder() {
        // 8bpp PTI: header, 256-entry palette, sub-header 2x1, two pixels.
        let mut pti = Vec::new();
        pti.extend_from_slice(&0u32.to_le_bytes());
        pti.extend_from_slice(&1u32.to_le_bytes());
        pti.extend_from_slice(&256u16.to_le_bytes());
        pti.extend_from_slice(&1u16.to_le_bytes());
        pti.extend_from_slice(&[0; 4]);
        for i in 0..256u32 {
            pti.extend_from_slice(&[i as u8, 0, 0, 0x80]);
        }
        pti.extend_from_slice(&[2, 0, 1, 0, 2, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        pti.extend_from_slice(&[0, 0]);
        let img = decode_lzx_image(&with_header(&enc_lit(&pti))).unwrap();
        assert_eq!((img.w, img.h), (2, 1));
    }

    /// Decodes every retail file when VF4_SEL_DIR points at the extracted fs/SEL folder;
    /// writes PNGs to VF4_LZX_OUT if set.
    #[test]
    fn retail_files() {
        let Ok(dir) = std::env::var("VF4_SEL_DIR") else { return };
        let out = std::env::var("VF4_LZX_OUT").ok();
        let mut n = 0;
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if !name.ends_with(".LZX") {
                continue;
            }
            let d = std::fs::read(&p).unwrap();
            assert_eq!(d.len(), 4 + 2 * (u32::from_le_bytes([d[0], d[1], d[2], d[3]]) as usize + 1));
            let raw = decode_lzx(&d).unwrap();
            assert_eq!(raw.len(), 132128, "{name}");
            let img = decode_lzx_image(&d).unwrap();
            assert_eq!((img.w, img.h), (256, 512));
            if let Some(o) = &out {
                img.save_png(&std::path::Path::new(o).join(name.replace(".LZX", ".png"))).unwrap();
            }
            n += 1;
        }
        assert_eq!(n, 28);
    }
}

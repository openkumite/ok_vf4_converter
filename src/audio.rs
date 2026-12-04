//! Audio decoding: CRI ADX (types 3/4, unencrypted), Sony PS-ADPCM (VAG),
//! and VF4 `.SP2` sound banks (VAG body + Sony "IECS" .hd header with a Vagi table).

use crate::util::*;
use anyhow::{Result, bail};

pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    /// interleaved i16 samples
    pub samples: Vec<i16>,
}

impl Pcm {
    pub fn duration(&self) -> f32 {
        self.samples.len() as f32 / self.channels.max(1) as f32 / self.rate.max(1) as f32
    }

    pub fn to_wav(&self) -> Vec<u8> {
        let data_len = (self.samples.len() * 2) as u32;
        let mut w = Vec::with_capacity(44 + data_len as usize);
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data_len).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&self.channels.to_le_bytes());
        w.extend_from_slice(&self.rate.to_le_bytes());
        w.extend_from_slice(&(self.rate * self.channels as u32 * 2).to_le_bytes());
        w.extend_from_slice(&(self.channels * 2).to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&data_len.to_le_bytes());
        for s in &self.samples {
            w.extend_from_slice(&s.to_le_bytes());
        }
        w
    }
}

// ------------------------------------------------------------------ ADX

pub struct AdxInfo {
    pub loop_start: Option<u32>,
    pub loop_end: Option<u32>,
}

pub fn decode_adx(d: &[u8]) -> Result<(Pcm, AdxInfo)> {
    if d.len() < 0x20 || d[0] != 0x80 || d[1] != 0x00 {
        bail!("not ADX");
    }
    let data_off = u16be(d, 2) as usize + 4;
    let enc = d[4];
    let block = d[5] as usize;
    let bits = d[6];
    let ch = d[7] as usize;
    let rate = u32be(d, 8);
    let total = u32be(d, 12) as usize;
    let hp = u16be(d, 16) as f64;
    let ver = d[18];
    let flags = d[19];
    if enc != 3 || bits != 4 || block < 3 || ch == 0 || ch > 8 {
        bail!("unsupported ADX (enc {enc}, bits {bits}, ch {ch})");
    }
    if flags & 0x08 != 0 {
        bail!("encrypted ADX not supported");
    }
    if data_off > d.len() || &d[data_off - 6..data_off] != b"(c)CRI" {
        bail!("ADX copyright marker missing");
    }
    let mut info = AdxInfo { loop_start: None, loop_end: None };
    if ver == 3 && data_off >= 0x2c && u32be(d, 0x18) != 0 {
        info.loop_start = Some(u32be(d, 0x1c));
        info.loop_end = Some(u32be(d, 0x24));
    } else if ver == 4 && data_off >= 0x38 && u32be(d, 0x24) != 0 {
        info.loop_start = Some(u32be(d, 0x28));
        info.loop_end = Some(u32be(d, 0x30));
    }
    // prediction coefficients
    let a = std::f64::consts::SQRT_2 - (2.0 * std::f64::consts::PI * hp / rate as f64).cos();
    let b = std::f64::consts::SQRT_2 - 1.0;
    let c = (a - ((a + b) * (a - b)).sqrt()) / b;
    let c1 = (c * 8192.0).round() as i32;
    let c2 = (-(c * c) * 4096.0).round() as i32;

    let spb = (block - 2) * 2; // samples per block
    let mut out = vec![0i16; total * ch];
    let mut hist = vec![(0i32, 0i32); ch];
    let mut pos = data_off;
    let mut produced = 0usize;
    while produced < total && pos + block * ch <= d.len() {
        if u16be(d, pos) & 0x8000 != 0 {
            break; // end-of-stream marker block
        }
        for (c, h) in hist.iter_mut().enumerate() {
            let bo = pos + c * block;
            let scale = (u16be(d, bo) & 0x1fff) as i32;
            for i in 0..spb {
                let byte = d[bo + 2 + i / 2];
                let nib = if i & 1 == 0 { byte >> 4 } else { byte & 15 } as i32;
                let nib = if nib >= 8 { nib - 16 } else { nib };
                let s = ((nib * scale * 4096 + c1 * h.0 + c2 * h.1) >> 12).clamp(-32768, 32767);
                h.1 = h.0;
                h.0 = s;
                let idx = produced + i;
                if idx < total {
                    out[idx * ch + c] = s as i16;
                }
            }
        }
        produced += spb;
        pos += block * ch;
    }
    out.truncate(produced.min(total) * ch);
    Ok((Pcm { rate, channels: ch as u16, samples: out }, info))
}

// ------------------------------------------------------------------ PS-ADPCM

const VAG_COEF: [(i32, i32); 5] = [(0, 0), (60, 0), (115, -52), (98, -55), (122, -60)];

/// Decode mono PS-ADPCM frames until an end flag or the end of the slice.
pub fn decode_vag(d: &[u8]) -> Vec<i16> {
    let mut out = Vec::with_capacity(d.len() / 16 * 28);
    let (mut h1, mut h2) = (0i32, 0i32);
    let mut started = false;
    for f in d.chunks_exact(16) {
        let shift = (f[0] & 15) as i32;
        let pred = ((f[0] >> 4) as usize).min(4);
        let flag = f[1];
        if flag == 7 {
            break;
        }
        // skip leading all-zero frames only before audio starts
        if !started && f.iter().all(|&b| b == 0) {
            continue;
        }
        started = true;
        let (k0, k1) = VAG_COEF[pred];
        for i in 0..28 {
            let byte = f[2 + i / 2];
            let nib = if i & 1 == 0 { byte & 15 } else { byte >> 4 } as i16;
            let s = ((nib << 12) >> shift.min(12)) as i32;
            let v = (s + (h1 * k0 + h2 * k1) / 64).clamp(-32768, 32767);
            h2 = h1;
            h1 = v;
            out.push(v as i16);
        }
        if flag & 1 != 0 && flag != 3 && flag != 2 {
            break;
        }
    }
    out
}

pub struct BankSample {
    pub index: usize,
    pub pcm: Pcm,
}

/// Parse a `.SP2` bank: u32 body_size at 0, VAG body at 0x20, then IECS chunks.
pub fn decode_sp2(d: &[u8]) -> Result<Vec<BankSample>> {
    let evo = crate::mrg::sp2_as_vf4(d);
    let d = evo.as_deref().unwrap_or(d);
    if d.len() < 0x30 {
        bail!("too small");
    }
    let body_size = u32le(d, 0) as usize;
    let body = 0x20usize;
    if body + body_size > d.len() {
        bail!("SP2 body overruns file");
    }
    // find Vagi chunk ("IECS" + "igaV")
    let mut p = body + body_size;
    let mut vagi = None;
    while p + 16 <= d.len() {
        if &d[p..p + 4] == b"IECS" {
            if &d[p + 4..p + 8] == b"igaV" {
                vagi = Some(p);
                break;
            }
            let sz = u32le(d, p + 8) as usize;
            p += sz.max(16);
        } else {
            p += 16;
        }
    }
    let Some(v) = vagi else { bail!("no Vagi chunk") };
    let max = u32le(d, v + 12) as usize;
    if max > 4096 {
        bail!("bad Vagi count");
    }
    let mut ents = vec![];
    for i in 0..=max {
        let eo = v + u32le(d, v + 16 + i * 4) as usize;
        if eo + 8 > d.len() {
            continue;
        }
        let off = u32le(d, eo) as usize;
        let rate = u16le(d, eo + 4) as u32;
        ents.push((i, off, rate));
    }
    let mut offs: Vec<usize> = ents.iter().map(|e| e.1).collect();
    offs.push(body_size);
    offs.sort();
    let mut out = vec![];
    for (i, off, rate) in ents {
        if off >= body_size {
            continue;
        }
        let end = offs.iter().copied().find(|&o| o > off).unwrap_or(body_size);
        let samples = decode_vag(&d[body + off..body + end]);
        if samples.is_empty() {
            continue;
        }
        out.push(BankSample { index: i, pcm: Pcm { rate: if rate == 0 { 22050 } else { rate }, channels: 1, samples } });
    }
    Ok(out)
}

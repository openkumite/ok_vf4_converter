//! CRI's "CRICMP" slide compression (Evolution's select portraits, OTHER/SEL_CHA_*.BIN), as `CMP_DecSlideStd`
//! 0x2ec9b0 in SLUS_206.16 undoes it:
//!
//! ```text
//! "CRICMP\0\0", the version as text ("2.10"), +0x14 u32 the size, +0x18 u32 the data's offset; at the data: u16
//! (skipped), the count of 16-token blocks (big-endian u32; u16 before version 2), the blocks, then i8 a trim, i8
//! the tokens of a last short block and that block. A block: u16 flags (big-endian, bit i = token i), then 16-bit
//! big-endian tokens: flag set = two literal bytes; else v & 0xf000 = 0: v + 3 copies of the last byte, else
//! (v >> 12) + 2 bytes from v & 0xfff back.
//! ```

use anyhow::{Result, bail, ensure};

fn be16(d: &[u8], p: &mut usize) -> Result<u16> {
    let v =
        d.get(*p..*p + 2).and_then(|v| v.try_into().ok()).ok_or_else(|| anyhow::anyhow!("CRICMP: data cut at {p}"))?;
    *p += 2;
    Ok(u16::from_be_bytes(v))
}

/// Decompresses a CRICMP file.
pub fn decode(d: &[u8]) -> Result<Vec<u8>> {
    ensure!(d.starts_with(b"CRICMP\0\0"), "not CRICMP");
    let word = |o: usize| d.get(o..o + 4).and_then(|b| b.try_into().ok()).map(|b| u32::from_le_bytes(b) as usize);
    let (Some(size), Some(start)) = (word(0x14), word(0x18)) else { bail!("CRICMP: header cut") };
    let version: f32 =
        d.get(8..16).map(|v| String::from_utf8_lossy(v).trim_end_matches('\0').parse().unwrap_or(1.0)).unwrap_or(1.0);
    ensure!(size > 0 && size <= 64 << 20, "CRICMP: size {size}");
    let mut p = start + 2;
    let blocks = if version > 2.0 {
        let hi = be16(d, &mut p)?;
        (usize::from(hi) << 16) | usize::from(be16(d, &mut p)?)
    } else {
        usize::from(be16(d, &mut p)?)
    };
    let mut out: Vec<u8> = Vec::with_capacity(size);
    // a block of `n` tokens; Some(true) when the output filled up within a literal pair (one byte of it written)
    let block = |p: &mut usize, n: usize, out: &mut Vec<u8>| -> Result<bool> {
        let flags = be16(d, p)?;
        for i in 0..n {
            ensure!(out.len() < size, "CRICMP: more data than its size");
            let v = be16(d, p)?;
            let room = size - out.len();
            if flags & (1 << i) != 0 {
                out.push((v >> 8) as u8);
                if room == 1 {
                    return Ok(true);
                }
                out.push(v as u8);
            } else if v & 0xf000 == 0 {
                let Some(&last) = out.last() else { bail!("CRICMP: a run before any byte") };
                out.extend(std::iter::repeat_n(last, (usize::from(v) + 3).min(room)));
            } else {
                let dist = usize::from(v & 0xfff);
                ensure!(dist > 0 && dist <= out.len(), "CRICMP: copy from before the start");
                for _ in 0..(usize::from(v >> 12) + 2).min(room) {
                    let b = out.get(out.len() - dist).copied().unwrap_or_default();
                    out.push(b);
                }
            }
        }
        Ok(false)
    };
    let mut half = false;
    for _ in 0..blocks {
        half = block(&mut p, 16, &mut out)?;
    }
    let trim = *d.get(p).ok_or_else(|| anyhow::anyhow!("CRICMP: no trim byte"))? as i8;
    let last = *d.get(p + 1).ok_or_else(|| anyhow::anyhow!("CRICMP: no last block"))? as i8;
    p += 2;
    if last > 0 {
        half = block(&mut p, last as usize, &mut out)?;
    }
    // (the game takes `trim` bytes back, less the one a half-written literal left out)
    let back = i32::from(trim) - i32::from(half);
    ensure!(back >= 0, "CRICMP: the last literal overruns");
    out.truncate(out.len().saturating_sub(back as usize));
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    #[test]
    fn literals_runs_and_copies() {
        // "ab", 2 more 'b' (run 0 -> 3, cut to the size? no: size 10), "cd", a copy of 4 from 4 back
        let mut d = b"CRICMP\0\x002.10\0\0\0\0".to_vec();
        d.extend([0x20, 0, 0, 0, 10, 0, 0, 0, 0x20, 0, 0, 0, 0, 0, 0, 0]);
        d.extend([0x10, 0x00, 0, 0, 0, 0]); // skipped u16, no full block
        d.extend([0, 4]); // trim 0, a last block of 4 tokens
        d.extend([0b0101u16.to_be_bytes()[0], 0b0101u16.to_be_bytes()[1]]);
        d.extend(b"ab");
        d.extend([0x00, 0x00]); // run: 3 x 'b'
        d.extend(b"cd");
        d.extend([0x10, 0x04]); // copy 3 from 4 back
        assert_eq!(super::decode(&d).unwrap(), b"abbbbcdbbc");
        assert!(super::decode(b"CRICMP\0\0").is_err());
    }
}

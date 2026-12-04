//! VF4 `.SP2` sound banks: full parse of the Sony "IECS" (SCEI) .hd/.sq chunks,
//! conversion of sequenced data to Standard MIDI Files, and a small software synth
//! that renders the sequences to 48 kHz stereo PCM using the bank's own samples.
//!
//! File layout (verified on all 36 files, sizes add up exactly):
//!   0x00 u32 bd_size, u32 hd_size, u32 sq_size, u32 0
//!   0x10 bd (PS-ADPCM body, bd_size bytes; Vagi offsets are relative to 0x10)
//!   0x10+bd_size  hd: Vers, Head, Vagi, then either Smpl/Sset/Prog (music bank)
//!                 or Setb (sound-effect timbres)
//!   then sq: Vers, Sequ, then either Midi/Song (music) or Sesq (SE sequences)
//! See NOTES.md for the per-chunk byte layouts.

#![allow(dead_code)]

use crate::util::*;
use anyhow::{Result, bail};
use serde_json::{Value, json};

pub const OUT_RATE: u32 = 48000;

// ------------------------------------------------------------------ data types

#[derive(Debug, Clone)]
pub struct Chunk {
    pub tag: String,
    pub off: usize,
    pub size: usize,
}

#[derive(Debug, Clone)]
pub struct Vag {
    pub index: usize,
    /// offset relative to the body start (file offset 0x10)
    pub offset: usize,
    pub rate: u32,
    /// Vagi attribute byte: bit0 = looped sample
    pub attr: u8,
    pub pcm: Vec<i16>,
    /// loop start / end in samples, from PS-ADPCM frame flags (start = flag bit 2,
    /// end = frame with flags 0x01|0x02)
    pub loop_start: Option<usize>,
    pub loop_end: Option<usize>,
}

/// Smpl entry (0x2a bytes).
#[derive(Debug, Clone)]
pub struct SampleParam {
    pub vag_index: u16,
    pub vel_low: u8,
    pub vel_crossfade: u8,
    pub vel_high: u8,
    pub base_note: u8,
    pub detune: i8,
    pub pan: u8,
    pub group: u8,
    pub priority: u8,
    pub volume: u8,
    pub adsr1: u16,
    pub adsr2: u16,
    pub lfo_attr: u8,
    pub spu_attr: u8,
}

/// Sset entry.
#[derive(Debug, Clone)]
pub struct SampleSet {
    pub vel_curve: u8,
    pub vel_low: u8,
    pub vel_high: u8,
    pub samples: Vec<u16>,
}

/// Program split block (0x14 bytes).
#[derive(Debug, Clone)]
pub struct Split {
    pub sset: u16,
    pub range_low: u8,
    pub crossfade: u8,
    pub range_high: u8,
    pub number: u8,
    pub bend_low: u16,
    pub bend_high: u16,
    pub volume: u8,
    pub pan: u8,
    pub transpose: i8,
    pub detune: i8,
}

#[derive(Debug, Clone)]
pub struct Program {
    pub volume: u8,
    pub pan: u8,
    pub transpose: i8,
    pub detune: i8,
    pub key_follow_pan: i8,
    pub key_follow_pan_center: u8,
    pub attr: u8,
    pub splits: Vec<Split>,
}

/// Setb timbre (0x32 bytes), used by Sesq SE sequences.
#[derive(Debug, Clone)]
pub struct SeTimbre {
    pub vag_index: u16,
    pub volume: u8,
    pub pan: u8,
    /// s8 at +5, values -6..+3 seen; treated as a semitone transpose (guess)
    pub transpose: i8,
    pub b6: u8,
    pub b7: u8,
    pub priority: u8,
    pub b13: u8,
    pub adsr1: u16,
    pub adsr2: u16,
}

#[derive(Debug, Clone)]
pub struct MidiEvent {
    pub tick: u64,
    /// complete message (status byte included); meta = FF type data...
    pub msg: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct SqMidi {
    pub index: usize,
    /// file offset of the Midi data block (u32 data offset, u16 division)
    pub block_off: usize,
    pub division: u16,
    pub events: Vec<MidiEvent>,
    /// bytes consumed from the block start to the end of FF 2F 00
    pub data_len: usize,
}

#[derive(Debug, Clone)]
pub enum SeCmd {
    /// A0 bank timbre velocity: key on a Setb timbre
    Play { bank: u8, timbre: u8, vel: u8 },
    /// B0 bank timbre ctrl dur(varlen) value: ramp a controller of a playing timbre
    /// (only ctrl 7 = volume, value 0 seen: a fade-out)
    Ramp { bank: u8, timbre: u8, ctrl: u8, dur: u32, value: u8 },
}

#[derive(Debug, Clone)]
pub struct SeSeq {
    pub set: usize,
    pub index: usize,
    pub volume: u8,
    pub pan: u8,
    pub ticks_per_sec: u16,
    pub events: Vec<(u64, SeCmd)>,
}

#[derive(Debug, Clone, Default)]
pub struct Sp2Bank {
    pub bd_size: usize,
    pub hd_size: usize,
    pub sq_size: usize,
    pub chunks: Vec<Chunk>,
    pub vags: Vec<Option<Vag>>,
    pub samples: Vec<Option<SampleParam>>,
    pub ssets: Vec<Option<SampleSet>>,
    pub programs: Vec<Option<Program>>,
    pub timbres: Vec<Vec<SeTimbre>>,
    pub midis: Vec<SqMidi>,
    pub songs: Vec<Vec<u8>>,
    pub se_seqs: Vec<SeSeq>,
}

// ------------------------------------------------------------------ PS-ADPCM

const VAG_COEF: [(i32, i32); 5] = [(0, 0), (60, 0), (115, -52), (98, -55), (122, -60)];

/// Decode one PS-ADPCM sample starting at its first frame (normally the 16-byte
/// zero frame). Stops after the frame carrying the end flag (bit 0); a leading
/// `xx 07` padding frame stops decoding without output. Returns pcm and loop points.
pub fn decode_vag_frames(d: &[u8]) -> (Vec<i16>, Option<usize>, Option<usize>) {
    let mut out = Vec::with_capacity(d.len() / 16 * 28);
    let (mut h1, mut h2) = (0i32, 0i32);
    let (mut ls, mut le) = (None, None);
    for (idx, f) in d.chunks_exact(16).enumerate() {
        let flag = f[1];
        if flag == 7 {
            break;
        }
        let shift = (f[0] & 15) as i32;
        let pred = ((f[0] >> 4) as usize).min(4);
        let (k0, k1) = VAG_COEF[pred];
        if flag & 4 != 0 && ls.is_none() {
            ls = Some(idx * 28);
        }
        for i in 0..28 {
            let byte = f[2 + i / 2];
            let nib = if i & 1 == 0 { byte & 15 } else { byte >> 4 } as i16;
            let s = ((nib << 12) >> shift.min(12)) as i32;
            let v = (s + (h1 * k0 + h2 * k1) / 64).clamp(-32768, 32767);
            h2 = h1;
            h1 = v;
            out.push(v as i16);
        }
        if flag & 1 != 0 {
            if flag & 2 != 0 {
                le = Some(out.len());
            }
            break;
        }
    }
    if le.is_none() {
        ls = None;
    }
    (out, ls, le)
}

// ------------------------------------------------------------------ parsing

fn rd8(d: &[u8], o: usize) -> Result<u8> {
    d.get(o).copied().ok_or_else(|| anyhow::anyhow!("read past end at {o:#x}"))
}
fn rd16(d: &[u8], o: usize) -> Result<u16> {
    if o + 2 > d.len() {
        bail!("read past end at {o:#x}");
    }
    Ok(u16le(d, o))
}
fn rd32(d: &[u8], o: usize) -> Result<u32> {
    try_u32(d, o)
}

/// Offset table of an indexed chunk: u32 max_index at +0x0C, u32 offsets at +0x10
/// (0xFFFFFFFF = empty slot). Returns absolute offsets.
fn index_table(d: &[u8], chunk: usize, table_at: usize, max_at: usize) -> Result<Vec<Option<usize>>> {
    let max = rd32(d, chunk + max_at)? as usize;
    if max > 4096 {
        bail!("bad index count {max}");
    }
    let mut v = Vec::with_capacity(max + 1);
    for i in 0..=max {
        let o = rd32(d, chunk + table_at + i * 4)?;
        v.push(if o == 0xffff_ffff { None } else { Some(chunk + o as usize) });
    }
    Ok(v)
}

fn read_varlen(d: &[u8], p: &mut usize) -> Result<u32> {
    let mut v = 0u32;
    for _ in 0..4 {
        let b = rd8(d, *p)?;
        *p += 1;
        v = (v << 7) | (b & 0x7f) as u32;
        if b < 0x80 {
            return Ok(v);
        }
    }
    bail!("varlen too long at {:#x}", *p)
}

/// Parse Sony SQ "Midi" data: SMF-like events with running status, plus two Sony
/// extensions: note-off (8x) carries only the key byte, and when the last data byte
/// of a channel message has bit 7 set, the bit is cleared and the next event follows
/// with an implied delta of 0 (no delta bytes).
pub fn parse_sq_midi_data(d: &[u8], start: usize, end: usize) -> Result<(Vec<MidiEvent>, usize)> {
    let mut p = start;
    let mut tick = 0u64;
    let mut status = 0u8;
    let mut ev = vec![];
    let mut read_delta = true;
    while p < end {
        if read_delta {
            tick += read_varlen(d, &mut p)? as u64;
        }
        read_delta = true;
        let mut b = rd8(d, p)?;
        if b >= 0x80 {
            p += 1;
            if b < 0xf0 {
                status = b;
            }
        } else {
            if status == 0 {
                bail!("running status without status at {p:#x}");
            }
            b = status;
        }
        match b {
            0xff => {
                let ty = rd8(d, p)?;
                p += 1;
                let len = read_varlen(d, &mut p)? as usize;
                if p + len > d.len() {
                    bail!("meta overruns");
                }
                let mut m = vec![0xff, ty];
                m.extend_from_slice(&d[p..p + len]);
                p += len;
                ev.push(MidiEvent { tick, msg: m });
                if ty == 0x2f {
                    return Ok((ev, p - start));
                }
            }
            0xf0 | 0xf7 => {
                let len = read_varlen(d, &mut p)? as usize;
                let mut m = vec![b];
                m.extend_from_slice(&d[p..(p + len).min(d.len())]);
                p += len;
                ev.push(MidiEvent { tick, msg: m });
            }
            0x80..=0xef => {
                let n = match b & 0xf0 {
                    0x80 | 0xc0 | 0xd0 => 1,
                    _ => 2,
                };
                let mut m = vec![b];
                for _ in 0..n {
                    m.push(rd8(d, p)?);
                    p += 1;
                }
                let last = m.len() - 1;
                if m[last] & 0x80 != 0 {
                    m[last] &= 0x7f;
                    read_delta = false;
                }
                if m[1] & 0x80 != 0 {
                    bail!("bad data byte at {:#x}", p);
                }
                ev.push(MidiEvent { tick, msg: m });
            }
            _ => bail!("unsupported status {b:#x} at {p:#x}"),
        }
    }
    bail!("Midi data has no end-of-track")
}

pub fn parse_sp2(d: &[u8]) -> Result<Sp2Bank> {
    let evo = crate::mrg::sp2_as_vf4(d);
    let d = evo.as_deref().unwrap_or(d);
    if d.len() < 0x20 {
        bail!("too small");
    }
    let mut b = Sp2Bank {
        bd_size: u32le(d, 0) as usize,
        hd_size: u32le(d, 4) as usize,
        sq_size: u32le(d, 8) as usize,
        ..Default::default()
    };
    let hd = 0x10 + b.bd_size;
    if hd + b.hd_size + b.sq_size != d.len() {
        bail!("SP2 sizes do not add up ({:#x} vs {:#x})", hd + b.hd_size + b.sq_size, d.len());
    }
    // walk all IECS chunks of hd and sq
    let mut p = hd;
    while p + 12 <= d.len() {
        if &d[p..p + 4] != b"IECS" {
            bail!("expected IECS at {p:#x}");
        }
        let tag: String = d[p + 4..p + 8].iter().rev().map(|&c| c as char).collect();
        let size = u32le(d, p + 8) as usize;
        if size < 0x10 || p + size > d.len() {
            bail!("bad chunk size {size:#x} at {p:#x}");
        }
        b.chunks.push(Chunk { tag, off: p, size });
        p += size;
    }
    if p != d.len() {
        bail!("chunks do not end at EOF");
    }
    let find = |t: &str| b.chunks.iter().find(|c| c.tag == t).map(|c| c.off);
    let body = 0x10usize;

    // Vagi
    if let Some(c) = find("Vagi") {
        let ents = index_table(d, c, 0x10, 0x0c)?;
        let mut offs: Vec<usize> = vec![];
        let mut raw = vec![];
        for (i, e) in ents.iter().enumerate() {
            if let Some(e) = *e {
                let off = rd32(d, e)? as usize;
                let rate = rd16(d, e + 4)? as u32;
                let attr = rd8(d, e + 6)?;
                offs.push(off);
                raw.push((i, off, rate, attr));
            }
        }
        offs.push(b.bd_size);
        offs.sort();
        b.vags = vec![None; ents.len()];
        for (i, off, rate, attr) in raw {
            if off >= b.bd_size {
                continue;
            }
            let end = offs.iter().copied().find(|&o| o > off).unwrap_or(b.bd_size);
            let (pcm, ls, le) = decode_vag_frames(&d[body + off..body + end]);
            b.vags[i] = Some(Vag { index: i, offset: off, rate: if rate == 0 { 22050 } else { rate }, attr, pcm, loop_start: ls, loop_end: le });
        }
    }
    // Smpl
    if let Some(c) = find("Smpl") {
        for e in index_table(d, c, 0x10, 0x0c)? {
            b.samples.push(match e {
                None => None,
                Some(o) => {
                    if o + 0x2a > d.len() {
                        bail!("Smpl entry overruns");
                    }
                    Some(SampleParam {
                        vag_index: u16le(d, o),
                        vel_low: d[o + 2],
                        vel_crossfade: d[o + 3],
                        vel_high: d[o + 4],
                        base_note: d[o + 11],
                        detune: d[o + 12] as i8,
                        pan: d[o + 13],
                        group: d[o + 14],
                        priority: d[o + 15],
                        volume: d[o + 16],
                        adsr1: u16le(d, o + 18),
                        adsr2: u16le(d, o + 20),
                        lfo_attr: d[o + 40],
                        spu_attr: d[o + 41],
                    })
                }
            });
        }
    }
    // Sset
    if let Some(c) = find("Sset") {
        for e in index_table(d, c, 0x10, 0x0c)? {
            b.ssets.push(match e {
                None => None,
                Some(o) => {
                    let n = rd8(d, o + 3)? as usize;
                    let mut s = vec![];
                    for k in 0..n {
                        s.push(rd16(d, o + 4 + k * 2)?);
                    }
                    Some(SampleSet { vel_curve: d[o], vel_low: d[o + 1], vel_high: d[o + 2], samples: s })
                }
            });
        }
    }
    // Prog
    if let Some(c) = find("Prog") {
        for e in index_table(d, c, 0x10, 0x0c)? {
            b.programs.push(match e {
                None => None,
                Some(o) => {
                    let sb = o + rd32(d, o)? as usize;
                    let n = rd8(d, o + 4)? as usize;
                    let sz = rd8(d, o + 5)? as usize;
                    let mut splits = vec![];
                    for k in 0..n {
                        let s = sb + k * sz;
                        if s + 0x14 > d.len() {
                            bail!("split overruns");
                        }
                        splits.push(Split {
                            sset: u16le(d, s),
                            range_low: d[s + 2],
                            crossfade: d[s + 3],
                            range_high: d[s + 4],
                            number: d[s + 5],
                            bend_low: u16le(d, s + 6),
                            bend_high: u16le(d, s + 8),
                            volume: d[s + 16],
                            pan: d[s + 17],
                            transpose: d[s + 18] as i8,
                            detune: d[s + 19] as i8,
                        });
                    }
                    Some(Program {
                        volume: d[o + 6],
                        pan: d[o + 7],
                        transpose: d[o + 8] as i8,
                        detune: d[o + 9] as i8,
                        key_follow_pan: d[o + 10] as i8,
                        key_follow_pan_center: d[o + 11],
                        attr: d[o + 12],
                        splits,
                    })
                }
            });
        }
    }
    // Setb
    if let Some(c) = find("Setb") {
        for e in index_table(d, c, 0x10, 0x0c)? {
            let mut v = vec![];
            if let Some(o) = e {
                let esz = rd16(d, o + 12)? as usize;
                let n = rd8(d, o + 14)? as usize + 1;
                if esz < 0x12 {
                    bail!("bad Setb entry size");
                }
                for k in 0..n {
                    let t = o + 16 + k * esz;
                    if t + esz > d.len() {
                        bail!("Setb overruns");
                    }
                    v.push(SeTimbre {
                        vag_index: u16le(d, t),
                        volume: d[t + 3],
                        pan: d[t + 4],
                        transpose: d[t + 5] as i8,
                        b6: d[t + 6],
                        b7: d[t + 7],
                        priority: d[t + 9],
                        b13: d[t + 13],
                        adsr1: u16le(d, t + 14),
                        adsr2: u16le(d, t + 16),
                    });
                }
            }
            b.timbres.push(v);
        }
    }
    // Midi
    if let Some(c) = find("Midi") {
        let csz = rd32(d, c + 8)? as usize;
        for (i, e) in index_table(d, c, 0x10, 0x0c)?.into_iter().enumerate() {
            let Some(o) = e else { continue };
            let data = o + rd32(d, o)? as usize;
            let division = rd16(d, o + 4)?;
            let (events, used) = parse_sq_midi_data(d, data, c + csz)?;
            b.midis.push(SqMidi { index: i, block_off: o, division, events, data_len: data - o + used });
        }
    }
    // Song (format unknown, kept raw)
    if let Some(c) = find("Song") {
        let csz = rd32(d, c + 8)? as usize;
        let ents = index_table(d, c, 0x10, 0x0c)?;
        let mut starts: Vec<usize> = ents.iter().flatten().copied().collect();
        starts.push(c + csz);
        starts.sort();
        for o in ents.into_iter().flatten() {
            let end = starts.iter().copied().find(|&s| s > o).unwrap_or(c + csz);
            let mut raw = d[o..end].to_vec();
            while raw.len() > 1 && raw[raw.len() - 1] == 0xff {
                raw.pop();
            }
            b.songs.push(raw);
        }
    }
    // Sesq
    if let Some(c) = find("Sesq") {
        let sets = index_table(d, c, 0x20, 0x0c)?;
        for (si, s) in sets.into_iter().enumerate() {
            let Some(s) = s else { continue };
            for (qi, q) in index_table(d, s, 0x10, 0x00)?.into_iter().enumerate() {
                let Some(q) = q else { continue };
                // offsets inside a set are relative to the Sesq chunk, not the set
                let q = q - s + c;
                let hl = rd32(d, q)? as usize;
                let len = rd32(d, q + 8)? as usize;
                let (vol, pan, tps) = (rd8(d, q + 4)?, rd8(d, q + 5)?, rd16(d, q + 6)?);
                let mut p = q + hl;
                let end = p + len;
                let mut t = 0u64;
                let mut events = vec![];
                let mut ended = false;
                while p < end {
                    t += read_varlen(d, &mut p)? as u64;
                    let op = rd8(d, p)?;
                    p += 1;
                    match op {
                        0xff => {
                            ended = true;
                            break;
                        }
                        // (Evolution's banks key on with 0x90)
                        0x90 | 0xa0 => {
                            events.push((t, SeCmd::Play { bank: rd8(d, p)?, timbre: rd8(d, p + 1)?, vel: rd8(d, p + 2)? }));
                            p += 3;
                        }
                        0xb0 => {
                            let (bank, timbre, ctrl) = (rd8(d, p)?, rd8(d, p + 1)?, rd8(d, p + 2)?);
                            p += 3;
                            let dur = read_varlen(d, &mut p)?;
                            let value = rd8(d, p)?;
                            p += 1;
                            events.push((t, SeCmd::Ramp { bank, timbre, ctrl, dur, value }));
                        }
                        _ => bail!("unknown Sesq opcode {op:#x} at {:#x}", p - 1),
                    }
                }
                if !ended || p != end {
                    bail!("Sesq {si}/{qi} does not end exactly at its length");
                }
                b.se_seqs.push(SeSeq { set: si, index: qi, volume: vol, pan, ticks_per_sec: tps, events });
            }
        }
    }
    Ok(b)
}

// ------------------------------------------------------------------ SMF export

fn push_varlen(out: &mut Vec<u8>, mut v: u32) {
    let mut buf = [0u8; 5];
    let mut n = 0;
    loop {
        buf[n] = (v & 0x7f) as u8;
        n += 1;
        v >>= 7;
        if v == 0 {
            break;
        }
    }
    for i in (0..n).rev() {
        out.push(buf[i] | if i > 0 { 0x80 } else { 0 });
    }
}

/// Standard MIDI File (format 0). Sony 1-byte note-offs become `8n kk 40`.
pub fn midi_to_smf(m: &SqMidi) -> Vec<u8> {
    let mut trk = vec![];
    let mut last = 0u64;
    for e in &m.events {
        push_varlen(&mut trk, (e.tick - last) as u32);
        last = e.tick;
        let s = e.msg[0];
        if s == 0xff {
            trk.push(0xff);
            trk.push(e.msg[1]);
            push_varlen(&mut trk, (e.msg.len() - 2) as u32);
            trk.extend_from_slice(&e.msg[2..]);
        } else if s == 0xf0 || s == 0xf7 {
            trk.push(s);
            push_varlen(&mut trk, (e.msg.len() - 1) as u32);
            trk.extend_from_slice(&e.msg[1..]);
        } else if s & 0xf0 == 0x80 && e.msg.len() == 2 {
            trk.extend_from_slice(&[s, e.msg[1], 0x40]);
        } else {
            trk.extend_from_slice(&e.msg);
        }
    }
    let mut out = b"MThd".to_vec();
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&m.division.to_be_bytes());
    out.extend_from_slice(b"MTrk");
    out.extend_from_slice(&(trk.len() as u32).to_be_bytes());
    out.extend_from_slice(&trk);
    out
}

// ------------------------------------------------------------------ SPU2-style ADSR

#[derive(Clone, Debug)]
struct EnvRate {
    rate: u8,
    dec: bool,
    exp: bool,
    counter: u32,
    inc: u32,
    step: i32,
}

impl EnvRate {
    /// `mask` is 0x7f for attack/sustain and 0x7c for decay/release (all-ones rate = frozen).
    fn new(rate: u8, dec: bool, exp: bool, mask: u8) -> Self {
        let base = 7 - (rate & 3) as i32;
        let mut step = if dec { !base } else { base };
        let mut inc = 0x8000u32;
        if rate < 44 {
            step *= 1 << (11 - (rate >> 2));
        } else if rate >= 48 {
            inc >>= (rate >> 2) - 11;
        }
        if rate & mask == mask {
            inc = 0;
        }
        EnvRate { rate, dec, exp, counter: 0, inc, step }
    }
    fn tick(&mut self, level: i32) -> i32 {
        let mut inc = self.inc;
        let mut step = self.step;
        if self.exp {
            if self.dec {
                step = (step * level) >> 15;
            } else if level >= 0x6000 {
                if self.rate < 40 {
                    step >>= 2;
                } else if self.rate >= 44 {
                    inc >>= 2;
                } else {
                    step >>= 1;
                    inc >>= 1;
                }
            }
        }
        self.counter += inc;
        if self.counter & 0x8000 == 0 {
            return level;
        }
        self.counter = 0;
        (level + step).clamp(0, 0x7fff)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Attack,
    Decay,
    Sustain,
    Release,
    Off,
}

#[derive(Clone, Debug)]
struct Adsr {
    adsr1: u16,
    adsr2: u16,
    phase: Phase,
    level: i32,
    sustain_level: i32,
    cur: EnvRate,
}

impl Adsr {
    fn new(adsr1: u16, adsr2: u16) -> Self {
        let ar = ((adsr1 >> 8) & 0x7f) as u8;
        let cur = EnvRate::new(ar, false, adsr1 & 0x8000 != 0, 0x7f);
        let sustain_level = (((adsr1 & 0xf) as i32 + 1) * 0x800).min(0x7fff);
        Adsr { adsr1, adsr2, phase: Phase::Attack, level: 0, sustain_level, cur }
    }
    fn release(&mut self) {
        if matches!(self.phase, Phase::Release | Phase::Off) {
            return;
        }
        self.phase = Phase::Release;
        let rr = ((self.adsr2 & 0x1f) << 2) as u8;
        self.cur = EnvRate::new(rr, true, self.adsr2 & 0x20 != 0, 0x7c);
    }
    fn tick(&mut self) -> f32 {
        match self.phase {
            Phase::Off => return 0.0,
            Phase::Attack => {
                self.level = self.cur.tick(self.level);
                if self.level >= 0x7fff {
                    self.phase = Phase::Decay;
                    let dr = (((self.adsr1 >> 4) & 0xf) << 2) as u8;
                    self.cur = EnvRate::new(dr, true, true, 0x7c);
                }
            }
            Phase::Decay => {
                self.level = self.cur.tick(self.level);
                if self.level <= self.sustain_level {
                    self.phase = Phase::Sustain;
                    let sr = ((self.adsr2 >> 6) & 0x7f) as u8;
                    self.cur = EnvRate::new(sr, self.adsr2 & 0x4000 != 0, self.adsr2 & 0x8000 != 0, 0x7f);
                }
            }
            Phase::Sustain => {
                self.level = self.cur.tick(self.level);
            }
            Phase::Release => {
                self.level = self.cur.tick(self.level);
                if self.level <= 0 {
                    self.phase = Phase::Off;
                }
            }
        }
        self.level as f32 / 32767.0
    }
}

// ------------------------------------------------------------------ synth core

struct Voice {
    vag: usize,
    pos: f64,
    step: f64,
    env: Adsr,
    gain: f32,
    pan: i32,
    /// extra multiplier (channel volume/expression or SE fade)
    mul: f32,
    ramp: Option<(f32, f32)>, // (target, per-sample delta)
    chan: i32,
    key: u8,
    released: bool,
    dead: bool,
}

fn pan_gains(p: i32) -> (f32, f32) {
    let p = p.clamp(0, 127);
    let l = if p <= 64 { 1.0 } else { (127 - p) as f32 / 63.0 };
    let r = if p >= 64 { 1.0 } else { p as f32 / 64.0 };
    (l, r)
}

#[derive(Clone, Debug)]
pub struct RenderOpts {
    /// seconds rendered after the last event while voices still sound
    pub tail_max: f32,
    /// absolute cap on output length in seconds
    pub max_seconds: f32,
    /// peak target if the mix would clip (0..1)
    pub normalize_to: f32,
}

impl Default for RenderOpts {
    fn default() -> Self {
        RenderOpts { tail_max: 30.0, max_seconds: 600.0, normalize_to: 0.95 }
    }
}

#[derive(Debug)]
pub struct Rendered {
    pub rate: u32,
    /// interleaved stereo
    pub samples: Vec<i16>,
    pub peak_before: f32,
    pub gain: f32,
    pub voices_started: usize,
    pub notes_unmapped: usize,
}

impl Rendered {
    pub fn duration(&self) -> f32 {
        self.samples.len() as f32 / 2.0 / self.rate as f32
    }
    pub fn rms(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let s: f64 = self.samples.iter().map(|&x| (x as f64 / 32768.0).powi(2)).sum();
        (s / self.samples.len() as f64).sqrt() as f32
    }
    pub fn to_wav(&self) -> Vec<u8> {
        wav_bytes(self.rate, 2, &self.samples)
    }
}

pub fn wav_bytes(rate: u32, ch: u16, s: &[i16]) -> Vec<u8> {
    let n = (s.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + n as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + n).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&ch.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * ch as u32 * 2).to_le_bytes());
    w.extend_from_slice(&(ch * 2).to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&n.to_le_bytes());
    for x in s {
        w.extend_from_slice(&x.to_le_bytes());
    }
    w
}

struct Mixer<'a> {
    bank: &'a Sp2Bank,
    pcm: Vec<Option<Vec<f32>>>,
    voices: Vec<Voice>,
    out: Vec<f32>,
    started: usize,
}

impl<'a> Mixer<'a> {
    fn new(bank: &'a Sp2Bank) -> Self {
        let pcm = bank
            .vags
            .iter()
            .map(|v| v.as_ref().map(|v| v.pcm.iter().map(|&x| x as f32 / 32768.0).collect()))
            .collect();
        Mixer { bank, pcm, voices: vec![], out: vec![], started: 0 }
    }
    #[allow(clippy::too_many_arguments)]
    fn start(&mut self, vag: usize, semis: f64, gain: f32, pan: i32, adsr1: u16, adsr2: u16, chan: i32, key: u8, mul: f32) {
        let Some(Some(v)) = self.bank.vags.get(vag) else { return };
        let step = v.rate as f64 / OUT_RATE as f64 * 2f64.powf(semis / 12.0);
        self.voices.push(Voice { vag, pos: 0.0, step, env: Adsr::new(adsr1, adsr2), gain, pan, mul, ramp: None, chan, key, released: false, dead: false });
        self.started += 1;
    }
    fn active(&self) -> bool {
        self.voices.iter().any(|v| !v.dead)
    }
    fn run(&mut self, n: usize) {
        let base = self.out.len();
        self.out.resize(base + n * 2, 0.0);
        for v in self.voices.iter_mut().filter(|v| !v.dead) {
            let info = self.bank.vags[v.vag].as_ref().unwrap();
            let pcm = self.pcm[v.vag].as_ref().unwrap();
            let end = info.loop_end.unwrap_or(pcm.len()).min(pcm.len());
            let (gl, gr) = pan_gains(v.pan);
            for i in 0..n {
                let ip = v.pos as usize;
                if ip >= end {
                    match info.loop_start {
                        Some(ls) if info.loop_end.is_some() && ls < end => v.pos -= (end - ls) as f64,
                        _ => {
                            v.dead = true;
                            break;
                        }
                    }
                }
                let ip = v.pos as usize;
                let fr = (v.pos - ip as f64) as f32;
                let nx = if ip + 1 < end { pcm[ip + 1] } else if let (Some(ls), Some(_)) = (info.loop_start, info.loop_end) { pcm[ls] } else { 0.0 };
                let s = pcm[ip] + (nx - pcm[ip]) * fr;
                let e = v.env.tick();
                if v.env.phase == Phase::Off {
                    v.dead = true;
                    break;
                }
                if let Some((t, dlt)) = v.ramp {
                    v.mul += dlt;
                    if (dlt <= 0.0 && v.mul <= t) || (dlt > 0.0 && v.mul >= t) {
                        v.mul = t;
                        v.ramp = None;
                    }
                }
                let a = s * e * v.gain * v.mul;
                self.out[base + i * 2] += a * gl;
                self.out[base + i * 2 + 1] += a * gr;
                v.pos += v.step;
            }
        }
        self.voices.retain(|v| !v.dead);
    }
    fn finish(mut self, opts: &RenderOpts, unmapped: usize) -> Rendered {
        // short fade on hard cut if anything still sounds
        if self.active() {
            let n = (OUT_RATE as usize / 20).min(self.out.len() / 2);
            let len = self.out.len() / 2;
            for i in 0..n {
                let g = i as f32 / n as f32;
                let k = len - 1 - (n - 1 - i);
                self.out[k * 2] *= g;
                self.out[k * 2 + 1] *= g;
            }
        }
        let peak = self.out.iter().fold(0f32, |m, &x| m.max(x.abs()));
        let gain = if peak > opts.normalize_to { opts.normalize_to / peak } else { 1.0 };
        let samples = self.out.iter().map(|&x| (x * gain * 32767.0).round().clamp(-32768.0, 32767.0) as i16).collect();
        Rendered { rate: OUT_RATE, samples, peak_before: peak, gain, voices_started: self.started, notes_unmapped: unmapped }
    }
    /// advance until `target` sample frames have been produced (in blocks of 256)
    fn advance_to(&mut self, target: usize) {
        while self.out.len() / 2 < target {
            let n = (target - self.out.len() / 2).min(256);
            self.run(n);
        }
    }
    fn drain(&mut self, last_event: usize, opts: &RenderOpts) {
        let cap = (opts.max_seconds * OUT_RATE as f32) as usize;
        let tail_end = last_event + (opts.tail_max * OUT_RATE as f32) as usize;
        while self.active() && self.out.len() / 2 < tail_end.min(cap) {
            let n = (tail_end.min(cap) - self.out.len() / 2).min(256);
            self.run(n);
        }
    }
}

#[derive(Clone, Copy)]
struct ChanState {
    program: u8,
    volume: u8,
    expr: u8,
    pan: u8,
}

/// Render a Midi sequence with the bank's Prog/Sset/Smpl instruments.
pub fn render_midi(bank: &Sp2Bank, midi_idx: usize, opts: &RenderOpts) -> Result<Rendered> {
    let Some(m) = bank.midis.get(midi_idx) else { bail!("no Midi block {midi_idx}") };
    let mut mx = Mixer::new(bank);
    let mut ch = [ChanState { program: 0, volume: 127, expr: 127, pan: 64 }; 16];
    let mut tempo = 500_000f64; // us per quarter
    let mut last_tick = 0u64;
    let mut t_sec = 0f64;
    let mut unmapped = 0usize;
    let cap = (opts.max_seconds * OUT_RATE as f32) as usize;
    for e in &m.events {
        t_sec += (e.tick - last_tick) as f64 * tempo / 1e6 / m.division.max(1) as f64;
        last_tick = e.tick;
        let at = ((t_sec * OUT_RATE as f64).round() as usize).min(cap);
        mx.advance_to(at);
        let s = e.msg[0];
        let c = (s & 15) as usize;
        match s & 0xf0 {
            0xf0 if s == 0xff && e.msg[1] == 0x51 && e.msg.len() >= 5 => {
                tempo = ((e.msg[2] as u32) << 16 | (e.msg[3] as u32) << 8 | e.msg[4] as u32) as f64;
            }
            0xc0 => ch[c].program = e.msg[1],
            0xb0 => {
                match e.msg[1] {
                    7 => ch[c].volume = e.msg[2],
                    10 => ch[c].pan = e.msg[2],
                    11 => ch[c].expr = e.msg[2],
                    _ => {}
                }
                let mul = ch[c].volume as f32 / 127.0 * ch[c].expr as f32 / 127.0;
                for v in mx.voices.iter_mut().filter(|v| v.chan == c as i32) {
                    v.mul = mul;
                }
            }
            0x80 | 0x90 => {
                let key = e.msg[1];
                let vel = if s & 0xf0 == 0x90 { e.msg[2] } else { 0 };
                if vel == 0 {
                    for v in mx.voices.iter_mut().filter(|v| v.chan == c as i32 && v.key == key && !v.released) {
                        v.released = true;
                        v.env.release();
                    }
                    continue;
                }
                let st = ch[c];
                let Some(Some(pg)) = bank.programs.get(st.program as usize) else {
                    unmapped += 1;
                    continue;
                };
                let Some(sp) = pg.splits.iter().find(|sp| sp.range_low <= key && key <= sp.range_high) else {
                    unmapped += 1;
                    continue;
                };
                let Some(Some(ss)) = bank.ssets.get(sp.sset as usize) else {
                    unmapped += 1;
                    continue;
                };
                if vel < ss.vel_low || vel > ss.vel_high {
                    continue;
                }
                let mul = st.volume as f32 / 127.0 * st.expr as f32 / 127.0;
                for &si in &ss.samples {
                    let Some(Some(smp)) = bank.samples.get(si as usize) else { continue };
                    if vel < smp.vel_low || vel > smp.vel_high {
                        continue;
                    }
                    let semis = key as f64 - smp.base_note as f64
                        + pg.transpose as f64
                        + sp.transpose as f64
                        + (smp.detune as f64 + pg.detune as f64 + sp.detune as f64) / 128.0;
                    let gain = pg.volume as f32 / 127.0 * sp.volume as f32 / 127.0 * smp.volume as f32 / 127.0 * vel as f32 / 127.0;
                    let pan = st.pan as i32 + (pg.pan as i32 - 64) + (sp.pan as i32 - 64) + (smp.pan as i32 - 64);
                    mx.start(smp.vag_index as usize, semis, gain, pan, smp.adsr1, smp.adsr2, c as i32, key, mul);
                }
            }
            _ => {}
        }
    }
    let last = mx.out.len() / 2;
    mx.drain(last, opts);
    Ok(mx.finish(opts, unmapped))
}

/// Render one Sesq SE sequence with the bank's Setb timbres (played at native pitch
/// plus the timbre transpose byte).
pub fn render_se(bank: &Sp2Bank, seq_idx: usize, opts: &RenderOpts) -> Result<Rendered> {
    let Some(q) = bank.se_seqs.get(seq_idx) else { bail!("no SE sequence {seq_idx}") };
    let mut mx = Mixer::new(bank);
    let tps = q.ticks_per_sec.max(1) as f64;
    let cap = (opts.max_seconds * OUT_RATE as f32) as usize;
    let mut unmapped = 0;
    for (t, cmd) in &q.events {
        let at = ((*t as f64 / tps * OUT_RATE as f64).round() as usize).min(cap);
        mx.advance_to(at);
        match *cmd {
            SeCmd::Play { bank: bk, timbre, vel } if vel == 0 => {
                // velocity 0 = key off for that timbre (seen in SE_STAGE_STANDS 0/4)
                for v in mx.voices.iter_mut().filter(|v| v.chan == bk as i32 && v.key == timbre && !v.released) {
                    v.released = true;
                    v.env.release();
                }
            }
            SeCmd::Play { bank: bk, timbre, vel } => {
                let Some(tb) = bank.timbres.get(bk as usize).and_then(|v| v.get(timbre as usize)) else {
                    unmapped += 1;
                    continue;
                };
                let gain = q.volume as f32 / 127.0 * tb.volume as f32 / 127.0 * vel as f32 / 127.0;
                let pan = tb.pan as i32 + q.pan as i32 - 64;
                mx.start(tb.vag_index as usize, tb.transpose as f64, gain, pan, tb.adsr1, tb.adsr2, bk as i32, timbre, 1.0);
            }
            SeCmd::Ramp { bank: bk, timbre, ctrl, dur, value } => {
                if ctrl != 7 {
                    continue;
                }
                let n = (dur as f64 / tps * OUT_RATE as f64).max(1.0) as f32;
                let target = value as f32 / 127.0;
                for v in mx.voices.iter_mut().filter(|v| v.chan == bk as i32 && v.key == timbre) {
                    v.ramp = Some((target, (target - v.mul) / n));
                }
            }
        }
    }
    let last = mx.out.len() / 2;
    mx.drain(last, opts);
    Ok(mx.finish(opts, unmapped))
}

// ------------------------------------------------------------------ metadata

fn adsr_json(a1: u16, a2: u16) -> Value {
    json!({
        "adsr1": format!("{a1:#06x}"), "adsr2": format!("{a2:#06x}"),
        "attack_rate": (a1 >> 8) & 0x7f, "attack_exp": a1 & 0x8000 != 0,
        "decay_rate": ((a1 >> 4) & 0xf) << 2, "sustain_level": ((a1 & 0xf) + 1) * 0x800,
        "sustain_rate": (a2 >> 6) & 0x7f, "sustain_dec": a2 & 0x4000 != 0, "sustain_exp": a2 & 0x8000 != 0,
        "release_rate": (a2 & 0x1f) << 2, "release_exp": a2 & 0x20 != 0,
    })
}

pub fn bank_json(b: &Sp2Bank) -> Value {
    let vags: Vec<Value> = b
        .vags
        .iter()
        .flatten()
        .map(|v| {
            json!({"index": v.index, "offset": v.offset, "rate": v.rate, "attr": v.attr,
                   "looped": v.loop_end.is_some(), "samples": v.pcm.len(),
                   "loop_start": v.loop_start, "loop_end": v.loop_end})
        })
        .collect();
    let samples: Vec<Value> = b
        .samples
        .iter()
        .enumerate()
        .filter_map(|(i, s)| s.as_ref().map(|s| (i, s)))
        .map(|(i, s)| {
            json!({"index": i, "vag": s.vag_index, "vel": [s.vel_low, s.vel_high], "vel_crossfade": s.vel_crossfade,
                   "base_note": s.base_note, "detune": s.detune, "pan": s.pan, "group": s.group,
                   "priority": s.priority, "volume": s.volume, "adsr": adsr_json(s.adsr1, s.adsr2),
                   "lfo_attr": s.lfo_attr, "spu_attr": s.spu_attr})
        })
        .collect();
    let ssets: Vec<Value> = b
        .ssets
        .iter()
        .enumerate()
        .filter_map(|(i, s)| s.as_ref().map(|s| json!({"index": i, "vel_curve": s.vel_curve, "vel": [s.vel_low, s.vel_high], "samples": s.samples})))
        .collect();
    let progs: Vec<Value> = b
        .programs
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            p.as_ref().map(|p| {
                let sp: Vec<Value> = p
                    .splits
                    .iter()
                    .map(|s| json!({"sset": s.sset, "keys": [s.range_low, s.range_high], "crossfade": s.crossfade,
                                    "number": s.number, "bend": [s.bend_low, s.bend_high], "volume": s.volume,
                                    "pan": s.pan, "transpose": s.transpose, "detune": s.detune}))
                    .collect();
                json!({"index": i, "volume": p.volume, "pan": p.pan, "transpose": p.transpose, "detune": p.detune,
                       "key_follow_pan": p.key_follow_pan, "key_follow_pan_center": p.key_follow_pan_center,
                       "attr": p.attr, "splits": sp})
            })
        })
        .collect();
    let timbres: Vec<Value> = b
        .timbres
        .iter()
        .map(|set| {
            Value::Array(
                set.iter()
                    .map(|t| json!({"vag": t.vag_index, "volume": t.volume, "pan": t.pan, "transpose": t.transpose,
                                    "b6": t.b6, "b7": t.b7, "priority": t.priority, "b13": t.b13,
                                    "adsr": adsr_json(t.adsr1, t.adsr2)}))
                    .collect(),
            )
        })
        .collect();
    let midis: Vec<Value> = b
        .midis
        .iter()
        .map(|m| {
            let notes = m.events.iter().filter(|e| e.msg[0] & 0xf0 == 0x90 && e.msg[2] > 0).count();
            json!({"index": m.index, "division": m.division, "events": m.events.len(), "notes": notes,
                   "ticks": m.events.last().map(|e| e.tick).unwrap_or(0)})
        })
        .collect();
    let se: Vec<Value> = b
        .se_seqs
        .iter()
        .map(|q| {
            let ev: Vec<Value> = q
                .events
                .iter()
                .map(|(t, c)| match c {
                    SeCmd::Play { bank, timbre, vel } => json!({"t": t, "play": [bank, timbre, vel]}),
                    SeCmd::Ramp { bank, timbre, ctrl, dur, value } => json!({"t": t, "ramp": [bank, timbre, ctrl, dur, value]}),
                })
                .collect();
            json!({"set": q.set, "index": q.index, "volume": q.volume, "pan": q.pan, "ticks_per_sec": q.ticks_per_sec, "events": ev})
        })
        .collect();
    let songs: Vec<Value> = b.songs.iter().map(|s| Value::String(s.iter().map(|x| format!("{x:02x}")).collect())).collect();
    json!({
        "bd_size": b.bd_size, "hd_size": b.hd_size, "sq_size": b.sq_size,
        "chunks": b.chunks.iter().map(|c| json!({"tag": c.tag, "off": c.off, "size": c.size})).collect::<Vec<_>>(),
        "vags": vags, "samples": samples, "sample_sets": ssets, "programs": progs,
        "se_timbres": timbres, "midi": midis, "songs_raw": songs, "se_sequences": se,
    })
}

/// Convenience: everything one bank produces. Returns (relative file name, bytes).
/// `<stem>.json` metadata; `<stem>_midiN.mid` + `<stem>_midiN.wav` per Midi block;
/// `<stem>_seS_Q.wav` per SE sequence whose span is >= `min_se_seconds`
/// (pass 0.0 to render all; plain one-shot SFX are already exported per sample).
pub fn export_bank(d: &[u8], stem: &str, opts: &RenderOpts, min_se_seconds: f32) -> Result<Vec<(String, Vec<u8>)>> {
    let b = parse_sp2(d)?;
    let mut out = vec![];
    for (i, m) in b.midis.iter().enumerate() {
        out.push((format!("{stem}_midi{}.mid", m.index), midi_to_smf(m)));
        let r = render_midi(&b, i, opts)?;
        out.push((format!("{stem}_midi{}.wav", m.index), r.to_wav()));
    }
    for (i, q) in b.se_seqs.iter().enumerate() {
        let span = q.events.last().map(|e| e.0).unwrap_or(0) as f32 / q.ticks_per_sec.max(1) as f32;
        if span < min_se_seconds {
            continue;
        }
        let r = render_se(&b, i, opts)?;
        out.push((format!("{stem}_se{}_{}.wav", q.set, q.index), r.to_wav()));
    }
    out.insert(0, (format!("{stem}.json"), serde_json::to_vec_pretty(&bank_json(&b))?));
    Ok(out)
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sony_midi_running_status_and_implied_delta() {
        // delta0 C0 80(prog0, no delta) FF51 tempo, delta0 90 30 CF (vel 4F, no delta)
        // 3C 4F (running), delta 0x78, 80 30 (1-byte note off), delta 0, 3C, delta 0, FF 2F 00
        let d = [
            0x00, 0xc0, 0x80, 0xff, 0x51, 0x03, 0x07, 0xa1, 0x20, 0x00, 0x90, 0x30, 0xcf, 0x3c, 0x4f, 0x78, 0x80, 0x30, 0x00, 0x3c, 0x00, 0xff, 0x2f,
            0x00,
        ];
        let (ev, used) = parse_sq_midi_data(&d, 0, d.len()).unwrap();
        assert_eq!(used, d.len());
        let m: Vec<(u64, Vec<u8>)> = ev.iter().map(|e| (e.tick, e.msg.clone())).collect();
        assert_eq!(m[0], (0, vec![0xc0, 0x00]));
        assert_eq!(m[1].1[..2], [0xff, 0x51]);
        assert_eq!(m[2], (0, vec![0x90, 0x30, 0x4f]));
        assert_eq!(m[3], (0, vec![0x90, 0x3c, 0x4f]));
        assert_eq!(m[4], (0x78, vec![0x80, 0x30]));
        assert_eq!(m[5], (0x78, vec![0x80, 0x3c]));
        let smf = midi_to_smf(&SqMidi { index: 0, block_off: 0, division: 480, events: ev, data_len: used });
        assert_eq!(&smf[0..4], b"MThd");
        assert!(smf.windows(3).any(|w| w == [0x80, 0x30, 0x40]));
    }

    #[test]
    fn vag_loop_flags() {
        let mut d = vec![0u8; 16 * 5];
        d[16 + 1] = 6; // loop start + repeat
        d[32 + 1] = 2;
        d[48 + 1] = 3; // loop end
        d[64 + 1] = 7;
        let (pcm, ls, le) = decode_vag_frames(&d);
        assert_eq!(pcm.len(), 4 * 28);
        assert_eq!(ls, Some(28));
        assert_eq!(le, Some(112));
        // one-shot: flag 1 ends with no loop
        let mut d = vec![0u8; 48];
        d[16 + 1] = 1;
        let (pcm, ls, le) = decode_vag_frames(&d);
        assert_eq!((pcm.len(), ls, le), (56, None, None));
    }

    #[test]
    fn adsr_shapes() {
        // fast attack, no decay (sustain level max), frozen sustain, linear release rate 60
        let mut a = Adsr::new(0x80ff, 0x5fcf);
        for _ in 0..100 {
            a.tick();
        }
        assert!(a.level >= 0x7f00);
        let mut n = 0;
        a.release();
        while a.phase != Phase::Off && n < 200_000 {
            a.tick();
            n += 1;
        }
        // 0x7fff / 8 steps * 16 samples = ~65k samples
        assert!((60_000..70_000).contains(&n), "{n}");
    }

    #[test]
    fn varlen_roundtrip() {
        for v in [0u32, 0x7f, 0x80, 2400, 19200, 0x0fff_ffff] {
            let mut b = vec![];
            push_varlen(&mut b, v);
            let mut p = 0;
            assert_eq!(read_varlen(&b, &mut p).unwrap(), v);
            assert_eq!(p, b.len());
        }
    }

    /// Runs over real files when SP2_DIR is set; writes outputs to SP2_OUT if set.
    #[test]
    fn real_banks() {
        let Ok(dir) = std::env::var("SP2_DIR") else { return };
        let out = std::env::var("SP2_OUT").ok();
        let min_se: f32 = std::env::var("SP2_MIN_SE").ok().and_then(|s| s.parse().ok()).unwrap_or(3.0);
        let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
        names.sort();
        let mut n = 0;
        for p in names {
            if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sp2")) {
                continue;
            }
            let d = std::fs::read(&p).unwrap();
            let b = parse_sp2(&d).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            let stem = p.file_stem().unwrap().to_string_lossy().to_string();
            for (i, m) in b.midis.iter().enumerate() {
                let mut on = [[0i32; 128]; 16];
                for e in &m.events {
                    let c = (e.msg[0] & 15) as usize;
                    match e.msg[0] & 0xf0 {
                        0x90 if e.msg[2] > 0 => on[c][e.msg[1] as usize] += 1,
                        0x80 | 0x90 => on[c][e.msg[1] as usize] -= 1,
                        _ => {}
                    }
                }
                assert!(on.iter().flatten().all(|&x| x == 0), "{stem}: unbalanced notes");
                let c = b.chunks.iter().find(|c| c.tag == "Midi").unwrap();
                let tail = &d[m.block_off + m.data_len..c.off + c.size];
                assert!(tail.len() < 16 && tail.iter().all(|&x| x == 0 || x == 0xff), "{stem}: Midi data not consumed");
                let r = render_midi(&b, i, &RenderOpts::default()).unwrap();
                eprintln!(
                    "{stem} midi{i}: {} events, {:.2}s, rms {:.4}, peak {:.3}, gain {:.3}, voices {}, unmapped {}",
                    m.events.len(),
                    r.duration(),
                    r.rms(),
                    r.peak_before,
                    r.gain,
                    r.voices_started,
                    r.notes_unmapped
                );
                assert!(r.rms() > 0.001 && r.notes_unmapped == 0);
            }
            for (i, q) in b.se_seqs.iter().enumerate() {
                for (_, c) in &q.events {
                    if let SeCmd::Play { bank, timbre, .. } | SeCmd::Ramp { bank, timbre, .. } = c {
                        assert!(b.timbres.get(*bank as usize).is_some_and(|t| (*timbre as usize) < t.len()), "{stem}: bad timbre ref");
                    }
                }
                let span = q.events.last().map(|e| e.0).unwrap_or(0) as f32 / q.ticks_per_sec as f32;
                if span >= min_se {
                    let r = render_se(&b, i, &RenderOpts::default()).unwrap();
                    eprintln!("{stem} se{}_{}: span {span:.1}s, {:.2}s, rms {:.4}, peak {:.3}, gain {:.3}", q.set, q.index, r.duration(), r.rms(), r.peak_before, r.gain);
                    assert!(r.rms() > 0.001);
                }
            }
            if let Some(o) = &out {
                for (name, bytes) in export_bank(&d, &stem, &RenderOpts::default(), min_se).unwrap() {
                    std::fs::write(std::path::Path::new(o).join(name), bytes).unwrap();
                }
            }
            n += 1;
        }
        eprintln!("parsed {n} banks");
    }
}

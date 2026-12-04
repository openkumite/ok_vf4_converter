//! PS2 system files: SYSTEM.CNF (boot config text), IOP modules (*.IRX, IOP ELF with a
//! `.iopmod` section holding version and module name), the IOPRP image, and the main executable
//! (ELF metadata plus the source-file paths and printable strings embedded in it).

use crate::util::*;
use anyhow::{Result, bail};
use serde_json::{Value, json};

struct Section<'a> {
    name: String,
    addr: u32,
    data: &'a [u8],
}

fn elf_sections(d: &[u8]) -> Result<Vec<Section<'_>>> {
    if d.len() < 0x34 || &d[..4] != b"\x7fELF" {
        bail!("not an ELF");
    }
    let shoff = u32le(d, 0x20) as usize;
    let shnum = u16le(d, 0x30) as usize;
    let shstr = u16le(d, 0x32) as usize;
    if shoff == 0 || shoff + shnum * 40 > d.len() || shstr >= shnum {
        return Ok(vec![]);
    }
    let sh = |i: usize| shoff + i * 40;
    let stroff = u32le(d, sh(shstr) + 16) as usize;
    let mut out = vec![];
    for i in 0..shnum {
        let o = sh(i);
        let name = if stroff + (u32le(d, o) as usize) < d.len() { cstr(d, stroff + u32le(d, o) as usize) } else { String::new() };
        let (typ, addr, off, size) = (u32le(d, o + 4), u32le(d, o + 12), u32le(d, o + 16) as usize, u32le(d, o + 20) as usize);
        let data = if typ != 8 && off + size <= d.len() { &d[off..off + size] } else { &d[0..0] };
        out.push(Section { name, addr, data });
    }
    Ok(out)
}

/// IOP module (.IRX): module name and version from the `.iopmod` section.
pub fn irx_info(d: &[u8]) -> Result<Value> {
    let secs = elf_sections(d)?;
    let m = secs.iter().find(|s| s.name == ".iopmod").map(|s| s.data);
    let (name, version) = match m {
        Some(m) if m.len() > 0x1a => (cstr(m, 0x1a), format!("{}.{}", m[0x19], m[0x18])),
        _ => (String::new(), String::new()),
    };
    Ok(json!({
        "format": "IOP module (IRX, MIPS R3000 ELF)",
        "module": name,
        "version": version,
        "sections": secs.iter().filter(|s| !s.name.is_empty()).map(|s| json!({"name": s.name, "addr": s.addr, "size": s.data.len()})).collect::<Vec<_>>(),
    }))
}

/// IOPRP image: a ROMDIR-style table of IOP replacement modules (16-byte entries {name[10], extinfo u16, size u32}).
pub fn ioprp_info(d: &[u8]) -> Result<Value> {
    let Some(start) = d.windows(10).position(|w| w == b"RESET\0\0\0\0\0") else { bail!("no ROMDIR table") };
    let mut ents = vec![];
    let mut off = 0usize;
    let mut p = start;
    while p + 16 <= d.len() && d[p] != 0 {
        let name = String::from_utf8_lossy(&d[p..p + 10]).trim_end_matches('\0').to_string();
        let size = u32le(d, p + 12) as usize;
        ents.push(json!({"name": name, "offset": off, "size": size}));
        off += size.div_ceil(16) * 16;
        p += 16;
    }
    Ok(json!({"format": "IOPRP (ROMDIR) module image", "modules": ents}))
}

/// Main executable: ELF header, segments, sections, embedded source paths and a string dump.
pub fn exe_info(d: &[u8]) -> Result<(Value, String)> {
    let secs = elf_sections(d)?;
    let phoff = u32le(d, 0x1c) as usize;
    let phnum = u16le(d, 0x2c) as usize;
    let segs: Vec<Value> = (0..phnum)
        .filter(|i| phoff + i * 32 + 32 <= d.len())
        .map(|i| {
            let o = phoff + i * 32;
            json!({"type": u32le(d, o), "file_offset": u32le(d, o + 4), "vaddr": u32le(d, o + 8), "file_size": u32le(d, o + 16), "mem_size": u32le(d, o + 20), "flags": u32le(d, o + 24)})
        })
        .collect();
    // printable ASCII strings of length >= 6
    let mut strings = String::new();
    let mut sources = vec![];
    let mut i = 0;
    while i < d.len() {
        let s = i;
        while i < d.len() && (0x20..0x7f).contains(&d[i]) {
            i += 1;
        }
        if i - s >= 6 {
            let t = String::from_utf8_lossy(&d[s..i]);
            strings.push_str(&format!("{s:08x} {t}\n"));
            if t.ends_with(".c") && t.contains('/') {
                sources.push(t.into_owned());
            }
        }
        i += 1;
    }
    sources.sort();
    sources.dedup();
    let meta = json!({
        "format": "PS2 EE executable (ELF32 MIPS R5900, little endian)",
        "entry": u32le(d, 0x18),
        "segments": segs,
        "sections": secs.iter().filter(|s| !s.name.is_empty()).map(|s| json!({"name": s.name, "addr": s.addr, "size": s.data.len()})).collect::<Vec<_>>(),
        "source_files": sources,
    });
    Ok((meta, strings))
}

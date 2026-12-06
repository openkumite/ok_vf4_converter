//! Evolution's MRG archives (`*.MRG`, and `*.MRG_GZ` = the same behind a `gzip <size> <name>` line):
//! `u32 count`, `u32 offset[count]`, each member's byte size in the `u32` just before it. When the first member
//! is `mrg.lst` (text: `mrg.lst`, the members' source names, `_`, the archive's name) it names the others.
//!
//! The members are listed as files of their own under the names the rest of the converter knows from
//! Virtua Fighter 4 (`PS2CH_AKI.LNK`, `MOTHEAD_AKI.BIN`, ...); FORMATS.md has the tables.
use anyhow::{Context, Result, bail, ensure};

/// How an archive's members are named.
#[derive(Clone, Copy)]
pub enum Names {
    /// `CH_<costume>.MRG_GZ`: mrg.lst's letters a..m, each one kind of file
    Character,
    /// `MOTMRG_<code>.MRG`: motions, move data and (not ADV*) smoothing, as the ELF's bank table names them (no mrg.lst)
    Motion,
    /// `STAGE/PS2_<code>.MRG_GZ` and Evolution's own `STAGE/EVOPS2_ST_<code>.MRG_GZ`: the stage model, its bank,
    /// the ring collision, then effect sets (model, bank, GID) and STB / TTB / APS tables (no mrg.lst)
    Stage,
    /// any other: mrg.lst's names, else the archive's name with the member's kind
    Listed,
}

/// The archive kind of a game path, if it is one.
pub fn is_archive(path: &str) -> Option<Names> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let stem = name.strip_suffix(".MRG").or_else(|| name.strip_suffix(".MRG_GZ"))?;
    Some(if stem.starts_with("MOTMRG_") {
        Names::Motion
    } else if stem.starts_with("CH_") && path.contains("/CH_") {
        Names::Character
    } else if path.contains("STAGE/") && (stem.starts_with("PS2_") || stem.starts_with("EVOPS2_ST_")) {
        Names::Stage
    } else {
        Names::Listed
    })
}

fn u32at(d: &[u8], o: usize) -> Result<usize> {
    let b = d.get(o..o + 4).and_then(|b| b.try_into().ok()).with_context(|| format!("read past the end at {o:#x}"))?;
    Ok(u32::from_le_bytes(b) as usize)
}

/// The members' (offset, size).
pub fn entries(d: &[u8]) -> Result<Vec<(usize, usize)>> {
    let n = u32at(d, 0)?;
    ensure!(n > 0 && n < 4096 && 4 + 4 * n <= d.len(), "not an MRG archive ({n} members)");
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let off = u32at(d, 4 + 4 * i)?;
        ensure!(off >= 8 + 4 * n, "member {i} at {off:#x} inside the header");
        let size = u32at(d, off - 4)?;
        ensure!(off.checked_add(size).is_some_and(|e| e <= d.len()), "member {i} ({off:#x} + {size:#x}) past the end");
        out.push((off, size));
    }
    Ok(out)
}

/// The kind of a member from its first bytes, as the extension Virtua Fighter 4's loose files have.
fn kind(m: &[u8]) -> &'static str {
    match m.get(..4) {
        Some(b"LNK0") => "LNK",
        Some(b"TEX2" | b"TEX1") => "TEX",
        Some(b"EMB1") => "PLY",
        Some(b"DSP\0") => "DSP",
        Some(b"GID1") => "GID",
        Some(b"STB\0") => "STB",
        Some(b"TTB\0") => "TTB",
        Some(b"APS\0") => "APS",
        // Evolution's raw PTI signature also occurs in WINTEX.MRG.
        // Calling these BIN made the pack omit the shared window/icon atlases.
        Some(b"\x00\x75\x37\x57") => "PTI",
        _ => "BIN",
    }
}

/// The members of archive `path` (its unzipped data `d`) as (game path, offset, size).
pub fn members(d: &[u8], path: &str, names: Names) -> Result<Vec<(String, usize, usize)>> {
    let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
    let stem = file.split('.').next().unwrap_or(file);
    let at = |n: &str| if dir.is_empty() { n.to_string() } else { format!("{dir}/{n}") };
    let mut ents = entries(d)?;
    let listed: Option<Vec<String>> = match ents.first() {
        Some(&(o, s)) if d.get(o..o + 7) == Some(b"mrg.lst") => {
            let text = String::from_utf8_lossy(d.get(o..o + s).unwrap_or_default()).into_owned();
            ents.remove(0);
            Some(text.lines().skip(1).map(str::trim).take_while(|l| *l != "_").map(str::to_string).collect())
        }
        _ => None,
    };
    if let Some(l) = &listed {
        ensure!(l.len() == ents.len(), "mrg.lst names {} files for {} members", l.len(), ents.len());
    }
    let mut out = Vec::with_capacity(ents.len());
    match names {
        Names::Motion => {
            let code = stem.trim_start_matches("MOTMRG_");
            ensure!(matches!(ents.len(), 2 | 3), "{} members, not 2 or 3", ents.len());
            for ((o, s), what) in ents.into_iter().zip(["MOTDAT_MASK", "MOTHEAD", "SMOOTH"]) {
                out.push((at(&format!("{what}_{code}.BIN")), o, s));
            }
        }
        Names::Character => {
            let code = stem.trim_start_matches("CH_");
            let letters = listed.context("no mrg.lst")?;
            for ((o, s), l) in ents.into_iter().zip(letters) {
                let n = match l.trim_end_matches(".bin") {
                    "a" => format!("PS2CH_{code}.LNK"),
                    "b" => format!("PS2CH_{code}.TEX"),
                    "c" => format!("KAO_{code}.LNK"),
                    "d" => format!("KAO_{code}.TEX"),
                    "e" => format!("SHADOW_{code}.LNK"),
                    "f" => format!("SHAPE_{code}_TE.LNK"),
                    "g" => format!("SHAPE_{code}_TE.TEX"),
                    "h" => format!("EX_{code}.LNK"),
                    "i" => format!("EX_{code}.TEX"),
                    "m" => format!("CTRL_{code}.BIN"),
                    other => format!("{}_{code}.BIN", other.to_ascii_uppercase()),
                };
                out.push((at(&n), o, s));
            }
        }
        Names::Stage => {
            // VF4's loose names (PS2_ARE.LNK_GZ, PS2_ARE.TEX, ST_ARE_COL.BIN, EF_ARE.PLY_GZ, .TEX, .GID); Evolution's
            // own stages get the prefix EVO
            let (code, p) = match stem.strip_prefix("EVOPS2_ST_") {
                Some(c) => (c, "EVO"),
                None => (stem.trim_start_matches("PS2_"), ""),
            };
            let mut effects = 0;
            let mut seen: Vec<&str> = Vec::new();
            for (i, (o, s)) in ents.into_iter().enumerate() {
                let k = kind(d.get(o..o + s).unwrap_or_default());
                let n = match (i, k) {
                    (0, _) => format!("{stem}.PLY"),
                    (1, _) => format!("{stem}.TEX"),
                    (2, _) => format!("{p}ST_{code}_COL.BIN"),
                    (_, "PLY") => {
                        effects += 1;
                        let e = if effects == 1 { "EF".to_string() } else { format!("EF{effects}") };
                        format!("{p}{e}_{code}.PLY")
                    }
                    (_, "TEX" | "GID") => {
                        let e = if effects <= 1 { "EF".to_string() } else { format!("EF{effects}") };
                        format!("{p}{e}_{code}.{k}")
                    }
                    _ => {
                        let again = seen.iter().filter(|x| **x == k).count();
                        seen.push(k);
                        if again == 0 { format!("{p}ST_{code}.{k}") } else { format!("{p}ST_{code}_{}.{k}", again + 1) }
                    }
                };
                out.push((at(&n), o, s));
            }
        }
        Names::Listed => {
            for (i, (o, s)) in ents.iter().copied().enumerate() {
                let n = match &listed {
                    Some(l) => {
                        let src = l.get(i).map(String::as_str).unwrap_or_default();
                        let base = src.rsplit(['\\', '/']).next().unwrap_or(src).to_ascii_uppercase();
                        match base.strip_suffix(".LINK") {
                            Some(b) => format!("{b}.LNK"),
                            None => base,
                        }
                    }
                    None => {
                        let k = kind(d.get(o..o + s).unwrap_or_default());
                        let same = ents.iter().filter(|&&(o2, s2)| kind(d.get(o2..o2 + s2).unwrap_or_default()) == k);
                        if same.count() == 1 { format!("{stem}.{k}") } else { format!("{stem}_{i:02}.{k}") }
                    }
                };
                if n.is_empty() {
                    bail!("member {i} has no name");
                }
                out.push((at(&n), o, s));
            }
        }
    }
    Ok(out)
}

/// Evolution's `.SP2` sound banks are MRG archives of the body, `.hd` and `.sq`; VF4's layout (what `sp2seq`
/// reads) is `u32 bd_size, hd_size, sq_size, 0` then the three. `None` when `d` is not such an archive.
pub fn sp2_as_vf4(d: &[u8]) -> Option<Vec<u8>> {
    let e = entries(d).ok().filter(|e| e.len() == 3)?;
    let part = |i: usize| e.get(i).and_then(|&(o, s)| d.get(o..o + s));
    let (bd, hd, sq) = (part(0)?, part(1)?, part(2)?);
    if !hd.starts_with(b"IECS") || !sq.starts_with(b"IECS") {
        return None;
    }
    let mut out = Vec::with_capacity(16 + bd.len() + hd.len() + sq.len());
    for n in [bd.len(), hd.len(), sq.len(), 0] {
        out.extend_from_slice(&(n as u32).to_le_bytes());
    }
    out.extend_from_slice(bd);
    out.extend_from_slice(hd);
    out.extend_from_slice(sq);
    Some(out)
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn archive(members: &[&[u8]]) -> Vec<u8> {
        let n = members.len();
        let mut d = vec![0u8; 4 + 4 * n];
        d[..4].copy_from_slice(&(n as u32).to_le_bytes());
        for (i, m) in members.iter().enumerate() {
            d.extend_from_slice(&(m.len() as u32).to_le_bytes());
            let off = d.len();
            d[4 + 4 * i..8 + 4 * i].copy_from_slice(&(off as u32).to_le_bytes());
            d.extend_from_slice(m);
            d.resize(d.len().next_multiple_of(16) + 12, 0);
        }
        d
    }

    #[test]
    fn character_and_listed_names() {
        let lst = b"mrg.lst \r\na.bin\r\nb.bin\r\nm.bin\r\n_\r\nCH_AKI.mrg \r\n";
        let d = archive(&[lst, b"LNK0body", b"TEX2tex", b"\x10\0\0\0ctrl"]);
        let m = members(&d, "VF4FILES/CH_AKI/CH_AKI.MRG_GZ", Names::Character).unwrap_or_default();
        let names: Vec<&str> = m.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(
            names,
            ["VF4FILES/CH_AKI/PS2CH_AKI.LNK", "VF4FILES/CH_AKI/PS2CH_AKI.TEX", "VF4FILES/CH_AKI/CTRL_AKI.BIN"]
        );
        assert_eq!(d.get(m[1].1..m[1].1 + m[1].2), Some(&b"TEX2tex"[..]));

        let lst =
            b"mrg.lst\r\n..\\..\\files\\ch_aki\\AKI_ATAM_00.itm\r\n..\\..\\files\\ch_aki\\AKI_ATAM_00.link\r\n_\r\n";
        let d = archive(&[lst, b"OSGT", b"LNK0"]);
        let m = members(&d, "VF4FILES/CH_AKI/AKI_ATAM_00.MRG", Names::Listed).unwrap_or_default();
        assert_eq!(
            m.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(),
            ["VF4FILES/CH_AKI/AKI_ATAM_00.ITM", "VF4FILES/CH_AKI/AKI_ATAM_00.LNK"]
        );

        let d = archive(&[b"DSP\0", b"CRIC"]);
        let m = members(&d, "VF4FILES/OTHER/SEL_CHA_AKI_1P.MRG", Names::Listed).unwrap_or_default();
        assert_eq!(
            m.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(),
            ["VF4FILES/OTHER/SEL_CHA_AKI_1P.DSP", "VF4FILES/OTHER/SEL_CHA_AKI_1P.BIN"]
        );
    }

    #[test]
    fn stage_names() {
        let d =
            archive(&[b"EMB1", b"TEX2", b"\x1c\x06", b"EMB1", b"TEX2", b"GID1", b"STB\0", b"TTB\0", b"EMB1", b"TEX2"]);
        let m = members(&d, "VF4FILES/STAGE/EVOPS2_ST_ROM.MRG_GZ", Names::Stage).unwrap_or_default();
        let names: Vec<&str> = m.iter().map(|x| x.0.rsplit('/').next().unwrap_or_default()).collect();
        assert_eq!(
            names,
            [
                "EVOPS2_ST_ROM.PLY",
                "EVOPS2_ST_ROM.TEX",
                "EVOST_ROM_COL.BIN",
                "EVOEF_ROM.PLY",
                "EVOEF_ROM.TEX",
                "EVOEF_ROM.GID",
                "EVOST_ROM.STB",
                "EVOST_ROM.TTB",
                "EVOEF2_ROM.PLY",
                "EVOEF2_ROM.TEX"
            ]
        );
    }

    #[test]
    fn sp2_layout() {
        let d = archive(&[b"\0\0adpcm", b"IECShd", b"IECSsq"]);
        let v = sp2_as_vf4(&d).unwrap_or_default();
        assert_eq!(&v[..16], &[7, 0, 0, 0, 6, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&v[16..], b"\0\0adpcmIECShdIECSsq");
        assert!(sp2_as_vf4(&archive(&[b"a", b"b", b"c"])).is_none());
    }

    #[test]
    fn broken_archives_are_errors() {
        assert!(entries(&[]).is_err());
        assert!(entries(&[1, 0, 0, 0, 0x40, 0, 0, 0]).is_err());
        let mut d = archive(&[b"abcd"]);
        d.truncate(d.len() - 14);
        assert!(entries(&d).is_err());
    }
}

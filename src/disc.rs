//! Disc image access: any image `ok_converter_common::disc` opens (.iso, .cue/.bin, .chd, ... and those in
//! .zip / .7z archives) or a folder of the disc's files, ISO9660 directory walking, CRI CVM (ROFS) containers
//! which embed an ISO9660 volume at offset 0x1800, and Evolution's MRG archives (`crate::mrg`), whose members
//! are listed as files of their own.

use crate::util::*;
use crate::version::Version;
use anyhow::{Context, Result, bail};
use ok_converter_common::disc::{Disc, Iso};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// A random-access source of 2048-byte logical sectors: the image's data track.
pub struct SectorImage {
    iso: Mutex<Iso>,
    /// keeps an archive's unpacked image alive
    _disc: Disc,
}

impl SectorImage {
    pub fn open(path: &Path) -> Result<Self> {
        let disc = Disc::open_path(path)?;
        Self::from_disc(disc)
    }

    /// An already-opened disc, including a browser worker's random-access stream.
    pub fn from_disc(disc: Disc) -> Result<Self> {
        let iso = Iso::open(disc.data()?)?;
        Ok(Self { iso: Mutex::new(iso), _disc: disc })
    }

    pub fn read(&self, lba: u64, size: u64) -> Result<Vec<u8>> {
        let mut iso = self.iso.lock().map_err(|_| anyhow::anyhow!("disc reader poisoned"))?;
        let mut out = Vec::with_capacity(size as usize);
        for i in 0..size.div_ceil(2048) {
            let s = iso.sector(lba + i)?;
            if s.len() < 2048 {
                bail!("sector {} beyond image", lba + i);
            }
            let take = (size - i * 2048).min(2048) as usize;
            out.extend_from_slice(&s[..take]);
        }
        Ok(out)
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub lba: u64,
    pub size: u64,
}

/// Walk an ISO9660 tree. `read(lba, size)` must return logical-sector data.
pub fn walk_iso(read: &dyn Fn(u64, u64) -> Result<Vec<u8>>) -> Result<Vec<Entry>> {
    let pvd = read(16, 2048)?;
    if &pvd[1..6] != b"CD001" {
        bail!("no ISO9660 primary volume descriptor");
    }
    let root = &pvd[156..190];
    let mut out = Vec::new();
    walk_dir(read, u32le(root, 2) as u64, u32le(root, 10) as u64, "/", &mut out, 0)?;
    out.sort_by_key(|e| e.lba);
    Ok(out)
}

fn walk_dir(
    read: &dyn Fn(u64, u64) -> Result<Vec<u8>>,
    lba: u64,
    size: u64,
    prefix: &str,
    out: &mut Vec<Entry>,
    depth: usize,
) -> Result<()> {
    if depth > 16 {
        bail!("directory nesting too deep");
    }
    let d = read(lba, size)?;
    let mut i = 0usize;
    while i < d.len() {
        let len = d[i] as usize;
        if len == 0 {
            i = (i / 2048 + 1) * 2048;
            continue;
        }
        if i + len > d.len() || len < 34 {
            break;
        }
        let r = &d[i..i + len];
        let elba = u32le(r, 2) as u64;
        let esz = u32le(r, 10) as u64;
        let flags = r[25];
        let nl = r[32] as usize;
        let name = &r[33..33 + nl];
        if name != [0] && name != [1] {
            let mut n = String::from_utf8_lossy(name).into_owned();
            if let Some(p) = n.find(';') {
                n.truncate(p);
            }
            let n = n.trim_end_matches('.').to_string();
            if flags & 2 != 0 {
                walk_dir(read, elba, esz, &format!("{prefix}{n}/"), out, depth + 1)?;
            } else {
                out.push(Entry { path: format!("{prefix}{n}"), lba: elba, size: esz });
            }
        }
        i += len;
    }
    Ok(())
}

/// A file inside the game: directly on the disc, within a CVM, in a folder, or a member of an MRG archive.
#[derive(Clone, Debug)]
pub struct GameFile {
    /// e.g. "VF4FILES/CH_AKI/PS2CH_AKI.LNK" or "SLUS_203.23"
    pub path: String,
    /// absolute byte offset inside the logical (2048-byte) disc address space
    pub disc_lba: u64,
    pub byte_off: u64,
    pub size: u64,
    /// an MRG member: the archive's index in `Game::files`, the member's offset in its (unzipped) data
    pub member_of: Option<(usize, usize)>,
}

enum Source {
    Image(SectorImage),
    Folder(PathBuf),
}

pub struct Game {
    src: Source,
    pub files: Vec<GameFile>,
    pub version: Version,
}

const CVM_ISO_BASE: u64 = 0x1800;

impl Game {
    /// A disc image, or a folder holding the disc's files (`SYSTEM.CNF`, `SLUS_*`, `VF4FILES/`, ...).
    pub fn open(path: &Path) -> Result<Self> {
        let (src, files) = if path.is_dir() {
            let mut files = Vec::new();
            walk_folder(path, path, &mut files)?;
            files.sort_by(|a: &GameFile, b| a.path.cmp(&b.path));
            (Source::Folder(path.to_path_buf()), files)
        } else {
            let img = SectorImage::open(path)?;
            let files = image_files(&img)?;
            (Source::Image(img), files)
        };
        Self::from_source(src, files)
    }

    /// Read a disc supplied by the host without requiring a filesystem path.
    pub fn from_disc(disc: Disc) -> Result<Self> {
        let img = SectorImage::from_disc(disc)?;
        let files = image_files(&img)?;
        Self::from_source(Source::Image(img), files)
    }

    fn from_source(src: Source, mut files: Vec<GameFile>) -> Result<Self> {
        let cnf = files.iter().find(|f| f.path == "SYSTEM.CNF").context("not a PlayStation 2 disc: no SYSTEM.CNF")?;
        let cnf = read_plain(&src, cnf)?;
        let version = Version::from_system_cnf(&cnf)?;
        // shortcut: Evolution's bonus game (VF1 10th Anniversary, VF10ANNI/: its own copy of most files) is left
        // out; upgrade when its mode is converted
        files.retain(|f| !f.path.starts_with("VF10ANNI/"));
        let mut game = Self { src, files: Vec::new(), version };
        for i in 0..files.len() {
            let Some(names) = crate::mrg::is_archive(&files[i].path) else { continue };
            let d = game.unpacked(&read_plain(&game.src, &files[i])?)?;
            match crate::mrg::members(&d, &files[i].path, names) {
                Ok(ms) => files.extend(ms.into_iter().map(|(path, off, size)| GameFile {
                    path,
                    disc_lba: 0,
                    byte_off: 0,
                    size: size as u64,
                    member_of: Some((i, off)),
                })),
                Err(e) => eprintln!("warn: {}: {e:#}", files[i].path),
            }
        }
        game.files = files;
        Ok(game)
    }

    pub fn read(&self, f: &GameFile) -> Result<Vec<u8>> {
        match f.member_of {
            None => read_plain(&self.src, f),
            Some((i, off)) => {
                let a = self.files.get(i).context("MRG archive index")?;
                let d = self.unpacked(&read_plain(&self.src, a)?)?;
                let end = off.checked_add(f.size as usize).context("MRG member size")?;
                Ok(d.get(off..end).with_context(|| format!("{}: past the end of {}", f.path, a.path))?.to_vec())
            }
        }
    }

    fn unpacked(&self, d: &[u8]) -> Result<Vec<u8>> {
        Ok(maybe_gunzip(d)?.unwrap_or_else(|| d.to_vec()))
    }
}

fn read_plain(src: &Source, f: &GameFile) -> Result<Vec<u8>> {
    match src {
        Source::Image(img) => read_bytes(img, f.disc_lba, f.byte_off, f.size),
        Source::Folder(root) => std::fs::read(root.join(&f.path)).with_context(|| format!("read {}", f.path)),
    }
}

fn walk_folder(root: &Path, dir: &Path, out: &mut Vec<GameFile>) -> Result<()> {
    for e in std::fs::read_dir(dir).with_context(|| format!("read {}", dir.display()))? {
        let p = e?.path();
        if p.is_dir() {
            walk_folder(root, &p, out)?;
        } else {
            let rel = p.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
            let size = std::fs::metadata(&p)?.len();
            out.push(GameFile { path: rel, disc_lba: 0, byte_off: 0, size, member_of: None });
        }
    }
    Ok(())
}

fn image_files(img: &SectorImage) -> Result<Vec<GameFile>> {
    let top = walk_iso(&|l, s| img.read(l, s))?;
    let mut files = Vec::new();
    for e in &top {
        let name = e.path.trim_start_matches('/').to_string();
        if name.to_ascii_uppercase().ends_with(".CVM") {
            let head = img.read(e.lba, 0x800)?;
            if &head[0..4] != b"CVMH" {
                eprintln!("warn: {name} is not a CVMH container, keeping as raw");
                files.push(GameFile { path: name, disc_lba: e.lba, byte_off: 0, size: e.size, member_of: None });
                continue;
            }
            let base_lba = e.lba;
            // Inner ISO sector n lives at byte CVM_ISO_BASE + n*2048 of the CVM.
            let reader = |l: u64, s: u64| -> Result<Vec<u8>> { read_bytes(img, base_lba, CVM_ISO_BASE + l * 2048, s) };
            let inner = walk_iso(&reader).with_context(|| format!("parse {name}"))?;
            let folder = name.trim_end_matches(".CVM").trim_end_matches(".cvm").to_string();
            for ie in inner {
                files.push(GameFile {
                    path: format!("{folder}{}", ie.path),
                    disc_lba: base_lba,
                    byte_off: CVM_ISO_BASE + ie.lba * 2048,
                    size: ie.size,
                    member_of: None,
                });
            }
        } else {
            files.push(GameFile { path: name, disc_lba: e.lba, byte_off: 0, size: e.size, member_of: None });
        }
    }
    Ok(files)
}

/// Read `size` bytes starting `off` bytes after logical sector `lba`.
fn read_bytes(img: &SectorImage, lba: u64, off: u64, size: u64) -> Result<Vec<u8>> {
    let first = lba + off / 2048;
    let skip = (off % 2048) as usize;
    let mut d = img.read(first, size + skip as u64)?;
    d.drain(..skip);
    Ok(d)
}

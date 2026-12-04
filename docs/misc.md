# misc: stage collision, stage effect data, DEF/GID text, memory-card files, VQ sequences

Module: `src_misc.rs` (tested in `proj/` as `src/misc_data.rs`, `mod misc_data;` in main.rs; the
project already has a `misc.rs`, so integrate it under the name `misc_data`).
Deps: anyhow, serde_json, encoding_rs, `crate::util::*`, `crate::texture::Image` (to_png). No new crates.

Verification: `VF4_FS=<scratch>/fs VF4_MISC_OUT=out cargo test --release misc_data -- --nocapture`
parses every file of every type below and writes all outputs to `out/`:
22 COL, 17 FLK, 29 GID, 38 DEF (2 text + 36 char tables), 136 MC + file list, 2 VQ files
(126 frames), 2 PVR. All parse without error; byte-exact end checks are noted per format.
Sample outputs: `out/` (everything), `ov_djo.png`, `ov_ban.png` (collision over stage model),
`v_mc.png`, `v_vq.png`, `v_flk.png` (contact sheets).

---------------------------------------------------------------------------------------------

## 1. Stage collision `ST_*_COL.BIN` (22 files)

ELF evidence: stage table at file 0x3521b4 (VA 0x4511b4), 0x70-byte records, one per stage
(`DEBUG STAGE`, `WAV STAGE`, `TRA0..2`, `DURAL`, `VF01..03`, `HLO`, `DJO`, `UMI`, `YAM`, `CAS`,
`AQUARIUM`, `ROME`, `NYC`, `GARDEN`, `VIP`, `HBR`, `CAV`, `NOH`, `ARE`, `BAN`), each with the COL
file name and a float floor height (4.0, but 12.6 for YAM and BAN). VF01-03/HLO/CAS share
`st_cas_col.bin`. ST_TEST0/TEST2 are not referenced (unused leftovers).

All little-endian, all pointers are file offsets.

Header (0x4c bytes, u32 words):
| off | meaning |
|---|---|
| 0x00 | varies (equals 0x24 in small files; unknown) |
| 0x04 | magic 0x3f2 |
| 0x08 | vertex table offset (0x60; 0x64 in ST_TEST0 = older layout) |
| 0x0c | face table offset |
| 0x10 | grid descriptor offset (0x4c) |
| 0x14 | grid cell pointer table offset |
| 0x18 | 0 or pointer to (pointer to fence segment list) |
| 0x24 | pointer to a pointer to a zero-filled runtime work area at the end of the file |
| 0x2c | vertex count |
| 0x30 | face count |
| 0x34 | grid cell count |
| 0x38 | fence segment count |
| 0x3c, 0x40 | 1, 1 |

Grid descriptor at 0x4c: `f32 min_x, f32 min_z, f32 inv_cell (0.5 = 2 unit cells), u16 nx, u16 nz,
u32 ncells` (ST_TEST0: `f32 min_x, f32 ?, f32 min_z, f32 inv_cell, u16 nx, u16 nz, u16, u16`).

Vertices: `f32 x, y, z` (12 bytes).

Face record (0x3c bytes, fixed size):
| off | meaning |
|---|---|
| 0x00 | u32 group (0; 1 for the low fence faces in BAN/DUR/GDN/NOH/TRA2/UMI/VIP) |
| 0x04 | u32 flags (see below) |
| 0x08 | u16 0, u16 vertex count (3 or 4) |
| 0x0c | u16 pitch, u16 yaw of the normal (0x10000 = 360 deg; pitch 0 = up, 0x4000 = wall, 0x8000 = down) |
| 0x10 | pointer to fence segment record (breakable faces) or 0 |
| 0x14 | 0 |
| 0x18 | f32 normal x, y, z (unit; walls point into the play area) |
| 0x24 | f32 d, plane is n . p = d |
| 0x28 | vertex pointers, n + 1 entries (closed loop, first repeated), unused slots 0 |

Flags (low 16 bits; ST_TEST0 uses other values 0x18000 / 0x80018000):
- 0x100: ring (floor when normal.y > 0.5, else the ring block side "ring_edge")
- 0x200: low fence; with 0x1000 (0x1200) a full-height wall; with 0x001 (0x201) breakable fence
- 0x400: outer bounds (ground, sky, outer box)
The names are inferred from geometry (heights, sizes, which stages have breakable walls: DJO, ROM,
YAM, TRA1, TEST2 all have 24 segments of 2 faces; DJO/ROM/YAM/TRA ship `EF_*_FENCE` models with
`*_WAREFENCE*` groups), not from code.

Face-pointer lists: after the face table, 0-terminated lists of face pointers; the cell table has
`nx * nz` pointers into these lists (lists share tails). Cell order (row = z or x) not verified.

Fence segments (when header 0x18 != 0): `*(0x18)` points at a 0-terminated list of segment record
pointers. Record: `u32 id (index << 8), u32 face_list_ptr, f32 cx, cy, cz` (0x14 bytes);
`face_list_ptr` is a 0-terminated face pointer list (2 faces: outer side + top). In DJO/ROM/YAM/TRA1
the face list (3 words) directly precedes the record; in DEBUG0 the lists are grouped first.
Face +0x10 points at the record. Parser checks every pointer, every polygon closes, counts match the
header, and the fence count matches header 0x38.

Orientation/scale: identical to the stage models produced by the main tool (no transform). Verified:
the floor plane height equals the ELF stage table value for every stage, the stage models have their
densest vertex layer at the same height (y = 4.0; 12.0/12.6 for BAN and YAM), and the overlays
`ov_djo.png` / `ov_ban.png` show the COL ring footprint on the model's ring and the DJO fences on the
ring edge above the floor. Y is up (fence tops at y = 5.8 above floor 4.0, light directions in
STAGE_LIGHT.DEF have negative Y).

Outputs: JSON (header, grid with per-cell face lists, vertices, faces with category, fences) and GLB
(one translucent double-sided mesh per category: floor green, ring_edge yellow, wall red, fence
orange, fence_breakable magenta, bounds blue; plus an `outlines` LINES mesh).

## 2. Stage effect data `STAGE/EF_*_DAT.BIN` ("FLK", 17 files)

Other non-model files in `STAGE/`: `*.GID` (section 3), `STG_LNK.` (plain text: the `mk_lnkobj`
command lines used to build PS2_*.LNK), the rest are models/textures handled by the main tool.

`"FLK\0"`, u32 0x100, u32 section count, u32 0, then u32 section offsets (padded with 0xff to 16).
Sections:
- `"APS\0"`, u32 count, count x 0x4c: 4x4 float matrix (rotation rows, translation in row 3),
  f32, f32, u32 (1000). ARE has 126 (y = 7, around the ring), DUR 28. Meaning of the name and the 3
  trailing values unknown (placement points for some effect).
- `"STB\0"`, u32 0x100, u32 count (0 or 1), -1, then 8 section-relative offsets:
  params (12 words + name at +0x30, e.g. `cav_spot_dummy`, `djo_light_damy`, `dur_fog_dummy`),
  32x32 8-bit gray map, 32x32 8-bit gray map, two raw images (fmt 3, 32x32 RGBA). Looks like
  projected light/caustic textures.
- `"TTB\0"`, u32 0x100, u32 count, -1, u32 entry offsets; entry = `u32 0, u32 nframes, f32 speed,
  -1, char name[0x100], u32 frame_offsets[nframes]` (section-relative). Frames are raw PTI images
  ("PTI\0" tag, 4bpp 32x32 or 8bpp). GDN `efgdn_numa01` (64 frames), SUI `efsui_kaimen01` (water
  surface, 49), UMI `efumi_kira_01` (60), DJO `tes_yu02`. Texture animations.
- untagged: raw image (DJO sections 4-6, 4bpp 32x32).
Every section is decoded to its end (sizes checked against the next offset).

## 3. GID `*.GID` (29: 8 in fs root for AI*_ROBO, 21 in STAGE)

`"GID1"`, u32 count, u32 offsets[count] to NUL-terminated names (object group names, e.g.
`DJO_WAREFENCE01..06`, `DUR_STG_A`). -> JSON list.

## 4. DEF files (38) and ZZZZ_FILELIST.TXT

Only two DEFs are text: `STAGE_LIGHT.DEF` and `ROB_OPTION.DEF` (Shift-JIS, `;` comments, CRLF).
Parsed generically: `KEY: args` statements and `KEY: arg { rows }` blocks; rows keep a `key` when the
first token ends with ':'; numbers become JSON numbers. Commented-out single identifiers inside a
block (the disabled ROB items) are kept in `disabled` with their trailing comment.
- STAGE_LIGHT: `ROB_LIGHT_ADJUST` (per character col/spec factors), per stage `STAGE_LIGHT`,
  `ROB_LIGHT`, `ROB_LIGHT2` (`GLOBAL_AMBIENT r g b`, `LIGHT_INFINITE lx ly lz r g b sr sg sb sa`),
  `STAGE_FOG` (r g b start end density).
- ROB_OPTION: `ROB_COLOR: CH_xxx p p p p` and `ROB_OPTION: CH_xxx { items }` (26 characters incl.
  2P variants CH_AK2 etc).

The other 36 DEFs (KUMITE, TRN_FREE, US_EU*, ZENKAKU_STR, CONSOLE_WIN, TRACE_ICON, TRAINING/*)
are binary character tables: `u16 count, u16 0xffff, count x 2-byte EUC-JP codes`, i.e. the glyph
subset a screen uses (matches the FTX font tables). US_EU*.DEF use rows 0xAA/0xAB which are not JIS
X 0208 (game-defined glyphs, probably accented Latin); they are emitted as `<aaXX>` and all codes
are kept in `codes`. Output: `.txt` (UTF-8) + `.json`.

`MEDIA_CD0/ZZZZ_FILELIST.TXT`: ASCII list of the 136 MC files (+ itself), name referenced in the ELF
(uf_cdrom.c). Test checks that every listed file exists.

## 5. Memory-card files `MEDIA_CD0/MC_*` (136)

Name prefixes from the ELF (`mc_action_`, `mc_replay_`, `mc_system_`, `mc_data___`,
uf_memorycard.c). Common header, 0xd3c bytes:
| off | meaning |
|---|---|
| 0x00 | u32 size = file length - 4 (checked) |
| 0x04 | u32 kind: 0 PL data (XZ*), 1 AI data (XY*), 4 replay, 5 action |
| 0x08 | 4 bytes, constant per kind (05011201 / 23141201 / 22081201); maybe a BCD save timestamp |
| 0x0c | u32 checksum (16-bit for action/replay, 32-bit for data); algorithm NOT found (plain byte sums, CRC32, CRC16 tried) |
| 0x14 | u8 character id (0 Akira, 1 Sarah, 2 Lau ... 12 Vanessa; same order as the letter in the file name), 0xff if none |
| 0x15 | u8 second character (replays: P2), else 0xff |
| 0x16..0x18 | flags |
| 0x19 | title, EUC-JP, 31 bytes (e.g. `アキラ　連係１`, `ＡＩ　ＡＫＩＲＡ`) |
| 0x38 | u8 glyph count, then glyph widths (up to 15) |
| 0x48 | 16 unknown bytes |
| 0x58 | 15 glyph cells, 20x22 pixels, 4bpp (low nibble first), the title pre-rendered with the game font |

The title bitmap is exported as PNG (cells cropped to their widths); all 136 render as legible text
(`v_mc.png`).

Payload (from 0xd3c):
- **Action** (88 files, 5556 bytes, "Replay recorded CPU action" for Kumite training): u16 x3,
  EUC title copy (0x20), 19 floats at +0x28 (start positions etc.), u32 id at +0x74, then a fixed
  array of 256 `(u32 pad, u32 frames)` pairs ending at pad 0xffff (one file fills all 256 slots and
  has no terminator). Decoded as input runs, 13..480 frames.
- **Replay** (22): 9 u32 at +0: P1 and P2 stream offsets (relative to 0xd3c), a 32-bit value
  (seed?), round time in frames (2700 = 45 s, 3600, 900), misc words; P1 info `{char, costume?,
  0xc9}` at +0x18, P2 at +0xd58. Each stream is u16 RLE: value < 0x8000 = pad state for one frame,
  `0x8000 | n` = previous state held n more frames, 0xffff ends the stream (each stream ends exactly
  at the next stream / end of file). Evidence for the RLE semantics: with this rule the P1 and P2
  totals differ by an exact multiple of 181 frames in all 22 replays (other readings do not), so
  there is some per-round segment present in one stream only (not identified).
- **PL / AI data** (13 + 13; 9084 and 584308 bytes): a name block (`ＰＬ　ＳＨＵＮ`) at +0x34;
  the rest (player stats / AI learning tables) is not decoded.

Pad word (both stream types, observed only): bits 0-2 buttons (values 1/2/4; which is P/K/G is
not verified), bits 4-7 and 8-11 two 4-bit direction masks (usually equal, e.g. 0x110, 0x220,
0x440, 0x880; mixed values like 0x120 also occur, possibly raw vs facing-relative).

## 6. MOV_SEL.BIN, SEF_HOROGRAPH.BIN, EF_SNOW

Both .BIN files are sequences of 18432-byte frames = Dreamcast-style VQ 256x256: 256-entry codebook
of 2x2 texels (16-bit, order TL, BL, TR, BR) + 128x128 u8 indices in twiddled (Morton) order.
- MOV_SEL.BIN: 120 frames (= ELF sprite names `sel_mov_l001..060`, `sel_mov_r001..060`), ARGB1555
  (98% of codebook words have bit 15 set). Frames 0 and 60 are blank; the rest is an animated cloud
  sky for the select screen (verified visually, `v_vq.png`).
- SEF_HOROGRAPH.BIN: 6 frames (low-entropy 2 KB codebook every 0x4800 bytes). Codebook is 100% gray
  in RGB565. The decoded frames are gray noise with horizontal bands: plausible for a hologram
  sparkle texture but NOT verified (no code reference found).
- EF_SNOW.BIN == EF_SNOW.PVR: Dreamcast PVR (`GBIX`, `PVRT`, ARGB4444, twiddled, 32x32): a soft
  white snow flake.
No other `.BIN` in fs root besides MOT/CTRL/CTTR/SMOOTH (other worker) and ST_*_COL.

---------------------------------------------------------------------------------------------

## Public API (`misc_data`)

```rust
// collision
pub fn parse_col(d: &[u8]) -> Result<Col>;
pub fn col_to_json(c: &Col, name: &str) -> Value;
pub fn col_to_glb(c: &Col, name: &str) -> Result<Vec<u8>>;
pub fn col_category(f: &ColFace) -> &'static str;
// FLK stage effect data
pub fn parse_flk(d: &[u8], base_name: &str) -> Result<Flk>;     // Flk { json: Value, images: Vec<(String, Image)> }
pub fn decode_raw_image(d: &[u8]) -> Result<(Image, usize)>;    // PTI-style raw image + bytes used
// GID / DEF / file list
pub fn parse_gid(d: &[u8]) -> Result<Vec<String>>;
pub fn convert_def(d: &[u8], name: &str) -> (String, Value);     // (UTF-8 text, JSON)
pub fn decode_char_table(d: &[u8]) -> Option<(String, Vec<String>)>;
pub fn parse_def_text(text: &str, name: &str) -> Value;
pub fn parse_filelist(d: &[u8]) -> Vec<String>;
// memory card
pub fn parse_mc(d: &[u8], name: &str) -> Result<McFile>;        // McFile { json: Value, title_image: Option<Image> }
pub fn decode_pad_stream(d: &[u8], start: usize) -> Result<(Vec<(u16, u32)>, u32, usize)>;
// VQ / PVR
pub fn vq_format_for(name: &str) -> Option<Pix16>;               // "MOV_SEL.BIN" / "SEF_HOROGRAPH.BIN"
pub fn decode_vq_sequence(d: &[u8], f: Pix16) -> Result<Vec<Image>>;
pub fn decode_vq256(d: &[u8], f: Pix16) -> Result<Image>;
pub fn decode_pvr(d: &[u8]) -> Result<Image>;
```

## Suggested integration (main.rs convert loop, per extracted file)

```rust
let up = file_name.to_ascii_uppercase();            // e.g. "ST_DJO_COL.BIN"
if up.starts_with("ST_") && up.ends_with("_COL.BIN") {
    let c = misc_data::parse_col(&data)?;
    write_file(&out.join(format!("collision/{stem}.glb")), &misc_data::col_to_glb(&c, &up)?)?;
    write_file(&out.join(format!("collision/{stem}.json")), &serde_json::to_vec(&misc_data::col_to_json(&c, &up))?)?;
    // manifest: {"type":"model","group":"collision","path":"collision/<stem>.glb","json":"collision/<stem>.json"}
} else if up.starts_with("EF_") && up.ends_with("_DAT.BIN") {
    let f = misc_data::parse_flk(&data, &stem)?;
    for (n, im) in &f.images { im.save_png(&out.join(format!("stage_fx/{n}.png")))?; }   // manifest: image items, group "stage_fx"
    write_file(&out.join(format!("stage_fx/{stem}.json")), &serde_json::to_vec(&f.json)?)?;
} else if up.ends_with(".GID") {
    let names = misc_data::parse_gid(&data)?;          // data/<path>.json {"groups": names}
} else if up.ends_with(".DEF") {
    let (txt, j) = misc_data::convert_def(&data, &up); // data/<path>.txt + .json; manifest "text" item
} else if up.starts_with("MC_") {
    let m = misc_data::parse_mc(&data, &up)?;          // memcard/<stem>.json (+ <stem>_title.png)
} else if up == "ZZZZ_FILELIST.TXT" {
    let l = misc_data::parse_filelist(&data);
} else if let Some(fmt) = misc_data::vq_format_for(&up) {
    for (i, im) in misc_data::decode_vq_sequence(&data, fmt)?.iter().enumerate() {
        im.save_png(&out.join(format!("images/{stem}/{i:03}.png")))?;   // or a sprite sheet / animated item
    }
} else if up.starts_with("EF_SNOW") {
    misc_data::decode_pvr(&data)?.save_png(&out.join(format!("images/{stem}.png")))?;
}
```
Gallery: the collision GLBs load in the existing model viewer as-is (they use the stage coordinate
frame, so they can also be overlaid on `models/.../stage/ps2_<st>.glb`; COL-to-model mapping:
`st_<x>_col` -> `ps2_<x>`, `st_traN_col` -> `ps2_tra`, cas also serves VF01-03/HLO).

## Open questions
- MC checksum algorithm; meaning of the 0x08 bytes and 0x48 block; replay header words 2, 4, 5, 8;
  the per-round 181-frame segment; exact button bit mapping; PL/AI payloads.
- APS record meaning (3 trailing values), STB parameter block, COL grid cell order and header 0x00.
- SEF_HOROGRAPH content correctness (decode is structurally consistent, image is noise-like).

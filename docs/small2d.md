# small2d: leftover raw formats (NTX, GSGS, PIC, PVR, DS, GF, PS2 icon)

Module: `src_small2d.rs` (copy as `src/small2d.rs`, `mod small2d;`). Tests: 6 synthetic unit tests plus
`real_files`, which runs on the real data when `VF4_FS=<scratch>/fs` is set (and writes samples when `VF4_OUT` is set).
Every file listed below parses with no errors; sample outputs are in `out/`.

## 1. NTX (VA_NAMES_JP/US/VA_NAMEnnn.NTX, 510 files, all 3362 bytes)
These are pre-rendered player names for the CPU "VA" opponents. The game loads one into struct+110 (sprintf at 0x19eb84, format
`va_names_us/va_name%03d.ntx`, load call 0x1641c0). Layout:
- 0x00 u8 n = glyph count (1..10 seen; 15 max by header space)
- 0x01 u8 advance[15]: per-glyph advance width in px
- 0x10 u8 xoff[16]: per-glyph left offset in px
- 0x20 4bpp coverage bitmaps, one 20x22 cell per glyph (220 bytes), low nibble = left pixel. Rows have a one pixel lead-in:
  nibble j in a cell is pixel (j+1) (column 19 of row r is really x=-1 of row r+1; verified by column histograms over all files).
- 0xd03 NUL-terminated EUC-JP name (full-width characters), e.g. "ＩＬｕｖＰａｎｄａｓ". Char count == n for all 510 files.
Rendering: cursor starts at 0; glyph i is drawn at cursor - xoff[i], then cursor += advance[i]. Output: white text, alpha = coverage*17.

## 2. GSGS (_BETA.GS, _RK_BASE.GS)
Not referenced by the ELF (no "GSGS" magic compare, no file names): leftover tool output.
Header 12 bytes: "GSGS", u8 1, u8 0, u8 psm (0x00 = PSMCT32, 0x13 = PSMT8, GS PSM codes), u8 1, u8 log2(w), u8 log2(h), u16 0.
- PSMCT32: w*h pixels of 4 bytes. _BETA.GS is 32x32 all 0xFF.
- PSMT8: 256 x 4 byte palette (linear order, not CSM1 swizzled; entries are sorted) then w*h index bytes, linear. _RK_BASE.GS = 256x256
  ranking-screen word sheet ("CHARACTER USAGE", "VICTORY STREAK", digits...).
Palette byte order: byte 0 is clearly alpha (full 0..255 range, 0xFF opaque), bytes 1..3 are equal (grey), so the colour channel order
(R,G,B vs B,G,R) is unprovable from these two files; decoded as A,R,G,B.

## 3. _GAM_CON_BAR.PIC
Standard Softimage PIC (big endian): u32 magic 0x5380F634, f32 version, 80 byte comment ("No comment..."), "PICT", u16 w=32, u16 h=32,
f32 ratio 1.0, u16 fields 3, u16 pad; then channel packets {u8 chained, u8 size=8, u8 type, u8 mask} (here one: mixed RLE, RGB);
scanlines top first, each RLE coded per packet (mixed RLE: c<128 -> c+1 literal pixels; c==128 -> u16 BE count + pixel; else c-127
repeats). Decodes byte-exact to EOF. Content: 4 vertical 8 px colour ramps (green, red, yellow, orange) in the top 16 rows, black below:
a life-bar colour swatch. Not referenced by the ELF.

## 4. EF_SNOW.PVR / EF_SNOW.BIN (identical bytes)
Dreamcast PVR: "GBIX" u32 len(4) u32 index(0); "PVRT" u32 len, u8 pixel format 2 (ARGB4444), u8 data format 1 (square twiddled),
u16 0, u16 w=32, u16 h=32, then 32*32*2 bytes. Twiddle index interleaves y in the even bits and x in the odd bits.
Result: a soft white snowflake dot (colour 0xFFF everywhere, radial alpha). The decoder also handles ARGB1555, RGB565 and format 9
(linear rectangle). Not referenced by the ELF (Dreamcast port leftover).

## 5. SMALL_HIT.DS / LARGE_HIT.DS (138 bytes, identical content)
DualShock vibration envelopes. Loaded at pad init 0x102a34 (`small_hit.ds` -> slot 0, `large_hit.ds` -> slot 1, loader 0x1028a8).
Player 0x1026b0: data pointer = file + 10, frame count = u16 at +4.
- "DS\0\0", u16 frames (=128), u32 0xFFFFFFFF (not read by the player), then frames x u8 motor intensity (one per game frame).
Data: 0xFF, then a linear ramp down (0xF5, 0xED, ... 0x0A, step ~8-10), then zeros: a ~28 frame (about half a second) hit rumble decay.
Output suggestion: JSON (`to_json`) and a small bar-graph PNG (`graph`).

## 6. GF bitmap fonts (AM220I22, AM226I32, SCE20I22, SCE24I26)
Headerless 4bpp (low nibble = left pixel) glyph cells, one per JIS X 0208 code point in row-major order:
index = (ku-1)*94 + (ten-1). Name = vendor + point size + "I" + cell height. Cell width found by autocorrelation and exact size division:
| file | cell | glyphs |
| AM220I22 | 18x22 | 8837 (94*94 + 1 trailing cell) |
| AM226I32 | 26x32 | 8837 |
| SCE20I22 | 22x22 | 8836 |
| SCE24I26 | 26x26 | 8836 |
All divide exactly. Atlas checked visually: row 1 punctuation, row 3 digits/Latin, rows 4/5 kana, 6/7 Greek/Cyrillic, 8 box drawing,
row 16 starts with 亜 as expected. The AM fonts put Latin-1 accented letters in row 9 (custom, not JIS); SCE fonts carry NEC row 13
specials (circled numbers, units). Load names in the ELF at 0x554540.. (`am226i32.gf` etc).
`gf_cell_size(name, len)` derives the cell from the name and size; `gf_atlas` gives a 94-column atlas (white, alpha = coverage);
`gf_index_json` gives the char for each cell via EUC-JP decoding.

## 7. PS2 memory card icons (CARD_ICON/*.ICO, 6 files)
Standard PS2 3D icon format, parsed byte-exact to EOF for all 6:
- u32 0x00010000, u32 shapes (1), u32 texture type (0x0F: bit 3 = RLE compressed), f32 1.0, u32 vertex count (132 = 44 triangles)
- vertex: shapes x s16[4] position, s16[4] normal, s16[2] uv, u8[4] rgba (fixed point 4096 = 1.0; PS2 y is down)
- animation: u32 1, u32 frame length, f32 speed, u32 play offset, u32 frames; frame = u32 shape, u32 nkeys, nkeys x (f32 time, f32 value).
  Note: the frame header here is 2 words (some docs list 4); the 2-word form is what makes every file end exactly.
- texture: u32 compressed size, then u16 codes: c & 0x8000 -> copy 0x10000-c literal u16; else repeat next u16 c times. 128x128 RGB555
  (R in low bits), alpha bit ignored.
Each icon is a flat VF4 card (front = upper half of the texture "VF4 CHARACTER ACCESS CARD" art, back = lower half with ACT/AI/PL/...).
GLB conversion rotates 180 degrees about X (y,z negated), which keeps CCW winding with the stored normals; UVs used as is (verified by a
software render of the front faces: card art is upright and not mirrored). Extra shapes, if any, become morph targets; animation keys
go into scene extras.
icon.sys: none on the disc. The ELF has `%s/icon.sys` (0x559148, used at 0x25af18) and `hddfiles/icon.sys`: it is built in memory at
save time, so there is nothing to decode.

## API
```rust
pub fn decode_ntx(d: &[u8]) -> Result<NtxName>          // .text, .advances, .x_offsets, .image
pub fn decode_gsgs(d: &[u8]) -> Result<Image>
pub fn decode_softimage_pic(d: &[u8]) -> Result<Image>
pub fn decode_pvr(d: &[u8]) -> Result<Image>
pub fn parse_ds(d: &[u8]) -> Result<DsVibration>          // .frames .unknown .levels; .to_json(), .graph()
pub fn gf_cell_size(name: &str, len: usize) -> Option<(usize, usize, usize)>  // (w, h, count)
pub fn gf_atlas(d: &[u8], cw: usize, ch: usize) -> Result<Image>
pub fn gf_index_json(cw: usize, ch: usize, count: usize) -> Value
pub fn gf_char(i: usize) -> Option<char>
pub fn parse_ps2_icon(d: &[u8]) -> Result<Ps2Icon>
pub fn ps2_icon_to_glb(ic: &Ps2Icon, name: &str) -> Result<Vec<u8>>
```

## Suggested integration (per file, by extension / magic)
```rust
match ext.as_str() {
    "NTX" => { let r = small2d::decode_ntx(&d)?; r.image.save_png(&out.with_extension("png"))?;
               /* manifest: image item, caption = r.text */ }
    "GS" if d.starts_with(b"GSGS") => small2d::decode_gsgs(&d)?.save_png(&png_path)?,
    "PIC" if u32be(&d, 0) == 0x5380F634 => small2d::decode_softimage_pic(&d)?.save_png(&png_path)?,
    "PVR" | "BIN" if d.starts_with(b"GBIX") || d.starts_with(b"PVRT") => small2d::decode_pvr(&d)?.save_png(&png_path)?,
    "DS" if d.starts_with(b"DS\0\0") => { let v = small2d::parse_ds(&d)?;
               write_file(&json_path, &serde_json::to_vec_pretty(&v.to_json())?)?; v.graph().save_png(&png_path)?; }
    "GF" => if let Some((w, h, n)) = small2d::gf_cell_size(&name, d.len()) {
               small2d::gf_atlas(&d, w, h)?.save_png(&png_path)?;
               write_file(&json_path, &serde_json::to_vec(&small2d::gf_index_json(w, h, n))?)?; }
    "ICO" if u32le(&d, 0) == 0x10000 => { let ic = small2d::parse_ps2_icon(&d)?;
               write_file(&glb_path, &small2d::ps2_icon_to_glb(&ic, &stem)?)?; ic.texture.save_png(&png_path)?;
               /* manifest: model item (glb) + texture image */ }
    _ => {}
}
```
Gallery note: NTX names and GF atlases are white on transparent; show them on a dark background.
Many NTX files (510) are small; consider grouping them in one gallery section, or tiling all names into a sheet.

## Unknown / guessed
- GSGS colour byte order (only grey data exists). Byte 7 (=1) and byte 4 (=1) meaning.
- NTX: exact meaning of xoff vs advance is inferred from rendering (looks right on every sample viewed); text offset 0xd03 is odd but fixed.
- DS: the u32 at +6 is never read by the player; which physical motor each slot drives was not traced.
- AM fonts' 8837th cell (blank-ish trailing cell) purpose.

# VF4 2D UI layouts: DSP / DSA / DSX

Module: `src_layout.rs` (copy to `src/layout.rs`, add `mod layout;`). Tests: 3 unit tests plus 2
`#[ignore]` tests that render the real files (`VF4_FS=<fs dir> LAYOUT_OUT=<dir> cargo test
--release layout -- --include-ignored`).

## Formats (all little endian)

### DSP (one layout = a set of cels on atlases + N frames)
```
0x00 "DSP\0"
0x04 u16 version   0x0100, 0x0113, 0x0120; bit 15 set = "compiled" frames (all DSX contents)
0x06 u16 nparts
0x08 u16 nframes
0x0a u16 screen_w (always 512)   0x0c u16 screen_h (always 448)   0x0e u16 unknown (0,18,72,88..105)
0x10 part[nparts], 0x70 bytes each:
     char scr[32]    editor script name "*.scr"
     char name[32]   cel name "*.gs" / "*.pic"
     char tex[32]    atlas name "_*.gs" (DSX image name, or loose fs/_NAME.PTI)
     u16 u, v, w, h  source rect in texels
     i16 extra[4]    unknown, constant within a file (e.g. 0,312,683,312), editor data
then frame[nframes], 0x10 + nparts*0x20 bytes each:
     header: u16 1, u16 80, u32 unk, u16 count, u16 512, u16 448, u16 unk
     nparts slots of 0x20 bytes
```
Slot layouts:
- Uncompiled slot (one per part, slot i = part i). Used in all slots of non-compiled files and in
  slots >= count of compiled files (stale leftovers, ignored):
  `u32 flags, i16 x, i16 y, i16 pivot_x-512, i16 pivot_y-512, f32 scale_x, f32 scale_y, 12 bytes junk`.
  x,y = top-left of the cel relative to the screen centre (256,224). Hidden cels use x=y=-512.
- Compiled draw record (slots 0..count of a compiled frame, in draw order, visible cels only):
  `u32 flags, i16 x0, x1, y0, y1, u16 u0, u1, v0, v1 (texels*16), i16 pivot_x-512, i16 pivot_y-512,
  u16 part_index, u16 18, u32 junk`. Mirroring is encoded as x0 > x1 / y0 > y1.
- flags: bit0 visible, bit2 horizontal flip, bit3 vertical flip (values seen: 0,1,4,5,9).
  Evidence: the 230 compiled records with flag 5 are exactly the 230 with x0 > x1, the 2 with
  flag 9 are exactly the 2 with y0 > y1; DSA vs DSX copies of sel_hikari / gam_con_light show
  the flip happens in place (same bounding box).
- Pivot: stored as (local pivot - 512); in all data it is the cel centre (w/2, h/2).
  Presumably for scale/rotation at run time; scale is always 1.0 in the files.

### DSA
`u32 n, u32 offsets[n]` (relative to DSA start) then 0xFF padding to 16 bytes, then the DSPs.

### DSX (what the game loads: dsp_logo.dsx, dsp_ingame_e.dsx, ... strings in SLUS_203.23)
`"DSX\0", u32 0x100, u32 n, u32 0xFFFFFFFF, u32 name_off[n] (char[32] atlas names),
u32 data_off[n+1]`: data[0] = DSA block, data[1..=n] = PTI atlases for names[0..n].

## Verification
- All 8 DSA, 13 DSX and 29 DSP files parse byte-exact to the end (DSA/DSP) or to the first
  image (DSX). Every part texture name in a DSX resolves to one of its images; every DSX image is
  used. All DSX images decode with `texture::decode_raw_image`.
- Compiled records: all 2952 have uv exactly equal to their part rect, |x1-x0| = w, |y1-y0| = h,
  and `count` in the frame header equals the number of leading compiled records in all 1182 frames.
- Renders checked visually: SEGA logo, "Created by" frame, character/stage select frames, ranking
  "CHARACTER USAGE", main menu dial, "Challenger Comes" message, SEL character portrait
  assembled from 5 cels, in-game console. Samples in `samples/`, full dump (2500 PNGs + one
  JSON per file) in `out/`.

## Unknown / caveats
- Frame timing: frame header u16 at +2 is always 80 (except one junk DSA), so per-frame duration
  is not in the file; frames look like states / animation keys chosen by game code (e.g. 20
  frames of message fly-in, 28 face frames = one per character, 26 digit frames).
- Many cels are authored at the origin (faces, digits, bar pieces, win marks) and positioned by
  game code at run time, so a full in-game HUD cannot be composited from the files alone.
  `Layer.offset` lets callers supply anchors.
- Blend mode is not stored: glow cels (gam_con_light, sel_hikari) have opaque black backgrounds
  and are obviously additive in game. `Layer.additive` exists for that; default is alpha-over.
- Draw order assumed = record order (first = back). Looks right on all checked screens.
- DSP_LOGO frame 1 references AM2 logo cels in `_adv_log_sega.gs` at y>=120,x>=56, but that
  region is empty (index 14, transparent) in both the DSX and the loose PTI; only "Created by"
  and the small AM2 piece render. Data issue, not a decode issue.
- Uncompiled frame slots: trailing 12 bytes and frame header u32 at +4 hold editor junk
  (Windows pointers like 0x77xxxxxx). Header field at 0x0e unknown.
- DSP_TEST.DSA references `ai_judment` atlases that do not exist (drawn as magenta outlines).
  SEL_CHA_DUR_*.DSP reference missing loose PTIs (_SEL_CHA_DUR_* only exist as LZX).
- Not traced in the ELF code; the format was derived from the data. The loader is near the
  `dsp_*.dsx` strings if someone wants to confirm flags/blend handling.

## Public API
```rust
pub struct Part { scr, name, tex: String, u, v, w, h: u16, extra: [i16; 4] }
pub struct Sprite { part: usize, flags: u32, x0, x1, y0, y1: i32, u0, v0, u1, v1: f32, pivot: (i32, i32) }
pub struct Frame { header: [u16; 8], sprites: Vec<Sprite> }   // normalised, draw order
pub struct Dsp { version: u16, compiled: bool, screen_w, screen_h, unk_hdr: u16,
                 parts: Vec<Part>, frames: Vec<Frame>, size: usize }
pub struct Dsx<'a> { names: Vec<String>, dsps: Vec<Dsp>, images: Vec<&'a [u8]> }
pub struct Layer<'a> { dsp: &'a Dsp, frame: usize, offset: (i32, i32), additive: bool }  // Layer::new(dsp, frame)

pub fn parse_dsp(d: &[u8], off: usize) -> Result<Dsp>
pub fn parse_dsa(d: &[u8]) -> Result<Vec<Dsp>>
pub fn parse_dsa_at(d: &[u8], off: usize) -> Result<(Vec<Dsp>, usize)>
pub fn parse_dsx(d: &[u8]) -> Result<Dsx<'_>>
pub fn dsx_textures(dsx: &Dsx) -> HashMap<String, Image>     // keyed by tex_key(name)
pub fn dsp_textures(dsp: &Dsp) -> Vec<String>
pub fn tex_key(name: &str) -> String                           // lower-case
pub fn loose_pti_name(tex: &str) -> String                     // "_a.gs" -> "_A.PTI"
pub fn dsp_to_json(dsp: &Dsp) -> Value
pub fn dsx_to_json(dsx: &Dsx) -> Value                         // {images, layouts:[...]}
pub fn render_frame(dsp: &Dsp, frame: usize, tex: &HashMap<String, Image>) -> Image  // 512x448, transparent
pub fn render_layers(layers: &[(&Dsp, usize)], tex, w, h, bg: [u8; 4]) -> (Image, Vec<String> /*missing*/)
pub fn render_layers_ex(layers: &[Layer], tex, w, h, bg) -> (Image, Vec<String>)
pub fn draw_sprite(canvas: &mut Image, tex: &Image, s: &Sprite)
pub fn draw_sprite_mode(canvas: &mut Image, tex: &Image, s: &Sprite, additive: bool)
```

## Suggested integration
```rust
// per *.DSX
let x = layout::parse_dsx(&data)?;
let tex = layout::dsx_textures(&x);
write_file(&out.join(format!("{stem}.json")), &serde_json::to_vec_pretty(&layout::dsx_to_json(&x))?)?;
for (i, d) in x.dsps.iter().enumerate() {
    for f in 0..d.frames.len() {
        layout::render_frame(d, f, &tex).save_png(&out.join(format!("{stem}_{i:02}_f{f:03}.png")))?;
    }
}
// per *.DSA / *.DSP: parse_dsa / parse_dsp(&data, 0), textures from loose files:
//   for t in layout::dsp_textures(d) { game.read(&layout::loose_pti_name(&t)) -> decode_raw_image }
// (SEL/*.DSP atlases: loose _SEL_CHA_*.PTI in the root, or the LZX worker's output.)
```
Gallery: one "layout" item per DSX/DSA/DSP (JSON link) with a frame strip of the rendered PNGs
(frames are states/animation keys; a slider over frames works well). Rendering all frames
produces about 2500 PNGs; rendering frame 0 of each layout plus the JSON is a lighter option.

# texid: how model texture IDs map to textures

## Result

The argument of command op `0x0b` is a **material index**, not a TEX entry index.
Every GMB1/EMB1 block carries its own material table, and each material names an
entry of the model's own TEX bank (or -1 for an untextured, flat-colour material).
The textures were on the disc all along.

Under this rule, **every texture ID of every model on the disc resolves**:
1182 models (LNK, LNK_GZ, PLY, PLY_GZ), 9486 distinct (model, ID) pairs, 7854 textured,
1632 flat colour, 0 unresolved. The old rule (ID = bank index) was wrong for most of them; it only
looked right where the material index happened to point at a plausible texture.

## Format

GMB1 / EMB1 header (offsets relative to the GMB1/EMB1 start; inside LNK0 the block is
found through the LNK0 header as before):

| off | type | meaning |
|---|---|---|
| 0 | char[4] | `GMB1` / `EMB1` |
| 4 | u32 | **offset of the material table**. It is also where the object data ends, which is why `model.rs` uses it as "total" |
| 8 | u32 | object count |
| 12 | u32[n] | object offsets |

Material table: 32-byte records. It ends at a record whose `+4` word is `0x01234567`
(the bytes on disc are `67 45 23 01 67 45 23 01`; in EMB1 `.PLY` files these are the last 8 bytes of the file).

| off | type | meaning |
|---|---|---|
| 0 | u16 | flags: `0x0004` or `0xffff`. Overlay/extra-pass materials tend to be `0xffff`; exact meaning unknown |
| 2 | s16 | **TEX entry index** in the model's own bank, `-1` = untextured |
| 4 | u32 | 0 on disc (the engine overwrites 0..7 with the TEX0 handle at load) |
| 8 | u8[4] | diffuse RGBA: RGB `0xff` = 1.0 (`cmd_prim_mater` 0x1d71a0: each byte / 255 to `glMaterialfv`), alpha `0x80` = 1.0; untextured materials draw it as their colour (low-detail models' skin `ff d6 b7 80` = the full models' skin textures, mean `d6 b1 93` for Pai), textured ones tint the texture by it |
| 12 | u8[4] | ambient RGBA (usually equals diffuse) |
| 16 | u8[4] | specular RGB plus one byte |
| 20 | f32 | specular power (12.8, 50, 100, 200) |
| 24 | u8[8] | 0 on disc. At runtime this holds a copy of +4 and the tex index, plus the swap-group flags |

ID resolution: `material = table[id]`, then `entry = material.tex`. The bank is the one with the same stem:
- A `.LNK_GZ` / `.PLY_GZ` model pairs with `.TEX_GZ` when that file exists, otherwise with `.TEX`.
- A plain `.LNK` / `.PLY` pairs with `.TEX`.

Evidence for the pairing from the data: the needed entry count (max tex index + 1) of each LNK_GZ
matches its TEX_GZ, not its TEX. For example, PS2CH_JEF.LNK_GZ needs 35 entries: TEX_GZ has 35 and TEX has 33.
PS2CH_AKI.LNK_GZ needs 17 (material 37 is `aki_o_mouth__VZ`, entry 16, which exists only in TEX_GZ).
Every plain LNK matches its plain TEX exactly.
**Note:** this contradicts the coordinator's "no tex_gz string" fact. `"%s%s.tex_gz"` exists at file offset
0x44f2c8 (VA 0x54e2c8). The body loader at 0x20f0b8 picks `.tex_gz` when the per-player byte at VA 0x315dd0 is 0,
and `.tex` otherwise. That byte is copied at 0x119318 from another per-player flag (possibly the AI or alternate model path; not traced further).
Stages have no TEX_GZ, and the stage name strings use `stage/PS2_XXX.lnk_gz` + `.tex`.

Palette (16-palette entries, fmt byte `0x40`): byte 3 of the 4-byte entry prefix is the
**palette group** (0..3). It is not a mip count, even though it equals the `MIPTBP1` placeholder `0xffffff0N` in
some streams. At upload (0x2415b0, `srl v1,24` and a lookup in the byte table at VA 0x454110) the engine
picks palette `colors[group]`. The 4-byte `colors` table is copied in by 0x240d60 from a per-character,
per-costume table at VA 0x40b3d0 (38 x 4 bytes = 19 characters x 2 costumes, values clamped to 0..15 by 0x20cb68).
The table is filled at runtime. On disc, `ROB_COLOR:` lines in ROB_OPTION.DEF are all `0 0 0 0`, so default
palette 0 is correct for the stock costume, and other indices are the player-selectable colours.

UV rect: there is no atlas sub-rectangle. GS `CLAMP_1` (`0x0c` reg 0x08 after the `0x0b`) only sets
wrap mode: REPEAT (0), or REGION_CLAMP (2) with a box that is usually the full texture.
The box is sometimes 1 texel smaller, sometimes larger than the texture (authored at a bigger size),
and in a few cases (e.g. PS2CH_PAI.LNK material 99: 0..31 on a 64x64) really smaller. UVs are clamped to it, not remapped.
The module reports `clamp_s/clamp_t` and the region only when it is smaller than the texture.
Use glTF CLAMP_TO_EDGE for clamp and REPEAT otherwise.

Other registers seen after `0x0b`: TEX1 (0x14), ALPHA (0x42), MIPTBP1 (0x34, placeholder).
`0x0b T` followed by `0x0f 1` with no primitives is a second pass over the previous geometry (alpha/specular overlay, e.g. material 4 = `aki_alfa` on o_arm).
Registers **follow** the `0x0b` op. The old texcmd.py attributed them to the next texture.

Swap groups (`__G3S1Z` names, the table at 0x8c4640, "tex change group %d swap %d") are runtime texture swaps
(e.g. JEF grid textures). They only add a flag in the material's runtime word and do not change the entry index.

## Engine evidence (SLUS_203.23, VA)

- 0x241cd0 (`makepoly.c`, GMB1/EMB1/EMB2 check): relocates header `+4` (the material table) and the object offsets.
- 0x241480 ("chk mater num.", "mater num %d"): counts 32-byte records until `rec+4 == 0x01234567`. For each record it does
  `lh 2(rec)` = tex index, then `rec[0..7] = texhandle[tex]` from the table at 0x6e7698. That table is indexed by bank entry, filled by 0x2415b0 (TEX upload, "tex num %d").
  At 0x2415b0 a 0x40 entry looks up its palette group with `lb (0x454110 + byte3)`.
- 0x20f000..0x20f3a0: builds the file names `%s%s.lnk_gz` / `%s%s.tex_gz` / `%s%s.tex` / `%s%s.lnk` for the body, face, hair, shape (hands) and option slots. Each part has its own bank; there is no shared pool.

## Verification

- `check_texid.py` (Python, `python3 -I check_texid.py $SCRATCH/fs [--verbose]`): `TOTAL models 1182, ids 9486, tex 7854, flat 1632, bad 0`.
  The old direct rule (`id < bank size`) gives 2821 "ok", most of them wrong.
- Rust test `real_all_models` reproduces the same totals with `src_texid.rs`.
- Semantic check: object names match the TEX name table (at the end of each TEX bank: n u32 offsets + strings).
  Akira (LNK_GZ + TEX_GZ): o_arm 7 -> aki_o_arm_128X128, o_jacket 24/26 -> aki_o_jacket__M1VZ,
  o_foot 18 -> aki_o_foot__VZ, o_obi_l 31 -> aki_o_obi_l_x__VZ, o_pants 33/34 -> aki_o_pants_b / _f,
  t_kao 37 -> aki_o_mouth__VZ. Jeffry: o_kutu 54 -> jef_soko__VZ, o_hige 36 -> jef_hige__VZ, o_ring 63 -> jef_ref2__VZ, etc.
  The earlier "arm = 7, collar = 10 look right" was a coincidence: 7 is the face skin and 10 the jacket.
- Low-detail PS2CH_*8/*9 and SHAPE_*8/*9 models (empty banks): every material has tex -1, so they are flat-colour models by design.

## Unknown

- Meaning of material flags `0x0004` vs `0xffff`, and of the spare byte at +19.
- Which runtime flag selects `.tex` instead of `.tex_gz` (VA 0x315dd0); the data says TEX_GZ goes with LNK_GZ.

## API (`src_texid.rs`, add `mod texid;`)

```rust
pub struct Material { pub flags: u16, pub tex: i16, pub diffuse: [u8;4], pub ambient: [u8;4],
                      pub specular: [u8;4], pub spec_power: f32 }   // fn diffuse_rgba8() -> [u8;4]
pub struct UvRect { pub clamp_s: bool, pub clamp_t: bool, pub region: Option<[u16;4]> } // minu,maxu,minv,maxv texels
pub enum Binding { Texture { bank: String, entry: usize, palette: usize, uv: Option<UvRect> },
                   Flat { rgba: [u8;4] }, Unresolved { reason: String } }
pub struct Resolved { pub id: u32, pub material: Option<Material>, pub binding: Binding }

pub fn parse_materials(model: &[u8]) -> Result<Vec<Material>>;           // LNK0/GMB1/EMB1, gzip ok
pub fn texture_uses(model: &[u8]) -> Result<Vec<(u32, Option<u64>)>>;    // (id, CLAMP_1 after it)
pub fn bank_path_for<'a>(model_path: &str, available: impl IntoIterator<Item=&'a String>) -> Option<String>;
pub fn resolve_texture_ids(model_path: &str, model: &[u8], banks: &HashMap<String, Vec<u8>>,
                           colors: [u8; 4]) -> Result<BTreeMap<u32, Resolved>>;
```

Integration snippet (models pass in `main.rs`):

```rust
// banks: HashMap<game path, bytes> of all .TEX/.TEX_GZ (or only the model's directory)
let ids = texid::resolve_texture_ids(&f.path, &data, &banks, [0; 4])?;
// when building glTF materials, key by the 0x0b id (Prim.texture):
match &ids[&prim_tex_id].binding {
    texid::Binding::Texture { bank, entry, palette, uv } =>
        // decode bank entry `entry` (texture::decode_tex_bank with all_palettes when palette != 0,
        // variants[palette - 1]), sampler = CLAMP_TO_EDGE if uv.clamp_s/t else REPEAT
    texid::Binding::Flat { rgba } => // baseColorFactor = rgba / 255, no texture
    texid::Binding::Unresolved { .. } => // keep grey
}
```

- Load `X.LNK_GZ` with `X.TEX_GZ` when present (the converter currently prefers the plain LNK; either works as long as it uses the matching bank via `bank_path_for`).
- The glTF material should also carry the specular power and diffuse colour from `Material`.
- Gallery: per model, add `"materials": [{id, bank, entry, palette}|{id, flat: [r,g,b,a]}]` if useful.

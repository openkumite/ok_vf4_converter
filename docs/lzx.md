# LZX (character select portraits)

Files: fs/SEL/_SEL_CHA_{AKI,AOI,DUR,JAC,JEF,KAG,LAU,LEI,LIO,PAI,SAR,SHU,VAN,WOL}_{1P,2P}.LZX (28).

## Format (verified)
Byte LZ77 with fixed 2-byte tokens, reimplemented from SLUS_203.23 VA 0x22ffa0:

    u32 le  N            ; routine executes N + 1 tokens
    token[N+1], 2 bytes each:
      b0 == 0 : literal, output b1
      b0 >  0 : match, copy (b1 + 1) bytes from out[pos - b0], byte by byte (overlap allowed)

No output size is stored. Max distance 255, max length 256.

ELF evidence: VA 0x22f6d0..0x22f7d4 picks a slot and starts the async load (0x255a10) of
name table entry (VA 0x452ea8 + 32*i, dsp/lzx names interleaved); VA 0x22fab4 calls
0x22ffa0(src = loaded buffer, dst = slot buffer + 32), then 0x243110 on the output.
Note: r2 with `-m 0x0ff000` shows addresses 0x1000 too low; load the ELF without -m.

## Output
Every file is consumed exactly (size == 4 + 2*(N+1)) and expands to 132128 bytes = an 8bpp PTI:
header {flags 0, fmt 1, ncol 256, npal 1}, 1024-byte palette, sub-header {256, 512, 256, 512},
256x512 indexed pixels. `texture::decode_raw_image` decodes it unchanged. The image is a
sprite sheet (face close-up, full body, chest pieces); SEL_CHA_*.DSP places the pieces on screen
(not decoded here).

## Verification
All 28 decode to 132128 bytes and 256x512 images; PNGs in png/ viewed (AKI_1P, SAR_2P) look correct.
Unit tests: literal/overlap match, bad distance, synthetic PTI round trip, plus `retail_files`
(runs when VF4_SEL_DIR is set; writes PNGs if VF4_LZX_OUT is set).

## API
    pub fn decode_lzx(d: &[u8]) -> anyhow::Result<Vec<u8>>
    pub fn decode_lzx_image(d: &[u8]) -> anyhow::Result<crate::texture::Image>

## Integration
Add `mod lzx;` to main.rs. For each game file ending in `.LZX`: `lzx::decode_lzx_image(&data)?`
then `img.save_png(out_dir.join(stem_path(rel) + ".png"))`, and add a gallery image item
(category like the other textures, e.g. "Select screen", 256x512).

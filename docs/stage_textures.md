# Evolution stage texture sequences

The original uses named texture replacement for the TTB files. This is data
export, not executable translation. The native engine advances a small texture
sequence clock at 60 Hz and changes an already uploaded texture binding.

Verified with SLUS-20616 and PCSX2 2.8.2:

- `effps2_tra_init` at `0x2693d0` initializes slide and texture animation.
- `effps2_init_trans_texture` at `0x26d2c0` reads TTB entries. Each entry has
  its frame count at +4, speed at +8, name at +0x10, and an array of frame
  offsets at +0x110. Frame offsets are relative to the whole TTB file.
- `effps2_ctrl_trans_texture` at `0x26d1d0` adds speed to the cursor once per
  tick, truncates to select a frame, and subtracts the frame count on wrap.
- `get_tex0_for_texname` at `0x1ceb90` resolves the name in the texture manager.
- `get_tex_name_addr` at `0x1d93b0` locates the TEX bank's name-offset table
  after its last image. The image's padded dimensions, pixel format and
  palette flag determine the extent; each name offset is relative to that table.

`stage_texture::export` resolves these names to original PLY material indices,
exports RGBA PNG frames, and writes a sequence table referenced by the stage's
optional manifest `animation` field. Existing packs without it remain usable.
Some sequences belong to separate effect models and have no base-stage target;
exporting them does not mean those effects are implemented by the engine.

The training room has four tracks: 18/18/14/6 frames, at speeds
0.25/0.15/0.25/0.25. A live 151-tick capture of the original cursors at
`0x782b40 + 0x110*i` is retained in the engine's
`tests/evo_ps2_stage_textures.json`. The native clock matches its float bits,
including the fractional increments and all four wraparounds. Native
round-to-nearest addition fails this check; the clock preserves the original
truncated operand and toward-zero addition for these nonnegative values.

The real-disc converter test resolves and decodes every exported stage sequence
and checks the training room's counts, speeds, material bindings and 56 images.
Rendered macOS checks confirm that its four sequences bind to 32 scene parts;
the arena sequence binds to 52. Lighting, reflections, geometry effects and
texture-coordinate animation remain separate work.

# Indexed TEX bank alpha

Evolution's indexed TEX palette bytes use full-range source alpha. They are not
already GS alpha (where 128 is unity). The previous decoder doubled these
source bytes and clamped them, making translucent stage surfaces opaque and
overstating additive effects.

SLUS-20616's `cnv_image_4` (`0x1d9c90`, loop `0x1d9db8`) and `cnv_image_8`
(`0x1d9a50`, loop `0x1d9b78`) explicitly upload:

```
gs_alpha = source_alpha == 255 ? 128 : source_alpha >> 1
```

The conversion applies to the selected costume palette too. `cnv_image_32`
(`0x1d9870`) copies direct-colour pixel words without this palette conversion;
the decoder retains its existing GS-alpha interpretation. UI/PTI decoding is
separate and unchanged.

The exported RGBA8 representation keeps 255 opaque and otherwise clears the
source alpha's low bit, preserving the original upload's quantization. The
native renderer uses ordinary normalized alpha; its 255 denominator still
differs slightly from the GS's 256-equivalent scale for intermediate values.

Live evidence: PCSX2 2.8.2 GS dump
`Virtua Fighter 4 - Evolution_SLUS-20616_20261206000702.gs.zst`, Training Room 1,
kept in the isolated reference's snapshots directory. The version-9 state
contains VRAM at offset 425. The 16-colour palette at GS block 12412 is an exact
RGB match for `EVOPS2_ST_TRA1.TEX` entry 32. Every palette alpha is 70; every
corresponding source alpha is 140. The relevant draw uses TEX0
`0x20060f9d9940b07e`, ALPHA `0x8000000044`, vertex RGB 95 and vertex alpha 0.
The original therefore blends this brown panel at 70/128 opacity.

The real-disc test checks that the exported 64x64 texture is smoothly blended
and all its alpha bytes are 140. Synthetic tests cover both indexed formats,
all 16 palette variants, truncation boundaries and the 255 exception; a
direct-colour control checks that this fix does not halve 32-bit image alpha.

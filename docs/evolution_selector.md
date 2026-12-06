# Evolution selector findings (SLUS-20616)

These findings concern Evolution. `menu_selector.md` describes the earlier
SLUS-20323 executable and must not be used as an Evolution address map.

`ts_sel_sky_start` (0x1ec400) configures SEL_SKY.VQM as a 60-frame 256x128 RGB555
loop, with two vertical blanks per frame. `decode_vq` (0x1ecbf0) expands each
10240-byte frame: 2048 bytes of codebook (256 row-major 2x2 RGB555 blocks), then
8192 bytes of indices for 128x64 blocks. The sky draws over [0,0,512,256], with
brightness 130/128. The selector adds a 50%-opaque grid and a white horizon.

A live 65536-byte frame from the buffer pointed to by 0x72f240 was identical to
source frame 39 expanded independently. `tests/evo_ps2_selector_sky.json`
records the raw SHA256 and the RGBA FNV-1a fingerprint. `tests/ui.rs` verifies
that fingerprint through the converter, all 60 frame bounds, and malformed
input handling. The pack exports PNG frames and `ui/selector_sky.json`; the
native engine does not execute the original decoder.

The selector border PTI (`_sel_waku.gs`) is 8bpp 128x256. Horizontal RGB-only
roughness erroneously prefers its stored layout, producing stripes. Scoring
both axes and alpha selects the correct rounded borders. A real-disc test
checks independent pixel samples, including transparency and yellow fill.

The ordinary Evolution DSX has 15 profile frames followed by common labels:
Akira, Aoi, Brad, Goh, Jacky, Jeffry, Kage, Lau, Lei-Fei, Lion, Pai, Sarah,
Shun, Vanessa, Wolf, labels. Its `_1evo` counterpart belongs to the bonus game.
Character-name layout frames come from the 19 pairs at 0x446960 (subtract 158).
`Console_Selector_CursorRequest` (0x261290) tints the first-player ring red;
nonselected face objects have opacity 0.5. Timer digit objects are at
(12,279.24) and (29,279.24), using layout 9 frames 0..9.

`parse_selector_evo` also exports signed portrait and figure offsets from
0x54cc70 (character * 8 + costume * 4) and the VS offsets at 0x54cd10
(character * 16 + player side * 8 + costume * 4). Within each record the
first two bytes place the portrait and the last two place the full-body
figure. The table at 0x54c7d0 XORs the costume with the artwork appearance:
Brad's default uses SEL_CHA_BRA_2P even though it is logical costume zero.
This mapping does not mean that his fighter model should use costume one.

For stable VS requests at scale .75, portrait bases are (80,299) and
(440,299); figure bases are (176,220.5) and (344,220.5). Add the signed
record offsets, then scale each DSP around its local origin, with negative
X scale on player two. Goh P1 requests portrait (-20,10), figure (-10,-50);
Brad P2 requests portrait (0,10), figure (5,-40). The real-disc UI regression
checks these independently observed requests.

Live VS selection confirms that both players navigate independently; the
countdown starts at 5999 frames. All face buttons, including Triangle,
confirm selection. Triangle is not a cancel button in this screen.

VS personal panels use DSP_SELECTOR layout 0, frames 0..4 for P1 and
5..9 for P2. Console_Selector_PlayerInfoRequest (0x261120) positions their
objects at (256,32). Dsp_SetScale (0x2c76a0) changes the current cels' sizes
without scaling their origins: the body is (5.4,11), the side cap (1,9),
and the remaining three frames (1,1). Scaling the whole layout about the
screen centre is incorrect.

Console_Selector_DispPlayerInfo (0x260cb0) draws the two u16 match counters
from crdGetDaniRamNewPtr(side)+6/+8. Numbers use Ascii_FontType(2) with
minimum advance 8: the top three rows of SCROLL/_ASC_FONT, 8x16 cells,
32 columns, starting at ASCII 32. Console_ConvWinRatio (0x24ed30) rounds
to one decimal; a live 2-win/1-loss record displayed 66.7%. Nonzero
percentages below 0.1 are clamped to 0.1; values approaching 100 with
losses are clamped to 99.9. No losses displays 100 without a decimal.
Rank labels come from UF_MESSAGE string 208 + rank (0x1b32b0), drawn
right-aligned at (240,75) and (501,75).

Select opens a separate menu for the acting player. The observed rows
are Switch Player Data and Return to the Main Menu; its lower panel
lists that character's two local profiles. This is not stage selection.

The shared WINTEX.MRG members have the PTI signature `00 75 37 57`.
The converter previously classified them as BIN, omitting all four from
the native pack. MRG kind detection now identifies PTI and the existing
SCROLL exporter writes `wintex_00.png` through `wintex_03.png`. Disc-backed
UI tests require all four images (128x64, 256x256, 128x128, 128x256).
`lwdLoadWinMrgTexture` (0x1be8e0) assigns them types 0,2,4,7.
`optst[18]` at 0x543ce0 is the green IMG_PLYER icon: source (176,160),
size (32,24) in member 1. This artwork must not be replaced with text.

Switch Player Data cycles immediately and leaves the selector menu open.
Choices persist per character: switching Goh to profile 2, selecting Sarah,
and returning to Goh restores profile 2. For a Goh/Goh mirror match,
switching P1's profile also exchanges P2's profile. The selection countdown
stops while the menu is open. Return to the Main Menu exits directly.

The appearance XOR mapping above applies to the VS requests. A separate
live Arcade check showed Brad's single-player portrait/full-body art uses
BRA_1P (red boxing shorts), while the default P2 VS art uses BRA_2P
(floral shirt). Do not blindly apply the VS mapping to the single-player UI.

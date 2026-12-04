# Character select / stage select (PS2 VF4 USA, SLUS_203.23)

Spec for a pixel- and timing-identical browser re-implementation of the selector screens.
Every fact is tagged:

- **CODE**: read from the executable (decompiled C or the MIPS disassembly; address given).
- **MEASURED**: measured on the emulator ground truth (`vf4_out/_ref/sel_van.png`, `sel_sar.png`,
  scratch video `select.mp4`, 59.94 fps).
- **GUESS**: inferred, not proven.

Conventions used below:

- Screen space is 512x448, origin top-left. "Sprite pos" is the DSP sprite position; a DSP frame's
  `dst` rectangles in `layout.json` are relative to that position. Sprites whose position is never
  set sit at the screen centre (256,224) (MEASURED: base frame, logo and labels line up with that).
- Timings are in game frames (60 Hz, one logic + draw per vblank). All per-player counters below
  are incremented/decremented once per frame unless the pause flag `DAT_00316034 & 4` is set.
- Colours: DSP sprite colour is three floats (0..1, 1.0 = texture unmodulated = PS2 0x80) and an
  alpha float (0..1, 1.0 = PS2 0x80). Sprite struct: +0x24 x, +0x28 y, +0x2c alpha, +0x30/+0x34/+0x38
  colour, +0x3c rotation (radians), +0x40/+0x44 scale x/y, +0x4c blend mode. The channel order of
  +0x30..+0x38 is taken as B,G,R because +0x38 = 1 gives the red 1P items in the screenshot (MEASURED,
  so `+0x38` = red).
- DSP priority 0..15: lower priorities are drawn first (behind); same priority = call order
  (the DSP manager appends to a per-priority FIFO, `FUN_00262328`). CODE.
- Library = `lc_selector.c` (VA 0x2301e8..0x233480); game logic = selector mode handlers
  (VA 0x10f0b8, 0x123460..0x12a2xx). Float arguments follow the PS2 EABI (f12, f13, f14, ...);
  Ghidra mislabels them, so all float values below were read from the disassembly.

---------------------------------------------------------------------------------------------------

## 1. State machine

### 1a. States (CODE, table 0x4c2bd8, state byte `DAT_00315c54`, displayed-state copy `DAT_00315c55`)

| # | Name | Handler | What it does |
|---|---|---|---|
| 0 | PS2_SELECTOR_INIT | 0x103b80 | window/colour defaults |
| 1 | PS2_SELECTOR_PROC | 0x103ed8 | per-frame mode proc |
| 2 | SEL_INIT | 0x10f0b8 | (no Ghidra function) builds the selector |
| 3 | SEL_INIT_WAIT | 0x10f218 | waits for memory-card / data-file checks -> 4 (or 11 when the mode skips selection) |
| 4 | SEL_LOAD | 0x10f340 | waits until `dsp_selector_e.dsx` is resident (`FUN_00233258`), sets timer rate 1.0, -> 5 |
| 5 | SEL_CHARA_INIT | 0x123460 | timer = 5940, fade-in, per-player init, -> 6 |
| 6 | SEL_CHARA_SELECT | 0x1240d0 | input, cursor, draw (`FUN_00128a08`) |
| 7 | SEL_CHARA_DECIDE | 0x1243c8 | 90 f hold, 30 f fade, choose next state |
| 8 | SEL_STAGE_INIT | 0x128e08 | timer = 5940, switch frame to stage layout, -> 9 |
| 9 | SEL_STAGE_SELECT | 0x128f48 | input, preview cross-fade, draw (`FUN_00129b18`) |
| 10 | SEL_STAGE_DECIDE | 0x129148 | 90 f hold, 30 f fade, -> 11 |
| 11 | SEL_EXIT | 0x129cb0 | frees selector (`FUN_00231e50`), game state -> 3 (loading / fight) |

Game mode `DAT_00564be0` (CODE for the tests, GUESS for the names): 1 = ARCADE, 2 = VS,
5 = an A.I./data-file mode that takes both fighters from files and skips character select.

### 1b. Per-player data (CODE)

| Var | Meaning |
|---|---|
| `DAT_0056e190[p]` | cursor cell (0..13), `e198[p]` = previous frame's cell |
| `DAT_003172a0[p]` = **t** | frames since the cursor landed on the current cell (reset to 0 on every move) |
| `DAT_003172b0[p]` = **b** | decide countdown: set to 90 on confirm, -1 per frame down to 0 |
| `DAT_003172c0[p]` = **c** | cursor move animation counter: 38 on every move, -1 per frame to 0 |
| `DAT_003172c8[p]` | cursor pulse alpha (0.2..0.7) |
| `DAT_003172b8[p]` | bits 0-3 last move direction (1 up, 2 down, 4 left, 8 right), bit 4 pulse direction |
| `DAT_003172a8[p]` | costume cross-fade counter (10 -> 0) |
| `DAT_00315e54` | player flags: per player p (table 0x4c2a20 + 16p): `+0` decided (0x4 / 0x8), `+4` selecting (0x40 / 0x80), `+8` active/joined (0x10 / 0x20). 0x100 = stage still being chosen |
| `DAT_003172d0[p]` | last chosen character, persists between visits; initial P1 = 12 (VANESSA), P2 = 11 (LEI-FEI) |
| `DAT_003172d2` | last chosen stage entry, initial 1 (grid entry 3, City) |

"Two players" (split layout) = both active flags set (0x10 and 0x20).

### 1c. Character select flow (CODE unless noted)

1. SEL_CHARA_INIT: timer `DAT_00315d14 = 0x1734 = 5940` (99.0 s), starts the white fade-in
   (section 7c), every active, not-yet-decided player gets cursor = cell of `DAT_003172d0[p]`
   (so ARCADE starts on VANESSA the first time, MEASURED and CODE), t = b = c = 0.
   The Dural cell (entry 0) is enabled only in VS when Dural is unlocked (`FUN_0015aab0()` and
   `FUN_00104e20()==1`); then layer 0 f18 (Dural icon) replaces f19 (logo).
2. SEL_CHARA_SELECT each frame:
   - timer -= 1.0 (global tick `0x10ddfc`, rate `DAT_00315d18` = 1.0). The timer is frozen (+1 back)
     while a memory-card / data-file window is open.
   - Per selecting human player: input (section 1e). On cursor change: c = 38, `3172c8` = 0.7, t = 0,
     SE 0x353. When cell unchanged: t += 1, c -= 1 (>0), b -= 1 (>0), costume counter -= 1 (>0).
   - Confirm (any of P/K/G, pad bits 0x1|0x2|0x4) or timer <= 0 (auto-confirm the hovered cell):
     chosen char stored, b = 90, costume counter = 0, flags selecting -> decided, SE 0x352.
   - When no player is still selecting: timer := 90, state 7 (`FUN_00123e18`).
3. SEL_CHARA_DECIDE: keeps drawing (timer digits hidden in this state); when timer (90 f) reaches 0
   starts the 30 f fade to grey 240 (`FUN_00258a90`), when the fade is done:
   - ARCADE (mode 1), or a network/AI special case, or either fighter is DURAL: -> 11 (exit).
   - mode 5: -> 8 (stage select) after preloading both portraits.
   - VS etc.: if the VS-stage-select option (`DAT_00874ab9`) is off: random stage
     (`FUN_00129db8`, avoids repeating the previous random pick) -> 11; else -> 8.
   MEASURED: confirm at video frame N, timer disappears at N, fade starts at N+90, screen solid
   (240,240,240) at N+120, then the LOADING screen.
4. There is no VS splash screen in any mode (the "VS" sprite is only an overlay in split layout,
   section 3f). ARCADE goes selector -> fade -> LOADING. MEASURED + CODE.

### 1d. Stage select flow (CODE)

- SEL_STAGE_INIT: timer = 5940, flag 0x100 set, chooser player `DAT_0056e188 = (DAT_00315e6c ^ 1) & 1`
  (GUESS: the player who did not win the last VS game; in mode 5 it is `DAT_00315e6c`),
  cursor = last stage entry (default City), preview counter `DAT_0031b538 = 120`, frame switched to
  layer 1 (`FUN_00232030(1)`, logo hidden), sky movie stopped (`FUN_002331f8`), fade-in 24 f.
- SEL_STAGE_SELECT: input only while c < 32 (i.e. 6 f after a move); move -> SE 0x353, c = 38,
  preview counter = 0. Any of P/K/G (pad & 0xF) clears flag 0x100 = decide. Decide or timer <= 0:
  stage stored, SE 0x352, timer = 90, -> 10.
- SEL_STAGE_DECIDE: 90 f hold, then 30 f fade to grey 240, -> 11.

### 1e. Input (CODE `FUN_00124870`, `FUN_00124e60`)

Game input word (per player `DAT_008433ac` edge | `DAT_008433a8` repeat): 0x80 up, 0x40 down,
0x20 left, 0x10 right (directions inferred from the cursor trail geometry, GUESS on the button
names), 0x1/0x2/0x4 = P/K/G (confirm). Moves are accepted only while c < 32.

Grid navigation `FUN_00124e60(cell, dir, count, table)` with columns = 7 (character, 19 entries) or
11 (stage, 37 entries): up = cell-cols with wrap to the bottom, down = cell+cols with wrap (mod cols),
left/right wrap inside the row. If the target entry is disabled (flag bit 0 clear) the move repeats
in the same direction until an enabled entry is reached. Effect: horizontal wrap within a row,
vertical toggles between the two rows, the locked Dural cell is skipped.

Costume (`FUN_00124650`, CODE): portrait/costume variant = player ^ table0x4c4380[char] ^ (held
bit 0x2000 of `DAT_008433b4`) (GUESS: 0x2000 = the Start/E button), forced opposite when both players
pick the same character. Table 0x4c4380 per char (AKI SAR LAU SHU JEF PAI JAC KAG LIO WOL AOI LEI VAN
DUR) = 0 1 0 0 1 1 0 0 0 1 1 0 0 0. Portrait flag bit0 = costume ^ table ^ 1: 1 -> `_1p` art, 0 -> `_2p` art.
A costume change while hovering sets the 10 f cross-fade counter.

---------------------------------------------------------------------------------------------------

## 2. Grid, cursor, highlights

### 2a. Character grid (CODE table 0x317358, 12-byte entries; char id order AKI 0, SAR 1, LAU 2, SHU 3,
JEF 4, PAI 5, JAC 6, KAG 7, LIO 8, WOL 9, AOI 10, LEI 11, VAN 12, DUR 13)

| row \ col | 0 | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|---|
| 0 | DUR (locked) | AKI | PAI | LAU | WOL | JEF | KAG |
| 1 | VAN | SAR | JAC | SHU | LIO | AOI | LEI |

Entries 14..18 exist but are disabled. Cell box (from the highlight sprites, CODE `FUN_00231618`):
top-left = (41 + 65*col, 323 + 47*row), size 64x48 (56x48 for SAR and LEI art). The SAR (cell 8)
and WOL (cell 4) highlights are drawn 1 px further left (x - 1).

Unselected icons: they are part of the base frame image (layer 0 f0, `_sel_waku_s1`), pre-washed-out
(no runtime tint). The hovered cell shows the full-colour face = layer 0 frame `char+1`
(f1..f14 in char id order) at the cell top-left, priority 8, alpha 1. CODE `FUN_00125330`:
- shown while the player's b <= 0;
- while b > 0 (90 f after confirm) it blinks: visible only when `(frameCounter & 4) != 0`
  (4 f on, 4 f off; `DAT_0056e1ac` counts frames since CHARA_INIT);
- with both cursors on one cell the decide timer of P1, else P2, is used.
Dural cell when locked: base art shows the VF4 logo there; layer 0 f19 (logo) is a separate sprite
(prio 8, centre position: dst (-248,104)-(-168,136) -> screen (8,328)-(88,360)). When Dural is
unlocked f18 (Dural icon) is drawn at pos (257,226) -> (41,324)-(169,388) and f19 hidden.

### 2b. Cursor (CODE `FUN_00126fd8`, library `FUN_00232fa8`)

Target point: X = 53 + 65*col + 39 = 92 + 65*col, Y = 346.5 + 48*row + 21 = 367.5 + 48*row
(stage grid: same; columns >= 7 would use X0 = 106 and Y0 = 692.5, unused). The library draws the
sprite at pos (X-20, Y-20), layer 4, rotation +0x3c, scale (s,s):

| kind | frame | colour | prio |
|---|---|---|---|
| 0 ring | f0 | P1 R=1 G=0 B=0 (red), P2 R=0 G=0 B=1 (blue) | 11 |
| 2 ring, both cursors on one cell (chara select only) | f5 (`cursor2`) | white | 11 |
| 1 tag | f1 "1P" (P1), f2 "2P" (P2); f3/f4 for the other-side/AI tag variant | white | 12 |

Animation by c (set to 38 on each move):

- c > 26 (first 12 frames, slide): up to 6 ghost rings, i = 0..5 while d = c - 26 - i >= 0:
  pos = target - dir * d/12 where dir = (dx,dy) of the move (left: dx = -65 means it comes from the
  right, i.e. pos.x = X + 65*d/12; right: X - 65*d/12; up: Y + 48*d/12; down: Y - 48*d/12);
  scale = |d - 6| * 0.5/6 + 0.5; alpha = 0.5 - 0.05*i; rotation = sign * (d/12) * pi
  (sign -1 for left/up, +1 for right/down; computed via a 16-bit angle, `(sign<<15)/12*d`).
  Each ghost also draws the tag at the same pos (alpha same, scale 1).
- 0 < c <= 26 (settle): ring at target, scale 1, alpha 0.3 + 0.4*(26-c)/20 for c >= 6, else 0.7;
  plus an expanding pulse ring (kind 0, or kind 2 when shared) with scale 1 + (26-c)*0.5/26 and
  alpha (1 - |13-c|/13) * 0.5; then the tag (scale 1, alpha 0.7 or pulse alpha).
- c <= 0 (idle): ring + tag, scale 1, alpha = pulse value: while the player is selecting (state 6/9)
  alpha moves by 0.012 per frame between 0.2 and 0.7 (down first after a move; full cycle ~84 f);
  otherwise fixed 0.7.
- On decide the code re-arms c = 12 once b > 0 (one short settle pulse).

---------------------------------------------------------------------------------------------------

## 3. Portraits, names, profile, effects

All per-player items use a base point and scale (CODE `FUN_002322c8` / `FUN_00232560`):
single player: base (384,224), s = 1; split (both players active): base (176,242) for P1,
(368,242) for P2, s = 0.75.

### 3a. Portrait rendering (CODE `FUN_00230eb0`, request `FUN_002320c8(x,y,sx,sy,alpha,char,flags)`)

Two requests per player per frame, drawn in DSP priority 1 (behind everything except the sky):
body first, then face (face on top). Each request names a slot = 4*file + {0 face of `_1p`,
1 body of `_1p`, 2 face of `_2p`, 3 body of `_2p`} (file order dur aki pai lau wol jef kag van sar jac
shu lio aoi lei, strings at 0x452ea8). The slot's `sel_cha_<code>_<p>` layout is first rendered
into a 512x320 off-screen page, with each layout sprite at page pixel (256 + dst.x, 224 + dst.y + K),
K = 96 for face slots (shows layout frame 0, the bust, rows dst.y in [-320,0]) and K = -70 for body
slots (frame 1, the full body, rows dst.y in [-154,166]); the page is clipped to 512x320.
The page is then drawn as ONE textured quad, UV (0,0)-(512,320), to:

    x0 = CX - 256*sx, x1 = CX + 256*sx
    y0 = CY - (224+K)*sy, y1 = CY + (128-K)*sy        (352*sy tall for 320 texels)

so the portrait is stretched vertically by 352/320 = 1.1 (MEASURED: the 1.1 stretch overlays the
screenshot exactly, 1.0 does not). Equivalently a layout sprite lands at

    screen.x = CX + dst.x*sx
    screen.y = CY + sy*(0.1*(224+K) + 1.1*dst.y)

with CX = 244 + x + T2*sx (+ split: T4*sx, + 64 if P2), CY = 320 + y + T3*sy, where (T2,T3,T4) is
the per-slot table at 0x4537b0 (5 ints per slot: slot, ptr, T2, T3, T4), T4 = -180 for all:

| char | 1p face T2,T3 | 1p body T2,T3 | 2p face | 2p body |
|---|---|---|---|---|
| DUR | 24,-8 | 145,-162 | 24,-8 | 145,-156 |
| AKI | 0,0 | 125,-172 | 16,0 | 124,-176 |
| PAI | 12,0 | 144,-180 | 24,0 | 138,-185 |
| LAU | 10,0 | 114,-191 | -2,0 | 114,-170 |
| WOL | 28,0 | 141,-190 | 8,0 | 135,-192 |
| JEF | 28,0 | 141,-178 | 8,0 | 126,-178 |
| KAG | 35,0 | 143,-178 | 6,0 | 164,-181 |
| VAN | 29,0 | 152,-165 | 8,0 | 132,-164 |
| SAR | 40,0 | 128,-196 | 12,0 | 141,-169 |
| JAC | 6,0 | 138,-178 | 18,0 | 138,-183 |
| SHU | 32,0 | 132,-174 | 27,0 | 122,-198 |
| LIO | 34,0 | 142,-169 | 24,0 | 114,-180 |
| AOI | 36,0 | 123,-192 | 13,0 | 120,-186 |
| LEI | 26,0 | 129,-178 | 32,0 | 129,-183 |

Split P2 (flags bits 2 and 8): sx is negated (horizontal mirror) and the x argument is negated by the
caller; single player: sx = sy = 1, split: 0.75. Blend: normal alpha (GS ALPHA 0x44), colour
0x808080, alpha = request alpha * 128. Example (MEASURED match): VAN 1p body centre (396,155) ->
body sprite (-52,-152)-(52,152) covers (344,3.2)-(448,337.6), face covers x 153..433.

Portrait loading is asynchronous (one file per frame, `FUN_00230678`): until loaded nothing is
drawn for that request, while the timing counters keep running. In the video a freshly visited
fighter's face appears with the scripted timing (cached), MEASURED.

### 3b. Portrait timing (CODE `FUN_00126520` body, `FUN_00125fc0` face; nothing drawn while t < 3)

Selecting (player flag "selecting"):
- Body: alpha = clamp((t-4)/10, 0, 1); slide s: at t = 4 s = 112, then while t-4 < 12:
  s -= trunc(s/4), afterwards s -= 1, clamped >= 0 (112, 84, 63, 48, 36, 27, 21, 16, 12, 9, 7, 6,
  then -1/f to 0 at t = 21); x = s * mirror, y = 0.
- Face: alpha = clamp((t-10)/20, 0, 1); slide s: at t = 10 s = -136, while t-10 < 16:
  s -= trunc(s/4) (toward 0), afterwards s += 1, clamped <= 0; x = s * mirror.
- Old portrait on a cursor move: not drawn any more from the next frame (no fade-out). MEASURED
  (the frame after a move shows only the sky).

Decided (b counts 90 -> 0, k = 90 - b):
- Body: alpha = clamp((b-45)/45, 0, 1), 0 when b <= 0 (body fades out in 45 f and stays hidden).
  MEASURED: body gone after confirm.
- Face, three draws: (1) x = y = 0, scale s0, alpha = k < 3 ? 1 - k/3 : clamp((k-3)/37);
  (2) zoom ghost: x = -18*s0*(k/40)*mirror, y = -20*s0*(k/40), scale s0*(1 + 0.2*k/40),
  alpha g = clamp((1 - k/40)*0.35); (3) x = y = 0, scale s0, alpha g.
  The confirm therefore "flashes": the face drops to 0 within 3 f and fades back over 37 f while an
  enlarging translucent copy fades out over 40 f.
- Costume cross-fade (counter cf 10 -> 0): two draws, alpha*(1-cf/10) and alpha*(cf/10).

### 3c. Name (CODE `FUN_002322c8`, layer 2, prio 5, bilinear filter, scale s)

Given name = layer 2 frame 2*char, family = frame 2*char+1 (DUR has frames 26 and 27 (empty)).
Sprite pos (base Bx,By, offset o):
- given: (Bx + (o-80)*s, By - 24*s); frame dst is left-anchored ([0,-1,w,47]).
- family: (Bx + (o+80)*s + 22, By + 32*s + 4); dst right-anchored ([-w,0,0,h]).
Each is drawn 3 times in this order: offset (+4s,+4s) colour 0.5 grey alpha A*0.3; offset (+2s,+2s)
colour white alpha A; offset (0,0) colour black alpha A. Single player: given name top-left
(304+o, 199), family right edge at 486+o, top 260 (MEASURED match).

Timing (selecting): given: alpha = clamp((t-26)/18)*F, o = 48 at t = 26, then o -= trunc(o/4) while
t-26 < 8, else o -= 1, clamp >= 0. Family: alpha = clamp((t-44)/22)*F, o = -34 at t = 44, then
o -= trunc(o/4) while t-44 < 10, else o += 1, clamp <= 0. Not selecting: alpha F, o keeps its value.
F (confirm flash) = 1, or while 50 < b (k = 90-b < 40): k < 20 ? 1 - k/20 : (k-20)/20.
MEASURED: given name darkens from t = 26 to 44, family from 44 to 66 (video).

### 3d. Red block, line and ring (CODE `FUN_00232560`, layer 2, prio 5, alpha 0.3)

Colour: P1 red (R=1,G=0,B=0), P2 blue (B=1). Position = (Bx + x*s, By + y*s), scale (sx*s, sy*s):

| item | frame | x,y | scale (selecting) | decided |
|---|---|---|---|---|
| block 1 | f29 (8x8 square) | -48, 0 | sx = sy = clamp((t-10)/16)*9 | 9 |
| block 2 (only if scale > 0) | f29 | -6, 46 | clamp((t-26)/18)*7.5 | 7.5 |
| line | f28 ([-4,0,4,8]) | -48+98 = 50, 20 | sx = clamp(t/44)*16, sy = 2 | 16, 2 |
| ring (t < 26 only) | f30 | -48, 0 | (1 - clamp(t/26))*1.5 + 1, white | - |

Single player: block 1 = (300,188)-(372,260), block 2 centred (378,270) 60x60 (MEASURED match).
These do not use F.

### 3e. Confirm flare and circles

Flare (CODE `FUN_00232560` kind 3): while 50 < b: layer 5 f0 (`sel_hikari`, two mirrored halves
224x64), blend mode 2 (GUESS: additive), white, alpha 0.3, prio 5, pos = (Bx + (-48 + 185.6*k/40 - 16)*s,
By + 35*s), scale e*s where e = k/7 (k < 7), 1 (k <= 33), (40-k)/7. The flare sweeps right along
the name line in 40 f.

Circles (CODE `FUN_00126888`, `FUN_00125bb8`, library `FUN_00232920`): layer 8 f0 (`sel_circle`,
208x248), bilinear, prio 7, white, scale (r,r):
- Selecting, ring A: e = t-14 in 0..60, alpha 1 - e/60, r: e = 0 -> 0.5, e < 18: r += (2-r)/16, else
  r += 0.01, max 2; centre (256,194) single, split P1 (124,175), P2 (420,175) (P2 x = 544 - x).
- Selecting, ring B: e = t-4 in 0..60, alpha 1 - e/60, r: e = 0 -> 0.2, e < 18: r += (0.8-r)/20, else
  +0.01, max 0.8; centre (345,97) single, split (185,106) / (359,106).
- Decided: three rings with e = 89-b, 81-b, 73-b (each 0..40): alpha 0.7 while e < 20, then
  1 - e/40; r: e <= 0 -> 0.3, e < 20: r += (2-r)*0.0625, else +0.01, max 2 (2 at e = 40); centre as ring A.

### 3f. Profile, VS, lattice (CODE)

- Profile (`FUN_00127b08`, single player only, not DUR): layer 3 frame char (frames 0..12 in char
  id order; dst right-anchored [-w,0,0,224]), prio 3, alpha clamp((t-10)/40). Drawn twice: shadow
  colour black at pos (138,18), then white at pos (139,19). Text right edge x = 139, top y = 19.
- Lattice "kousi" (`FUN_00232a30`): layer 0 f16 at pos (256 + dx, 224), dx = 0 single / -80 split,
  alpha 0.5, prio 4, every frame (character and stage select). It is the striped panel behind the
  profile column.
- VS (`FUN_00232b08`): split layout only, layer 0 f15 at pos (254,224) -> (249,141)-(305,221), prio 4.

---------------------------------------------------------------------------------------------------

## 4. Background

### 4a. Sky (CODE `FUN_00257290` / `FUN_00256c58` / thread `FUN_00256ff0`)

- Source is `VF4FILES/SEL_SKY.VQM` (614400 bytes), NOT `MOV_SEL.BIN` (that one is a Dreamcast leftover
  with the `sel_mov_l/r` sprite names; no PS2 code references it, GUESS by absence).
- Player parameters: 60 frames (0x3c), 256x128, decoder format 2, looping (flag 4).
  614400 / 60 = 10240 bytes per frame = 2048-byte codebook (256 entries of 2x2 16-bit texels) +
  8192 index bytes for 128x64 blocks (GUESS on the exact layout; the converter currently mis-decodes
  it as a 640x480 16-bit image `vf4_out/images/vf4files/sel_sky.png`).
- Playback: decode one frame, wait 1 vblank, wait 1 vblank -> 30 fps, 2.0 s loop (CODE).
  MEASURED: the sky changes every second video frame.
- Draw: DSP priority-0 callback, 8 strips of 16 rows, scale 2: rectangle (0,0)-(512,256), no scroll,
  colour 0x80808080, GS ALPHA A=Cs B=0 C=FIX D=0 with FIX = 0x82, i.e. opaque copy brightened by
  130/128 (CODE). Not dimmed.
- Below y = 256 the screen is plain white (255,255,255) (MEASURED: pixel rows 255 -> 256 go from the
  sky's (252,252,252) to (255,255,255) across the whole width). Where the base frame does not cover
  it, use white.
- The sky starts after the selector is loaded (MEASURED: it pops in about 14 f after the frame
  becomes visible) and is stopped on entering stage select.

### 4b. Frame (CODE `FUN_00231618`)

- Layer 0 f0 (character) or layer 1 f0 (stage, `FUN_00232030(1)`) at the centre position, prio 8.
- Layer 0 f17 (`sel_waku_base_en2`, the glass lens over the timer, (24,265)-(72,321)) at prio 10,
  above the timer digits.
- Logo f19 prio 8 (hidden in stage select / when the Dural icon is shown).
- No mirroring of the frame for 2P or split; only portraits (sx < 0) and circle x (544 - x) mirror.

### 4c. Draw order (priority, CODE)

0 sky | 1 stage previews then portraits | 3 profile | 4 lattice, VS | 5 red blocks, line, ring,
flare, names | 6 stage label | 7 circles, stage flare | 8 frame, highlight faces / stage thumbs,
logo | 9 timer digits | 10 timer lens | 11 cursor ring | 12 cursor tag | then the footer bar and text,
then the screen fade quad.

---------------------------------------------------------------------------------------------------

## 5. Timer (CODE `FUN_00232bc8`, `FUN_0010da00`)

- Start 5940 frames (99.0 s) in both selects; -1 per frame; value read truncated to int.
- Digits: layer 6, prio 9, y = 280 (sprite top; digits are 16x24). tens = v/600 (mod 10),
  units = (v/60) mod 10. If v >= 600: tens at x = 34, units at x = 50; else only units at x = 44.
  v >= 6000: frame 10 (infinity, 32 px) at x = 36, no units (not used by the selector).
  So "99" shows for one frame only, then 98 for 60 frames, etc.
- Hidden in the decide states (7 and 10).
- At 0: every still-selecting human auto-confirms the hovered character; in stage select the hovered
  stage is taken. MEASURED: timer reads 99 at screen appearance and counts 1/s.

---------------------------------------------------------------------------------------------------

## 6. Stage select

### 6a. Grid (CODE table 0x317f00, 24-byte entries, 11 columns; stage id = byte 1)

| row \ col | 0 | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|---|
| 0 | Palace (7, new) | Arena (22, are) | Cave (20, cav) | City (1, nyc) | Castle (2, cas) | Island (5, umi) | Shrine (21, noh) |
| 1 | Harbor (19, hbr) | Aquarium (3, sui) | Temple (4, yam) | Gymnasium (16, djo) | Colosseum (0, rom) | Great Wall (23, ban) | Garden (17, gdn) |

(id, preview file `sel/_sel_st_bak_<code>`). Entries 7-10, 18-36 disabled. Same cell boxes and cursor
geometry as the character grid (top-left (41+65c, 323+47r); cursor target (92+65c, 367.5+48r)).
Random stage (`FUN_00129db8`) picks among entries with flag bit 1 (all 14).

### 6b. Highlight thumbnail: layer 1 frame id+1 at its cell (table 0x452cf8 maps id -> cell), prio 8,
shown for the hovered entry; after decide it blinks with `frameCounter & 4` like the faces.

### 6c. Preview (CODE `FUN_00129b18`, `FUN_001296d8`, draw `FUN_00230eb0` type 1)

- Preview image `_sel_st_bak_<code>.png` (512x256) drawn 1:1 at (0,0)-(512,256), prio 1, before
  the portraits, colour 0x808080, alpha a.
- Counter p (`DAT_0031b538`) = 0 on each move, +1 per frame up to 120. p < 3: old preview alpha 1;
  3 <= p < 20: new at p/20 drawn first, then old at 1 - p/20 on top; p >= 20: new at 1.
  The old one is unloaded at p = 33.
- Decided (k = 90 - timer): alpha = k < 10 ? (10-k)/10 : 1 - (90-k)/80 (dip and slow return), plus a
  flare for k < 40: layer 5 f0, blend 2, prio 7, pos ((236 + 4.9k)*0.8, 162), scale = envelope
  (k < 10: k/10, k < 30: 1, else (40-k)/10).
- Both chosen fighters' portraits, names and effects (sections 3b-3e) keep drawing over the preview
  (except mode 5), with the chooser's cursor on the grid.

### 6d. Stage label (CODE `FUN_00232de0`, layer 7, prio 6, only for enabled entries)

Draw order: f24 haze at pos (256,256) scale 1.5 bilinear; label frame = stage id at the centre, colour
black; f25 at (256,256) scale 1.5. (The label frames hold name, size and wall type text.)

---------------------------------------------------------------------------------------------------

## 7. Fades and LOADING

### 7a. Fade module (CODE `FUN_00258838`)

Full-screen quad (0,0)-(512,480), colour (240,240,240), alpha = level*128 where level moves linearly
toward its target over n frames (level += (target-level)/n, n -= 1).
- Fade-in on CHARA_INIT and STAGE_INIT: from the current level to 0 over 24 f (`FUN_00258a38(0x18)`).
- Fade-out on decide: to 1.0 over 30 f (`FUN_00258a90`), colour 240 (MEASURED: grey 240, 30 f).

### 7b. LOADING crossword (CODE `FUN_00258ef8` / `FUN_00258d58`)

Texture `_gam_nowloading.pti` (`vf4_out/images/vf4files/_gam_nowloading.png`, 256x128, letters
N/O/W vertical crossing L-O-A-D-I-N-G) drawn at (328,344)-(584,472) over a (240,240,240) background,
alpha ramps 4/128 per frame (0 -> 1 in 32 f), then stays. No other animation. MEASURED: visible
box (330..496, 350..433) on grey 240, before the selector (the selector loads under it) and after
the decide fade. There is no VS screen.

### 7c. Entering: main menu ARCADE -> white fade -> LOADING (selector data) -> frame fades in
(24 f) -> sky appears -> BGM. MEASURED at 59.94 fps: frame visible at 3.18 s, sky +14 f.

---------------------------------------------------------------------------------------------------

## 8. Sound

- SE (CODE `FUN_0016e750` table 0x5069c0, 16-byte records; `FUN_00171bc8(bank, seq)`):
  0x353 cursor move (both grids) -> bank 0 seq 0; 0x352 decide (character and stage) -> bank 0 seq 1.
  Bank 0 is the resident system bank (GUESS: `se_system`, i.e. `vf4_out/sfx/vf4files/sound/se_system/000.ogg`
  (move) and `001.ogg` (decide); the converted numbering may not equal the sequence number, verify by ear).
  Player-specific move SE table 0x4c4478 holds 0x353 for both players.
- BGM: `adx/selector1.adx` (`vf4_out/audio/vf4strms/adx/selector1.ogg`) in ARCADE (MEASURED: audio
  envelope correlation 0.77 vs 0.61 for selector2, 0.42 for sysselect), starting ~0.25 s after the
  frame becomes visible. `selector2` (ADX table index 91; selector1 = 90) is presumably used by
  another mode (GUESS). The request goes through `FUN_00107268(0x14, 0x0c)` at CHARA_INIT (GUESS).
- Voices / announcer: none found in the selector code paths; nothing audible beyond BGM and SE in the
  video (GUESS).

---------------------------------------------------------------------------------------------------

## 9. Footer text (CODE `FUN_00231b78`, drawn after the DSP list, every frame in both grids)

- Bar: black, alpha 0x40 (25 %) rectangle (127,420)-(384,438); left gradient x 127 -> 95 and right
  gradient x 385 -> 417 (alpha 0x40 -> 0), y 421..439 (two gouraud strips, prim 0x4c).
- Text "SELECT BUTTON : MENU" at (129,424), lc font 1, size 1, colour (0x80,0x80,0x80,0x80) = white,
  opaque. MEASURED: text spans x 130..382, y 424..436.

---------------------------------------------------------------------------------------------------

## 10. Not determined

- `SEL_SKY.VQM` exact pixel format and decoding (layout guessed above); use MOV_SEL frames only as
  a stand-in.
- Meaning of DSP blend mode 2 (`+0x4c`) used by the flares (additive assumed).
- Which converted file is SE bank 0 seq 0/1, and when `selector2` plays.
- Mode numbers other than ARCADE = 1, VS = 2; join-in / challenger handling during select; the
  network/AI tag variants (cursor f3/f4).
- Exact button for the alternate costume (input bit 0x2000).

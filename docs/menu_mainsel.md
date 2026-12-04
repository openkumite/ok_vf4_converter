# VF4 (PS2, SLUS_203.23) main menu "MAINSEL": recreation spec

Sources: `lc_mainsel.c` (functions 0x233288..0x23b030), DSP runtime 0x25fd00..0x263148, text system 0x1d6xxx,
item data at VA 0x5559a8, layout `vf4_out/screens/vf4files/dsp_mainsel/layout.json`, reference video
`rec3.mp4` / `nav.mp4` (59.94 fps). Tags: **CODE** = from code or ELF data, **MEASURED** = from frames,
**GUESS** = inferred. All timings are in 60 Hz frames; the menu updates once per frame (FUN_00238fd0 from
the UI tick FUN_0022d760).

Coordinates: unless said otherwise, "screen" = 0..512 x 0..448 pixels, and "centre-relative" = the
layout's `dst` space (screen centre 256,224 = 0,0).

---------------------------------------------------------------------------------------------------

## 0. DSP sprite runtime (applies to everything below)

| Object field | Meaning (CODE) |
|---|---|
| +0x24, +0x28 | x, y in screen pixels. Default 256, 224. Every sprite of the bound frame is drawn at `dst * scale (rotated) + (x, y)`; corners rounded to nearest pixel |
| +0x2c | alpha 0..1 |
| +0x30 / +0x34 / +0x38 | **B / G / R** multipliers (note order). 1.0 = GS 0x80 = texture unchanged |
| +0x3c | rotation (radians, about object origin) |
| +0x40 / +0x44 | scale X / Y (about object origin) |
| flag "visible" | FUN_00261b48 |
| flag "filter" | FUN_00261b98(obj,1) = bilinear; default nearest |
| mask mode | FUN_00261bf0: 0 normal, 5 = mask writer (writes source alpha to framebuffer alpha only), 6 = clipped (drawn only where framebuffer alpha bit7 == 0) |
| trail | FUN_00261bf8 on / FUN_00261cb8 off: motion trail = object drawn at alpha 1.0 plus 42 ghosts interpolated over the last 8 positions (6 sub-steps per segment), ghost k alpha = 1/(k+4) |

- Vertex colour = round(channel*128) each, alpha round(a*128). Blend for all mainsel sprites: normal
  `(Cs-Cd)*As + Cd` (GS ALPHA 0x44); they never write framebuffer alpha (TEST 0x3001). CODE.
- Draw order: buckets 0..15; a bucket's callback runs before its sprites; within a bucket, insertion
  order (first inserted = back). CODE.

### Bucket plan for this screen (CODE)

| Bucket | Callback (before sprites) | Contents |
|---|---|---|
| 0 | wallpaper mesh, then 4 white rects (sec. 2) | side frame layer 4 f28 (alpha 0.8); then every node's title shadow + title (layer 3) |
| 1, 2, 3 | clear framebuffer alpha to 0 (full screen) | mask layer 5 f2 (mode 5) first; then depth-2 nodes: plate (b1), art strip (b2), plate glow + label glow + label (b3), all mode 6 |
| 4, 5, 6 | same clear | mask layer 5 f0 (mode 5); then depth-1 nodes: plate (b4), art strip (b5), glow + label glow + label (b6), mode 6 |
| 7 | - | depth-0 (top-level) nodes: plate, art strip, plate glow, label glow, label, mode 0 |
| 8 | overlays incl. the description text (sec. 5) | dial (layer 4 f14), left frames f16 and f15, LED arrows f17..f20, triangles f30/f31, LCD shutter f21..f27 |
| 9 | set framebuffer alpha to 0x80 full screen | mask layer 5 f1 `msk_den` (mode 5; transparent inside the LCD window) then LCD glyph objects (layer 0 frames 0..15, 26, 31 in mode 6 = clipped to the LCD window; frames 27..30 mode 0) |
| 10 | drawn separately after the rest | clock digits (layer 0 f16..f25) |

Masks mean: child plates are hidden wherever a parent-level plate silhouette is (they appear to slide
out from behind the translucent parent plates). Depth-2 items are also hidden under depth-1 plates.

---------------------------------------------------------------------------------------------------

## 1. State machines

### 1a. Scene task "MAINSEL" (table at VA 0x4c3170; state byte 0x315c54), CODE

| # | Name | Handler | Work |
|---|---|---|---|
| 0 | MAINSEL_MASK_INIT | 0x115e38 | SE 0x806 (`se_ps2_common/006.ogg`), camera reset -> 1 |
| 1 | MAINSEL_MASK | 0x115e68 | fade to RGB(240,240,240) over 30 frames; then show the "NOW LOADING" mask screen (light grey + cross-shaped LOADING icon bottom right) until its texture is loaded -> 3 |
| 2 | MAINSEL_INIT | 0x116030 | (return path) same fade via FUN_002590c0, then as INIT2 |
| 3 | MAINSEL_INIT2 | 0x115f70 | free previous UI, load SE pack 0x48 (`se_ps2_unq_selector`) into slot 9, start loading wallpaper (sec. 2), init ripple mesh, load font; reset "last mode" (DAT_006cd2ac = 0xff => intro animation will play) -> 4 |
| 4 | MAINSEL_INIT_WAIT | 0x116118 | load `dsp_mainsel.dsx`; when DSX + wallpaper are loaded build all objects (FUN_00236288); wait for the dummy text window; free mask screen, **fade in over 24 frames**, preload "now loading" for mode 0x40 -> 5 |
| 5 | MAINSEL_DISP | 0x116210 (empty) | the menu runs in FUN_00238fd0 every frame |

MEASURED (rec3.mp4): fade-out frames 399..428 (30 f, linear), mask screen held ~44 f (load time), fade-in
472..497 (~24 f). BGM `adx/sysselect.adx` (ADX table index 0x17, `vf4_out/audio/vf4strms/adx/sysselect.ogg`)
is started at build time (FUN_00171bc8(0x7ffe,0x17)), SE 0x904 (bank 9 seq 4 = `se_ps2_unq_selector/002.ogg`
left + `003.ogg` right) plays at build. CODE.

### 1b. Menu state `*DAT_006cd2a0` (FUN_00238a00), CODE

| State | Meaning |
|---|---|
| 0 | idle / navigating |
| 1 | back pressed on top level: all nodes -> hide (sec. 3e), LCD shutter close -> 2 |
| 2 | fade out (same white fade, 30 f) then exit callback -> title screen (stops BGM) |
| 3 | mode confirmed: hide all nodes, LCD shutter close, ripple impulse amp 20 at grid (23,20) -> 4 |
| 4 | counter++ each frame; second impulse at counter 10; selected art strip blinks (alpha 0 when counter&2); titles grow (sec. 5). Leaves at counter >= 21 if item+0x34 (`fast`) = 1, else at counter >= 101 -> 5 |
| 5,6,7 | run the chosen mode's init/run/exit callbacks (sub-screens). Afterwards either leave MAINSEL (next game mode set; fade colour (192,192,192)) or "RESTORE" (states 8..11: reload SE pack, font, text) |
| 11 -> 0 | restore: re-show the top level and the path to the last item (FUN_00239a70: next state 8, stagger 3 f per item), LCD shutter open, no intro |

`fast` (item+0x34) = 1 for ARCADE, VS, KUMITE, TRAINING>FREE. CODE.

### 1c. Intro animation (only when coming from the title: LCD mode = -1), CODE

All three intro objects use the motion trail while animating.
1. Dial (layer 4 f14, object at screen (52,65), i.e. dst offset (-204,-159)): starts scale 0, rotation
   pi/2. Frame 1 scale jumps to 1.0; rotation -= 0.2 rad/frame until <= 0 (8 frames). On reaching 0:
   ripple impulse amp 20 at screen (52,65).
2. When rotation < 0.3: left frame f16 (object y starts at -224, i.e. 448 px above) drops +32 px/frame
   to y=224, bounces up 8 px/frame to 200, back down 8 px/frame to 224.
3. Left frame f15 does the same, starting 8 frames later (countdown 13 -> 5).
4. While the intro runs a ripple impulse amp 20 is added every frame at screen (32, f16.y + 200)
   (the splash follows the falling frame).
5. When all done: trails off, LCD mode 0 (closed), top-level items get next state 1 (slide in) with
   delays 1,3,5,...,15 (2-frame stagger, top to bottom).

Without the intro (return from a mode) the dial/frames are in place and the LCD shutter opens at once.

### 1d. Per-node state (byte node+0x80), CODE

A node has a pending `next` state and a `delay`; each frame `delay--`, at 0 `state = next` (except: a
pending 8/9 is ignored while state is 9/10/11). Target x offset per state (FUN_00233d98):
0 for 1,2,8,9,11; -320 for 7; +24 for 10 (others keep).

Movement of x offset `cur` toward `target` each frame (FUN_00233df0):
- cur < target: if target > 0: cur += 24 (clamped); else cur += (target-cur)*0.28, snap when within 0.5.
- cur > target: state 11: cur += (target-cur)*0.15 (snap within 0.5); otherwise cur -= 32 (clamped).

| State | Behaviour |
|---|---|
| 7 | hidden: slides left 32 px/frame to -320; when there, all 5 sprites invisible. Starting state of every node. Art strip trail on while sliding out and alpha > 0.1 |
| 0 | parked off-screen (intro, before slide-in) |
| 1 | slide in (ease 0.28). While cur > -96: ripple amp 20 each frame at T[art] + (cur+8, 0). On arrival -> 2; the last top-level item's arrival sends all top-level items `next=3` with delays 1,3,5,... |
| 3 | art strip "flash" (alpha set 1.0, then 0.7 cap and fades, sec. 3c) -> 4; the last one sends `next=5` bottom-up with delays 1,2,3,... |
| 5 | flash again -> 6; when it is ARCADE (first item): current = ARCADE, all top-level `next=8` (delay 1), SE 0x802, LCD shutter opens (mode 1) |
| 8 | shown, not selected (ease 0.28 to 0, ripple trail like state 1) -> 9 on arrival |
| 10 | selected: jumps to +24 in 1 frame (trail on); next frame -> 11 with ripple amp 20 at T[art]+(8,0) |
| 11 | selected and settled: eases back to 0 by factor 0.15/frame; counter `sel` (node+0x99) += 1 per frame (cap 127); ripple amp 1.0 at T[art] whenever global frame % 30 == 0 |

When a node becomes current while in state 8/9 it is switched to 10. MEASURED (nav.mp4): the new
selection pops right and glides back over ~10 frames, the plate flashes white (sec. 3b).

---------------------------------------------------------------------------------------------------

## 2. Wallpaper (bucket 0 callback), CODE unless noted

- Texture: index from save data (DAT_0056fad0 byte 1), clamped 0..38, table at VA 0x453e88:
  0 `_mm_wk_bak` (default), 1..9 `_mm_kabe_0`..`_8`, 10..38 aki, aki2, aki3, aoi, aoi2, dur, dur2, jac,
  jac2, jef, jef2, kag, kag2, lau, lau2, lei, lei2, lio, lio2, pai, pai2, sar, sar2, shu, shu2, van,
  van2, wol, wol2r (`vf4_out/images/vf4files/kabegami/`). FUN_0023a238 cycles it with pad bits 0x08
  (R1, +1) / 0x04 (L1, -1) (caller not in the main menu, GUESS: Options > Game).
- Mesh: 67 x 59 vertices, vertex (i,j) at screen (8i-8, 8j-8) (covers -8..520 x -8..456), never moves.
  58 triangle strips (one per row). Rest UV: u = (x-8)/512, v = y/512 (texture 1:1, shifted 8 px right,
  U clamped, V repeat, nearest filter, rows 448..511 unused). PRIM 0x5c (Gouraud, textured, blended),
  ALPHA 0x44, one constant vertex colour (R,G,B,128); output = texel*colour/128.
- Ripple (water): two height buffers, one full step every 2 frames (30 Hz; the work is split top/bottom
  rows on alternate frames, the drawn field lags one step). Interior i=1..65, j=1..57 (border stays 0):
  `Hnew[i,j] = ((H[i-1,j]+H[i+1,j]+H[i,j-1]+H[i,j+1])*0.5 - Hprev[i,j]) * (11/12)`.
  Heights only offset UVs: `u = (x-8 + 8*(H[i,j]-H[i-1,j]))/512`, `v = (y + 8*(H[i,j]-H[i,j-1]))/512`.
- Impulse(amp, x, y): i = trunc((x+8)/8), j = trunc((y+8)/8); adds amp to the 2x2 vertices
  (i..i+1, j..j+1) if 0 <= i < 68 and 0 <= j < 60. Per-art anchor table T (VA 0x555930), art index 0..14:
  (224,56) (200,104) (176,152) (152,200) (136,248) (120,296) (104,344) (88,392) (272,224) (256,272)
  (240,320) (224,368) (384,248) (368,296) (352,344). Impulse sites: see sec. 1c/1d and state 3.
  MEASURED: distortion visible ~0.5..1 s after a slide.
- Tint: on entry (90,100,110) (R,G,B, PS2 scale 128 = 1.0), alpha 128. Each frame the current node
  (only while in state 11) moves it: `c = trunc(c + (T-c)*t)`, `t = min(sel/60, 1)`; reaches T at
  sel = 60. Target by item byte +2 ("colour group"):

  | group | items | R,G,B (0..128) |
  |---|---|---|
  | 0 | all top-level items | 90, 100, 110 |
  | 1 | Training children | 96, 88, 104 (lavender) |
  | 2 | A.I. System children | 68, 80, 100 (blue) |
  | 3 | Data Files children | 80, 90, 80 (green) |
  | 4 | Options children and grandchildren | 100, 88, 88 (mauve) |

  MEASURED: transitions 13..58 frames; pixel colours match within +-2.
- After the mesh: 4 untextured white rects RGBA (255,255,255, 30/128) normal blend, screen coords:
  (0,0)-(512,144), (0,144)-(496,192), (0,192)-(456,320), (0,320)-(376,448). Then layer 4 f28 (`ita_1..3`,
  the dark arc at right) at alpha 0.8 covers exactly the staircase the rects leave. So
  `P = tex*tint/128`, then `P + (255-P)*30/128` under the rects.

---------------------------------------------------------------------------------------------------

## 3. Plates and items

### 3a. Item table (VA 0x5559a8, 0x40-byte records + name), CODE

Record: +0 enabled, +1 text id (description record & LCD index), +2 colour group, +4 next sibling,
+8 first child, +0xC action id (0xff = has children), +0xD plate frame (layer 4), +0xE art frame
(layers 7 and 6), +0xF label frame (layers 1, 2 and title layer 3), +0x10 announcer ADX index,
+0x14/+0x18 label offset x,y, +0x1C/+0x20 title "header" position (screen) used in sub-modes,
+0x24 art-strip y offset, +0x28/+0x2C title offset from centre, +0x30 child-reveal order, +0x34 fast exit,
+0x38 name.

| Item | depth | id | plate | art | label | grp | label off | title off | header pos | announcer (`audio/vf4strms/adx/`) |
|---|---|---|---|---|---|---|---|---|---|---|
| ARCADE | 0 | 0 | 0 | 0 | 0 | 0 | 0,0 | 132,-132 | 366,36 | 01_arcade |
| VS | 0 | 2 | 1 | 1 | 1 | 0 | 0,0 | 208,-132 | 366,36 | 03_vs |
| KUMITE | 0 | 1 | 2 | 2 | 2 | 0 | 0,0 | 140,-132 | 366,36 | 02_kumitea |
| TRAINING | 0 | - | 3 | 3 | 3 | 0 | 0,0 | 128,-132 | 382,36 | 04_training |
| . COMMAND | 1 | 3 | 8 | 8 | 8 | 1 | 0,0 | 112,-132 | 372,34 | 08_commandtraining |
| . FREE | 1 | 4 | 9 | 9 | 9 | 1 | 0,0 | 128,-132 | 372,34 | 07_freetraining |
| . TRIAL | 1 | 5 | 10 | 10 | 10 | 1 | 0,0 | 128,-132 | 372,34 | 09_trial |
| A.I. SYSTEM | 0 | - | 4 | 4 | 4 | 0 | 0,0 | 120,-132 | 376,36 | 10_aisystem |
| . SPARRING | 1 | 9 | 9 | 9 | 11 | 2 | 0,0 | 120,-132 | 380,34 | 13_sparring |
| . REPLAY | 1 | 10 | 10 | 10 | 12 | 2 | 0,0 | 120,-132 | 380,34 | 14_replay |
| DATA FILES | 0 | - | 5 | 5 | 5 | 0 | 0,0 | 124,-132 | 380,36 | 15_datafiles |
| . PLAYER FILE | 1 | 6 | 9 | 9 | 13 | 3 | 0,0 | 124,-132 | 387,34 | 16_newplayer |
| . A.I. FILE | 1 | 7 | 10 | 10 | 14 | 3 | 0,0 | 124,-132 | 387,34 | 17_newai |
| . EDIT FILE | 1 | 8 | 11 | 11 | 15 | 3 | 0,0 | 124,-132 | 387,34 | 18_editfile |
| REPLAY | 0 | 11 | 6 | 6 | 6 | 0 | 0,0 | 144,-132 | 400,36 | 14_replay |
| OPTIONS | 0 | - | 7 | 7 | 7 | 0 | 0,0 | 132,-132 | 386,36 | 19_options |
| . SETTINGS | 1 | - | 9 | 9 | 16 | 4 | -20,48 | 144,-132 | 404,34 | 65_settings |
| . . GAME | 2 | 12 | 13 | 13 | 20 | 4 | -18,48 | 144,-132 | 404,34 | 20_game |
| . . SOUND | 2 | 13 | 29 | 14 | 22 | 4 | 0,0 | 144,-132 | 404,34 | 21_sounds |
| . SYSTEM FILE | 1 | - | 10 | 10 | 17 | 4 | -18,48 | 144,-132 | 404,34 | 63_systemfile |
| . . SAVE | 2 | 16 | 13 | 13 | 23 | 4 | 0,0 | 144,-132 | 404,34 | 25_save |
| . . LOAD | 2 | 17 | 29 | 14 | 24 | 4 | 0,0 | 144,-132 | 404,34 | 62_load |
| . RESULTS | 1 | 15 | 11 | 11 | 18 | 4 | -12,48 | 144,-132 | 404,34 | 23_results |

Art-strip y offset (+0x24): 1.5 for top-level items with children, 1.0 otherwise. Child reveal order
(+0x30): 1 (bottom-up) only for OPTIONS. Text id (+1) is the row order 0..23 above, except SOUND = 19,
SAVE 21, LOAD 22, RESULTS 23, SYSTEM FILE 20, GAME 17, SETTINGS 16 (ids 18 = CONTROLLER is absent).

Visibility rules (CODE): the USA tree has **no CONTROLLER and no HARD DISK nodes at all** (the strings
exist but no records). VS (id 2) is flagged disabled every frame unless both controller ports report
status 2 or 6 (DAT_0090fac8 / DAT_0090fb74; GUESS: "controller connected"). A disabled item can be
selected but not confirmed. Node flag 4 ("unavailable", skipped by up/down) is never set by this unit.

### 3b. Sprites per node and their positions, CODE

Each node owns: plate (layer 4, plate frame), art strip (layer 7, art frame), plate glow (layer 6,
art frame), label glow (layer 2, label frame), label (layer 1, label frame), title + shadow (layer 3,
label frame). Insert order inside a bucket: plate, art, plate glow, label glow, label.

- art.x = 256 + cur, art.y = 224 + artYoff; plate.x = glow.x = art.x, plate.y = 224.
- label.x = labelglow.x = art.x + labelOff.x; label.y = labelglow.y = art.y + 2 + labelOff.y.
- Layout dst of these frames are centre-relative, so with cur = 0 they sit exactly as in layout.json.

### 3c. Alpha / colour rules (CODE; colours written as (R,G,B))

Art strip (layer 7) alpha `a` (FUN_002340d8), per frame:
- node is current, or in state 3/5: a = 1.0 (but 0 on frames where menu state 4 and counter&2: blink).
- node is an ancestor of current: a -= 0.02, floor 0.3.
- otherwise: a -= 0.03, and capped at 0.7 (so it drops to 0.7 at once, then fades to 0 in ~23 f);
  its title/shadow alpha set 0.
- Art colour: (1,1,1); (0.6,0.6,0.6) if disabled.

Current node, enabled, by `sel` (frames in state 11):

| sel | label (layer 1) | label glow (layer 2) |
|---|---|---|
| 0..15 | (0.4,0.4,0.4) a 1 | (1,1,1) a 0.7 |
| 16..29 | t=(sel-15)/15: R=G=0.4-0.4t, B=0.4+0.4t, a 1 | (1,1,1) a 0.7+0.3t |
| >= 30 | (0,0,0.8) blue, a 1 | (1,1,1) a 1.0 |

Current node, disabled: label (0.4,0.4,0.4) a 1; glow (0.85,0.85,0.85) a 1.

Plate glow (layer 6) of the current node (colour (1,1,1)), alpha by sel: 0 -> 0; 1..2 -> sel/3;
3..5 -> 1.0; 6..22 -> (23-sel)/17; 23..126 -> 0; 127 -> pulse: rises +0.02/f to 0.85, falls -0.01/f to 0,
repeat (rise first). MEASURED: the white plate flash on landing.

Non-current nodes: label (0.4,0.4,0.4) a 1, label glow (1,1,1) a 0.7, plate glow colour (0,0,0).
"Dim" counter `d` (0..64, +1/frame) rises when the node is unrelated to the current one, else falls
by 1. Related = same sibling group as current, current's parent or grandparent, or a child of current.
With d:
- plate glow (black) alpha = 0.3*d/64 (darkens the plate),
- label glow alpha = 0.7*(64-d)/64,
- label alpha = 0.2 + 0.8*(64-d)/64, label colour = 0.4*(64-d)/64 grey (d=64: black, a 0.2).

Plates (layer 4) have no alpha/colour changes: always (1,1,1) a 1.0 (translucency is in the texture).

### 3d. Selection triangles (layer 4 f30, f31), CODE
Shown only for the current node while sel < 30 and its children are still hidden/opening: on frames
where sel bit2 and bit1 are both set (sel = 6,7,14,15,22,23), at (T[art].x + 24, T[art].y - 10);
f30 colour (1,1,1), f31 colour (1,1,0) yellow, both alpha 0.4.

### 3e. Showing / hiding child groups, CODE
- Show children (preview or open): children get `next=8` with delays 1,5,9,... top-down
  (OPTIONS: bottom-up), SE 0x905 (sequence 5 of bank 9 does not exist on disc: silent).
- Hide children: `next=7`, 4-frame stagger, deepest/last first (OPTIONS group: top-down).
- **Auto-preview**: 20 frames after the cursor lands on a node with hidden children, they are shown
  without moving the cursor.

---------------------------------------------------------------------------------------------------

## 4. Labels
Covered in 3c. Label glow layer 2 is the white halo drawn under the label; the selected label is the
blue-tinted (B 0.8) black text over the art strip at full glow. Sub-level labels use label offsets
from the table.

---------------------------------------------------------------------------------------------------

## 5. Titles and descriptions

### Titles (layer 3, frame = label frame), CODE
- Title at (256+titleOff.x, 224+titleOff.y) (e.g. ARCADE (388,92)), colour (1,1,1), max alpha 0.8,
  bilinear. Shadow: same frame at (+12,+8), colour 0, alpha = title alpha*0.125. Bucket 0.
- Visible: the current node's title and its top-level ancestor's title (child title frames 8..27 are
  the small sub-titles drawn under the parent title, dst y +28..+52). All others hidden.
- Menu state 0: alpha += 0.05/f up to 0.8 (16 f), scale 1. Menu state 2 (exit): alpha -= 0.05.
  State 4 (confirmed): scale += (7-scale)*0.1, alpha -= 0.04, colour -> 1. Return from a mode with
  fast = 0: title moves to the header position (sec. 3a), scale from 5.0 down by 0.4/f (while
  alpha < 0.4) or 0.15/f, min 1; alpha += 0.04 up to 0.8.

### Description text (text-window system, drawn in bucket 8), CODE + MEASURED
- Record per text id (lang table VA 0x5558c0): box x 190, y 104 (children 138), w 288, h 124.
  Origin (x+16, y+16) = (206,120) / (206,154); `<ALN_R>` right-aligns each line to x = 494; `<BR>`
  next line. Line pitch MEASURED 24 px.
- Font: game Latin font, white with black outline, proportional (~7.5 px average advance, MEASURED).
  Exact US font file not pinned (GUESS: `vf4_out/fonts/` 22-px font).
- Typing: 1 character per frame (spaces count, tags do not), characters appear at their final
  right-aligned positions. Newest char alpha 0.25, then 0.5, 0.75, 1.0 for older ones. No typing SE.
- Change: when the settled current node's text id differs, the old text vanishes instantly and the
  new one starts ~4 frames later (MEASURED). The text id is taken whenever the text system is idle.

---------------------------------------------------------------------------------------------------

## 6. LCD dial

Dial body: layer 4 f14 at object (52,65). Shutter: layer 4 f21..f27 (f21 = closed cover with the
VF4 logo, f27 = open black dot-matrix screen). LED arrows: layer 4 f17 (up), f19 (down), f20 (left),
f18 (right). Window: layer 5 f1 mask; LCD glyphs are layer 0.

### Shutter (LCD mode DAT_00453e3c), CODE
- mode 1 (open): show f21, f22, ... f27, one per frame (previous hidden); f27 stays; -> mode 2.
- mode 3 (close): f27 down to f21, one per frame, then all hidden -> mode 0 (dial's own cover shows).
- mode 0: all hidden. mode -1: intro.
- LED arrows: only in menu state 0; up if current has a previous sibling, down if a next sibling,
  left if it has a parent, right if it has children. Alpha 1.

### Message timeline (mode 2 only; restarts at step 0 whenever the shutter opens), CODE
Blink: every LCD glyph alpha = 1.0 on odd step-frames, 0.9 on even ones. Scroll: object x starts at
256 and moves -1 px/frame until it reaches the target (then hidden). Glyph y from the layout.

| Step | Shows | Duration |
|---|---|---|
| 0->1 | f6 "Welcome!!" scrolling, target x 0 | 256 f |
| 2 | f7 "Please select a mode" scrolling, target -128 | 384 f |
| 4 | by step frame n: (n & 64) -> f31 slash only; else n < 128 mod 256 -> f0 (slash + button glyphs); else f1 (slash + OK/EXIT). i.e. 64 f each: buttons, slash, OK/EXIT, slash, buttons | 300 f |
| 5 | LCD arrows f2 (up), f4 (down), f5 (left), f3 (right) by the same availability bits as the LEDs | 300 f |
| 6 | clock HH:MM: digits layer 0 f(16+d) at screen x 16, 32, 53, 69, y 54; colon f26 at (46,54) | 180 f, then back to step 2 |

- Clock source: PS2 RTC via sceCdReadClock (BCD hour/minute), no timezone conversion, so it shows the
  RTC time (JST on real hardware). Re-read when entering step 6 and every 60 global frames. Read error
  -> "88:88". The colon is effectively always on (its blink counter compares against a value that is
  never updated). CODE.
- Sleep: a counter resets on any new button press (either pad). At 3600 frames (60 s) without input,
  the LCD shows "z" glyphs f10, f11, f12, none, 64 f each, looping. Any press -> step 2.
  No attract/demo timeout exists in the main menu code. CODE.
- Steps 9/10 ("HURRY UP" f8 + face glyphs f14/f15) exist but are unreachable here.

---------------------------------------------------------------------------------------------------

## 7. Input and sound

Pad word (both pads OR-ed): UP 0x1000, RIGHT 0x2000, DOWN 0x4000, LEFT 0x8000, TRIANGLE 0x10,
CIRCLE 0x20, CROSS 0x40, SQUARE 0x80. "rep" = pressed-with-auto-repeat, "edge" = newly pressed. CODE.

| Input (menu state 0) | Condition | Action | Sound |
|---|---|---|---|
| UP / DOWN (rep), not both | current not hidden, sibling exists and not unavailable | current -> next 8 (deselect), its open children hidden, sibling -> 10 after 1 f | SE 0x802 |
| CIRCLE / CROSS (edge) | current settled (state 11), leaf, enabled (VS needs 2 pads) | confirm: menu state 3 | SE 0x903 |
| RIGHT / CIRCLE / CROSS (rep) | current settled, has children | show children if hidden, select first child (waits for reveal) | SE 0x905 (silent) + 0x802 |
| LEFT / TRIANGLE / SQUARE (rep) | current settled, has parent | hide current's children, parent becomes current (current group stays visible as its preview) | SE 0x802 |
| TRIANGLE / SQUARE (edge) | top level | exit to title (menu state 1) | - |

Announcer: 16 frames after a node becomes current (whatever its state), the voice stream is stopped
and the item's ADX (table above, `vf4_out/audio/vf4strms/adx/<name>.ogg`) plays. Moving away before
16 f cancels it. CODE.

SE mapping (CODE: id = bank<<8 | sequence; set 1):

| SE | Bank / file | Use |
|---|---|---|
| 0x802 | se_ps2_common seq 2 -> `vf4_out/sfx/vf4files/sound/se_ps2_common/002.ogg` (seq vol 95, timbre 90) | cursor move / back / ARCADE auto-select |
| 0x806 | se_ps2_common `006.ogg` | entering MAINSEL (MASK_INIT) |
| 0x800 | se_ps2_common `000.ogg` | played by the text system when a window opens normally (not for the 0x40c description) |
| 0x903 | se_ps2_unq_selector seq 3 -> `000.ogg` (L) + `001.ogg` (R), vol 110 | mode confirmed |
| 0x904 | se_ps2_unq_selector seq 4 -> `002.ogg` (L) + `003.ogg` (R), vol 127/90 | menu built |
| 0x905 | se_ps2_unq_selector seq 5: not present on disc | child group revealed (silent) |

BGM: `sysselect` (sec. 1a), started at build time; stopped on exit to the title.

---------------------------------------------------------------------------------------------------

## 8. Other details for an identical recreation

- Draw everything at 512x448 with nearest sampling except titles (bilinear).
- Side frame f28 (right arc, bucket 0, alpha 0.8) and left frames f16/f15 (bucket 8) are static after the intro.
- Layer 5 masks: f0 = top-level plate silhouettes (except ARCADE), f2 = f0 + depth-1 silhouettes,
  f1 = LCD window. Implement as a stencil: draw the mask's alpha > 0 area as "blocked" before the
  depth-1 / depth-2 / LCD sprites of that bucket.
- Return from a mode skips the intro and the "Welcome" restart only via shutter open (step 0 again).
- Global frame counter (for "% 30" ripple pulses and "% 60" clock reads) runs continuously.

## Not determined
- Exact US description font file and glyph advance table (text system 0x1df998 not decoded).
- Meaning of pad status values 2/6 for the VS check (assumed "controller connected").
- Who calls the wallpaper-cycling routine (L1/R1) and the "unavailable" node flag 4.
- Loading-screen hold time is load-dependent (~44 f measured).

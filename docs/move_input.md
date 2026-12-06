# Move input: from pad to motion (VF4 PS2, SLUS_203.23)

Companion to `ctrl_vm.md`, which specifies the command recognizer VM (CTRL/CTTR bytecode,
input history, backward matching, follow-up scripts). This file covers what that VM needs
around it to produce real moves: where each move table lives, the MOTHEAD `branch_list`
(per-motion cancel records and their data-pool code), cancel windows and input buffering,
how class-coded requests become motions, and CHECKCOMMAND. It also describes the JSON written
by the dumper.

Legend: **[V]** read in decompiled code or verified on data, **[C]** consistent with data,
**[G]** guess. VA = file offset + 0xFF000. F = fighter, C = controller (see `ctrl_vm.md` 2.1).

## 1. Summary for an engine

| question | answer |
|---|---|
| Where is the neutral move table? | Entry 0 of section `F+0x510` of the character's CTRL/CTTR script. One program holds every ground command: standing, crouching (`2P` = "any down" pad op), after walking, back-turned, opponent down, wall, rising (`r` moves). Fighter-state tests in the script pick the variant. Nothing comes from MOTHEAD or CHECKCOMMAND. [V] |
| Strings and cancels | Op 12/1 set a follow-up script (`C+0x70`) when a motion starts. Op 16/17 give the window (for example "starts at `hit_end+0`, accepted until `hit_end+6`"). [V] |
| Motion-specific inputs | MOTHEAD `branch_list`: each record has a frame window on the *current* motion, an input condition, and a short code fragment from the data pool. The fragment uses the CTRL instruction set, runs in list mode, and ends in a request. Used for throw escapes, G-cancels, charge/fast variants, step-cancels and stance follow-ups. [V] |
| What does a request turn into? | `F+0x5c = class<<24 \| byte2<<16 \| id16`. Class 0 is a plain global motion id. Other classes look up the per-character basic motion table (92 u16, section 4) or carry a global id in the low 16 bits. [V for the mechanism and the table, C for the per-index roles] |
| When can a new command fire? | When the fighter is free: `F+0x20 & 1` is cleared at `recovery_end` (`F+0x2ee`), or the motion has header flag bit0 = 0. While busy, only the follow-up script and the MOTHEAD records run. Inputs made while busy stay in the history and are replayed for at most 12 frames back when the fighter becomes free. [V] |
| CPU | Emits pad bits, which go through the same VM (`ctrl_vm.md` 0). MOTHEAD records run for both players. |

## 2. Cancel windows and buffering (motion phase) [V: 0x18ee80, 0x18fc28, 0x1998b0, 0x199e58]

On motion start (0x18ee80): `F+0x2ea = 1`, and `F+0x2e8 = F+0x2ec = F+0x2ee = F+0x2f4 = len`.
Here `len` = motion length, from 0x18ee28. Then setup type 1 overwrites `hit_start` (0x2ea),
`hit_end` (0x2ec) and `recovery_end` (0x2ee). `F+0x20` = header flags with bit 0x4000 cleared.

The per-frame phase byte `F+6` (0x18fc28) works as follows. `F+10` is the current frame.

| phase | until | effect |
|---|---|---|
| 1 startup | `F+10 >= hit_start` | then phase 2 |
| 2 active | `F+10 >= hit_end` | hit flags cleared (`F+0x20 &= ~0x4000`), phase 3 |
| 3 recovery | `F+10 >= recovery_end` (0x2ee; skipped if 0x2ee == -1) | `F+0x20 &= 0xfbfbff7e`: bit0 (busy), bit7, 0x40000 and 0x4000000 are cleared, so the fighter is **free**. Exception: if `recovery_end == F+0x2e8` and a next motion `F+0x2e2` is queued, the fighter stays busy into the chained motion. |

The controller is busy (C flag 8) while `F+0x20 & 1` or `F+0x18 & 0x80`. While busy:
- `C+0x70` (follow-up script) is still evaluated. Its `wait_frame` (op 16) defers the motion
  to the given frame. That is the input buffer for strings: input early, the motion executes at
  `hit_end+k`. `until_frame` (op 17) closes the input window.
- The MOTHEAD records of the current motion (`F+0x384`, `F+0x388`) are evaluated every frame.
- All other inputs only accumulate in the 64-entry history. When free again, 0x199e58
  replays the unprocessed frames, at most 12 back (0x199de0 clamp), oldest first, until one
  produces a request. So a command entered up to 12 frames before recovery ends still comes out.

Motion header flags (`MOTHEAD` +0) used here [V]: bit0 = busy until recovery_end
(attacks); bit 0x40 = op 38 "motion_if_meter" cancels allowed; 0x100000 / 0x200000 select
request class 5 / 6 in the chained-motion path (0x18fc28).

## 3. MOTHEAD branch_list = per-motion cancel records [V: 0x18ee80, 0x199a18, 0x19ded8, 0x19dfa0, 0x199f68]

### 3.1 Wiring
- On motion start: `F+0x384 = header.branch_list`. `F+0x388` = the same list if any record has
  flag bit1, else 0.
- Every frame (0x199a18 step c, before the normal triggers), if `F+0x384 != 0`:
  `run_list(C+0x6c, kind 1)`, then `run_list(F+0x384, kind 0)`. The first record that
  issues a request wins. `listmode` = 3 when kind 1 and `F+0x31a & 0x20`, else 1. In
  listmode 3, op 16 does not wait.
- Replay (0x199f68): when history frames are replayed, `run_list(F+0x388, kind 2)` runs for
  each replayed frame, testing only records with flag bit1. Inputs made *before* the motion
  started can therefore trigger it (throw escapes typed during the throw startup).
- Any CTRL motion request (op 2 and relatives) clears `F+0x384`. Record flag bit0 additionally clears
  `F+0x384` when a G/guard default fires (0x19a458).

### 3.2 Record `S` (16 bytes; the `{cond, mask, value, refs}` of charlogic.md)

| off | type | meaning |
|---|---|---|
| 0 | u8 | flags: bit0 clear-list-on-guard, bit1 also check replayed history (`F+0x388`) |
| 1 | s8 | input condition A, index into table VA 0x5161e8 (below); 0 = none |
| 2 | s8 | input condition B (same table; skipped when the throw-escape buffer `F+0x21c` supplied the input) |
| 3 | s8 | hold condition: index into table VA 0x390c88 (as op 43); 0 = none |
| 4 | u16 | hold threshold (frames) for byte 3 |
| 6 | s16 | `frame_min`: record active while `frame_min <= F+10` |
| 8 | s16 | `frame_max`: and `F+10 <= frame_max` |
| 10 | u16 | unused (0) |
| 12 | ptr | **pc-list**: 0-terminated list of pointers into the data pool |

`branch_list` entries are `{ptr S, u32 0}`. The second word is always 0 in all files.

Input condition table 0x5161e8 (54 entries of `{u16 value, u16 mask, u16 kind}`). It tests the
current frame's `held` (C history +0xc) and `pressed` (+0xa). Kind 0: `!(held & value)`.
Kind 1: `(pressed & mask) == value`. Kind 2: `(held & mask) == value`.

| idx | test |
|---|---|
| 1..9 | kind 0 (not holding): 1 PKG, 2 any of 0x330 (fwd/back/abstract up/down), 3 P, 4 K, 5 G, 6 P+K, 7 P+G, 8 K+G, 9 PKG |
| 10..17 | press button set: P, K, G, P+K, P+G, K+G, P+K+G, 4th (0x8) |
| 18..25 | press direction (mask 0x3c0): 8, 2, 4, 6, 9, 7, 3, 1 |
| 26..31 | press abstract dir (mask 0xf00): 0x800, 0x400, 0x900, 0x500, 0xa00, 0x600 (evade up/down variants) |
| 32..39 | hold button set (same order as 10..17) |
| 40..47 | hold direction (same order as 18..25) |
| 48..53 | hold abstract dir (same order as 26..31) |

Hold table 0x390c88 (`{counter, release-flag mask, dir}`) [V]. idx 1..7 = P, K, G, P+K, P+G, K+G,
P+K+G hold counters (history +0x14..+0x20). idx 8..15 = direction held, with last direction
8, 2, 4, 6, 9, 7, 3, 1. The condition is `(C+0x42 & mask) && thr <= counter && (idx < 8 || C+0x40 == dir)`.

### 3.3 The data pool is CTRL code
The area after the offset table holds setup/timeline records **and** instruction words in the
CTRL/CTTR instruction set (same opcode numbering and sizes, `ctrl_vm.md` 5). The pc-list is
executed in list mode: "advance" means `pc = *(++plist)`. Fragments are shared between records,
which is why ref lists point into the middle of each other. Flow-control ops (10, 11, 19, 21,
24, 41-44, 65) end the run in list mode. Tokens seen: `0x00000210|k<<16, 0x2ea` = op 16
`wait_frame hit_start+k`; `0x2d, n` = op 45 (class 0x12 request); `0x02, req` = motion;
`0x3f` = op 63 (escape counter); `0x01400004` = op 4 (`pad_eq` down-forward).

### 3.4 What the 409 character records and 171 COMMON records do (deduplicated) [V data, C names]

| count | flags / condition / window | fragment | meaning |
|---|---|---|---|
| 189+17+8 | bit1, press P+G (or P+K+G, hold G), window `[-1, ~10]` on `*_YA` (thrown) motions | op63, `pad_eq dir`, `wait_frame hit_start+k`, motion class 0x10 `*_SK_YA` / `*_ESCP` | **throw escape**: victim enters the throw's direction + P+G. op 63 uses the escape counter `F+0x2b5`. |
| 44 | press G, `[-1, ~12]` on kicks | `wait_frame hit_start-k`, op45 `n` | **G-cancel**: request `0x12000000+n`, where n = cancel motion (`VFX_SY_KI_CANCEL`, `VFX_TA_LH_KICK_CANCEL`) |
| 33 | not holding P/K (button released early), `[-1, 30..40]` on charge moves | `wait_frame hit_start-k`, motion `*_FAST` | release a charge early: switch to the uncharged version (Akira `AKI_TA_CHOZAN` 46P+K to `AKI_TA_CHOZAN_FAST`, Lau `LAU_D_HAND`) |
| 24 | bit0, press P+K+G on evade motions | `wait_frame hit_start`, motion | evade-attack follow-up (for example Shun `SHUN_YOKEDA_L` to `SHU_LSTEP_KI01`) |
| rest | press/hold direction or button on stance/special motions | waits/windows and a motion | stance transitions, Shun/Kage/Aoi follow-ups, step-cancels |

## 4. Request classes and the basic motion table [V mechanism; C index roles]

`F+0x5c` (u32) is dispatched by class (high byte) through table VA 0x515d00 (28 entries,
`{start, per_frame}` handlers). Unless noted, the low 16 bits are a global motion id.

| class | meaning | resolution |
|---|---|---|
| 0x00 | plain motion | global id (all attack moves) |
| 0x01 | stand / crouch | basic[0] stand, `sub & 1` basic[1] crouch (`0x01020000` = turn-around variant) |
| 0x02 | move: sub byte = `kind \| dir` | dir 0 F, 1 DF, 2 UF, 3 D, 4 U, 5 B, 6 DB, 7 UB (mirrored by table 0x515ec8 when facing/side flags are set). Kind 0 walk = basic[14+dir]; 0x20 dash (0x20 F = basic[22], 0x25 B = basic[25]); 0x28/0x2d crouch dash F/B = basic[32]/[36]; 0x10 evade (0x13 = 2-tap, 0x14 = 8-tap) = basic[26]/[27] |
| 0x03 | jump | sub: 1 forward, 2 back, 4 high/variant (0x08 attack pending). id = jump attack (global) or 0 = basic[39] (basic[40] if sub & 4) |
| 0x04 | guard | `0x04000000` stand guard basic[4..6], `0x04010000` crouch guard basic[7..9] |
| 0x05 / 0x06 | throw / reaction | global id (attacker `*_NA`), resolved through the chained-motion path |
| 0x0e | grab attempt | id = generic grab (`PG_NG_MIS_00`, common 0xaa). The real throw is in `F+0x218` (op 59) and fires through 0x1451e0 when the grab connects and bit `F+0x214` of the throwable mask is set |
| 0x09 / 0x0b / 0x0f / 0x1b | wake-up, struggle, special states | hard-coded in modes 1/6/7 (`ctrl_vm.md` 3.1) |
| 0x10 | throw escape | global id of the escape motion |
| 0x12 | cancel (op 45) | `0x12000000+n`, n = global id of the cancel motion |
| 0x14 | roll / evade class | sub 1/2/4/8 = basic[77..80] (`KAIHI_*ZENTEN`), or the given id |

**Basic motion table** [V location]: character table VA 0x4c9c30 + id*0xe8, +0x30 = 0-terminated
list of pointers to 92-entry u16 tables, one per command set (`F+0x510`). Akira's is at
0x4ee510. The active one is `F+0x1e4`. Akira's entries give these roles:

| idx | role (Akira motion) |
|---|---|
| 0 / 1 / 2 / 3 | stand `AKIRA_TA_KAMAE_VFX`, crouch `AKI_SY_KAMAE_VFX`, stand to crouch, crouch to stand |
| 4..11 | guard: stand (idle/start/end), crouch (idle/start/end), stand to crouch, crouch to stand |
| 12, 13 | guard turn (stand, crouch) |
| 14..21 | walk F, RF, LF, R, L, B, RB, LB (R = toward camera = D, L = U) |
| 22..25 | dash F, R, L, B |
| 26..31 | evade R/L, failed evade, back evade |
| 32..37 | crouch dashes (`VFX_TA_SY_DASH*`) |
| 38 / 39 / 40 / 41 / 42 | run, jump, small jump, back roll, turn |
| 43..68 | down/wake-up set (`VFX_DT_*`, rising kicks, `VFX_UTU_*`) |
| 69..76 | default throws by side/back (`AKI_ASIBR_VF3_NA`, `AK_BACK_NA`, `AK_YOKO_NAGE_L/R_NA`) |
| 77..80 | `KAIHI_*ZENTEN` (class 0x14) |
| 81..83 | tug-of-war (`TSUNA_*`) |
| 84..91 | rising/down kicks |

Defaults issued outside the VM (0x19a2b8, 0x19a5b8) when no command matched [V]:

| input | request |
|---|---|
| nothing | `0x01000000` stand |
| any down | `0x01010000` crouch |
| direction held | `0x02000000 \| table[0x390b18][dir] \| (down ? 0x80000 : 0)`: walk |
| G held | `0x04000000` stand guard, or `0x04010000` with down (crouch guard) |

### Evolution input tables (SLUS-20616)

Pack format 6 adds `assets/gameplay/input.json`, emitted by
`fightdata::parse_input_evo` during gameplay assembly. It contains the 54
`conditions` triples at VA `0x548960` and 16 `holds` triples at `0x3e86b0`,
with format tag `vf4evo_input` and source addresses. The reader is
`rct_select_mhsub` at `0x1ee840`; its hold comparison starts at `0x1eeba0`.
Thresholds are inclusive and are the low 16 bits of a branch record's `mask`.

These tables were compared with live PCSX2 2.8.2 memory on 2026-12-05.
Aoi's `AOI_TENCHI_KAMAE`, while holding G+P+K, branches to
`AOI_TENCHI_HAIMEN_L` on up, `AOI_TENCHI_HAIMEN_R` on down, and
`AOI_TENCHI_KAMAE_EN` on release, starting the new animation at frame 1.
This validates those transitions, not the complete branch-list interpreter
or throw-escape buffering.

Evolution's button counters count subsets independently: holding G+P+K
increments P, K, G, PK, PG, KG and PKG counters together. Sampling at
`0x1f57d0..0x1f5a6c` retains a counter on the first release frame, clears
it on the following frame, and restarts at 1 when pressed again after a
one-frame gap. Live checks at context `0x732500`, counters `+0x30..0x3e`
and events `+0x42`, confirmed held events `0x5554`, release `0xaaa8`,
then zero for a G+P+K sequence.

## 5. Notation details the engine needs [V]
- F/B selectors follow `F+0x18 bit5` (body facing), not the opponent. In back-turned scripts
  (`F+0x1ec bit0`), script "6" is away from the opponent. The dumper flips these to
  opponent-relative notation (training list "Opponent behind 4K" = script `6K`).
- "Fresh" vs "held" direction: `tap_eq` (op 8) needs the direction newly pressed inside the
  window, and `pad_eq` (op 4) only needs it held. The elbow `6P` (Akira `AKI_TA_HIJI_VFX`,
  op 8 within 6 frames) is tested before the held-forward jab `AKI_PU_02_VFX`. A browser pad
  must send `6` and `P` within 6 frames for the elbow.
- Simultaneous buttons: a press is held back 1 frame and OR-ed with the next frame
  (0x199758). So `P+K` = P and K pressed on the same or adjacent frames.
- State bits used by the scripts [C]: `F+0x18` bit4 = crouching, bit26 = rising from crouch
  (`r` moves), bit11 = tug state. `F+0x1ec` bit0 = back turned to the opponent, bit1 =
  opponent back turned (back throws), bit3 = opponent down. `F+0x1f0` = wall/env bits used by
  op 59. Ops 66/67 test bit4 in the history snapshot ("was crouching within the window").

## 6. CHECKCOMMAND_<CHR>.BIN [V mechanism, G semantics]
This is not used for move execution. It is the Command Training checker. 0x1c7470 loads
`training/checkcommand_<chr>.bin` (13 characters, `{u32 id, u32 off}` table, id = command-list id
0x20+index). 0x1c76b0 runs the body for the current training command on its own VM: the opcode is
the first byte (< 0x4d), handlers at VA 0x39fe98, and results are NEXT/FAULT/SUCCESS/SHIFT/WAIT.
It is called from the CTRL path (0x199a18, 0x19a0d8) in training mode. It compares the command
tags written by CTTR ops 72-74 (`0x5ac998[player]`, read by 0x19e740) and the fighter state
against the expected sequence. Its tokens look like the data pool, but it is a separate
instruction set (for example `0x15 n 0` [G] = "expect command tag group n"). Not needed for an engine.

## 7. CTRL vs CTTR [V differences, G which is used when]
Both files hold the same programs. CTTR adds the command-list tags (ops 72-74), which link a
transition to `command_lists.json`. The only file names in the ELF are `cttr_*.bin`
(table VA 0x39dd38). `ctrl_vm.md` argues that CTRL is loaded for normal play by file id. Motion
ids differ in places. For example, Akira jump+P in CTRL requests common `JU_PU_SYO_AKI` (83), and
in CTTR it requests `JU_KI_SYO_S` (82). The dumper emits both files; use CTRL for versus play.

## 8. Dumper

`dump_moveinput.py` (with `cttr.py` next to it; a one-off script, not in this repository). Run: `python3 -I dump_moveinput.py [FS_DIR] [GAMEPLAY_DIR] [OUT_DIR]`.
It reads the extracted disc files, `SLUS_203.23` and `vf4_out/gameplay/moves_*.json` and
`command_lists.json`. Output goes to `out/`:

| file | content |
|---|---|
| `moveinput_<chr>.json` | CTTR-based (tagged), one per character |
| `moveinput_ctrl_<chr>.json` | same from CTRL |
| `moveinput_all.json` | all characters |
| `moveinput_common_branches.json` | COMMON motion records |

Per character:
```
{character, char_id, script, mothead,
 basic_motions: [[{index, role, motion_id, motion}] per command set],
 sections: [{section, entries, continuation_tables}],
 transitions: [{
   section, table, table_role ("entry0".."entry5" | "continuation@<pc>"),
   from ("free (...)" | "after <motion>"), priority (order to try within the table),
   trigger ("press P+K" | "release K" | "direction only" | "air(asc) press K" ...),
   input (VF notation, e.g. "46P+K", "r26P", "66"), pattern (chronological pad steps),
   conditions [...], window ["starts at frame >= hit_end+0", "input only until frame <= hit_end+6"],
   actions [{next_table: pc}], command_tag, command_list {command, name},
   request, type, class, motion_id, motion, basic_index?, req_flags?, op, pc}],
 motion_branches: [{from_motion, from_id, window [min,max], flags, replay_buffered_input,
   input_conditions [...], pattern, start [...], fragment [disassembly], request, class, motion}],
 notation_check: {neutral_tagged, match, fallback_rows, mismatches}}
```
To use it with a CTRL VM: `section` + `pc` point at the instruction that issues the request, and
`table` is the script start (entry or follow-up). To use it without a VM: for a free fighter,
try the `entry0` transitions of the active section in `priority` order. Match the trigger
buttons, the `pattern` (oldest step first, each `within N` = frames allowed back) and the
`conditions`. The first match gives the request. Then switch to the `continuation@` table named
in `actions` while the motion runs, and run that motion's `motion_branches` every frame inside
`window`.

### Results (CTTR; deduplicated paths)

`match` counts transitions whose derived notation equals the training-list command, after
normalising prefixes such as "Opponent behind". `fallback` counts lower-priority rows that the
list tags with the same move, such as `P+K` falling back to `P`. The remainder are mostly
descriptive list entries ("High P reversal", "From Defensive m9P while holding G") or rising
variants.

| char | transitions | MOTHEAD records | tags used / list size | notation match+fallback / tagged |
|---|---|---|---|---|
| Akira | 196 | 25 | 53/78 | 36+16/86 |
| Sarah | 269 | 13 | 82/110 | 33+15/106 |
| Lau | 185 | 14 | 57/85 | 30+12/48 |
| Shun | 266 | 30 | 101/141 | 33+9/86 |
| Jeffry | 210 | 34 | 64/107 | 37+14/62 |
| Pai | 259 | 22 | 78/123 | 32+14/86 |
| Jacky | 238 | 24 | 93/123 | 34+12/60 |
| Kage | 258 | 28 | 80/118 | 37+8/83 |
| Lion | 210 | 32 | 65/94 | 39+13/62 |
| Wolf | 208 | 40 | 62/103 | 33+13/79 |
| Aoi | 243 | 52 | 72/108 | 29+15/92 |
| Lei-Fei | 225 | 20 | 89/113 | 32+10/94 |
| Vanessa | 287 | 57 | 132/178 | 37+3/132 |
| Dural | 141 | 18 | - | - |
| Ayu | 72 | 57 | - | - |

COMMON motion records: 171.

Spot checks [V]:

| list command | script (pc) | pattern | motion | notes |
|---|---|---|---|---|
| Akira 46P+K | entry0 pc 1668 | `tap 6 within 20` after `4`, neutral before | `AKI_TA_CHOZAN` ("Chouzan Housui") | MOTHEAD: releasing P/K within frames up to 30 gives `AKI_TA_CHOZAN_FAST` |
| Lau 3K | pc 2348 | `hold 3 within 2` | `LAU_TA_KI_LOW_03` ("Senchutai") | with opponent down (`relpos.bit3`), pc 2312 gives `LAU_DAT_SMISS` |
| Sarah 6P+K | none | - | - | Sarah has no ground 6P+K in VF4 (list: P+K "Hide Side Kick" = `SAR_KI_RE_1`, matched). 6P+K exists only in the air table (entry1, `FL_PU_01`). |

## 9. Open points
- Exact game meaning of `F+0x2f0`, `F+0x12` windows (entry 3), `F+0x298` (entry 2 reversals),
  and classes 0x09/0x0b/0x0f/0x1b. Per-index roles 43..68 of the basic table are [C] from names.
- Which modes load CTRL vs CTTR (section 7).
- Converter notes:
  - `ctrl_op_shape` in `src/charlogic.rs` treats ops 73/74 as 4 bytes; they are 8.
  - In `moves_common.json` the MOTHEAD header of name index i belongs to global id i+1. The COMMON
    offset table starts at id 1 (`0x184b30(id-1)`) while names start at id 0 (NULL), so
    flags, frame_data and branches there are shifted by one entry.

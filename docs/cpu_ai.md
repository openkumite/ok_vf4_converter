# VF4 (PS2 SLUS_203.23) arcade CPU opponent AI: implementable spec

Legend: **[V]** read in decompiled code / dumped from the ELF; **[G]** guess (naming or meaning
inferred). VA = file offset + 0xFF000. "F" = the CPU's own fighter struct (0x7a8 bytes, array at
0x879c10), "O" = its opponent, "C" = the controller struct (ctrl_vm.md). "ctx" = the CPU context
(0x154 bytes, section 2). Offsets hex. Data tables are exported by
`scratchpad/cpuai/dump_cpu_ai.py` to `scratchpad/cpuai/cpu_ai_tables.json` (section 8).

## 0. Correction: two different AI modules

| module | VA | what it is |
|---|---|---|
| **ENEMY task** | 0x1abd50 (init), 0x1abf40 (run), 0x1ac218..0x1b6c00 | **the arcade/versus CPU** described here. Rule-based state machine that replays fixed pad sequences from per-character tables. Writes the pad word C+0x28 [V] |
| libaicore "AI_CORE" | 0x1a2f00..0x1ab818 (source path string `vf4lib/libaicore/src/aic_main.c` at 0x51b450) | the PS2 **AI mode** learning character (memory-card AI data, 0x8c72c bytes, 256 action slots x 0x8b4, strings LEARN/FORGET/THROW+/GUARD+..., "extra learn"). Per-player records 0x3a4 at `*(0x5af008)`, situation mask 0x1a3248. Active only when `0x5aeb38 != 0` [V]. Not needed for arcade play; see section 7 |

ctrl_vm.md's guess that the arcade CPU lives at 0x1a3000..0x1a6000 is wrong: that is libaicore [V].

Task table record (9 words, 0x4c2200 = name "ENEMY", then 2, 0x844fd0, 0, 0, init 0x1abd50,
run 0x1abf40, 0, 0) [V words, G record layout].

## 1. Entry point, call chain, pad hand-off

```
task ENEMY run 0x1abf40 (once per game frame) [V body, G "every frame"]
  P0 = fighter(0), P1 = fighter(1)
  control mode 0x315fb8: 1 both human, 2 P1 CPU / P2 human, 3 P1 human / P2 CPU, 4 both CPU
       -> sets/clears F+0x18 bit 4 ("pad from the physical pad") on each fighter        [V]
  if AIC active (0x5aeb38) and aic_mode(player)==1: clear F+0x18&4 for that player     [V]
  for each fighter without F+0x18&4 (P0 first):                                        [V]
      ctx = P0 ? 0x5af930 : 0x5afa84 ; self = that fighter ; opp = the other
      selfChar (0x5afbe0) = self+1 (character id)
      cpu_frame()                       = 0x1ac218
      export ctx.state to 0x315fc4 (P0) / 0x315fc8 (P1)
```

`cpu_frame` 0x1ac218 [V]:
```
if 0x316034 & 4: return                                  # paused: pad word unchanged
if self.health(+0x10) < 1 or opp.health < 1 or (mode 0x315c4c==3 and timer 0x315df4 < 1)
   or 0x315e4c & 0x40:  C.pad(+0x28) = 0; return
if training CPU status 0x315fcc != 0 and mode==3: fixed behaviours (not arcade)
record_opponent()                     0x1adaa0   (section 4.6)
stage  = 0x315e77  (arcade stage counter 0..13)   -> ctx global 0x3995d4
diff   = byte 0x874ab8 (CPU skill option 0..4)    -> 0x3995d5
sense()                               0x1ac4a0   (sections 2, 3)
if replay/training-record 0x5eb338 == 0: think_and_output()   0x1ad220
```

`think_and_output` 0x1ad220 [V]:
```
prev = ctx.state
decide()                       0x1ad648  (section 4.2), only acts when ctx.flags & READY
if ctx.flags & 0x20000000: STATE_HANDLER[ctx.state]()     table 0x3995e0 (section 4.4)
stuck = (ctx.state == prev) ? stuck+1 : 0                 (global 0x3995c8)
seq_step()                     0x1ad440  (section 1.1)
pad = ctx.pad(+0x134); if opp.x(+0xc0) < self.x(+0xc0) and pad & 0x30: pad ^= 0x30     0x1ad590
C(self).pad(+0x28) = pad
if stuck > 179: ready()        (force a new decision after 180 frames in one state)
if 0x3995d6: 0x3995d6--        (reversal re-roll timer, 4.3 state 10)
```

Hand-off to the input layer [V]: the pad sampler 0x198eb0 uses `C+0x28` for any fighter without
`F+0x18 & 4`, so CPU pad bits go through the normal command recognizer (ctrl_vm.md) exactly like a
human's, including the 2-frame button merge. Whether the ENEMY task runs before or after
0x198d80 in the same frame was not traced [G: one frame of latency at most].

**Pad encoding in sequences** [V]: G 1, P 2, K 4, 0x10 = **toward the opponent** (raw right,
xor-swapped with 0x20 when the opponent is to the left on the world x axis), 0x20 = away, 0x40
down, 0x80 up (screen up/down, not swapped). Abstract bits 0x100..0x800 are not used by the arcade
CPU (only in the AIC path, 0x100 -> 0x10, 0x200 -> 0x20).

### 1.1 Pad sequences and how long an action is held [V]

A sequence is an array of `{u32 pad, u32 frames}` pairs, ended by a pair with `frames == 0` (its
pad is ignored) or after 26 steps. Each step outputs `pad` for exactly `frames` game frames.
Started by `seq_start(ptr)` 0x1b1078: `seqflags(+0x14) = 0x40000000, seqptr(+0x1c) = ptr,
step(+0x138) = 0, rem(+0x13c) = 0, pad = 0`.

```
seq_step():                                   # 0x1ad440, once per frame
  s = ctx.seqflags
  if s & 0x60000000 == 0: seq_clear(); return            # idle: pad 0
  if s & 0x04000000 and self busy: pad = 0, rem = 0; return
  if s & 0x40000000: ctx.seqflags = s & ~0x40000000 | 0x20000000; i = 0     # first frame
  else:
      if rem != 0: rem -= 1; return                   # keep pad
      i = ++ctx.step
  if i > 25 or seq[i].frames == 0: seq_clear(); return
  pad = seq[i].pad; rem = seq[i].frames - 1
seq_clear(): seqflags = 0x80000000 (IDLE); pad = step = rem = 0      # 0x1ac4f8
```
A sequence started by a state handler is output in the same frame. Many handlers re-start their
sequence every frame while a condition holds (e.g. guard), which simply holds the first step.

## 2. CPU context (ctx, 0x154 bytes, P0 at 0x5af930, P1 at 0x5afa84) [V]

| off | type | meaning |
|---|---|---|
| 0x04 | u32 | **flags**: situation bits rebuilt every frame (section 3) + control bits READY 0x40000000, ACTIVE 0x20000000, SELF_BUSY 0x80000000 |
| 0x08 | u32 | flags of the previous frame |
| 0x0c | s32 | **state** 0..15 (section 4.4); 16..35 training/record only |
| 0x10 | s32 | aggression phase 0..2 (0 = aggressive), section 4.1 |
| 0x14 | u32 | seqflags: 0x80000000 IDLE, 0x40000000 just started, 0x20000000 playing, 0x10000000 ended, 0x04000000 wait until free |
| 0x18/0x1c/0x20 | ptr | sequence ids (0x1c = current) |
| 0x32 / 0x34 / 0x36 | s16 | cooldowns: attack, throw, guard-reroll (frames) |
| 0x38 / 0x3a / 0x3c | u16 | cooldown bases from the level table |
| 0x40 + 8i | {u16 id, pad, f32 dist} x16 | opponent moves that connected (history) |
| 0xc0 + 8i | same x8 | "known moves" (seen twice in the history) |
| 0x100 + 2i | u16 x16 | opponent throw starts (history); 0x120: known throws x8 |
| 0x130 | s32 | per-state step counter (0 = state not started yet) |
| 0x134 / 0x138 / 0x13c | u32 | current pad, step index, frames left - 1 |
| 0x140 | s8 | **level** 0..30 |
| 0x141..0x148 | u8 x8 | base probabilities/counters for this level |
| 0x149..0x150 | u8 x8 | effective values for this frame (section 4.1) |

Globals shared by both CPU contexts (a CPU-vs-CPU quirk) [V]: 0x3995b0 down-attack lock,
0x3995b4 wake-up step, 0x3995a0, 0x3995c4 phase counter, 0x3995c8 stuck counter, 0x3995d0 idle
counter, 0x3995d6/d8 reversal roll.

## 3. Inputs

### 3.1 Fighter fields read [V reads; meanings G unless marked]

| field | type / unit | use |
|---|---|---|
| F/O+0x01 | u8 char id (charlogic.md order) | table index, reversal chars |
| +0x08 | u16 current motion id | move memory, "new motion" test |
| +0x0a | s16 current motion frame | timing tests |
| +0x0e | u16 facing angle (0x10000 = 360 deg) | turn test |
| +0x10 | s16 **health** [V fight_rules] | losing test, no input at 0 |
| +0x12 | s16 stun frames left [V fight_rules] | wake-up, advantage |
| +0x18 | u32: 4 human pad, 8, 0x10 **crouching** [V fight_rules], 0x80 | flags |
| +0x1ec | u32: bit 0 **back turned to opponent** | flags |
| +0x1f0 | u32: & 0x107 | "may punish" test |
| +0x1f8 | u16 angle toward the opponent | turn test |
| +0x1fc | f32 **distance to opponent**, metres (game units) | all range tests |
| +0x20 | u32 state bits: 1 busy (in a non-free motion) [V ctrl_vm], 0x20, 0x40 airborne, 0x80, 0x800 knocked down, 0xc00 lying, 0x1000, 0x4000, 0x8000, 0x40000, 0x100000 throwing, 0x200000 being thrown, 0x1000000 staggered, 0x4000000 | flags, states |
| +0x24 | u32: 0x100, 0x400 (Lei-Fei stance), 0x8000 | flags |
| +0x28 / +0x2c | u32 / u8 attack status bits (0x28: 0x40, 0x40000000; 0x2c: 2 hit consumed [V fight_rules], 4 attack over [G], 8) | evade/guard choice |
| +0x38 -> +0x20, +0x94 | ptr to the current hit record; +0x94 = result class (1..5 = contact) | move memory, abort |
| +0x58 | u32 current motion request (0x04000000 = stand guard) | evade |
| +0x5a, +0x5b | u8 (+0x5b == 9: down state class [V ctrl_vm]) | wake-up |
| +0x88 | f32 (opponent) compared to the down-attack window | down attacks |
| +0xc0 | f32 world x | facing swap, evade side |
| +0x118 | u8 fall/landing bits (0x25 = ukemi window) | state 11 |
| +0x154/+0x158/+0x15c | f32 distances to the ring edge/wall in three directions, metres | evade/escape |
| +0x18a | s16 frame disadvantage (positive = this fighter recovers later), written for both fighters by 0x11ce38 [V computation] | punish tests |
| +0x202 | u16 | display only |
| +0x25c | s16 combo hits taken [V fight_rules] | guard boost |
| +0x2ac | u8 **hit level** of the current attack [V fight_rules] (1 high, 2/4 mid, 3/5/12 low, 6, 7, 8..10 throw) | guard height |
| +0x2ea / +0x2ec / +0x2ee | s16 hit_start / hit_end / recovery_end of the current motion [V] | timing |
| +0x320 | u32 motion class flags: 0x4000 attack [V], 0x40, 0x200, 0x800, 0x40000 | flags |
| +0x324 | u32 attack flags [V fight_rules]: 0x100 / 0x200 (tracking side [G]) | evade side |
| +0x328 | u32 attack attribute bits (reversal compatibility [G]) | state 10 |
| +0x31a | u16: 0x10 | evade side |
| +0x53c | ptr to last frame's snapshot (first u16 = previous motion id) [V] | "new motion" |

### 3.2 Globals [V reads]

| global | meaning |
|---|---|
| 0x315e77 | arcade stage counter 0..13 (incremented after each win, 0x1127c0) [V] |
| 0x874ab8 (byte) | CPU skill option 0..4 ("Level 1..5", copied from option byte 0x56fac8; static default 2) [V] |
| 0x39099c (via 0x192478) | global hitstop frames left (written by 0x147160) [V writer, G name] |
| 0x315de0 | global frame counter (used as `frame & 1`, `% 3/4/5/10/12` for cheap choices) [G name] |
| 0x315df4 | round time left, frames [G] |
| 0x315c4c / 0x315c55 | game mode / sub mode |
| 0x8433ac + 0x13*player*2 | opponent pad word (idle test) |
| rand8 | `FUN_001b1190` = low byte of `(rand() >> 16) & 0x7fff`, uniform 0..255 [V] |

## 4. Decision logic

### 4.1 Level and effective probabilities (sense 0x1ac4a0 -> 0x1ac520, 0x1ac8a0, 0x1ac780) [V]

```
level = LEVEL[diff][stage]                     # 0x51b890, 5 rows x 16, values 0..30
if 0x315e4c & 0x40000: level = max(level-5, 0)
idle = (opp pad == 0 or opp pad & 0x2000) and opp not AIC ? idle+1 : 0      # 0x3995d0
if idle > 599 or game mode 0x315c4c == 1: level = 30                       # idle human -> max
level = min(level, 30)
(game-mode global 0x843038 == 2: level from 0x19f5c0, params from ALT[0x19f608()] if >= 0)
P = PARAMS[level]                              # 0x3993c0, 14 bytes
ctx.atkCoolBase = P.atk_cooldown ; throwCoolBase = P.throw_cooldown ; guardCoolBase = P.guard_cooldown
base[0..7] = P.p_attack, p_throw, p_guard, p_evade, p_reversal, evade_counter, p_stagger_escape, p_ukemi
```
LEVEL table (rows = skill option, columns = stage 0..15; stages 14/15 unused):
```
L1: 0  1  1  2  4  4  4  5  5  5  5  7  7  7  7  7
L2: 1  2  2  4  6  6  7  8  9 10  7 13 18 16 16 16
L3: 2  3  3  8 10  7 11 11 12 15 10 17 28 24 24 24
L4: 4  5  5 12 14 12 13 13 14 18 15 21 29 28 28 28
L5: 6  7 15 29 27 30 30 30 30 30 30 30 30 30 30 30
```
PARAMS excerpt (all 31 rows in the JSON; probabilities are out of 256, cooldowns in frames):

| lvl | atkCool | throwCool | guardCool | p_atk | p_throw | p_guard | p_evade | p_rev | evadeCnt | p_stagEsc | p_ukemi |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 0 | 64 | 80 | 84 | 8 | 1 | 1 | 1 | 0 | 240 | 1 | 4 |
| 5 | 48 | 48 | 49 | 32 | 9 | 6 | 24 | 0 | 240 | 48 | 64 |
| 10 | 34 | 28 | 24 | 88 | 36 | 36 | 32 | 16 | 160 | 64 | 168 |
| 15 | 16 | 19 | 9 | 128 | 56 | 80 | 40 | 32 | 128 | 112 | 184 |
| 20 | 11 | 14 | 7 | 160 | 68 | 120 | 64 | 32 | 64 | 128 | 208 |
| 25 | 6 | 9 | 4 | 200 | 96 | 160 | 80 | 64 | 48 | 255 | 224 |
| 30 | 1 | 4 | 2 | 232 | 120 | 224 | 112 | 112 | 48 | 255 | 240 |

Every frame `eff = base`, then:
```
if stage > 1:                                       # 0x1acf38
    phaseTick++ ; if flags & 0x200004 (anyone lying) or phaseTick % 180 == 0: ctx.phase = rand15 % 3
    if ctx.phase == 0: eff.p_atk = AGGR[diff] (0x399848: 20,130,180,220,240); atkCool = 0
if self free and seq not playing: seqflags |= IDLE
if flags & 0x4000000 (O+0x24&0x100): p_atk += 0x30, p_throw += 0x30, atkCool = throwCool = 0
if flags & 0x1000000 (opp recovering): p_atk += 0x20
if flags & 0x800090: p_atk += 0x10
if downAttackLock (0x3995b0): p_atk = 255
if self.health < opp.health and opp.health > 100: p_atk += 0x20, p_throw += 0x20, p_guard += 0x20
p_guard += self.comboHitsTaken(+0x25c) * level * 8
clamp each to 255
```

### 4.2 Situation flags (ctx+4), built every frame by 0x1ac8a0 [V bits, G names]

`flags = old & 0x60010200` (keeps READY, ACTIVE, OPP_NEW_MOTION, 0x200), then:

| bit | condition | name |
|---|---|---|
| 0x1 / 0x2 | self+0x18 & 8 / & 0x80 | |
| 0x4 | self+0x20 & 0xc00 | SELF_LYING |
| 0x8 | self+0x20 & 0x40000 | |
| 0x10 | self+0x20 & 0x20 | |
| 0x40 | self+0x20 & 0x4000 | |
| 0x100 | (self+0x118 & 0x25) == 0x25 | UKEMI_WINDOW |
| 0x800 | opp+0x20 & 0x100000, opp frame < 11, self+0x20 & 0x200000 | BEING_THROWN |
| 0x1000 | !(self+0x20 & 1) | SELF_FREE |
| 0x2000 | self+0x20 & 0x1000000 | SELF_STAGGERED |
| 0x8000 | self+0x1f0 & 0x107 and (opp not attacking, or opp past hit_end with hitstop < 8, self+0x18a < -8 and !(opp+0x320 & 0x40)) | PUNISH_OK |
| 0x10000 | opp motion id != its previous-frame id (latched) | OPP_NEW_MOTION |
| 0x20000 | opp+0x320 & 0x4000 and frame <= hit_end+1 and !(opp+0x20 & 0xc000) | OPP_ATTACK_ACTIVE (startup or active) |
| 0x1000000 | opp attacking, past hit_end+1 or opp+0x20 & 0xc000 | OPP_RECOVERING |
| 0x4000000 | opp+0x24 & 0x100 | OPP_VULNERABLE |
| 0x40000 | opp+0x20 & 0x100000 | OPP_THROWING |
| 0x80000 | opp+0x28 & 0x40000000, !(opp+0x320 & 0x104000), frame <= hit_start-2 or <= hit_end-2 | OPP_THROW_STARTUP |
| 0x100000 | opp+0x18 & 8 | |
| 0x200000 | opp+0x20 & 0xc00 | OPP_LYING |
| 0x400000 | opp+0x20 & 0x20 | |
| 0x2000000 | opp+0x1ec & 1 | OPP_BACK_TURNED |
| 0x8000000 | opp+0x20 & 0x8000 | |
| 0x10000000 | self+0x1ec & 1 | SELF_BACK_TURNED |
| 0x80000000 | self+0x20 & 1 and self frame < recovery_end-5 | SELF_BUSY |

`ready()` 0x1ac4d0: `state = 0, ctx+0x130 = 0, flags |= READY`. A state is entered by
`enter(n)` 0x1b11b0: `flags = flags & ~READY | ACTIVE; state = n; ctx+0x130 = 0`.
Cooldown 0x36 (guard reroll) re-arms OPP_NEW_MOTION when it reaches 0 (0x1ac780) [V].

### 4.3 decide() 0x1ad648: priority chain [V]

Each handler runs only while READY is still set (exceptions noted), and the first that calls
`enter()` wins. `abort()` 0x1b0f78 first: if the opponent's hit record is valid with result &
0x23 and dist <= 2.1, clear cooldowns, `ready()`, `seq_clear()` and skip this frame; else if flags
& 0x800, the same reset without skipping.

```
if !SELF_BUSY:
    H11 ukemi, H5 turn, H1 approach, H10 reversal, H8 wake-up
    if stage >= 2: H13 known-move
    elif timer > 1500: H15 interrupt
    H6 evade, H12 throw-escape, H4 guard, H3 throw, H9 stagger, H2 attack, H14 re-face
else (SELF_BUSY):
    H11 ukemi, H10 reversal
    if stage >= 2: H13 known-move (only if READY; if not READY, H8 is skipped too)
    H8 wake-up
    H12 throw-escape (runs even when not READY)
    H4 guard, H7 stagger-escape
```

| H | fn | condition -> state |
|---|---|---|
| 1 | 0x1ae930 | !(flags & 0x4080) and dist > 2.6 -> **1 approach** |
| 2 | 0x1aeb40 | if atkCool > 0: atkCool--; else if !(opp+0x20 & 0x40800), dist <= 2.6, !(self+0x20 & 0x40000): if rand8 < eff.p_atk: (if !(opp+0x20 & 0xc0) or opp frame > hit_end or !(opp+0x320 & 0x4000)) -> **2 attack**; else atkCool = atkCoolBase >> 2 |
| 3 | 0x1ae9e0 | if throwCool > 0: throwCool--; else if !SELF_BACK_TURNED, !(flags & 0x100000), hitstop == 0, !(self+0x20 & 0x40000), !(opp+0x20 & 0x40800), !(opp+0x320 & 0x40800), (PUNISH_OK or frame even), !OPP_LYING, dist <= 1.5: if rand8 > eff.p_throw: throwCool = base >> 2; else throwCool = base, -> **3 close/throw** |
| 4 | 0x1ae860 | OPP_NEW_MOTION, OPP_ATTACK_ACTIVE, !(flags & 0x84000), dist <= 3.0: rand8 < eff.p_guard -> **4 guard**; else clear OPP_NEW_MOTION, guardCool = guardCoolBase |
| 5 | 0x1ae828 | SELF_BACK_TURNED -> **5 back-turned** |
| 6 | 0x1ae6a0 | OPP_NEW_MOTION, !(flags&0x4000), dist <= 2.6, and `--eff.evadeCnt == -1` (s8). Then OPP_ATTACK_ACTIVE: rand8 < eff.p_evade -> **6**; else near a wall (any of +0x154/158/15c <= 2.0) and opp+0x20 & 0x40c00 and rand8 < eff.p_evade -> **6**. Note: eff.evadeCnt is reloaded from the table (48..240) every frame, so this test never passes in arcade play [V]; state 6 is reached only from state 2 |
| 7 | 0x1ae640 | SELF_STAGGERED and rand8 < eff.p_stagEsc -> **7** |
| 8 | 0x1ae5f8 | self+0x20 & 0x800 and !(flags & 8) -> **8 wake-up** |
| 9 | 0x1ae5b8 | opp+0x20 & 0x1000000 -> **9 vs stagger** |
| 10 | 0x1ae3a0 | !(flags & 0x4d), selfChar in {0 Akira, 5 Pai, 7 Kage, 9 Wolf, 10 Aoi, 12 Vanessa}, OPP_ATTACK_ACTIVE, !(opp+0x328 & 0x180); p = eff.p_rev (Akira: p = REV[diff]*0.8*level/30 + REV[diff]*0.2, REV = 0x51b8e0 = 24,64,110,140,208, roll refreshed every 30 frames); rand8 < p, dist < 1.7, opp frame < hit_start, hit_start - frame <= 11, frame != 1 -> **10 reversal** |
| 11 | 0x1ae338 | UKEMI_WINDOW and rand8 < eff.p_ukemi -> **11 ukemi** |
| 12 | 0x1ae238 | BEING_THROWN: stage < 3: rand8 < eff.p_rev -> 12; stage >= 3: opp motion in known-throws (ctx+0x120) -> 12, else rand8 < eff.p_rev -> 12. Else OPP_THROW_STARTUP and stage > 3 -> **12 throw escape** |
| 13 | 0x1ae088 | opp motion id in known-moves (ctx+0xc0, 8 ids): phase = 4, eff.p_atk = eff.p_guard = AGGR[diff], eff.p_evade = AGGR[diff]/2, guard cooldown 0 -> **13 anticipate** |
| 14 | 0x1aeca8 | !(flags & 0x2000080), !(self+0x20 & 0x40000), angle diff d = s16(self+0xe - self+0x1f8) with 30 deg < abs(d) < 150 deg (0x1553 / 0x6aa4) -> **14 re-face** |
| 15 | 0x1ae1a8 | opp hit level not 8/9: if opp+0x2c & 4 and opp+0x24 & 0x8000: ready(); elif OPP_ATTACK_ACTIVE -> **15 interrupt** |

### 4.4 State handlers (table 0x3995e0), run every frame while ACTIVE [V]

`pick(T)` = `seq_start(T[selfChar][rand8 % count])` (0x1b10a8, uniform). "idle" = seqflags &
IDLE. Sequence names refer to section 8.

| st | fn | behaviour |
|---|---|---|
| 0 | 0x1aedc8 | ready() |
| 1 approach | 0x1b0490 | first frame: start `f,n,f*50` (dash then walk; Lei-Fei in stance self+0x24&0x400: `G`). Then when dist <= 2.6 or the sequence ended: seq_clear, ready() |
| 2 attack | 0x1b0568 | see 4.5 |
| 3 close | 0x1b0b48 | first frame: if !(opp+0x20 & 0xc000): wait while opp frame < recovery_end-10, and while opp attack is before hit_end. Then: opp facing & standing -> pick(T2 throws); opp facing & crouching -> pick(T3) if self+0x18a < -9 or (hitstop < 13 and !OPP_ATTACK_ACTIVE) else pick(T8); opp back turned & standing -> pick(T2); back turned & crouching -> pick(T7). throwCool = base. Later frames: if OPP_BACK_TURNED and opp dist <= 1.5 -> pick(T7) again; when the sequence is no longer playing -> seq_clear, ready() |
| 4 guard | 0x1b0db0 | if OPP_THROW_STARTUP or !OPP_ATTACK_ACTIVE or !OPP_NEW_MOTION: ready(). If opp attack is over (opp+0x2c & 4 and opp+0x24 & 0x8000): ready(); dist <= 1.5 -> run state 3 logic, else state 2 logic (punish). Else: if opp frame > hit_end: ready() (stay guarded this frame); seq_clear; by opp hit level: **1 high**: stage > 3 -> crouch guard `d+G*7`, else 90% stand guard `G*7` / 10% (frame % 10 == 0) crouch; **3, 5, 6, 12**: `d+G*7`; others: `G*7`. Restarted every frame while the attack is live |
| 5 back-turned | 0x1b0388 | dist < 2.1, (!OPP_ATTACK_ACTIVE or opp recovery_end - frame > 15) and rand8 < eff.p_atk: pick(T4), state = 2 (wait like an attack). Else tap forward, ready() |
| 6 evade | 0x1afb68 | if OPP_ATTACK_ACTIVE: self motion request == stand guard (+0x58 == 0x04000000): ready, seq_clear. If idle: if !(opp+0x28 & 0x40 or opp+0x2c & 8): (opp frame >= hit_start-10 and !(self+0x20 & 0x4000000)): ready, 25% evade_pick(); else if frame odd: ready; else -> guard (flags |= OPP_NEW_MOTION, enter 4, run 4). Else -> guard. If not attacking: return if opp airborne; ready(); wall escape (4.5) |
| 7 stagger escape | 0x1afaf8 | ready(); if no sequence: tap back (frame even) or tap forward (odd). Repeated decisions wiggle the stick |
| 8 wake-up | 0x1af948 | not down (self+0x5b != 9 and !SELF_LYING): wake=0, ready(). If self stun (+0x12) < 1: when idle and wake==1: WAKE[rand8 & 7] if dist < 2.1 else WAKE[frame % 4], wake=2. Else if wake==0 and self+0x20 & 0x1000: WAKE[rand8 & 3], wake=1. Else if idle: `n,G` |
| 9 vs stagger | 0x1af8b0 | dist > 1.8: start `f,n,f*5` (every frame). Else once: pick(T6); then wait for the sequence end, ready() |
| 10 reversal | 0x1af4a8 | ready(); if idle: per own char and opp+0x328 bits, start one of `b+P+K`, `db+P+K*2`, `b+P+K+G,n*2,f+P`, `b+P+K+G`, `d+P+K`, `df+P+K*2`, `f+P+K`, `d+G*7` (table in 4.5) |
| 11 ukemi | 0x1af438 | if UKEMI_WINDOW: UKEMI[frame % 3] (`P+K+G`, `u+P+K+G`, `d+P+K+G*2`); else ready(), seq_clear |
| 12 throw escape | 0x1af350 | when idle: if !OPP_THROW_STARTUP: TESC[frame % 12] (alternates `P` with `P+G`, `f+G`, `b+G`, `d+G`, `df+G`, `db+G`, `n`); if opp frame > 10: ready, seq_clear. Else (throw startup): ready; opp char in {1,7,9,12}: `d+P*2` |
| 13 anticipate | 0x1aede0 | 4.5 |
| 14 re-face | 0x1b0a10 | start `G*1`, ready() |
| 15 interrupt | 0x1b1338 | seq_clear, ready(); if dist <= 1.8, opp attacking, hit_start-4 < opp frame < hit_start, self free, idle: `K*1` |

States 16..35 (0x1b1ad0..0x1b6a68) are training "record/replay CPU action" handlers (entered only
when 0x315fd0 != 0 or replay 0x5eb338 != 0) [V].

### 4.5 Details

**State 2 attack** (0x1b0568) [V]:
```
if ctx130 != 0:                       # a move is running
    if seq not playing and !SELF_BUSY: downLock = 0; seq_clear; ready()
    return
if SELF_BUSY or !idle: return
lo, hi = DOWN[selfChar] + *(*(0x450ea8)+0x54)          # 0x399704: (1.2, 2.2) most chars, Lau (1.0, 2.5), Kage/Dural (1.3, 3.0)
if (flags & 0x8020000) == OPP_ATTACK_ACTIVE:
    if !OPP_VULNERABLE or dist > 1.8: goto state 6 (evade) logic (tail jump 0x1afb68)
    T = T1
else T = T0
if opp crouching and OPP_ATTACK_ACTIVE: T = T8 elif self crouching: T = T9
if OPP_RECOVERING:
    left = (opp.recovery_end - opp.frame) - self.stun
    if left < 6:
        if frame even or dist > 1.5: T = T1
        elif opp standing (and not training-restricted): T = T2
        else T = T0
    elif opp crouching and OPP_ATTACK_ACTIVE: T = T8
    elif self crouching: T = T9
    else T = T0
elif OPP_BACK_TURNED and rand8 < 0x20: T = T7
pick(T); atkCool = atkCoolBase
if OPP_LYING and !(opp+0x20 & 0x1000) and lo <= opp+0x88 <= hi: atkCool = 0; downLock = 1; pick(T5)
if stage == 0 and idleCounter < 600: pick(T0 first 5 entries if dist < 1.8 else first 8)
if opp+0x88 > hi: seq_clear()
ctx130++
```

**Evade pick** 0x1b0098 [V]:
```
if self+0x320 & 0x200: enter(4) and run the guard logic
af = opp+0x324 ; s = opp+0x31a & 0x10 ; right = self.x <= opp.x
if !(af & 0x300): if rand8 % 11 > 5: (frame even ? `evade down, P+K+G` : `evade up, P+K+G`)
                  else (frame odd ? evade up `n*2,u` : evade down `n*2,d`)
else: side = (af & 0x100) ? right : !right
      A = side ? s : !s
      A  -> frame even ? evade up : `evade up, P+K+G`
      !A -> frame odd ? `evade down, P+K+G` : evade down
```

**Wall escape** (state 6, opponent not attacking) [V]: a = +0x154, b = +0x158, c = +0x15c,
"near" = <= 2.0, L = self.x < opp.x.

| a b c near? | action |
|---|---|
| none | frame%5 == 2: backdash `b,n,b`; else evade up if opp.x <= self.x else down |
| a only | evade down if opp.x <= self.x else up |
| b only | L: (a <= c ? up : down); else (a <= c ? down : up) |
| c only, or b and c | L: down; else up |
| other combos | frame%4: 0 evade up, 1 nothing, 2 dash in `f,n,f*5`, 3 `uf+K+G*2` |

**Reversal sequence by char** (state 10, f = opp+0x328) [V]:

| own char | f & 0x50005 | choice |
|---|---|---|
| Akira 0 / Aoi 10 | set | f & 0x50000, hit_start-frame >= 12, frame odd, frame != 1: Akira `b+P+K+G,n*2,f+P`, Aoi `b+P+K+G`; else `b+P+K` |
| | clear | f & 0x12: (!(f & 2) `d+P+K`; Akira `b+P+K+G,n*2,f+P`; Aoi none); f & 0x680268: `db+P+K*2` |
| Pai 5 | set | frame odd `f+P+K` else `b+P+K` |
| | clear | f & 0x680068: frame odd `df+P+K*2` else `db+P+K*2` |
| Vanessa 12 | set / clear | `b+P+K` / (f & 0x680068) `db+P+K*2` |
| Wolf 9 | f & 0x40004 | crouching `d+G*7` else `b+P+K`; else f & 0x80008: `db+P+K*2` |
| Kage 7 | f & 0x10001 | `b+P+K` |

**State 13 anticipate** (0x1aede0) [V]: `adv = opp.hit_start - opp.frame` (0 on frame 1); ready().
If (OPP_VULNERABLE and dist <= 1.8) or adv > 17 or opp+0x20 & 0xc0 or self+0x18a < -9: when
idle, if opp not attacking or past hit_end: pick(T3) if opp crouching and !OPP_ATTACK_ACTIVE and
!opp airborne, else pick(T9) if hitstop < 13 (same conditions) else pick(T1); else frame even ->
evade pick, odd -> `G*10`. Otherwise (opp attack coming within 17 f) once: `r = rand8 % 13`:
0-1 `d+P*2` if self+0x20 & 0x4000000 else evade pick (if opp+0x28 & 0x40 / +0x2c & 8 clear);
5-7 `d+P*2` if the hit level is 1 or 7 or adv > 13; 8 `evade down, P+K+G`; 9 `evade up, P+K+G`
(both need the same clear bits); everything else -> enter(4) guard.

### 4.6 Opponent move memory (0x1adaa0) [V]

Every frame where the opponent's hit record is valid with result 1..5: push `{opp motion id,
opp distance}` to the 16-entry history ctx+0x40; any id present at least twice is inserted at the
front of the 8-entry known list ctx+0xc0 (if not already there). When opp+0x20 & 0x100000,
self+0x20 & 0x200000 and opp frame == 1 (a throw starts on the CPU): same with ctx+0x100 /
ctx+0x120. Used from stage index 2 (H13) and 3 (H12). Context is reset per round by 0x1abda8
(level from the first LEVEL entry, cooldowns 8).

### 4.7 Reaction to attacks, summary

- Guard (H4): one roll `rand8 < p_guard` per new opponent motion during its startup/active frames,
  re-rolled whenever the guard cooldown (`guard_cooldown` frames) expires; reaction delay 0 frames
  after the roll succeeds. Height from the attack's hit level (4.4 state 4). +0x20 when losing,
  + combo hits x level x 8.
- Evade: from state 2 when the opponent is attacking at range > 1.8 or not vulnerable.
- Reversal (H10): chars 0/5/7/9/10/12 within 11 frames before the hit.
- Throw escape (H12) and ukemi (H11) by probability; anticipation (H13) at stage >= 3rd.
- Difficulty = LEVEL[skill option][stage]; probabilities and cooldowns from PARAMS[level];
  aggressive phase (1/3 of the time from stage index 2) uses AGGR[skill].

## 5. Per-character data

All 10 action tables are indexed by the CPU's own character id (0..13 real, 14..18 share one
list); each entry is a 0x391758-terminated list of sequence pointers [V]. Counts (Akira .. Dural):

| table | VA | use | entries per char (0..13) |
|---|---|---|---|
| T0 | 0x398bb0 | general attacks | 35 39 47 65 50 56 63 43 46 44 38 24 22 17 |
| T1 | 0x398c00 | quick attacks / short punish | 5 15 6 5 15 10 6 14 4 10 14 5 4 6 |
| T2 | 0x398c50 | throws (opp standing) | 3 5 5 3 13 8 4 6 6 8 5 3 4 5 |
| T3 | 0x398ca0 | vs crouching, fast | 11 13 9 8 3 1 9 10 7 3 1 2 2 3 |
| T4 | 0x398cf0 | own back turned | 2 2 2 4 2 2 5 4 2 2 3 2 2 2 |
| T5 | 0x398d40 | down attacks | 5 4 3 2 2 3 5 4 3 3 2 2 3 5 |
| T6 | 0x398d90 | vs staggered | 4 4 2 1 2 4 3 4 3 4 1 2 4 3 |
| T7 | 0x398de0 | vs opponent's back | 2 3 3 1 2 1 2 3 3 3 1 1 1 1 |
| T8 | 0x398e30 | vs crouching | 6 10 4 13 7 8 10 4 4 5 2 2 6 2 |
| T9 | 0x398e80 | from crouch / quick | 11 13 9 8 9 9 9 10 7 12 11 2 6 3 |

Example (Akira T2): `f+P+G`, `b,n,df+P+G*2`, `db,f+P+G`. Long sequences are strings with timed
gaps (e.g. `f,n,d+P+K,n*35,...`), so the CPU replays canned combos through the command recognizer.

## 6. JS re-implementation outline

```js
// data = cpu_ai_tables.json ; fighters expose the fields of section 3 under readable names
const SEQ = id => data.sequences[id].steps;                       // [[pad, frames], ...]
function rand8() { return (Math.random() * 256) | 0; }

class CpuAI {
  constructor(side) { this.side = side; this.resetRound(); }
  resetRound() {
    Object.assign(this, { flags: 0, state: 0, phase: 0, cool: {atk: 8, thr: 8, grd: 0},
      hist: [], known: [], thrHist: [], thrKnown: [], s130: 0,
      seq: null, step: 0, rem: 0, seqf: 0x80000000, pad: 0, stuck: 0, wake: 0, downLock: 0 });
  }
  seqStart(id) { this.seq = SEQ(id); this.step = 0; this.rem = 0; this.pad = 0; this.seqf = 0x40000000; }
  seqClear() { this.seq = null; this.seqf = 0x80000000; this.pad = 0; this.step = this.rem = 0; }
  ready() { this.state = 0; this.s130 = 0; this.flags |= READY; }
  enter(n) { this.flags = (this.flags & ~READY) | ACTIVE; this.state = n; this.s130 = 0; }
  pick(t) { const l = data.char_tables[t].by_char[CHARS[this.self.char]].seqs;
            this.seqStart(l[rand8() % l.length]); }

  // one game frame; returns the pad word to feed into the command recognizer
  step(g) {                          // g = {self, opp, stage, skill, frame, hitstop, timeLeft}
    this.self = g.self; this.opp = g.opp;
    if (g.self.health < 1 || g.opp.health < 1) return 0;
    this.recordOpponent(g);          // 4.6
    this.sense(g);                   // 4.1 level/eff, 4.2 flags, cooldown re-arm
    const prev = this.state;
    this.decide(g);                  // 4.3 priority chain
    if (this.flags & ACTIVE) STATES[this.state].call(this, g);   // 4.4
    this.stuck = this.state === prev ? this.stuck + 1 : 0;
    this.seqStep();                  // 1.1
    let pad = this.pad;
    if (g.opp.x < g.self.x && (pad & 0x30)) pad ^= 0x30;          // 0x10 = toward opponent
    if (this.stuck > 179) this.ready();
    return pad;                      // G1 P2 K4, 0x10 right 0x20 left 0x40 down 0x80 up
  }
  seqStep() {
    if (!(this.seqf & 0x60000000)) return this.seqClear();
    let i;
    if (this.seqf & 0x40000000) { this.seqf = (this.seqf & ~0x40000000) | 0x20000000; i = 0; }
    else { if (this.rem) { this.rem--; return; } i = ++this.step; }
    if (i > 25 || i >= this.seq.length) return this.seqClear();
    [this.pad, this.rem] = [this.seq[i][0], this.seq[i][1] - 1];
  }
}
// LEVEL: data.level_table_0x51b890.rows[skill][stage]; PARAMS: data.level_params_0x3993c0[level]
// decide(): implement the table of 4.3 in the listed order; STATES[0..15]: section 4.4/4.5.
```

Notes for a port: use the same rand8 for every roll and `frame` (a global frame counter) for the
`frame % n` choices; distances are in the game's metre units (F+0x1fc); "frame" fields are motion
frames (F+0xa). The CPU does not read the round number, wins, or the opponent's health beyond
the losing bonus [V].

## 7. libaicore (AI mode) in short [V unless noted]

- Enabled when 0x5aeb38 != 0. Per player `aic_mode = *(*(0x5af008) + p*0x3a4)`: 0 off, 1 = the
  ENEMY task drives the pad but asks libaicore for some choices (state table 0x399670; picks via
  0x1a3bc8/0x1a3c00/0x1a3ca8/...), 2/3 = the pad comes straight from a recorded u16 list at
  record+0x1b4 (count +0x234, cursor +0x238) through 0x1a37a8 (abstract bits 0x100..0x800
  allowed).
- 0x1a3e78 (per frame) builds a 32-bit situation mask per player with 0x1a3248 (character style
  bits 1..0x10 from F+0x510, opponent attack phase, own state, opponent state), and 0x1a42a0 grows
  or shrinks a 0.01..99.99 "ability" float (+0x28c) on hits taken/given. Learned actions
  (256 x 0x8b4 bytes, 32 per-mask weights at +8) are chosen by weighted random 0x1ab2a0/0x1ab588/
  0x1ab818.
- In ENEMY with aic_mode 1: stage forced to 0x10 and skill to 3 (level from LEVEL[3][16] =
  LEVEL[4][0] = 6) [V reads, G effect].

## 8. Dumped data

`python3 scratchpad/cpuai/dump_cpu_ai.py [SLUS_203.23] [out.json]` (default input
`scratchpad/raw/SLUS_203.23`) writes `cpu_ai_tables.json`:
`level_table_0x51b890`, `level_params_0x3993c0` (31 rows, named fields), `alt_params_0x399578`,
`aggressive_p_attack_0x399848`, `reversal_base_0x51b8e0`, `down_attack_window_0x399704`,
`state_handlers_*`, `char_tables` (T0..T9 by character, sequence ids), `lists` (wake-up 0x3997e8,
ukemi 0x399808, throw escape 0x399818, training-excluded 0x398b20), `fixed_sequences` (the fixed
pads above with names) and `sequences` (441 sequences: `steps` `[pad, frames]`, readable `text`
with f/b/u/d relative to the opponent, total `frames`).

## 9. Open

- Exact meaning of several state bits (F+0x20 0x40000/0x4000000/0x1000, F+0x24 0x100, F+0x28,
  F+0x2c, F+0x328) and of opp+0x88 (down-attack window value) [G].
- Global offset `*(0x450ea8)+0x54` added to the down-attack window (runtime value) not traced.
- Task order of ENEMY vs the pad sampler (latency 0 or 1 frame).
- Modes 0x315c4c / 0x843038 / 0x315e4c & 0x40000 that override the level are named by guess.

## 10. Converter output

`vf4conv convert` exports these tables as `gameplay/cpu_ai.json` (`charlogic::parse_cpu_ai`): `level_table`,
`level_params`, `aggressive_p_attack`, `reversal_base`, `down_attack_window`, the ten `char_tables` (sequence
keys per character), `lists` (wake-up, ukemi, throw escape), `fixed` (named sequences used by the state
handlers) and `sequences` (`[pad, frames]` steps). The gallery's port is `gallery/cpu_ai.js`.

## Evolution (SLUS_206.16)
The CPU is rewritten; none of the tables above exist there. `parse_cpu_ai_evo` exports its data objects by their
symbol names (format `vf4evo_cpu_ai`); map and functions in the job notes (vf4/RE.md, "CPU opponent").

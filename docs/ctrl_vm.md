# CTRL / CTTR bytecode VM (VF4 PS2, SLUS_203.23): implementable spec

Legend: **[V]** read in decompiled code or dumped from the ELF; **[G]** guess (meaning inferred).
VA = file offset + 0xFF000. "F" = the fighter struct (0x7a8 bytes, array at 0x879c10), "O" = the
opponent fighter (`F+0x30` points to it). "C" = the per-player controller struct (section 2.1).
Offsets are hex. Decompiled sources used: interpreter 0x19b168 (the loop at 0x19b268 is inside
it), handlers from table 0x390b58, callers 0x198d80 .. 0x19afb0, relocator 0x197eb8.

## 0. Correction: this is the command-input recognizer, not a CPU AI

CTRL/CTTR scripts are **not** CPU opponent logic. They are the per-character **move command
lists**: each frame, for **both** fighters (human or CPU), the game samples the pad into a 64-frame
input history, then runs the script to decide which motion the inputs request (e.g. `4 6 P`
-> AKI_SY_BYAKKO). [V: the VM reads the input history ring (C+0x84), pad ops compare stick bits,
the only outputs are motion requests in F+0x5c.]

- Pad source per fighter (0x198eb0) [V]: if `F+0x18 & 4` the physical pad word
  `u16 [0x564b68 + 2*F.player]` (filled by the pad driver 0x106ec0), else `C+0x28` (u16 written
  by someone else: CPU/demo). Then overrides: replay/link (`0x5eb338 != 0`, 0x1d5f68) and the
  AI module (`0x5aeb38 != 0`: `0x1a3230(player)` returns 1 = use C+0x28, 2+ = take the pad from
  `0x1a37a8(player)` which may contain the abstract direction bits 0x100..0x800).
  So the CPU "drives" a fighter by producing pad bits that go through this same VM. [V path,
  G that the arcade CPU uses it]
- The CPU AI itself is a separate module around 0x1a3000..0x1a6000 (per-player 0x3a4-byte records
  at `*(0x5af008)`, situation bitmask builder 0x1a3248, motion-request hook 0x1a3620 -> 0x1a4958,
  input-history feed 0x19e1e0). It is **not decoded here**. [V addresses, G role]
- Consequence for a browser engine: implement this VM as the input -> motion layer for every
  fighter; a CPU opponent then only has to emit pad bits per frame (or call motion requests
  directly).

CPU difficulty is **not** read anywhere in this VM (no handler reads a level/difficulty global)
[V]. It must live in the AI module.

## 1. File format (see charlogic.md section 3 for the verified layout)

After relocation [V]:
- File start: list of section pointers (0-terminated). `C+0x60` = this list.
  `section = list[F+0x510]` (F+0x510 = s8 "command set" index, 0 normally; the extra sections in
  BLACK, BOZ, KAGE, SARAH, SHUN are alternative command sets selected by this index) [V index,
  G meaning: stance/style].
- Section: 7 u32 entry pointers, u32 header word, code.

| entry | byte off | run by (section 3.2) | acc on entry |
|---|---|---|---|
| 0 | +0x00 | normal commands (modes 0/1/2), and the default "current script" | trigger code, section 4 |
| 1 | +0x04 | mode 2 (F+0x5b == 3 and F+5 < 2), 0x19a830 | `btn | 0x10000000` or `btn | 0x40000000` |
| 2 | +0x08 | when `F+0x298 != 0` (and F+0x29c == 0), 0x199a18 | `F+0x298` |
| 3 | +0x0c | input window `F+0x2f0` (0x199a18, mode 5 0x19ad40) | new buttons `& 0xf` |
| 4 | +0x10 | mode 3 (F+0x24 & 1), 0x19ac70 | new buttons `& 0xf` |
| 5 | +0x14 | mode 4 (F+0x24 & 2), 0x19acd8 | new buttons `& 0xf` |
| 6 | +0x18 | **not code**: pointer table for op 12 in list mode | - |

**Header word** [V]: byte size of the pointer table at entry 6. The relocator stops decoding
instructions at entry 6, stores `header/4` (a count) back into the header slot, and relocates that
many u32 pointers. 4 = one pointer (Jacky 8 = two); 0 = no table (extra sections).
Roles of entries 1..5 [V for the trigger, G for the game meaning]: 3 = throw escape window
(Akira entry 3: acc==7 (P+K+G) + direction -> motions 0x1401xxxx/0x1402xxxx), 2 = reaction
branch set by the hit/guard code, 1 = during-motion inputs of state class 3, 4/5 = special
states flagged in F+0x24.

**Parser bugs in charlogic.rs / JSON** [V]:
- ops 73 and 74 are **8 bytes** (handlers advance 8); the relocator and `ctrl_op_shape` treat them
  as 4, so the following u16 pair is decoded as a bogus op (the ops 76..127 and negative ops seen
  only in CTTR files). Not fatal (neither word is a pointer).
- the entry 6 pointer table (last `header` bytes of a section) is decoded as instructions (bogus
  negative/high ops at section ends).

These are historical VF4 findings. The parser now retains those operand
words and separates the entry-6 table. Evolution uses a different extension
table (`SLUS_206.16`, 0x548820): opcode 73 is `rctc_nage_change` (0x1ef000),
12 bytes containing a replacement throw request at +4 and a continuation
pointer at +8; opcode 74 is the four-byte `rctc_com_clear2` (0x1ef030).
Its move-number handlers are 75–77. `parse_ctrl_evo` selects this layout,
while `parse_ctrl` preserves the original VF4 layout. The real-disc Aoi
regression checks all four throw changes and their null continuations.

Instruction word 0 (as in the JSON): `op = s8 byte0`, `imm = [b1, b2, b3]`,
`imm8 = b1` (signed where noted), `imm16 = b2 | b3<<8` (= `pad_bits` for ops 4..9; signed for
op 68), `args = u32 words 1..n`. Ops >= 75 stop the interpreter (`while op < 0x4b`) [V].

## 2. Data structures

### 2.1 Controller struct C (0x90 bytes, `0x87ab60 + player*0x90`, init 0x198c60, `F+0x44 -> C`) [V layout]

| off | type | use |
|---|---|---|
| 0x00 | u32 | flags: 2 = release-event run in progress, 4 = (history lag guard), 8 = fighter busy (F+0x20&1 or F+0x18&0x80), 0x10, 0x20 = pad off, 0x40 = motion requested this frame, 0x80 = "tap" event (sec. 4), 0x100 = G+P/K pending |
| 0x04/0x05 | u8 | previous / current controller mode (section 3.2) |
| 0x06..0x08 | u8 | timed-script slots, `C+8 & 0x10` enables slot A |
| 0x09 | u8 | list-mode record id (`0x5ac589`) |
| 0x0a | s16 | lookback floor: history index the VM may not step back past |
| 0x0c | s16 | newest index used by this run (consume point on success) |
| 0x0e | s16 | "consumed" index (floor after a motion: set from 0x0c on result 1) |
| 0x10 | s16 | secondary consumed index (set on results 1 and 2) |
| 0x12 | s16 | history write head (next slot) |
| 0x18 | s16 | press-combine counter, 0x44 u16 stored presses (section 3.1) |
| 0x28 | u16 | external pad word (CPU/demo source) |
| 0x48/0x4a | u16 | step-back masks, set to 0xf1 / 0xff before most runs |
| 0x4c | s16 | resume frame (0 = none, 0x7fff = resume every frame) for `C+0x70` |
| 0x4e | s16 | same for list mode (`C+0x64`) |
| 0x50 / 0x52 | s16 | timed script A / B frames left |
| 0x58 | u32 | **acc**: the VM accumulator ("state"); see section 4 |
| 0x60 | ptr | relocated CTRL file (section list) |
| 0x64 | ptr | list-mode resume pointer |
| 0x6c | ptr | cancel list (list mode source) |
| 0x70 | ptr | **current script**: resume/follow-up pc (0 = use entry 0) |
| 0x74 | ptr | follow-up from op 59 |
| 0x78 / 0x80 | ptr | timed script A / B (op 26) |
| 0x84 | ptr | input history ring: `0x5aad88 + player*0xc00`, 64 entries of 0x30 |
| 0x88 | ptr | fighter F |
| 0x8c | u16 | cursor at the end of the last run (written unless flags & 8) |

### 2.2 Input history entry (0x30 bytes, ring of 64, written by 0x198eb0 every frame) [V]

Pad bits: G 0x1, P 0x2, K 0x4, 0x8 = 4th button (only kept when `0x874ac0 & 0x400`), raw stick
0x10 right, 0x20 left, 0x40 down, 0x80 up (screen space). Abstract bits added each frame:
0x100 = forward, 0x200 = back, 0x400 = `D594`, 0x800 = `D596` (below).

| off | type | content |
|---|---|---|
| 0x00 | u32 | snapshot of F+0x18 flags (read by ops 66/67 as `flagsnap`) |
| 0x04 | u16 | raw pad |
| 0x06 | u16 | released this frame (`prev_held & ~held`) |
| 0x08 | u16 | held, with the last horizontal (0x30) and vertical (0xc0) bits kept while neutral ("sticky") |
| 0x0a | u16 | newly pressed (`held & ~prev_held`) |
| 0x0c | u16 | held (incl. abstract 0x100..0x800) |
| 0x0e | u16 | released (sticky variant) |
| 0x10 | s16 | frames any direction held |
| 0x12 | s16 | frames the same direction held (counter index 0) |
| 0x14..0x20 | s16 x7 | frames held: P, K, G, P+K, P+G, K+G, P+K+G (counter index 1..7) |
| 0x22 | u16 | current direction `held & 0x3c0` |
| 0x24 | u16 | hold/release event bits: dir 1/2, P 4/8, K 0x10/0x20, G 0x40/0x80, P+G 0x100/0x200, K+G 0x400/0x800, P+K 0x1000/0x2000, P+K+G 0x4000/0x8000 (low bit = held now, high bit = released this frame; counters keep their value on the release frame) |
| 0x28 | u32 | AI situation mask (0x1a3248), only when the AI module is active |
| 0x2c | f32 | F+0x1fc (distance) snapshot, same condition |

Direction selectors (recomputed each frame, 0x198eb0) [V]:
`F+0x18 & 0x20` clear: FWD=0x10, BACK=0x20, D594=0x80, D596=0x40; set: FWD=0x20, BACK=0x10,
D594=0x40, D596=0x80; then `F+0x31a & 8` swaps D594/D596. So 0x400/0x800 are side-relative
up/down (evade directions) [V mapping, G meaning]. Scripts use raw 0x40/0x80 for down/up and
0x100/0x200 for forward/back (e.g. `0x0140` = down-forward).
`OPPDIR` (0x5ac598, op 70) = 0x20, or 0x10 if `O+0x28 & 0x80000`, xor 0x30 if
`O+0x31a & 0x10` and O's motion is 0xab9/0xabb [V].

### 2.3 VM registers (globals) [V]

| global | name | meaning |
|---|---|---|
| 0x5ac5b0 | pc | instruction pointer |
| 0x5ac58a | cur | history index being examined (starts at newest, steps back) |
| 0x5ac59c | held | `entry.held` (directions only, `& 0xf0` after a step) |
| 0x5ac59a | press | `entry.new_pressed` (masked, see step) |
| 0x5ac59e | sticky | `entry.sticky_held` (op 69) |
| 0x5ac5a8 | flagsnap | `entry.flags` (ops 66/67) |
| 0x5ac5b8 | last | last accepted `held` value |
| 0x5ac5ba | tol | tolerance mask (op 5) |
| 0x5ac5bc | tolcnt | tolerance changes left (op 5) |
| 0x5ac5be | window | step-backs left (op 13); 0 at run start |
| 0x5ac940 | sp | choice-stack depth (0..32) |
| 0x5ac5c0 + 28*i | stack[i] | {u8 type, s16 cur, u16 held, u16 press, u16 last, u16 tol, s16 tolcnt, s16 window, u32 acc, u32 flagsnap, ptr altpc} |
| 0x5ac588 | listmode | 0 = normal, 1 = pc-list, 3 = pc-list without waits |
| 0x5ac5b4 | plist | pc-list cursor (list mode) |
| 0x5ac5ac | script | "current script" for this frame (C+0x70 or entry 0) |

## 3. Execution model

### 3.1 Per-frame pipeline [V]
`0x198d80` (called once per game frame; skipped while `0x316034 & 4`) for each fighter with
`F+0x18 & 1` and not `F+0x18 & 0x400` (KO):
1. `0x198eb0` sample: pick pad (section 0), compute selectors, write history entry at C+0x12,
   advance head. Press combining (0x199758): a button press (not 0, 7 or 0xf alone) is withheld
   for 1 frame and OR-ed with the next frame's presses, so presses on consecutive frames count as
   simultaneous. When the combined value ends with `stored==5 and held&0xf==4` or
   `stored==1 and no button held`, C flag 0x80 ("tap") is set.
2. `0x1998b0` choose mode and the current script: busy flag 8 = `F+0x20 & 1 or F+0x18 & 0x80`.
   `script = C+0x70`; in mode 0 when not busy, if `script == 0` or `C+0x4c == 0` then
   `script = entry0; C+0x70 = 0`. Modes:

   | mode | condition (first match) | handler |
   |---|---|---|
   | 6 | `!(F+0x20 & 0x10000)` and (`F+0x5b == 0xf` or `F+0x118 != 0`) | 0x19adc8 (struggle/fall states, hard-coded 0x0f0xxxxx requests) |
   | 1 | `F+0x20 & 0x800`, or `F+0x5b == 9 and F+5 < 4` | 0x19aa58 (down / wake-up, hard-coded wake-up ids, entry 0 with 0x2000000) |
   | 2 | `F+0x5b == 3 and F+5 <= 1` | 0x199e58 (-> entry 1) |
   | 5 | `F+0x5b == 0xd` | 0x19ad40 (entry 3) |
   | 7 | `F+0x5b == 0x1b` | 0x19af70 (request 0x1b020000) |
   | 3 | `F+0x24 & 1` | 0x19ac70 (entry 4) |
   | 4 | `F+0x24 & 2` | 0x19acd8 (entry 5) |
   | 0 | otherwise | 0x199e58 (normal) |

3. `0x199a18` dispatch, in this order (first that starts a motion returns):
   a. entry 3 if `0x874ac0 & 0x10`, a new button press, `F+0x2f0 > 0` and `F+10 <= F+0x2f0`.
   a2. if `F+0x20 & 0x80000`, `F+0x1d9 != 0` and a new press: request 0xb000000 directly
      (when `F+0x1d9 & 2`, only while `F+0x12 < F+0x2ee - F+10 - 3`) and return.
   b. if `F+0x298 != 0`: acc = F+0x298, run entry 2 (or request `F+0x29c` directly); clear both.
   c. list mode: cancel lists `C+0x6c` and `F+0x384` (section 3.6); resume `C+0x64` when `C+0x4e` is due.
   d. timed script A (`C+0x78` while `C+0x50 > 0`, decremented each frame, only if `C+8 & 0x10`).
   e. `0x19a458`: G handling: if a new G press without P/K: acc = 1, run `script`; then the
      default guard/stand/crouch request 0x19a5b8 (G held: request 0x4000000 stand guard,
      0x4010000 crouch guard; P/K pressed while guarding -> acc = `(press & 6) | 0x1000000`,
      run `script`).
   f. resume: if `C+0x70 != 0` and `C+0x4c != 0`: wait while `F+10 + 1 < C+0x4c` and
      `F+10 + 1 < F+0x2e8` (input buffer opens at F+0x2e8); then run `script` (from the resume pc)
      and return: while a resume is pending the mode handler does not run.
   g. mode handler (when busy with no follow-up script, mode 0 only re-syncs the cursor) (table 0x390ad8). Normal mode = 0x199e58 -> 0x199f68 / 0x19a0d8: walk every
      history frame not yet processed (from C+0xc to the head; after a gap at most 12 frames back),
      and for each frame try in order:
      1. release events `ev = entry.events & 0xa2aa` != 0 -> acc = `entry.events | 0x8000000`,
         C flag 2, run `script`;
      2. new buttons `b = press & 0xf` != 0 -> acc = `b` (`| 0x4000000` if C flag 0x80), run;
      3. direction change (`held & 0x3c0` and a dir press/release this frame, C flags & 0xc == 0)
         -> acc = 0, run `script` with the lookback floor C+0x10.
      If none matched and the fighter is free: default movement request 0x19a2b8 (stand
      0x1000000, crouch 0x1010000, walk/stance ids from table 0x390b18 by direction).
4. AI hooks (only when `0x5aeb38 != 0`): 0x1a3620(player, F+0x5c), 0x19e1e0 (history feed).

So the VM runs **every frame**, possibly several times (one run per trigger), whether or not the
fighter is idle; while busy it runs the follow-up script in `C+0x70` (string/cancel inputs).

### 3.2 One run: `run(C, script)` = 0x19b168 [V]
Only when `0x315e4c & 4` (fight active). Caller sets `C+0xa` (floor) and acc first.
```
stack[0] = caller's {cur, held, press, flagsnap, acc}   // restored at exit and on depth-0 failure
cur = (C+0xc - 1) & 63          // newest frame
last = held & 0xf0; held = last; press &= 0xf0; tol = tolcnt = window = 0; sp = 0; pc = script
loop while op(pc) < 75:
    r = handler[op](C)
    if r == 0: continue                 // pc already advanced
    if r in (3, 4): r = 0               // stop, nothing matched / deferred
    break                               // r = 1, 2 or 5
if !(C.flags & 8): C+0x8c = cur
restore held/press/cur/flagsnap and acc from stack[0]   // acc changes are local to a run
return r
```
Return codes: 1 = motion requested, consume input (caller: `C+0xe = C+0x10 = C+0xc`);
2 = motion requested, `C+0x10 = C+0xc` only; 5 = op 45 request (no consume); 0 = nothing.

### 3.3 Matching backwards in time [V]
The run starts at the **newest** frame and **steps back** through history. Scripts are therefore
written in reverse input order: the trigger button is in acc, then pad ops check the directions
leading up to it. `step()` (0x19b508):
```
if window == 0 or cur == C+0xa: return fail()
window--; cur = (cur - 1) & 63; e = ring[cur]
flagsnap = e.flags; held = e.held & 0xf0
if cur is inside the current press-combine span: press = e.new & 0xf0; return 0
press = e.new & C+0x48 (0xf1)
if press != (e.new & C+0x4a (0xff)): return fail()   // a P/K press older than the trigger aborts
return 0                                              // re-execute the same instruction
```
`expand(imm16) = (imm16 & 0xff) | (0x100? FWD) | (0x200? BACK) | (0x400? D594) | (0x800? D596)`;
`bit(imm8) = 1 << imm8` for 0..7, 8 = FWD, 9 = BACK, 10 = D594, 11 = D596.
`accept()`: `last = held; tol = tolcnt = 0; pc += 4` (stays on the same frame).
`mismatch()` (0x19b410, held differs from the wanted value):
```
if held == last: return step()          // input unchanged, look further back
if tol == 0: return fail()
if tol == last: if tolcnt < 1 or (held & ~tol): return fail(); tolcnt--; tol = last = held
else if held == 0: last = 0
else if held & ~tol: return fail()
else: tol = last = held; tolcnt--
return step()
```

### 3.4 Backtracking (choice points) [V]
`push` (op 10/11) stores a frame with an alternative pc; `fail()` (0x19b610) pops it:
```
fail(): if sp > 0 and C+0x4c != 0x7fff:
            f = stack[sp]; pc = f.altpc
            if f.type == 0: held, press, flagsnap, last, tol, cur, window = f.*   // op 10
            sp--; return 0                                                     // op 11: pc only
        restore registers from stack[0]; acc = stack[0].acc
        return (C+0x4c == 0x7fff) ? 1 : 3
```
Depth: `sp` increments up to 31; a 32nd push writes slot 32 (overflow bug, keep max 32 slots).
acc and tolcnt are not restored on backtrack.

### 3.5 Resume / follow-up scripts [V]
- `C+0x70` is the "current script". op 1 and op 12 set it (follow-up commands for the motion just
  requested, e.g. the next hit of a string); op 14/16/64 set it to a pc inside the script and set
  `C+0x4c` (frame number to resume at, or 0x7fff = every frame) so the run continues on a later
  frame. op 15/71 clear it. While the fighter is busy (flag 8) the follow-up stays active;
  in mode 0 when free and `C+0x4c == 0` it reverts to entry 0.
- op 16 is the input-buffer wait: `v = F.field + k`; if `F+10 + 1 < v` the run stops with result 1
  and resumes at the next instruction when the motion frame reaches v (or F+0x2e8).
- Timed scripts (op 26): A runs for `C+0x50` frames (0x199a18 d), B is stored in C+0x80/0x52 (use
  not traced) [G].

### 3.6 List mode (cancel lists) [V mechanism, G source]
`0x19ded8(C, list, kind)`: `list` = `{ptr rec, u32}` pairs, 0-terminated. `listmode = 3` if kind 1
and `F+0x31a & 0x20`, else 1. Record (0x19dfa0): `u8 id(bit0 clear-on-use, bit1 = check per
frame)`, `u8 condA`, `u8 condB` (indices into the 6-byte table 0x5161e8 `{u16 value, u16 mask,
u16 kind}`: kind 0 `!(held & value)`, kind 1 `(press & mask) == value`, kind 2 `(held & mask) ==
value`), `u8 holdIdx` (table 0x390c88, as op 43), `u16 holdFrames`, `s16 frameMin`,
`s16 frameMax` (F+10 must be inside), `ptr pclist @0xc`. The pclist is a list of instruction
pointers executed in order: in list mode "advance" means `pc = *(++plist)` instead of `pc += size`,
and flow-control ops end the run. Sources: `F+0x388` (checked per history frame), `F+0x384`,
`C+0x6c`; filled by motion data [G: MOTHEAD]. A first JS port can skip list mode.

## 4. acc ("player+88 state") values

`+0x58` is **C+0x58, the VM accumulator**, not a fighter field (the fighter is C+0x88). The caller
loads a trigger code before each run [V]:

| acc | when (caller) | entry |
|---|---|---|
| 0 | direction pressed/released, no button (0x19afb0) | script (entry 0) |
| 1 | G pressed alone (0x19a458) | script |
| 2 P, 4 K, 3 P+G, 5 K+G, 6 P+K, 7 P+K+G, 8 4th button | new presses `& 0xf`, combined over 2 frames (0x19a0d8) | script |
| `0x4000000 | b` | same, C flag 0x80 "tap" (K+G with G already released, or G tapped and released) | script |
| `0x8000000 | events` | a button/direction release this frame (`events & 0xa2aa`), events = history +0x24 bits | script |
| `0x1000000 | (press & 6)` | P/K pressed while holding G and standing (0x19a5b8) [G: throw inputs] | script |
| `0x2000000 | b` | button in the down state (mode 1) | entry 0 |
| `0x10000000 | b`, `0x40000000 | b` (if F+0x5a & 4) | mode 2; b may be rebuilt from a release matching F+0x20c (op 46) | entry 1 |
| F+0x298 | game-set reaction code | entry 2 |
| `b` | modes 3/4/5 and the F+0x2f0 window | entries 3..5 |

Akira entry 0 dispatches exactly on these: `if acc & 0x8000000 goto release`, then `acc==2,4,6,3,5,7,8,0`,
`0x4000005`, `0x4000001` [V]. The values 0x80000000 / 0x20000000 tested in entry 1 come from a
caller not found [G].

## 5. Opcodes 0..74

`adv(n)`: listmode 0 -> `pc += n`; else `pc = *(++plist)`. `END` = op 0 behaviour (restore from
`stack[sp]`, acc = stack.acc, stop with no match). "list->END" = the op ends the run in list mode.
`rd(p, sz)`: sz 0 s8, 1 u8, 2 s16, 3 u16, 4/5 u32 (unaligned read) [V]. `wr(p, sz, v)`: 2/3 u16,
4/5 u32, else u8 [V]. Field offsets below are into F unless prefixed O or C.

| op | name | size | operands | semantics (all [V] unless marked) |
|---|---|---|---|---|
| 0 | end | 4 | - | restore regs + acc from stack[sp]; stop, result 0 |
| 1 | follow | 8 | a1 ptr | list mode or C.flags&2 -> END. Else restore regs from stack[sp], `C+0x70 = a1`, stop (result 0): sets the follow-up script, no motion |
| 2 | motion | 8 | a1 request | `F+0x5c = a1`; clear C+0x4c, C+0x74, C+0x68, F+0x214, F+0x384, F+0x218; `C.flags |= 0x40` unless F+0x31a & 0x100; stop, result 1 |
| 3 | motion_keep | 8 | a1 request | as op 2, result 2 (does not move the main consume point C+0xe) |
| 4 | pad_eq | 4 | imm16 bits | `t = expand(imm16)`; `held == t` -> accept; else mismatch() |
| 5 | pad_tol | 4 | imm8 count (s8), imm16 bits | `tol = expand(imm16); tolcnt = imm8; pc += 4`; continue if `held == last` or `!(held & ~tol)`, else fail |
| 6 | pad_bit | 4 | imm8 bit | `held & bit(imm8)` -> accept; else mismatch() |
| 7 | pad_nbit | 4 | imm8 bit | `!(held & bit(imm8))` -> accept; else mismatch() |
| 8 | tap_eq | 4 | imm16 bits | `press == 0` -> step(); `press == t and held == t` -> accept; else fail |
| 9 | tap_bit | 4 | imm8 bit | `press == 0` -> step(); `press & bit` -> accept; else step() |
| 10 | push | 8 | a1 alt ptr | list->END. `sp++` (max 32); frame type 0 = all registers, acc, `altpc = a1`; `pc += 8` |
| 11 | push_pc | 8 | a1 alt ptr | list->END. As op 10 but type 1: on failure only pc is restored (keep the scan position) |
| 12 | set_follow | 8 | a1 ptr | normal: `C+0x70 = a1; pc += 8`. List: `t = section.entry6[a1 < count ? a1 : 0]` (a1 is a pointer, so 0 in practice); none -> END; `C+0x70 = t`; adv |
| 13 | window | 4 | imm8 frames (s8) | `window = imm8` (max step-backs for the following pad ops); `pc += 4` |
| 14 | resume_here | 4 | - | normal: `C+0x4c = 0x7fff; C+0x70 = pc; pc += 4`. List: `C+0x4e = 0x7fff; C+0x64 = plist; pc = *(++plist)`. Both: `C.flags |= 0x40; F+0x31a |= 0x100`; continue |
| 15 | resume_clear | 4 | - | normal: `C+0x70 = 0; C+0x4c = 0; pc += 4`. List: clear C+9, C+0x4e, C+0x64; adv |
| 16 | wait_frame | 8 | imm8 size, imm16 k, a1 field | `v = rd(F+a1, imm8) + k` (s16). adv. If `F+10 + 1 < v` and listmode != 3: store `C+0x4c = v, C+0x70 = pc` (list: C+0x4e, C+0x64, C+9), `F+0x31a |= 0x100, C.flags |= 0x40`, stop result 1. Else clear C+0x70 (list: C+9, C+0x64), continue |
| 17 | req_frame_le | 8 | imm8 size, imm16 k, a1 field | `v = rd(F+a1, imm8) + k`; `pc += 8`; fail if `v < F+10 + 1` (i.e. require current frame < v) |
| 18 | clear_timed | 4 | - | clear C+0x50, C+0x7c, C+0x80, C+6, C+7, C+0x78, C+8; adv(4) |
| 19 | goto | 8 | a1 ptr | list->END. `pc = a1` |
| 20 | req_acc_eq | 8 | a1 | `acc == a1` -> adv(8); else fail |
| 21 | if_acc_eq | 12 | a1, a2 ptr | list->END. `pc = (acc == a1) ? a2 : pc + 12` |
| 22 | req_acc_ge | 8 | a1 | list->END. fail if `acc < a1` (u32); else `pc += 8` |
| 23 | req_acc_le | 8 | a1 | list->END. fail if `acc > a1` (u32) |
| 24 | branch_dir | 16 | a1, a2, a3 ptr | list->END. `s = ring[cur].sticky`: `s & FWD` -> a1; `s & BACK` -> a2; else a3 |
| 25 | set_floor | 4 | imm8 | `C+0xa = imm8 ? C+0x10 : C+0xe`; adv(4) |
| 26 | arm_timed | 12 | s16 slot @4, s16 frames @6, a2 ptr | slot 0: `C+0x50 = frames, C+0x78 = a2, C+8 = 0`; else `C+0x80 = a2, C+7 = slot, C+0x52 = frames`; adv(12) |
| 27 | req_bit | 8 | imm8 bit, b2 size, a1 field | require `rd(F+a1, size) & (1<<bit)`; else fail; adv(8) |
| 28 | req_nbit | 8 | same | require bit clear |
| 29 | req_obit | 8 | same | as 27 on O (`F+0x30`) |
| 30 | req_onbit | 8 | same | as 28 on O |
| 31 | ld | 8 | imm8 size, a1 field | `acc = rd(F+a1, size)`; adv(8) |
| 32 | st | 8 | imm8 size, a1 field | `wr(F+a1, size, acc)`; adv(8) |
| 33 | ld_opp | 8 | same | `acc = rd(O+a1, size)` |
| 34 | st_opp | 8 | same | `wr(O+a1, size, acc)` |
| 35 | req_dist_le | 8 | a1 f32 | fail if `F+0x1fc > a1`; distance to opponent [V use as distance in MOTHEAD type 11; unit metres G] |
| 36 | req_dist_ge | 8 | a1 f32 | fail if `F+0x1fc < a1` |
| 37 | req_5a | 4 | imm8 mask | require `F+0x5a & imm8` |
| 38 | motion_if_meter | 8 | a1 request | if `F+0x20 & 0x40` and `r = 0x18eae8(a1 & 0x7fff, 0, 2)` exists and `r.s16@6 <= F+0x202`: `F+0x5c = a1; C+0x4c = 0`; result 1. Else fail [G: resource gate] |
| 39 | req_acc_bit | 4 | imm8 bit | require `acc & (1<<imm8)` |
| 40 | req_acc_nbit | 4 | imm8 bit | require `!(acc & (1<<imm8))` |
| 41 | if_acc_any | 12 | a1 mask, a2 ptr | list->END. `pc = (acc & a1) ? a2 : pc + 12` |
| 42 | if_acc_none | 12 | a1 mask, a2 ptr | list->END. `pc = (acc & a1) ? pc + 12 : a2` |
| 43 | req_held_ge | 4 | imm8 idx, imm16 n | list->END. `T = 0x390c88[idx]` `{ci, mask, dir}`; require `acc & T.mask` and `n <= ring[cur].counter[ci]` and (idx < 8 or `ring[cur].dir == T.dir`); pc += 4 |
| 44 | if_held_ge | 8 | imm8 idx, imm16 n, a1 ptr | list->END. as 43 with counter != 0: goto a1, else `pc += 8` |
| 45 | motion_raw | 8 | a1 n | `F+0x5c = 0x12000000 + a1`; clears C/F request fields; result 5 (no consume) [G: class 0x12] |
| 46 | motion_on_release | 8 | a1 request | `F+0x5c = a1 & 0x3070000; F+0x208 = a1; F+0x20c = acc`; result 1. Later (mode 2) when `held & F+0x20c` no longer covers F+0x20c, `F+0x5c = F+0x208` and `C+0x70 = F+0x210` [V; G: charge/hold moves] |
| 47 | set_release_follow | 8 | a1 ptr | normal: `F+0x210 = a1; pc += 8`; list: adv |
| 48 | req_throwable | 4 | - | list->END. require `!(F+0x20 & 1)`, `!(F+0x1ec & 2)`, `!(O+0x20 & 0x400064c1)`, and if global 0x39099c != 0 also `O+0x24 & 0x8000` [G: opponent free to be thrown] |
| 49 | set_330 | 8 | a1 | `F+0x330 = a1; C+0x4c = 0`; result 1 [G] |
| 50 | req_dirhold_ge_frame | 4 | - | fail if `ring[cur].samedir_frames < F+10` |
| 51 | req_196_ge | 4 | imm8 (s8) | require `s8 F+0x196 >= imm8` [G: Shun drink points] |
| 52 | ld_imm | 8 | a1 | `acc = a1` |
| 53 | add_imm | 8 | a1 | `acc += a1` |
| 54 | req_self_le | 8 | imm8 i, a1 f32 | `v = F.f32[0x140 + 4*(i&3)]`; require `v <= a1` and `F.s16[0x160 + 2*(i&3)] < 0x1001`, else fail [G: distance to ring edge/wall in direction i] |
| 55 | req_self_ge | 8 | same | require `v >= a1` and the s16 check |
| 56 | req_opp_le | 8 | same | as 54 on O |
| 57 | req_opp_ge | 8 | same | as 55 on O |
| 58 | clr_172 | 4 | - | `F+0x172 &= ~1`; adv(4) |
| 59 | motion_alt | 16 | imm8 bit, imm16 pad, a1 req, a2 req, a3 ptr | if `!(0x874ac0 & 0x100)` and `F+0x1f0 & (1<<bit)`: `F+0x5c = a2, C+0x70 = a3`. Else `F+0x5c = a1, F+0x214 = bit, F+0x218 = a2, F+0x21c = imm16, C+0x74 = a3`; result 1 [G: a1 is a generic 0x0e request, a2 the real move; F+0x21c is replayed as pad input in state F+0x5b == 6] |
| 60 | motion_if_female | 8 | a1 req | if `F+0x18 & 0x4000` (set for chars 1,5,10,12,14,15) request a1 (as op 2, result 1); else `pc += 8` |
| 61 | motion_if_male | 8 | a1 req | inverse of 60 |
| 62 | motion_if_char | 8 | imm8 id, a1 req | if `F+1 == imm8` (character id) request a1; else `pc += 8` |
| 63 | escape_count | 4 | - | if `O+0x28 & 0xc0000`: require `s8 F+0x2b5 > 0` and decrement it. Then `F+0x18 = (F+0x18 & ~0x20000000) | 0x10000000`; adv(4) [G: throw escape] |
| 64 | mode_gate | 4 | - | if `!(0x874ac0 & 0x800000)` or `0x39099c < 1` or `F+0x24 & 0x8000`: clear C+0x4c/C+0x70 (list: C+0x4e/C+0x64/C+9), adv(4). Else if `!(0x874ac0 & 0x1000000)`: END. Else `C+0x4c = 0x7fff, C+0x70 = pc` (list variant), `F+0x31a |= 0x100`, stop (result 0) [G: game-mode gated hold] |
| 65 | if_held_le | 8 | imm8 idx, imm16 n, a1 ptr | list->END. `T = 0x390c88[idx]`; if `acc & T.mask` and `c = counter[T.ci]` with `0 < c <= n` and (idx < 8: idx != 3 or c >= 2; idx >= 8: `c + n >= ring[cur].anydir_frames` and dir == T.dir): goto a1; else `pc += 8` |
| 66 | req_flagsnap | 4 | imm8 bit | `flagsnap & (1<<imm8)` -> `pc += 4`; else step() |
| 67 | req_flagsnap2 | 4 | imm8 bit | identical to 66 |
| 68 | if_motion | 8 | imm16 id (s16), a1 ptr | `pc = (F+8 == id) ? a1 : pc + 8` (F+8 = current motion id) |
| 69 | req_sticky_bit | 4 | imm8 bit | require `sticky & bit(imm8)` |
| 70 | req_toward_opp | 4 | - | require `held & OPPDIR` |
| 71 | resume_clear2 | 4 | - | as op 15 but advances with adv(4) |
| 72 | cmd_id | 4 | imm16 id | `0x5ac998[F.player] = imm16` (CTTR only; command-list id 0x20+index) |
| 73 | cmd_id_if | **8** | imm16 id, u16 @4 prev | if the last recorded command of `F+0x30`'s player (0x19e740) == u16@4: as op 72 |
| 74 | cmd_id_sel | **8** | imm16 a, u16 @4 b | op 72 with `F+0x31a & 8 ? b : a` |

Field use in the 35 files (ops 16/17/27..34) [V counts, G names]: F+0x2ea/0x2ec/0x2ee =
hit_start/hit_end/recovery_end of the current motion (charlogic type 1); F+0x2f0 and F+0x12 are the
other frame windows (both 350x, mostly as `wait_frame`), F+8 current motion id, F+0xf0, F+0x10c
(1 = throw connected), F+0x18/0x20/0x1ec/0x1f0/0x318/0x31a state bits (e.g. 0x1ec bit 0 = back
turned to the opponent, used before VFX_TA_DTURN), F+0x197 (read/write counter), O+0x18 bit 10
(KO), O+0x20 bit 23.

## 6. Pad ops and how a motion starts

- Pad ops **never write pad bits**; they only test history entries. The pad is sampled once per
  frame into the ring (section 2.2); the VM reads it. A CPU therefore injects bits **before**
  the VM (C+0x28 or the AI override) and its inputs go through exactly the same recognition,
  including the 2-frame button merge and the window/step-back rules [V].
- Matching starts on the trigger frame and walks back at most `window` frames per pad op
  (`window` is set by op 13; it is 0 at run start, so a pad op before any op 13 can only look at
  the current frame), never past `C+0xa` (last consumed command), and aborts when it crosses a
  P/K press older than the trigger [V].
- op 2 writes the request u32 to **F+0x5c** immediately and stops the run with result 1; there is
  no other gate in the VM. The request is consumed by the motion system (0x18f340 etc.) [V write,
  G timing: same frame]. Requests are either a plain global motion id (low 16 bits, high 16 = 0,
  e.g. 917 AB_031) or a class-coded id `class<<24 | sub<<16 | n` resolved by the motion system
  (seen: 0x01 stand/crouch, 0x02 walk/dash, 0x03/0x05 character banks, 0x04 guard, 0x09, 0x0b,
  0x0e, 0x0f, 0x12, 0x14 throw escape, 0x1b) [V values, G classes].
- When the request comes from a follow-up/buffer (op 16 wait), it is applied on the frame the
  current motion reaches the stored frame (C+0x4c), i.e. input buffering into the cancel window.

## 7. CTRL vs CTTR, difficulty

- Loader [V]: the character load (0x197ad8, called per player slot) relocates whatever is in the
  per-slot buffer `0x564df8[slot]` (0x2800 bytes). The only file names in the ELF are the
  `cttr_<char>.bin` strings (character table 0x4c9c30 + char*0xe8 + 0x34), loaded by name by
  0x1980d8 from 0x1979f8 (character change, reached only via a function pointer 0x197bc8).
  CTRL files are loaded through the normal file-id lists (not traced).
- Content [V]: CTTR = the same command scripts plus ops 72/73/74 that tag each command with its
  **command-list id** (0x20 + index, the id scheme of CMTR_*.DEMO and CHECKCOMMAND_*.BIN), stored
  in 0x5ac998[player] and consumed by 0x19e4c8 (only when F+0x31a & 0x20). Akira: identical motion
  sets; Lau CTRL has three extra PPP strings. So **CTTR = Training "command training"
  variant**, CTRL = normal play (arcade/versus/kumite) [G for the mode, V for the markers].
- Difficulty: none in this VM [V]. Version/option gates that do exist: `0x874ac0` bits 0x10
  (entry 3 window), 0x100 (op 59), 0x400 (4th button), 0x800000/0x1000000 (op 64);
  `0x315e4c & 4` (VM enabled at all).

## 8. Inputs a re-implementation must supply

| input | type / unit | used by |
|---|---|---|
| pad bits per frame per fighter | u16: G1 P2 K4 (8), 0x10 right 0x20 left 0x40 down 0x80 up | history |
| facing / side | bool (F+0x18 & 0x20), evade swap (F+0x31a & 8) | FWD/BACK/D594/D596 |
| current motion frame | s16 frames since motion start (F+10) | 16, 17, 50, resume |
| current motion id | u16 global id (F+8) | 68, 31 |
| motion windows | s16 frames: hit_start 0x2ea, hit_end 0x2ec, recovery_end 0x2ee, 0x2f0, 0x12, buffer start 0x2e8 | 16, 17, resume |
| busy | bool: in a motion that cannot be cancelled (F+0x20 & 1) | mode select |
| state class | u8 F+0x5b (3, 9 down, 0xd, 0xf, 0x1b), F+5, F+0x24 bits 1/2 | mode select |
| distance to opponent | f32 metres [G] (F+0x1fc) | 35, 36 |
| wall/edge distances | 4 x f32 + 4 x s16 (F+0x140, F+0x160) [G] | 54..57 |
| state bit words | F+0x18, 0x20, 0x1ec, 0x1f0, 0x318, 0x31a, 0x5a; O+0x18, 0x20, 0x24, 0x28 | 27..30, 37, 48, 63 |
| character id, gender | u8 F+1, F+0x18 & 0x4000 | 60..62 |
| command set index | s8 F+0x510 | section select |
| misc counters | s8 F+0x196, F+0x197, F+0x2b5, u16 F+0x202 | 51, 31/32, 63, 38 |
| reaction trigger | u32 F+0x298 (+ F+0x29c) | entry 2 |
| outputs | F+0x5c request; F+0x208/0x20c/0x210, 0x214/0x218/0x21c, 0x330, 0x172, 0x18 bits | ops 2,3,38,45,46,49,58,59..63 |

Field reads in ops 27..34 are data driven (`rd(F + offset, size)`), so a port needs an
offset -> value map for the offsets listed in section 5, not a full struct.

## 9. JS skeleton

```js
// one fighter, one trigger
function run(c, script, acc, floor) {
  const v = {pc: script, cur: (c.newest) & 63, acc, sp: 0, window: 0, tol: 0, tolcnt: 0};
  const e = c.ring[v.cur];
  v.held = v.last = e.held & 0xf0; v.press = e.newp & 0xf0; v.flagsnap = e.flags;
  c.floor = floor; v.stack = [snapshot(v)];
  for (;;) {
    const op = s8(code, v.pc);
    if (op >= 75) return 0;
    const r = OPS[op](c, v);          // returns 0 to continue
    if (r === 3 || r === 4) return 0;
    if (r) return r;                   // 1, 2, 5: a request was written to c.fighter.request
  }
}
```
Per frame: push the history entry, choose mode/script (3.1 step 2), then try the triggers in the
order of 3.1 step 3; stop at the first run that returns non-zero and apply the consume rules of
3.2.

## 10. Unknowns
- Callers that load acc with 0x20000000 / 0x80000000 (entry 1) and the writer of F+0x298.
- Meaning of F+0x5b classes, F+5, F+0x24 bits 1/2 (modes 3/4), F+0x2f0, F+0x12, F+0x202, F+0x140/0x160.
- Request class table (how 0x0305xxxx etc. resolve to motions) and the list-mode record source.
- The 4th button (bit 8, option 0x874ac0 & 0x400).
- CPU AI module 0x1a3xxx..0x1a5xxx (difficulty, decision making) and who writes C+0x28.
- Exact CTRL loader (file-id list) and which game modes pick CTTR.

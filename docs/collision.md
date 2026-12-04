# VF4 (PS2 SLUS_203.23) collision: hit spheres, body push, walls, ring-out

Legend: **[V]** read in decompiled code / disassembly or dumped from the ELF or a data file;
**[G]** guess (naming or meaning inferred, not proven). VA = file offset + 0xFF000.
`F` = fighter struct (0x7a8 bytes, `0x879c10 + 0x7a8*side`, from 0x192458), `C` = its collision
record (`F+0x38`, 0x454 bytes, side 0 at 0x8477e0, side 1 at 0x847c34), `O` = the opponent (`F+0x30`).
Data tables: `vf4_out/gameplay/collision.json`, written by
`scratchpad/collision/gen_collision.py` (inputs: the ELF, the `ST_*_COL.BIN` files,
`moves_common.json`, `aki_1.glb`).

## 0. Corrections to fight_rules.md

| item | fight_rules.md | actual |
|---|---|---|
| 0x22b2c8 / 0x22b180 | "sphere-sphere tests" | vector subtract and normalize. 0x11a020 only computes the push **direction** between the fighters [V] |
| sphere tests | - | all body/attack sphere pairs are tested in **0x11a8f0** (swept, 26 x 26) [V] |
| radius source | "not traced" | static per-character table in the ELF: `char_record(0x4c9c30 + 0xe8*id) + 0x38` -> 26 x 20 bytes, copied to `C+900` at round start by 0x1198f0 [V] |
| A[0x358] | "attack sphere multiplier" | = type 4 record f32@8 (player offset 856), default **1.2** (charlogic.md) [V] |
| COMMON motion ids | "json index g" | in the current `moves_common.json` the **`global_id`** field is right (VFX_TD_NORMAL global_id 520 = 0x208, TSUNA_OKOSARE 287 = 0x11f). All ids below are global ids [V] |
| "hit bits 0x380" of the collision record | hit flags | `C+0xc` bits 0x80/0x100/0x200 come from the rope tether 0x11b218 (debug stage only, section 6); hit spheres are `C+0x20` [V] |

## 1. Per-frame order [V]

0x11993c (once per game frame, after motions and poses are updated):

1. **0x119cd0** for each fighter: clear the per-frame fields of `C`, set the attack sphere mask
   `C+0x18`, the wall filter `C+0x54` and the "may be pushed" bit `C+0xc & 1`; then **0x11a210**
   builds the 26 sphere centres and radii. Then **0x11a020** computes the push direction.
2. **0x11a3f8**: swept sphere test 0x11a8f0 (contacts and body push), section 3.
3. 0x11ae78: rope tether (debug stage only). 4. **0x11ac50**: 8 m leash.
5. apply `C+0x364` (sum of 2-4) to both fighters with 0x11cc30 (moves position x/z, all 86 node
   matrices and all sphere centres).
6. **0x11b338**: wall collision and wall hits, section 4.
7. **0x11bee8** -> 0x11c3b0 per fighter: floor probe, landing, ring-out, section 5.
8. **0x143e48**: hit filter 0x143f90 per fighter, then 0x1442c8 / 0x144678 resolve (fight_rules.md).

Contacts used for hits (step 8) come from the sphere positions of step 2, before any push.

## 2. Body spheres [V]

### 2.1 Sphere table and placement
`char_record = 0x4c9c30 + 0xe8*char_id` (ids as in charlogic.md: 0 Akira ... 13 Dural, 14 Ayu).
`char_record+0x10` = weight (Akira 79, Jeffry 111, Dural 200), `+0x38` = sphere table:

```
struct SphereDef { f32 offset[3]; f32 radius; i32 slot; }   // 20 bytes, 26 entries
```

`slot` indexes the fighter's world matrices `F+0x50 + 0x40*slot`, which are the named joints of the
87-name table 0x40ad60 (the same slot/name mapping rig.md describes for 0x183980). Centre =
`offset` transformed by the joint's world matrix (0x227d6c load + 0x2277cc transform). The joint
frames are the MTX1 bind frames (rig.md section 2), which are the glTF joint frames, so in the browser:

```
centre_world = jointNode.matrixWorld * vec4(offset, 1)      // glTF node named `node`
```

Units are metres in both, no scale. The game world is the glTF world (ring floor at y = 4.0, 12.6 on
BAN/YAM; manifest `floor_y` agrees). Checked: Akira's table on `aki_1.glb` in the rest pose puts
sphere 3 at the head (y 1.67), 18/24 at the ankles (y 0.11), 19/25 ahead of the feet (z -0.12,
the model faces -Z) (`check_akira_rest_pose_aki_1_glb` in the JSON).

Layout (identical slots for all 17 tables; offsets and radii differ per character, see JSON):

| sphere | node (glTF name) | Akira offset | Akira r |
|---|---|---|---|
| 0 | k_kosi (hips) | (0.03, 0, 0) | 0.16 |
| 1, 2 | STN_MUNE (chest, +X up the spine) | (0.25, 0, +-0.07) | 0.16 |
| 3 | j_kubi (head) | (0.015, 0, 0.12) | 0.18 |
| 4, 5 | j_kata_r (right upper arm) | (0,0,0), (0.13,0,0) | 0.11, 0.095 |
| 6, 7 | j_ude_r (right forearm) | (0,0,0), (0.165,0,0) | 0.10, 0.095 |
| 8 | k_te_r (right hand) | (0.065, 0, 0) | 0.10 |
| 9..13 | same on j_kata_l, j_ude_l, k_te_l | mirror | |
| 14, 15 | j_momo_r (right thigh) | (0,0,0), (0.2,0,0) | 0.13 |
| 16, 17 | j_sune_r (right shin) | (0.04,-0.08,0), (0.24,-0.05,0) | 0.125, 0.12 |
| 18 | k_asi_r (right foot) | (0.03, -0.02, 0) | 0.12 |
| 19 | k_toe_r (right toes) | (-0.05, 0, -0.03) | 0.11 |
| 20..25 | same on j_momo_l, j_sune_l, k_asi_l, k_toe_l | | |

Right (`_r`) is +X when the fighter faces -Z.

### 2.2 Per-frame centre and radius (0x11a210)
```
swap(C+4, C+8)                      // C+8 = last frame's centres, C+4 = this frame's
for k in 0..25:
    c = M[slot_k] * offset_k
    if c.y < F.ground_y (F+0x70): c.y = F.ground_y + 0.0001
    C+4[k] = c
C+0x374 = max c.y ; C+0x378 = min c.y (only updated when not a new max: code quirk)
s   = (F+0x20 & 0x800) ? 1.3 : 1.0          // 0x800 = launched / airborne-hit state [G]
atk = (F.frame < F.hit_start) ? 0 : C+0x18  // attack mask, see 3.1
for k: r = base_r[k] * s
       if atk bit k: r *= F[0x358]          // type 4 f32@8, default 1.2
       if k == 3 and (F+0x18 & 0x10):  r *= 1.2   // crouching: head sphere bigger
       C+0x3ec[k] = r
```
`F.frame` = `F+10` (s16 motion frame), `hit_start` = `F+0x2ea`, `hit_end` = `F+0x2ec`.

## 3. Hit test and body push

### 3.1 Attack sphere mask (0x119cd0) [V]
```
C+0x18 = 0
if (F.motion_flags (F+800) & 0x4000) and F.frame < F.hit_end:
    C+0x18 = limb_mask[F+0x2ab]          // table 0x4c8778, 43 entries (JSON "limbs")
    C+0x1c = 0x3fffde0                   // set but not read by any routine traced here
```
`F+0x2ab` is type 3 record byte 1, already remapped through the mirror table 0x4c8748 when the
attack was started mirrored (charlogic.md). In the browser: if a mirrored move is played so that
the physical other arm/leg swings, remap the limb id with `mirror_limb` from the JSON.

The attack becomes live separately (0x18fc28, motion phase machine `F+6`) [V]:
phase 1 -> 2 when `frame >= hit_start` sets `F+0x20 |= 0x4000` (only if motion flags & 0x4000);
phase 2 -> 3 when `frame >= hit_end` clears it. So hits can register on frames
**hit_start <= frame < hit_end** (start inclusive, end exclusive). The attack radius multiplier is
applied from hit_start; between motion start and hit_start the limb spheres are already excluded
from body push (3.3).

### 3.2 Swept sphere test 0x11a8f0 [V]
Runs only when both fighters have `F+0x18 & 1` (active). For every pair (i of fighter 0, j of
fighter 1), with `p` = last frame's centres (`C+8`), `q` = this frame's (`C+4`), radii `C+0x3ec`:

```
d0 = pA_i - pB_j                     // separation last frame
dv = (qA_i - qB_j) - d0              // relative motion this frame
a = dv.dv ; if a == 0: skip pair     // quirk: a pair with no relative motion never touches
b = d0.dv ; R = rA_i + rB_j ; c = d0.d0 - R*R
if b*b - a*c < 0: skip
if c > 0 and (c + 2b + a) > 0 and (b >= 0 or a <= -b): skip   // not overlapping at t=0, t=1 or in between
// contact: the segment of relative motion comes within R
npairs++ ; A.C+0x34 |= 1<<i ; B.C+0x34 |= 1<<j
if (A.C+0x18 >> i) & 1 or (B.C+0x18 >> j) & 1: continue          // attack spheres never push
  (a fighter with F+0x24 & 0x2000 uses mask 0 here, so its attack spheres push too)
t = -b/a
D2 = t <= 0 ? d0.d0 : t >= 1 ? d0.d0 + b : d0.d0 + b*t   // t>=1 branch is a code quirk (not +2b+a)
D = max(D, sqrt(D2))
```
Outputs: `C+0x34` (own spheres in contact, both fighters), `C+0x38` = npairs, `C+0x37c` = D.
Equivalent: contact iff the minimum distance between the two centres over the frame's linear
motion is <= R. **D is the closest-approach centre distance, not a penetration depth** [V; it is
what the push uses].

### 3.3 Hit registration (0x143f90 per attacker A, V = opponent) [V]
```
if A.C+0x18 == 0 or !(A+0x20 & 0x4000) or !(A+0x2c & 2): no hit      // not live / already hit once
... V-state filters (fight_rules.md section 1.3: lying, crouch vs high, throws, levels 7/8/9) ...
hit = A.C+0x34 & A.C+0x18            // A's attack spheres that touched ANY of V's 26 spheres
if hit: A.C+0x20 |= hit              // 0x1442c8 / 0x144678 then resolve
```
So the victim side is the full body (all 26 spheres, including V's own limbs, no mask), the attacker
side is the limb mask, the test is swept over one frame, and there is no extra distance, height or
facing precheck in the collision stage (height and facing only matter in the outcome rules of
0x144678). One hit per activation (`A+0x2c & 2`, fight_rules.md).

### 3.4 Push direction 0x11a020 [V]
```
u = A+0x20 | B+0x20 ; m = (A+0x25c > 3 or B+0x25c > 3) ? 0x1040e60 : 0x40820   // combo count > 3
use_residual = (u & m) or (((A+0x31a | B+0x31a) & 0x20) and (u & 0x4000000))
               or A.frame == 1 or B.frame == 1 or A.dist (A+0x1fc) > 1.2
               or ((A+0x28 | B+0x28) & 1)
if use_residual: dir = normalize((A.pos + A.C+0x31c) - (B.pos + B.C+0x31c))
elif u & 0x300000: dir = normalize(A.pos - B.pos)
else: keep last frame's dir        // inside 1.2 m the direction is frozen (no side switching)
```
`pos` = `F+0x84..0x8c` (x, y, z), `F+0x1fc` = horizontal distance between the fighters (0x11d0e8,
updated when > 0.05). `dir` (0x56d498) points from B (side 1) to A (side 0).

### 3.5 Body push 0x11a3f8 [V]
Only if 0x11a8f0 found D > 0. (Special case first: if `u & 0x2000400 == 0x2000400`, the fighter with
`+0x20 & 0x2000000` is lifted by `F+0x360` in y instead (`C+0x368 += F+0x360` when `C+0xc & 1` and
grounded) and nothing else happens; [G] standing on a downed body.)

```
P = dir ; if !(A+0x18 & 8 and B+0x18 & 8): P.y = 0       // y only if both airborne
who = 3 (both)
if A out (A+0x18&0x100): who = B out ? 3 : 2
elif B out: who = 1
elif u & 0x800:  who = A+0x20&0x800 ? (B has it ? 3 : 2) : 1   // launched fighter is not pushed
elif u & 0x4000: who = A attacking ? (B attacking ? 3 : 2) : 1  // the attacker is not pushed
elif both grounded and (u & 0x40400):                          // someone down
     who = !(A+0x20&0x40400) ? 1 : !(B+0x20&0x40400) ? 2 : 3   // the lying fighter is not pushed
k = 0.05
for F in (A, B): if F+0x5b == 2: k += (F+0x5a & 0x40) ? 0.3 : (F+0x5a & 0x20 [and, for A only, !(F+0x5a & 7)]) ? 0.1 : 0
d = A+0x1fc ; if d < 1.0: k += 0.38*(1-d)^2 + 0.24*(1-d) + 0.01*npairs
k += 0.4 for each fighter with F+0x24 & 0x2000
k = k > 1 ? 1 : (k < 0 ? 0.05 : k)
P *= (who == 3) ? D*0.5 : D
if who & 1: v = k*P ; A.C+0x310 += v ; A.C+0x31c = P - v ; if A.C+0xc & 1: A.C+0x364 += A.C+0x310
if who & 2: v = k*P ; B.C+0x310 -= v ; B.C+0x31c = -(P - v) ; if B.C+0xc & 1: B.C+0x364 += B.C+0x310
```
So per frame a pushed fighter moves `k*D` (or `k*D/2` each) away from the other, the unapplied rest
`C+0x31c` only biases next frame's direction. `C+0xc & 1` ("may be pushed", 0x119cd0) is set unless
either fighter has `+0x24 & 0x80`, either has `+0x18 & 0x40000`, or both have `+0x20 & 0x300000`
(throw states [G]). Typical numbers: standing at 0.6 m with 10 contacting pairs, k = 0.05 + 0.061 +
0.096 + 0.10 = 0.31. Bits `+0x5a/+0x5b` are motion class bytes [G].

### 3.6 Leash 0x11ac50 [V]
If `A+0x1fc >= 8.0` (and not game mode 6 with the 0x104e20==2 flag): `v = normalize(B.pos - A.pos)
* (8.0 - dist)` with y = 0 (negative length, i.e. pulls them together); A gets `wA*v`, B gets `wB*v`
into `C+0x34c` then `C+0x364`: (wA, wB) = (-0.5, +0.5); (-1, 0) if B is out of the ring; (0, +1)
if A is out (no-op if both); (-0.2, +0.8) if A+0x20&0x10 and not B; (-0.8, +0.2) if B+0x20&0x10 and not A.

## 4. Walls

### 4.1 Stage collision file `ST_<code>_COL.BIN` [V]
Loaded and relocated by 0x131fa0 / 0x131fe8 (pointers are file offsets), global 0x564dbc.
```
header u32[20]: +0 size, +8 vertices, +0xc polygons, +0x10 grid header, +0x14 cell table,
  +0x18 breakable groups (0 = none), +0x1c/+0x24 moving parts lists (count +0x40), +0x30 polygon
  count, +0x34 cell count
grid: f32 x0, f32 z0, f32 1/cell (0.5 => 2 m cells), u16 nx, u16 nz, u32 ncell; cell = ptr list of polys
polygon (0x3c bytes): i32 state (0 active, 1 disabled/broken), u32 flags, u16 ?, u8 nverts @10,
  i16 pitch @12 (0 floor, 16384 wall, -32768 ceiling), u16 yaw @14 (direction of the normal, 0 = -Z),
  ptr break_group @16, ptr @20, f32 normal[3] @0x18, f32 d @0x24 (plane n.p = d), ptr vert[5] @0x28
flags: 0x100 ring (pitch 0: ring floor; pitch 16384: outward faces of the ring step),
       0x200 wall/fence, 0x1000 with 0x200 on fixed fences/high walls [G], 0x001 breakable,
       0x400 out-of-ring area (floor below the ring, outward faces, arena boundary, ceiling),
       0x80000000 also "out" (only TEST2)
```
All rings are axis-aligned squares centred on the stage record's centre (0, 4, 0) / (0, 12.6, 0):

| code (stage) | ring floor | walls | label |
|---|---|---|---|
| WAV (Palace) | +-4.2 | fence planes +-4.0, y 4.0-5.8, fixed (0x1200) | 8 fence |
| ARE, HBR, SUI, TRA0 | +-5.2 | +-5.0, y 4-10 (0x1200) | 10 high |
| CAV | +-6.2 | +-6.0, y 4-10 | 12 high |
| NYC, CAS | +-6.2 | +-6.0, y 4.0-5.8 (0x1200) | 12 fence |
| ROM | +-6.2 | 24 breakable segments at +-5.85, y 4.0-5.8 (0x201) | 12 breakable |
| DJO, YAM, TRA1 | +-6.2 | 24 breakable at +-6.0 (YAM y 12.6-14.4) | 12 breakable |
| NOH, GDN, UMI, BAN, DUR, VIP, TRA2 | +-7.2 | 4 walls present but `state = 1` (disabled) | 14 open |

Out floors sit 0.1-1 m below the ring (JSON `stage_collision.<code>.summary`). The full polygon lists
are in the JSON (for open stages the disabled walls are kept with `state: 1`).

### 4.2 Sphere vs polygon (0x132910) [V]
Swept test of one sphere from last frame's centre `p` to this frame's `q`, radius r:
```
skip poly if poly.state != 0 and !(mask & 2)
fl = poly.flags
if fl & 0x80000400: test only if mask & 0x40
elif fl & 0x200:    test only if (mask & 0x24) == 4 and ((mask & 0x10) or poly.pitch != 0)
elif fl & 0x100:    skip if poly.pitch == 0 and !(mask & 0x48)        // ring floor not a wall
hit if (n.q - d) < r and (n.p - d) >= -r ; X = point where the segment (p + n r) -> (q - n r) meets
the plane, inside the polygon (edge cross products along n all >= 0); resolved centre = X + r*n;
keep the polygon whose resolved centre is nearest to p.
```
The mask is `C+0x54` (0x119cd0): 5 normally; 7 if `F+0x20 & 0x40000` or `F+0x24 & 0x20000000`
(also tests disabled walls); `|0x10` when down (`+0x20 & 0x400`) and `+0x18 & 0x10000`; 0x40 when
no sphere was over the ring floor last frame (fighter is out: out-area polygons become solid);
0x41 when `+0x18 & 0x40000` or after a ring-out (fences no longer block). Walls are one-sided:
the normal points to the side they block from (ring walls inward, out-area faces outward).

### 4.3 Wall push 0x11b5c4, two passes [V]
For spheres in mask **0x36db18f** = {0,1,2,3,7,8,12,13,15,16,18,19,21,22,24,25} (hips, chest,
head, forearm ends, hands, thighs, shins, feet, toes) with radii `C+0x3ec`:
```
for each sphere: poly = 0x132910(...) ; if none: continue
   track the poly with the largest |resolved - q| as `main`
   if poly.pitch > 0x1000 or poly.flags & 0x200:
       delta = resolved - q
       per axis where poly.normal[axis] != 0: keep the delta component with the largest |value|
push = those per-axis maxima ; if !(F+0x20 & 0x40): push.y = 0     // y only when airborne
if |push| == 0: done
if !(F+0x28 & 4): F.vel.x = F.vel.z = 0 (F+0xa8, F+0xb0)
(wall hit check, 4.4, pass 0 only)
C+0x380 = |push| ; C+0xc |= 0x30 ; C+0x98 = main
pass k stores push in C+0x328 (k=0) / C+0x334 (k=1); 0x11b338 applies it with 0x11cc30 after each pass
transfer to the opponent O (only if O active and !(F+0x18 & 0x40000)):
   F.motion in {0x823, 0x824}: O.C+0x340 += push
   elif C+0x34 != 0 (bodies touching): if F+0x20 & 0x21300600: O.C+0x340 += push
        elif |push| > F.dist: O.C+0x340 += normalize(push)*(|push| - F.dist)
```
Then 0x11b338: if both pushes `C+0x340` point the same way (dot >= 0) each fighter moves by its own;
otherwise (squeezed between wall and opponent) and dist < 1.4, each fighter is moved by `|C+0x340|`
along the push direction rotated by +45 or -45 degrees (0x1017a0, angle 0x2000), picking per fighter
by the sign comparison of the two dot products (slides out sideways) [V structure, G which side].

### 4.4 Wall hit -> KABE / MYA_FENCE reaction (0x11b5c4 -> 0x145570) [V]
Pass 0 only, on the `main` polygon:
```
need: main.state == 0, F+0x18 & 0x10000 (hit knockback in progress [G]), !(C+0xc & 0x1000),
      !(main.flags & 0x400), F.frame < F+0x2ec, !(F+0x24 & 0x2000000),
      and (!(F+0x20 & 0x880) or (F.frame >= F+0x2f2 and F.y - F.ground_y >= 0.8))
if F+0x20 & 0x200000: wall damage = F+0x316 or O+0x188, applied (0x191c98) while frame < F+0x2f6;
     F+0x250 = (F+0x24 bit 31)
over = 0
if main.pitch == 0 and !(F+0x18 & 0x40):        // hit the TOP of a fence/wall (fence-out)
    c = centre of main's 4 vertices; replace c.x (if |c.x| <= |c.z|) else c.z by the fighter's own x / z
    yaw = heading from the fighter to the ring centre, snapped to the dominant axis
    if |yaw - F+0x180| <= 0x4000: q = 2 else q = 0, yaw += 0x8000
    pass-0 push := (c.x - pos.x, 0, c.z - pos.z)  (put the fighter on the fence line)
    F+0x18 |= 0x40000 ; over = 1
else:                                           // hit a wall face
    q from diff = (u16)(F+0x180 - main.yaw) as s16:  q0 |diff| <= 0x2000, q1 0x2001..0x5fff,
         q3 -0x5fff..-0x2001, q2 otherwise      (F+0x180 = knockback heading [G]); push.y = 0
    yaw = main.yaw + q*0x4000
F.facing (F+0xc) = yaw ; F+0x20 &= ~0x100 ; rumble (0x109730, strength 4, or 5 when F+0x258 >= 31)
breaks = (main.flags & 1) and (F+0x250 or (0x874ac0 & 0x10000000 and airborne))
if breaks: 0x133180 sets state = 1 on every polygon of main.break_group; C+0xc |= 0x2000;
           F+0x24 |= 0x20000008, velocities cleared
0x145570(F, q, over | (breaks ? 2 : 0)):
  standing (!(F+0x20&0x440) and !(F+0x18&0x400)):
     light = F+0x318 == 1 or (F+0x318 != 2 and damage F+0x256 < 21 and F+0x258 < 21)
     V request 0x0d010000 + table 0x4e4030[q][light ? 0 : 1]; stun F+0x12 = 0; a global
     freeze counter (0x192478/0x192488) is raised to at least that motion's length + 3 [G name]
  airborne / down: request 0x08080000 + 0x4e4040[q][F+0x20&0x800000 ? 1 : 0]
     if over: table 0x4e4050 instead, and F+0x238/0x240 = normalize(pos.x, pos.z) * f32 0x315ef8
     (outward), F+0x23c = 0x564c40 * s16 0x315ef6 (upward)
  F+0x108 = 120 ; F+0x18 &= ~0x10000 ; effect 0x16f978 (0x2000 when the wall broke, else 0x400)
```
| q | standing light / heavy | air/down | over the fence (air/down) |
|---|---|---|---|
| 0 | MYA_FENCE_W / MYA_FENCE_S | VFX_FENCE_TEST_UTU | CMN_NEW_MOT05 / VFX_FENCEOUT_FRONT |
| 1 | MYA_FENCE_RW / _RS | VFX_TD_NORMAL / VFX_AIR_DOWN_UT | same |
| 2 | MYA_FENCE_BK_FURI | VFX_FENCE_TEST_AO | VFX_FENCEOUT_BF / VFX_AIR_DOWN_UT |
| 3 | MYA_FENCE_LW / _LS | VFX_TD_NORMAL / VFX_AIR_DOWN_UT | same |

The `KABE_*` motions (KABE_ATK_*, KABE_BAK_0) are not referenced by this path (attacker wall moves,
chosen by the input layer [G]); `VFX_RO_KABE_*` belong to ring-out (5.2).

## 5. Floor and ring-out (0x11c3b0) [V]

### 5.1 Floor probe
Per fighter, the ground under the centre: 0x133230 casts a ray down from `pos.y + 0.5` to -1000
(mask 9, or 0x49 when `C+0x48 != 0`) -> `F+0x70` ground height; `F+0x74` = last ground that was
not an out-area floor. For each sphere in **0x32ca94f** = {0,1,2,3,6,8,11,13,15,18,19,21,24,25}
(only {0,3,18,24} = 0x1040009 once ringed out):
```
fy, flags = floor under (c.x, C+0x374 (top sphere y) + r, c.z) ; r' = r + 0.01
if !(flags & 0x80000400):              // over the ring floor
    in_ring++ ; if not out and |c.y - fy| <= r': touching |= bit
else:                                  // over the out area, or nothing (flags 0x400, fy = -1000)
    over_out |= bit ; n_out++
    if |c.y - fy| <= r': touching |= bit ; on_out_floor |= bit
    elif c.y <= F+0x74 + r': hanging |= bit, remember the farthest such sphere x/z in F+0x244/+0x24c
```
Saved: `C+0x40` touching, `C+0x44` on-ring touching, `C+0x48` over_out, `C+0x50` hanging,
`C+0x4c` on_out_floor, `C+0x90` n_out, `C+0x91` in_ring (drives the 0x40 wall mask next frame).
Landing: airborne (`+0x18&8`, not `+0x18&0x40`), touching != 0, `pos.y <= F+0x340 + ground + 0.1`
-> 0x193150 (land).

### 5.2 Ring-out decision
Evaluated unless game mode 3 with sub-mode outside 9..13, `F+0x18 & 0x140`, or `F+0x24 & 0x20000000`
(and skipped while being thrown before the throw's release frame `F+0x2b6` on the ground):
```
trigger = hanging != 0 or (O ringed out and O+0x24 & 0x40000000 and in_ring == 0)
if !trigger or (F+0x18 & 0x48) == 0x48: no ring-out
s = F+0x20 ; mf = F.motion_flags
if s & 0x40000: none
elif (s & 0x300000) and grounded:                    // thrown
     if in_ring == 0 and (s & 0x200000 or F+0x24 & 0x10000000): out = 3
     else out = (mf & 0x400 and frame >= F+0x2f6 - 5) ? 2 : 1
elif s & 0x200: out = 1
elif (mf & 0x400) and frame < F+0x2f2 and !(s & 0x840): out = 1
elif !(s & 0x400) and !(mf & 0x400): out = (s & 0x40 and in_ring == 0) ? 3 : 1
elif n_out > 2:
     if frame >= F+0x2f2 or (s & 0x40): out = in_ring >= 3 ? 2 : (attack motion or (F+0x5a&1 and mf&0x40) ? 3
                                                     : airborne ? 4 : in_ring ? 2 : 3)
     else out = 1
else: none
```
| out | effect |
|---|---|
| 1 | 0x11bf80 with the stage's standing ring-out table (entry +0, or +2 when the opponent is already out) |
| 2 | 0x11bf80 with the down table (entry +4, +6 when `F+0x20 & 0x800000`) |
| 3 | request 0x0c020000 + ring-out flags (0x11bf40) |
| 4 | ring-out flags only |

0x11bf40 = **the ring-out**: `F+0x18 |= 0x100` (out), `&= ~0x10000`, opponent `+0x44` flag 0x20, round
flags `0x315e4c |= 0x48`. 0x11bf80 (out 1/2): outward axis = dominant of `pos - ring_centre`
(x or z), heading `yaw` toward it; if the fighter faces away from it (`|yaw - facing| > 0x4000`) the
"back" entry (+1) is used and `yaw += 0x8000`; for standing ring-outs two side rays at +-0x6000
(0.7 m to 2.7 m) pick a corner variant from the table's 6th list; the fighter is snapped onto the
edge line (x or z of the farthest hanging sphere), `facing = yaw`, request 0x0c010000 + id, then
0x11bf40. Tables (stage record `+0x4c`, `0x451c50` list) [V ids, G naming]:

| table | stages | standing face / back | opp-out variant | down |
|---|---|---|---|---|
| 0x387188 | ROME, CAS, UMI, TRA1, TRA2, DURAL, DJO, GARDEN, NOH, BAN | VFX_RO_BACK1_A / VFX_RO_FRONT1_A | VFX_RO_BACK1_A_T00 / FRONT1_A | VFX_OUT_DW_F00_UM_L, _00_UM_L / _00_DM_L, _F00_DM_L |
| 0x387110 | NYC, AQUARIUM, YAM, WAV, TRA0, VIP, HBR, CAV, ARE, debug | VFX_OUT_TA_F00_FM_L / VFX_OUT_TA_00_BM_L | same | same |

Corner lists: `VFX_RO_KABE_FR/FL/BR/BL(_T00)` (0x387188) and `DMY_VFX_RO_KABE_*` (0x387110).
Summary for an implementation: **a fighter rings out when a low body sphere (hips/chest/head,
forearms, hands, thighs, feet, toes; at most `ground + r + 0.01` high) has its centre outside the
ring floor square and is not resting on the outer floor**, with the outcome chosen by state as
above. On walled stages the wall push (4.3) stops the spheres before the floor edge (walls are 0.2 m
inside the floor edge), so ring-out only happens through broken or disabled walls, or after a
fence-top contact (4.4) has put the fighter over a low fence (`F+0x18 |= 0x40000`, wall mask 0x41).

[G] Voluntary walking off the edge: nothing in this path blocks it (the ring-step faces only
block from outside); if the game prevents it, that is in the movement code (not traced). The four
`F+0x140..0x170` wall/edge ray distances (0x11c3b0 tail, 20 m rays at facing + k*90 degrees, mask 7)
feed the CPU AI.

## 6. Rope tether 0x11ae78 (debug stage only) [V]
Enabled only on stage index 6 (`DEBUG STAGE`, 0x21ae00 sets 0x315f50 = stage == 6). Pulls two
joint points together beyond a runtime length (0.02 * rope value); sets `C+0xc` 0x80/0x100/0x200
(TSUNA_* reactions). Not needed for normal matches.

## 7. Browser implementation checklist
1. Per fighter keep `prev[26]`, `cur[26]` centres (glTF joint world * offset, y clamped to ground).
   Radii from JSON `characters[char_id].spheres`, x1.3 when launched, attack spheres x(type 4 f32@8,
   default 1.2) from hit_start, head x1.2 when crouching.
2. Swept pair test 3.2 (keep the `a == 0` skip and the D formula if you want bit-exact pushes).
3. Hit = live attack (`hit_start <= frame < hit_end`, not yet hit) and any attack-mask sphere in
   contact with any of the opponent's 26 spheres; then fight_rules.md filters/outcome.
4. Body push 3.4-3.5 (direction frozen inside 1.2 m), leash 3.6.
5. Walls: load the polygons from JSON `stage_collision.<code>.polys`, swept sphere tests 4.2 with the
   wall sphere set, push 4.3, wall hit 4.4, breakable groups.
6. Ring-out 5.2 with the probe sphere set; `ring_floor` square from the JSON summary.

## 8. Open
- Meanings of many state bits (`+0x18`, `+0x20`, `+0x24`, `+0x5a/5b`, `+0x180`) are inferred [G].
- The exact selection in the squeezed-sideways case (4.3) and the corner ring-out variants (5.2).
- Where (if anywhere) walking off an open ring edge is prevented.
- `C+0x1c = 0x3fffde0` while attacking has no reader in the traced code.

## 9. Evolution (SLUS_206.16): the same rules at its addresses [V code; PCSX2 rows below]
Evolution keeps sections 4 and 5 with its symbols (RE.md): per frame `rcc_calc_wall_coli_` 0x203580 (4.3-4.4, its
0.8 height as VF4's), `rcc_calc_stage_coli_` 0x202760 (5.1-5.2: probe from y + 0.5, 0.01 touch margin, the sphere
sets 0x32ca94f / 0x1040009, 0.1 landing margin, 20 m edge rays) -> `rcc_set_ringout_main` 0x2030d0 (0.7 / 2.0 side
rays, request 0x0c01xxxx; the speed `ringout_speed` 0x3e8a78 = 0.03) and `rcc_set_kabe_yoroke` 0x1f89d0 (4.4's
0x145570). Differences from VF4:
- **Wall hit light / heavy**: the attack's setup type 36 (`smd_kabe_damage`, F+0x300 damage, F+0x302) picks it: 1
  light, 2 heavy, else light when the victim's damage F+0x23c < 21 and F+0x23e < 21. Tables `kabe_yoroke_mot_tbl`
  0x548b50 (standing, [q][heavy]: MYA_FENCE_W / _S, _RW / _RS, _BK_FURI x2, _LW / _LS), `kabe_down_mot_tbl` 0x548b60
  (air / down, [q][F+0x20 & 0x80_0000]), `kabe_bound_mot_tbl` 0x548b70 (over the fence, with an outward speed
  normalised x f32 0x43e158 and up = the global 0x738470 x s8 0x737840); request 0x0d01xxxx standing, 0x0808xxxx
  else. Rumble 5 when F+0x23e >= 31, else 4.
- **Breakable walls**: a wall polygon with flags & 1 breaks when the victim's F+0x234 is set (by a hit whose type 3
  flags have 0x2000_0000, `rcc_attack_hit_sub` 0x1f9dbc, or F+0x24 bit 31), or under the global 0x747f90 &
  0x1000_0000 when airborne, and `field_break_mesh` 0x220b20 accepts the polygon's break group: then 0x737958 |= 8,
  0x737968 = the group, C+0xc |= 0x2000, the victim's speeds cleared, F+0x24 |= 0x2000_0008. Stage effects:
  `efc_<stage>_fence_*` (ARE, TRA, DJO, YAM, ROM), `tile_break_req` / `stg_break_check` (floor tiles), statues
  (`efc_statue_break_*`).
- **Ring-out tables** (stage record +0x24): `vfx_ringout_mot_tbl` 0x45d9b0 = {normal x5, wall} lists, 0x45d990
  VFX_OUT_TA_F00_FM_L / _00_BM_L ..., 0x45d9a0 DMY_VFX_RO_KABE_*; `vfx_ringout_mot_tbl_low` 0x45da30 = {normal,
  ya_small, ya_large, my_small, my_large, wall} (VFX_RO_BACK1_A / FRONT1_A, BACK1_B / FRONT2_A, BACK2_C / FRONT3_B,
  ..., VFX_RO_KABE_*): Evolution picks a list by the edge [G: the victim's / attacker's ("ya" / "my") height step].
- **PCSX2** (vf4conv8, `re/py/rev3.py` / `ringstate.py`; tests/evo_ps2_moves.json "walls"): training ring types
  (FreeTrn word 0x8fbbc0 -> `TrnStage` 0x4ba7a0): 0 TRA1 glass walls (Akira stops at x -4.55), 1 TRA3 low fence and
  3 TRA2 railing (x -5.47), 2 TRA4 open. Akira backed to the wall, hit by Sarah's jab (10) / 3K (14) -> one frame of
  the hit reaction, then MYA_FENCE_W, lock 0; by her K (21) -> MYA_FENCE_S: the standing light / heavy rule, q 0 (his
  back to the wall), the same on all three walls. On TRA4 the same hits at x -5.8 .. -6.1 leave him standing (no
  hanging sphere: no ring-out). Knocked down into the glass wall or the low fence by Sarah's low dash kick
  (SAR_TA_KI_DSMASH, 28): VFX_TD_NORMAL one frame, then VFX_FENCE_TEST_UTU (`kabe_down_mot_tbl` q 0) ["walls_air"];
  on TRA4 he flies to x -7.0 and lands (no edge reached); a throw at its edge (SAR_PG_RUSH01) carries him to x -7.5,
  no ring-out. Not measured yet: ring-outs, fence-outs, breaking walls (TRA4 has no ring-out within 7.5 m, the
  training walls do not break: VS stages needed).
- **VS stages on PCSX2** (vf4conv9: `re/py/arc9.py` arcade states, the course by `save_enemy_type` 0x737078 written
  first: 0 Aoi -> NOH, 1 Sarah -> ROME, 2 Pai -> AQUARIUM, 3 Lion -> CAS, each its course's first pair; the CPU made idle
  with its F+0x18 |= 4 (robot_open: entry_flag 0x10 / 0x20 -> F+0x18 = 4, a pad-driven fighter; pad 2 at 0); `re/py/req9.py`
  requests Goh's moves through F+0x68; tests/evo_ps2_moves.json "ringouts", "walls", "walls_air"): **ring-out** on NOH (open,
  8.2): the toe kick at x 8.23, Aoi facing Goh (away from the edge) -> two frames later VFX_RO_FRONT1_A (low table entry 1,
  the back one), F+0x18 |= 0x100, the round over; the charged punch's knockdown sliding her to x 8.19 -> VFX_OUT_DW_00_UM_L
  (a down entry). **Walls**: ROME's breakable fence (5.85, Sarah backed to it): toe kick 24 -> MYA_FENCE_S, knee 20 ->
  MYA_FENCE_W, charged punch 45 -> MYA_FENCE_S (light under 21 as the training walls); a knockdown into it and into
  AQUARIUM's 6 m wall -> VFX_FENCE_TEST_UTU. None of these hits broke the fence (vf4conv10
  below: the bit without a knockdown, or a knockdown without the bit). Training is no substitute: a VS
  stage written into `TrnStage` loads with training's ring (floor 5.0) and garbage textures, and on the Metal renderer it
  ran PCSX2 to 22 GB of wired memory; sessions now use the software renderer.

- **Fence breaks** (vf4conv10: `re/py/req10.py`, ROME arcade state; tests/evo_ps2_moves.json "fence_breaks", "ringouts")
  [V code, PCSX2]: `efc_type` 0x732640 is the attacker's F+0x314 = its type 3 record's flags (`smd_attack` 0x1ff95c;
  `rcc_attack_hit` 0x1fa03c stores it, 0x28 instead when the victim's C+0xc & 0x780). `rcc_attack_hit_sub` sets the
  victim's F+0x234 = 1 (and F+0x18 |= 0x1_0000) only in its knockdown branch (s0 != 0 at 0x1f9d54: for a standing victim
  the type 3 flags' 0x400, or the other cases of 0x1f9954..0x1f9c28) when those flags have 0x2000_0000. So a fence
  breaks under a **knockdown hit whose type 3 flags have 0x2000_0000**, no damage threshold (`field_break_mesh`
  0x220b20 sets state 1 on every polygon of the group, always accepting): Goh's JDK_TA_EL_BON2P (0x2142_0404, 20)
  broke ROME's fence at the hit (Sarah backed to it) or 4 frames later when she flew into it from 0.8 m; his toe kick /
  knee (0x2000_0000 without a knockdown), JDK_SY_EL_HOZAN (0x6180_802d: a stagger, K_UFYARA3) and the knockdowns without
  the bit (TAME_02 0x416, KI_TOME 0x42c) did not. At the break: F+0x24 = 0x2000_0008 (cleared again ~29 frames later),
  the victim plays VFX_TD_NORMAL one frame, then `kabe_down_mot_tbl`'s VFX_FENCE_TEST_UTU and bounces back into the
  ring (no ring-out at the break: F+0x24 & 0x2000_0000 skips it); the debris flies (still review/vf4conv10/ps2/
  arc_rom_bon2p_58.png). 0x737968 = the broken segment's number (8 for z -2..0, 9 for 0..2: 24 segments, 2 m),
  0x737958 has 8 for the break's frame only. **After a break** the gap stays (the round): a second BON2P at the same
  segment's middle (z 1.0) knocked Sarah through it to x 6.78, then VFX_OUT_DW_00_UM_L (the ring-out table's down entry
  5) and the round over (sub mode 12); a toe kick there (a stagger, K_MFYARA1) left her standing at x 6.0 (no low
  sphere over the edge 6.2: no ring-out); hits at a segment's edge (z 0) still met the unbroken neighbour (MYA_FENCE_S).
- **CAS's open corners** (vf4conv10, Lion placed at z 5.2 where the corner segments z 4..6 are disabled, state 1):
  the ring-out goes through the corner as on an open ring: Goh's toe kick -> VFX_RO_FRONT1_A (standing, the back entry,
  x 6.76 two frames on), TAME_02 -> VFX_OUT_DW_00_UM_L, BON2P -> VFX_FENCE_TEST_AO at x 6.29 (a touch of the corner's
  edge faces) then VFX_OUT_DW_00_UM_L; the round over each time (still review/vf4conv10/ps2/arc_cas_e_toe_140.png). At
  z 1.0 the same BON2P meets the (unbreakable) fence: VFX_FENCE_TEST_UTU, back in.
- **Fence-out** (over a low fence's top, `kabe_bound_mot_tbl`): not reproduced. The top faces (pitch 0, y 5.8, 0.2 m
  deep) are tested only for a downed victim in knockback (mask 0x10, 4.2) whose sphere comes down onto them; Goh's
  knockdowns near ROME's fence (BON2P, FBODY, KI_TOME, TAME_02, a counter-hit knee K_FCOUNTER then TAME_02 / BON2P)
  lift Sarah's hips to 5.1-5.5 at most and meet the fence's face (VFX_FENCE_TEST_UTU) instead.
  What it takes (vf4conv11, from the code): the victim down (F+0x20 & 0x400) and in knockback (F+0x18 & 0x1_0000) so
  its wall mask has 0x10, falling (F+0x18 & 0x40 clear), and a wall sphere (mask 0x36db18f) swept down across the top
  plane inside its 0.2 m strip, the top then the pass's `main` polygon (the largest push): every sphere above the
  1.8 m fence at the fence line, i.e. hips about 1.9 m or more over the ring floor there. One launch does not reach it
  (knockback, physics.md 4.4: the highest, class 1 / 13 counter, lifts a 50 kg victim's hips by about 0.64 m, from 1.0
  m); a juggle has to. PCSX2 (re/py/req11.py on ROME's arcade state, sessions s11_d..f, 18 runs): the counter-hit
  knee (CMN TA_KI_HIZA_L on Sarah's jab) 1.2-1.9 m from the fence peaks her hips at 1.71 m (y 5.71) at x 5.1-5.3;
  a second knee at that apex (Goh put 0.6 m from her) takes her to x 5.75 at 1.70 m: VFX_AIR_DOWN_UT, then the face
  again (VFX_FENCE_TEST_UTU) and back in (review/vf4conv11/ps2/arc_rom_fo2_knee66_80.png: her legs at the top, the
  body above it); TAME_02 at the apex missed. Not reproduced: no move tried lifts the hips past 1.72 m by the fence.

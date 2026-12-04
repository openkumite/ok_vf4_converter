# VF4 (PS2 SLUS_203.23) movement physics: implementable spec

Legend: **[V]** read in disassembly / decompiled code or dumped from the ELF; **[G]** guess (meaning or
naming inferred, not proven). VA = file offset + 0xFF000. Offsets into the fighter struct (0x7a8 bytes,
array at 0x879c10, `fighter(i)` = 0x192458) are hex. "s" = per-fighter playback speed +0x68 (1.0 in
normal play, see section 7). Angles are s16 binary angles, 65536 = 360 deg. Units: metres and 60 Hz frames.

Data tables are dumped by `scratchpad/physics/dump_physics.py` (run `python3 -I dump_physics.py`) to
`vf4_out/gameplay/physics.json`: constants, the 14 knockback classes, the 17 character records,
turn-rate table, mirror table, and every per-motion type 2 / 5 / 8 / 20 setup record (decoded).

Topics owned by other specs and only referenced here: body push, walls, ring-out, hit spheres
(docs/collision.md); CPU AI (docs/cpu_ai.md); outcome / stun / damage rules (docs/fight_rules.md).

## 0. Corrections to fight_rules.md section 6

| item | fight_rules said | is |
|---|---|---|
| knockback | force sqrt(dmg/30)*30*0.0025*class_mult, "damped by weight param+0x10*0.17+20" | `E = sqrt(dmg/30)*30*0.0025*class.energy_mult` is an **energy**; the speed is `sqrt(E / (weight_kg*0.17 + 20))` (0x147278 calls the real sqrt). Weight is char record +0x10 (Akira 79, Jeffry 111, Dural 200) [V] |
| class table 0x874810 | runtime BSS, source not traced | **copied from ROM 0x4c8860** (14 x 0x30) by 0x143db0 (collision task init). Class 1 is rebuilt on every class-1 hit from class 0 + the attack's type-20 setup record [V]. Layout in section 4.4 |
| hitstop 0x39099c | "the game freezes both fighters" [G] | **nothing freezes.** No code in motion advance, physics, animation or camera reads 0x39099c. It is a global "post-hit window" counter that blocks throws, throw escapes and reversals and is read by the controller VM and the CPU (section 6) [V] |

## 1. Fighter struct fields used by movement [V unless marked]

| off | type | meaning |
|---|---|---|
| +0x0a | s16 | current frame (int) = round(+0x64) |
| +0x0c | s16 | **yaw** (model facing). Forward vector = (sin yaw, 0, -cos yaw); yaw 0 faces -Z |
| +0x0e | s16 | logical facing = yaw + +0x2fa (minus when the motion is mirrored), written by 0x18db48 |
| +0x12 | s16 | hitstun / guard stun counter (fight_rules) |
| +0x18 | u32 | bit 0x8 **airborne (ballistic physics)** [V], bit 0x40 rising (vy >= 0) [V], 0x10000 set by every launch [V], 0x40000 take velocity from +0x238 [V], 0x100 special carry state [G] |
| +0x20 | u32 | state bits [G names, V tests]: 0x1 in action, 0x40 air state (juggle), 0x400 down, 0x800 re-launched in the air, 0x1000000 crouching, 0x100 turn motion (bake +0x2fa into yaw at the next motion start) [V] |
| +0x30 | ptr | opponent |
| +0x34 | ptr | character record 0x4c9c30 + 0xe8*char_id (set by 0x198598) |
| +0x58/+0x5c/+0x60 | u32 | current / pending / incoming motion request `id + (kind<<24)` (kind = byte +0x5b / +0x5f) |
| +0x64 | f32 | frame (float) |
| +0x68 | f32 | playback speed s |
| +0x70 | f32 | floor height under the root (stage query 0x133230, every frame in 0x11c3b0) |
| +0x74 | f32 | floor height used for landing (same, not updated over special surfaces) |
| **+0x78,+0x7c,+0x80** | f32 x3 | **position = motion anchor** (world). On the ground the body is drawn at anchor + R(yaw)*root_translation(anim). In the air it is the root (pelvis) itself |
| +0x84,+0x88,+0x8c | f32 x3 | world position of the root node after animation (0x183980). +0x88 = root height |
| +0x9c..+0xa4 | f32 x3 | previous-frame anchor copy |
| **+0xa8,+0xac,+0xb0** | f32 x3 | **velocity** (vx, vy, vz) in m/frame |
| +0xb4..+0xbc | f32 x3 | one-shot displacement (throws snap to the thrower), zeroed each physics step |
| +0xf8 | s16 | turn target yaw (copy of +0x1f8 unless tracking is frozen) |
| +0x1ec | u32 | relation bits to opponent (bit 0x1: opponent behind me) (0x11d0e8) |
| +0x1f8 | s16 | yaw from my root to the opponent root (0x11d0e8) |
| +0x1fc | f32 | horizontal root distance to the opponent |
| +0x202 | s16 | predicted frames until landing (0x191ad0) |
| +0x220..+0x228 | f32 x3 | **knockback velocity** written by the hit code, copied into +0xa8 by the reaction kind |
| +0x22c,+0x230,+0x234 | f32 x3 | extra-velocity vector e (see 2.2: e.x and e.y are used, e.z is not) |
| +0x238..+0x240 | f32 x3 | carry velocity (setup type 30, walls/fences: collision.md) |
| +0x2a4 | s32 | yaw to force at the next motion start (-1 = none) |
| +0x2e8/+0x2ea/+0x2ec/+0x2ee | s16 | motion length, hit_start, hit_end, recovery_end (charlogic type 1) |
| +0x2f2 | s16 | takeoff frame (default 1) |
| +0x2f4 / +0x2f6 | s16 | landing window start / landing frame (default motion length) |
| +0x2fa / +0x2fc | s16 | facing offset / turn applied at motion start (0x8000 when header flags 0x100 / 0x400000) |
| +0x2fe | s16 | jump airtime in frames (-1 = default) |
| +0x31a | u16 | 0x8 mirror requested for next motion, 0x10 current motion mirrored |
| +0x340 | f32 | landing root height (default 1.0) |
| +0x344 | f32 | vertical knockback multiplier of the *current* motion (default 0 = off) |
| +0x348 | f32 | gravity multiplier (default 1.0) |
| +0x34c,+0x350 | f32 | jump landing target relative to opponent (type 8) |
| +0x53c | ptr | previous-frame snapshot of this fighter ("old" copy) |

Motion-start defaults (0x18ee80 / 0x18eba8) [V]: +0x340 = +0x348 = 1.0; +0x344 = +0x34c = +0x350 = 0;
+0x2fe = -1; +0x2f2 = 1; +0x2f4 = +0x2f6 = motion length; +0x230 = 0; frame = 1, +0x64 = 1.0. The setup
list then overwrites them (type 2 and type 8, section 4.1).

## 2. Position: root motion plus velocity

### 2.1 Anchor model [V]
```
world_root = anchor + R(yaw) * rootT(frame)          (on the ground, 0x183980)
R(a)*(x,z) = (x*cos a - z*sin a,  x*sin a + z*cos a)  (0x1017a0; sin = low word of 0x22ac18)
```
`rootT(frame)` = translation channels of rig node 0 (and the pelvis node 46) of the playing motion, sampled
at time `frame/30` (the motion curves use 1/30 s units). The anchor only moves through velocity, the
one-shot displacement, turning, and the motion-start rebase:

- **Motion start** (0x18eba8 set_motion): unless +0x20 & 0x10, `anchor.x = root.x, anchor.z = root.z`
  (y is kept). Yaw becomes +0x2a4 if set (forced facing after a hit), else yaw +/- 0x2fa if the
  previous motion had +0x20 & 0x100 (turn motions bake their rotation in). [V]
- **First frame of the motion** (0x190240, once, when +0x20 & 8 is clear):
  `anchor.xz = root.xz - R(yaw) * rootT(current frame).xz`, so the body does not pop when the new
  motion's root does not start at the origin. [V code; G that the 0x5aa998+i*0x40 block holds rootT]
- So walking, dashing, stepping and attack lunges move the fighter **only through the animation root**,
  re-based at every motion change. Nothing integrates a walk speed (section 7).

### 2.2 Per-frame integration 0x18e188 [V]
```
v = (vx,vy,vz) = +0xa8 ; e = +0x22c ; r = +0xb4 ; s = +0x68
if airborne (+0x18 & 8):
    d.x = vx + s*(e.x + r.x)
    d.y = vy + s*(e.y + r.y)
    d.z = vz + s*(e.y + r.z)          # e.y, not e.z: original code
    vy  = vy + s*e.y - g*s*(+0x348)    # g = 0.0029944446 (0x564c40)
    +0x18 bit 0x40 = (old vy >= 0)
else if !(+0x18 & 0x40):               # grounded
    d.x = vx + e.x + r.x ; d.y = r.y ; d.z = vz + e.y + r.z
    vy = 0
    k = pow(+0x20 & 0xc00 ? 0.6 : 0.4, s) ; if +0x51c != 0: k = 1
    vx *= k ; vz *= k ; e.x *= k ; e.z *= k
    if +0x18 & 0x100 and frame < +0x2f2: d.x += +0x238 ; d.z += +0x240
    +0x51c == 3: d = (0, +0x524, 0) until frame > +0x51e      (scripted lift)        [G use]
    +0x51c == 1/2: d.xz = (target +0x520 - root) / (remaining frames + 1)             [G use]
else: d = 0 (grounded but still flagged rising)
if +0x28 & 2 and (old.+0x3c & 0x20 and +0x1ec & 0x10  or  old.+0x3c & 0x10 and +0x1ec & 0x20):
    vx = vz = 0                         (stored velocity only)  [G meaning: blocked by opponent]
store v ; r = 0
anchor += s * d
```
Notes [V]: the doubled push `e.x = 2*vx` set by hit and guard reactions (section 5) only exists on world X,
and `e.y` (+0x230, used as extra gravity) also drifts world Z. This is what the code does; a faithful
port keeps it. With s = 1 the air step is plain Euler: `pos += v; v.y -= g*m`.

### 2.3 Facing [V]
Target yaw (0x11d0e8, ROB_COLI task, every frame): `dx,dz = opp.root - my.root` (+0x84/+0x8c);
`dist = sqrt(dx^2+dz^2)`; if dist > 0.05: +0x1fc = dist; if dist > 0.2: `+0x1f8 = atan2(dx, -dz)` (s16).
Back-turned bit +0x1ec & 1 = |+0x1f8 - +0x0e| > 0x4800.

Turn step (0x18e558 chooses a mode, 0x18e920 turns):
```
if +0x18 & 0x100: return
# tracking: copy the target unless frozen
freeze = false
if !(+0x2c & 0x02000008) and opp.+0x106 < 1:
    if opp.+0x20 & 0x4000000 and opp.frame < opp.recovery_end and !(opp.+0x28 & 0x30) and !(+0x28 & 0x40):
        freeze = true ; +0x18 |= 0x20000 ; +0x31a |= 0x800
    elif (motion_flags +0x320 & 0x4000) and !(+0x20 & 0x4000000):        # I am attacking
        if +0x18 & 0x20000: freeze = true
        elif !(+0x31a & 0x20) and frame < recovery_end and !(opp.+0x20 & 0x600)
             and (opp.+0x20 & 0x8001) != 0x8001: freeze = true
if !freeze: +0xf8 = +0x1f8
# mode
if +0x20 & 0x800 or (+0x20 & 0x40400) == 0x400 or +0x2f & 1 or +0x24 & 0x4000000: return
b = +0x2f
mode = b&2 ? 4 : b&4 ? 6 : b&8 ? 7 : choose()
choose():
    if +0x20 & 0x300480: none
    if +0x20 & 0x21000200 and frame < recovery_end: none
    if opp.+0x20 & 0x4000000 and !(+0x2c & 8): none
    if +0x20 & 0x21000200: 5
    elif +0x320 & 0x50000: 4
    elif +0x2d (guard state) != 0: 3
    elif attacking and frame >= recovery_end: 8
    elif !(+0x20 & 1): (+0x20 & 0x1000) ? none : 0
    elif +0x20 & 2: 2
    elif +0x20 & 0x4000000: 0
    elif +0x20 & 4: 7
    else none
turn(mode):
    diff = s16(+0xf8 - +0x0e)
    if |diff| <= 0x5b: return
    if mode != 4 and |diff| > 0x4800: diff = s16(diff - 0x8000)   # keep a back-turned stance back-turned
    step = round(TURN[mode] * s) ; diff = clamp(diff, -step, step)
    if !(airborne and +0x2e & 1): rotate anchor (x,z) about the root (+0x84,+0x8c) by diff
    yaw += diff
```
TURN (0x515c68), deg/frame: mode 0 12, 1 16, 2 8, 3 24, 4 24, 5 8, 6 10, 7 4, 8 2.
So an idle fighter re-faces at 12 deg/frame, a guarding one at 24, during recovery at 2; during the
active part of an attack nothing turns. [V]
Hit reactions also snap the victim: 0x147278 sets `+0x2a4 = +0x1f8` (+0x8000 when hit in the back)
unless the victim is in the air state or the hit type is 14/15, so the reaction motion starts facing
the attacker. [V]

### 2.4 Mirrored motions [V]
A request with bit 0x8000 toggles +0x31a & 8; set_motion copies it to +0x31a & 0x10 (mirrored). For a
mirrored motion:
- animation: 0x188fd0 with table 0x3904c0 negates X of root node 0 and nodes 46, 44, 45, and swaps the
  wrist/ankle targets 40<->41, 42<->43 with X negated (rotations mirrored by 0x188f18). Forward (Z) and
  height are unchanged, so a mirrored step goes the other way sideways, same distance forward.
- logical facing `+0x0e = yaw - +0x2fa` and the baked turn `yaw -= +0x2fa`, `+0x2fc` likewise.
- jump target `+0x34c` (lateral) is negated (0x1941f0); attack angle negated (charlogic type 3).

## 3. Per-frame order [V inside each task, G between tasks]
```
fighter task run 0x18d060 (skipped while paused 0x316034 & 4):
  0x192640: for P0,P1 0x192688: hitstun -1 (not in kinds 6,8,0x16,0x18,0x1a); +0x60 -> +0x5c request
            then throw-pair reconciliation (both fighters' kinds 5/0x15/0x17/0x19/0x10)
  0x18d410:
    for P0,P1: 0x18d580 motion advance
        frame += s (0x18d860, incl. air-sync hold, 4.3); request -> kind init+run (0x192f78,
        set_motion 0x18eba8, setup list); end-of-motion chaining; attack phase; timeline 0x190328;
        first-frame anchor fix 0x190240
    for P0,P1 (not in replay mode 0x315e4c & 0x2000):
        0x18e188 integrate (2.2) ; 0x18e558 facing (2.3) ; 0x18db48 state bits (+0x0e, crouch)
        0x183980 skeleton -> root +0x84 ; face/blink
collision task 0x119938: spheres 0x119cd0 ... body push / walls (collision.md) ...
        0x11bee8 -> 0x11c3b0 per fighter: floor height +0x70/+0x74, ground contact, landing (4.3)
        0x143e48: hit filter 0x143f90, resolve 0x1442c8 / apply_hit 0x144678, throws 0x1452f0
ROB_COLI task 0x11ce3c: hitstop counter -1; per fighter 0x11d0e8 (target yaw, distance,
        frames-to-land +0x202, throw windows); frame advantage +0x18a
```
The fighter task creates COLLISION (TCB 0x844fa8) and ROB_COLI (0x844f58) as children in that order
(0x18cfc8), so the order above is the likely run order [G]. Consistent with it [V]: apply_hit only writes
requests (+0x60) and velocities (+0x220); they take effect in the next frame's fighter task. A hit
detected in frame N therefore starts the reaction motion and its knockback in frame N+1.

## 4. Air: jumps, launches, juggles, landing

### 4.1 Setup records that drive the air phase [V, 0x18f4a8 / 0x18f750]
| type | fields |
|---|---|
| 2 (24 B) | u8@0 -> +0x2e (bit 1: keep anchor x/z on takeoff/landing); u16@2 takeoff +0x2f2; u16@4 +0x2f4; u16@6 landing frame +0x2f6 (raised to +0x2f4); f32@12 landing root height +0x340; f32@16 `f`: +0x348 += f and +0x230 = -f*g; f32@20 vertical knockback mult +0x344 |
| 8 (16 B) | u16@0 airtime +0x2fe; f32@4 target x +0x34c; f32@8 target z +0x350; f32@12 `f`: +0x230 = -f*g |
| 5 (8 B) | s16 launch angle, s16 pad, f32 launch energy. Not run at motion start; read from the *reaction* motion by 0x1458b0 (4.4). Only 6 COMMON motions have one (e.g. VFX_TA_DOWN_04: 0x3500, 1.4) |
| 20 (48 B) | a knockback class record (4.4) used when the attack's class is 1 (41 records) |
| 30 (8 B) | `+0x238 = normalize(+0x238)*f@0`, `+0x23c = g*f@4` (carry, walls) |

### 4.2 Taking off [V]
`0x193100`: if not airborne: `+0x18 |= 0x48; anchor.y = root.y (+0x88)`; unless +0x2e & 1,
`anchor.xz = root.xz`; `+0x20 |= 0x40`. From now on +0x78 is the root itself (0x183980 draws the
model at anchor - R(yaw)*rootT so the animated root lands exactly on it; the animation's root translation
no longer moves the fighter).

**Jump (kind 3, 0x193f78 / 0x194290):** at frame >= +0x2f2 take off, then
```
T = +0x2fe if > 0 else charrec[+0x0c] (50 f) or charrec[+0x0d] (30 f) when request byte +0x5a & 4
vy = (g - +0x230) * T * 0.5 + ((+0x340 + floor) - root.y) / T
if +0x5a & 0x10 (jump at the opponent) and dist > 0.1:
    t = opp.root + R(+0x1f8) * (+/-(+0x34c), 0, -(+0x350)) - my.root   (y = 0, x sign = mirror)
    vxz = t * min(|t|, charrec[+0x14] (3.0 m, Jeffry/Sarah 2.5)) / |t| / T
elif +0x200 (dir -1/0/+1): vxz = dir * (+0x5a & 0x20 ? 0.1 : 0.05) * forward(yaw)
```
While airborne and frame <= 10 (0x390a31) a homing jump re-aims vxz the same way with T replaced by
(+0x2fe - +0x2f2). On landing the jump zeroes v, e (+0x22c..+0x234) and +0x208..+0x210.

**Launch (kind 8, knockdown reaction, 0x195928 / 0x195978):**
```
state 0: play the reaction motion; vy = 0
         if !(V.+0x24 & 0x40) and (+0x20 & 0x2440 == 0 or (+0x20 & 0x2000 and attacking)):
             root.y = max(root.y, floor + LAUNCH_MIN[char])      (0x390a38: 0.87..1.11, Akira 1.0)
         if request byte +0x5a & 2: state 4 (no air phase)
         elif +0x5a & 1: v = 0, land at once (0x193150), state 3
         elif +0x2f2 == -1: state 4
         elif +0x5a & 8: take off now with v = (0, g, 0), state 5 (hover 0x315ef4 = 0 frames)
         else state 1 (same frame)
state 1: when frame >= +0x2f2: take off (0x193100);
         v.xz = (+0x220, +0x228) ; v.y = +0x224   (min(current vy, +0x224) unless +0x18 & 0x10000,
         which every launch sets) ; or v = +0x238.. when +0x18 & 0x40000
state 2: airborne; when landed: frame = +0x2f6, landing sound/dust/rumble, state 4
state 4: when frame >= recovery_end: request kind 9 (down motions) unless +0x20 & 0x40000
```
Ground hits (kind 7, 0x1957b0) and guard (kind 0xa, 0x194c18) copy the velocity in state 0 with no
takeoff: `v.xz = (+0x220, +0x228); e.x = e.z = 2*+0x220`. [V]

### 4.3 Animation sync, landing, bounce
- Air sync (0x18d860) [V]: while airborne and frame > +0x2f4: `rem = +0x2f6 - frame`;
  if rem < +0x202 (frames to land) the frame does not advance (frame -= s); if rem > +0x202 it advances
  1.5x (frame += 0.5*s). Frames to land (0x191ad0) solve `root.y + n*(vy - (n+1)*a/2) = floor + h`
  with `a = g*m*s`, `h = +0x340`, rounded, +1 when off by >= 0.02. Also: when vy < 0, clear +0x18 & 0x40.
- Landing test (0x11c3b0, collision task) [V]: floor = stage height under the root (0x133230; 0 on flat
  stages [G]). For each body sphere of mask 0x32ca94f, contact = |sphere.y - floor(sphere.xz)| <= r + 0.01.
  The fighter lands when **airborne, falling (+0x18 & 0x40 clear), some sphere touches the floor, and
  root.y <= floor + +0x340 + 0.1**. Landing 0x193150: clear +0x18 & 0x40008 and +0x20 & 0x40; unless
  +0x2e & 1: `anchor.xz -= R(yaw)*rootT(frame +0x2f6).xz`; `anchor.y = +0x74` (floor). Velocity is not
  cleared: horizontal speed keeps sliding with the ground damping (0.6/frame in down states), vy is zeroed
  by the ground branch. Practical simplification for a flat floor: land when falling and
  `root.y <= floor + 0x340 + 0.1` [G: drops the sphere test].
- Landing frame snap (0x18d860) [V]: if the previous-frame copy was airborne and this frame is not, and
  the kind matches (or is 0xf), jump the animation to +0x2f6.
- Bounce: there is no physics bounce [V: landing never reflects vy]. The post-landing bounce is in the
  landing animation's root channel [G]. A hit on a low / lying victim (hit type 0xf) uses class angle +0
  (56 deg) and replaces E with class +0x14 (0.075): a ~0.26 m pop (4.4) [V].
- Hitstun does not count down in knockdown kinds 6, 8, 0x16, 0x18, 0x1a (0x192688) [V].

### 4.4 Knockback and launch velocity [V]
`apply_hit` 0x144678 fills a global hit context:
```
ctx.angle  (0x56fab6) = A[+0x2c8] + A.yaw          # throw clash: A.yaw - 0x8000, class 10, dmg 0
ctx.class  (0x56fac4) = &CLASS[A[+0x2ae]]          # 0x874810 + 0x30*class
ctx.E      (0x56fac0) = sqrt(dmg/30) * 30 * 0.0025 * class.energy_mult   # dmg = A[+0x2c2] before CH/air scaling
ctx.flags  (0x56fabc) = outcome bits: 2 counter, 0x800 minor counter, 4 victim in air state, 0x10 KO
```
Velocity 0x147278(V, elev):
```
speed = sqrt(E / (V.charrec.weight * 0.17 + 20))
vy = speed * sin(elev) ; h = speed * cos(elev)
vx = h * sin(ctx.angle) ; vz = -h * cos(ctx.angle)   # away from A along A's facing + attack angle
if V.+0x344 != 0: vy *= V.+0x344
if ctx.flags & 0x10 (KO): vy *= class.ko_vertical_mult ; vx,vz *= class.ko_horizontal_mult
elif V's current request (+0x58) is kind 8 with +0x5a & 8 (hover launch): vy = min(vy, 0)
V.+0x220.. = (vx, vy, vz)
```
Elevation per path:
| path | elev | E |
|---|---|---|
| normal hit 0x1454f8, stagger 0x1457e8, guard 0x145d00, clash 0x146a50 / 0x146bf8 | 0 | E (guard-crush mode 1 and half-damage guard 0x146da8: E*0.5; stagger guard 0x146d08: E*class+0x10) |
| knockdown / launch 0x1458b0 | see below | see below |

Launch (0x1458b0):
```
if reaction motion has a type-5 record (except id 0x135 with class 8/9): elev, E = record     (replace)
elif hit type 0xf: elev = class.angle[+0]; E = class.down_hit_energy      # replace
     # 0xf = victim in air/down state (+0x20 & 0x40400) and: re-launched (+0x20 & 0x800), or was
     # airborne last frame, or already past its landing frame +0x2f6; levels 11/13 give type 0xe
else:
    (a, m) = crouching (V.+0x20 & 0x1000000) ? (+8, +0x24)
           : air (ctx & 4) or V.+0x24 & 0x1000 ? (+4, +0x1c)
           : counter (ctx & 2) ? (+6, +0x20) : (+2, +0x18)
    elev = class.angle[a] ; E *= class.float[m]
    if V.juggle_hits(+0x264) >= 2:                          # option byte 0x3160df = 1 in ROM
        n = count of A.motion in A's last 16 attack motions (ring A+0x278, includes this hit)
        elev = max(elev - 0x600*n, -0x3e00)
if V.juggle_hits > 3:
    floor = elev < -0x3e00 ? 0 : -0x3e00
    elev = max(elev - 0x600*(juggle_hits - 1), floor)
elev = min(elev, 0x3e00)
```
juggle_hits (+0x264) was already incremented for this hit by apply_hit; 0x18db48 resets it whenever
+0x20 & 0xc00 is clear. Class 1 = class 0 with the attack's type-20 overrides
(0x147408: s16 0x8000 and f32 0.0 mean keep).

Knockback classes (ROM 0x4c8860 -> 0x874810), angles in degrees:

| cls | down | normal | air | CH | crouch | Emult | stag | downE | L.norm | L.air | L.CH | L.crouch | KO vy | KO h |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0 | 56.2 | 49.2 | 67.5 | 59.1 | 49.2 | 0.7333 | 1 | 0.075 | 1.5 | 1.3 | 1.9 | 1.5 | 1 | 1 |
| 1* | 56.2 | 71.7 | 43.6 | 85.8 | 64.7 | 0.7333 | 1 | 0.075 | 2.6 | 1.5 | 3.2 | 3 | 1 | 1 |
| 2 | 78.8 | 70.3 | 67.5 | 71.7 | 70.3 | 0.7333 | 1 | 0.075 | 1.8 | 1.3 | 2 | 1.8 | 1 | 1 |
| 3 | 78.8 | 70.3 | 81.6 | 71.7 | 70.3 | 0.7333 | 1 | 0.075 | 1.8 | 1.7 | 2 | 1.8 | 1 | 1 |
| 4 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.7333 | 1 | 0.025 | 0.5 | 0.5 | 0.5 | 0.5 | 1 | 1 |
| 5 | 56.2 | 45.0 | 26.7 | 40.8 | 45.0 | 0.7333 | 1 | 0.075 | 1.1 | 1.3 | 1.3 | 1.1 | 1 | 1 |
| 6 | 56.2 | 39.4 | 28.1 | 43.6 | 39.4 | 0.7333 | 1 | 0.075 | 1.5 | 1.3 | 1.8 | 1.5 | 1 | 1 |
| 7 | 56.2 | 45.0 | 46.4 | 61.9 | 56.2 | 0.5133 | 1 | 0.065 | 1 | 1.8 | 1.2 | 1.9 | 1 | 1 |
| 8 | -73.1 | -73.1 | -73.1 | -73.1 | -73.1 | 0.7333 | 1 | 0.4 | 8 | 8 | 10 | 10 | 1 | 1 |
| 9 | -73.1 | 46.4 | -73.1 | 47.8 | 46.4 | 0.7333 | 1 | 0.4 | 1.1 | 8 | 1.3 | 1 | 1 | 1 |
| 10 | 56.2 | 56.2 | 40.8 | 85.8 | 87.2 | 0.7333 | 1 | 0.075 | 2 | 1.8 | 3 | 3 | 1 | 1 |
| 11 | 56.2 | 45.0 | 52.0 | 47.8 | 45.0 | 0.7333 | 1 | 0.075 | 1.8 | 1.2 | 1.9 | 1.8 | 1 | 1 |
| 12 | 56.2 | 63.3 | 45.0 | 67.5 | 47.8 | 0.5133 | 1 | 0.075 | 3 | 2 | 3 | 3 | 1 | 1 |
| 13 | 56.2 | 71.7 | 43.6 | 80.2 | 64.7 | 0.7333 | 1 | 0.075 | 2.6 | 1.5 | 3 | 3 | 1 | 1 |

(*) the ROM row for class 1 is never used: it is overwritten from class 0 + type 20 on every class-1 hit.
Class 8/9 rows (-73 deg, 8-10x energy) push the victim down: slam / ground-bounce classes [G name]. Exact values,
s16 raw angles and all floats are in physics.json.

Worked numbers (victim 79 kg, class 0) [V formula]: dmg 10 -> speed 0.0308 m/f; dmg 30 -> 0.0406.
Launch dmg 30 normal: speed 0.0497, vy 0.0376, h 0.0325, about 25 frames, 0.24 m apex, 0.8 m travel;
counter: vy 0.048, 32 frames, 0.38 m apex.

## 5. Ground hits and guard: knockback timeline [V]
Hit (kind 7) and guard (kind 0xa) entry in frame N+1: `v.xz = (vx, vz)` from 4.4 with elev 0,
`e.x = 2*vx` (and e.z = 2*vx, unused). Each ground frame k = 0,1,2,... (s = 1):
```
dx_k = 3*vx*0.4^k     dz_k = vz*0.4^k     (0.6^k when the victim is in a down state)
total = 5*vx, 1.667*vz  (sums of the geometric series); 99% done after 5 frames
```
The x/z asymmetry is the original code (2.2). The velocity survives motion changes (set_motion never
clears +0xa8) and simply decays. Duration of the reaction itself is the hitstun / guard stun
(fight_rules section 6). No velocity is given to the attacker on guard or hit [V: no write to A's +0x220].

## 6. Hitstop / freeze [V]
0x147160(A, V, stun) is called with the stun just computed:
```
c = A.col(+0x38).+0x3c
v = (c&0x20 and A[0x2da]!=-1) ? A[0x2da]          # guard override (type 4)
  : (V.+0x20&0x1000000 and A[0x2e0]!=-1) ? A[0x2e0]  # crouching victim
  : (c&2 and A[0x2de]!=-1) ? A[0x2de]                # counter
  : (A[0x2dc]!=-1) ? A[0x2dc]
  : (c&0x200) ? stun+3
  : (c&0x80) ? (A.+0x24&0x200000 ? stun : stun+3)
  : min(stun+3, 34)
if HS(0x39099c) < v: HS = v
```
HS is decremented by 1 per frame in ROB_COLI (0x11ce3c). Kind 9 (down) entry sets HS = 0 (0x195e00);
(unless the opponent has +0x20 & 0x21040e00); 0x195ed8 (rise from down) sets it to
max(HS, rise recovery_end), or the rise's hit_end for rising attacks. Readers: throw/escape windows (0x11d558 clears
+0x1f0/+0x1f4 while HS > 0 unless the opponent has +0x24 & 0x8000), throw/reversal resolution 0x1452f0,
timeline op 24 (0x1912b8, conditional throw branch), controller VM ops 0x19d220/0x19d8d8, CPU AI.
**No fighter freezes and no animation or physics step is skipped**; the camera task (0x107538/0x107640)
does not reference it either. The
only global stop is the pause flag 0x316034 & 4 (and replay mode 0x315e4c & 0x2000, which skips physics).
The global game speed 0x315d18 is 1.0 everywhere it is set (0x10da78 callers) [V].

## 7. Walk, dash, evade, run [V]
Kind 2 (0x1937a0 / 0x193d30) only picks motions from the character's basic-motion table (+0x1e4, index
0x0e+dir, 0x1a/0x1b dash, 0x20..0x26 special) with direction remap 0x515ec8 when back-turned or mirrored.
No kind-2 code writes velocity, +0x230 or +0xb4. Walk, dash, back-dash, crouch-dash, evade (side step) and
run therefore move **only by the animation root** (2.1). 0x1937a0 also uses the opponent distance
+0x1fc: a forward request closer than 1.2 m (and not back-turned) falls back to stance, and 2.0 m selects
a different dash variant (+0x5a = 0xc0). The only non-root
movement in normal play: jump velocity (4.2), knockback (4.4/5), turning about the root (2.3), throw
snapping (+0xb4, kinds 5/6) and wall/fence carry (+0x238, collision.md).

Play speed s: `s = 0x315d18 (1.0)`, times a per-motion factor while a setup type-19 record (+0x36c) is
active: record {u32 flags, s16 end_frame, u8 marker, s8 offset, f32 min, f32 max}; while
frame < end_frame, `s *= clamp((end_frame - frame) / (opp.marker_frame + offset - opp.frame), min, max)`
with marker 1 length, 2 hit_start, 3 hit_end, 4 recovery_end; flags 0x200 always, 0x100 only when the
opponent is attacking with a hit level listed at 0x3909e8[flags & 0xff] (0x18d860 / 0x18d748)
[V code, G purpose: sync counters / parries to the opponent's attack].

## 8. Implementation recipe (browser engine)
1. State per fighter: anchor (x,y,z), yaw, v (x,y,z), e.x, e.y(=+0x230), airborne, rising, frame, motion
   with its type 1/2/8 values, mirrored flag, juggle_hits.
2. Each frame (no hitstop freeze): apply pending hit requests; advance frame (+air sync); on motion start
   rebase the anchor (2.1) and apply forced yaw; run kind logic (jump takeoff/launch velocities); integrate
   (2.2); turn (2.3); evaluate the skeleton: ground `root = anchor + R(yaw)*rootT`, air `root = anchor`;
   floor/landing test (4.3); hit detection (fight_rules); then target yaw / distance (2.3).
3. Knockback: section 4.4 formulas with physics.json classes and character weights; ground victims
   decay at 0.4/frame (0.6 when down), the x component gets the extra 2*vx term.
4. Gravity 0.0029944446 m/frame^2 times +0x348 plus +0x230 extra; land at floor + +0x340 + 0.1 when
   falling.

## 9. Open
- Exact scheduler order of the fighter, COLLISION and ROB_COLI tasks (data flow fits section 3) [G].
- Meaning of +0x51c modes (scripted glides, probably throws) and of +0x28 & 2 velocity cancel [G].
- Floor query 0x133230 on non-flat stages (stage geometry; arenas are flat in practice [G]).
- Which data the 0x5aa998 + 0x40*player block holds (root translation sampled for the rebase) [G].

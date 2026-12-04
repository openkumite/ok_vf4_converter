# VF4 (PS2 SLUS_203.23) fight rules: implementable spec

Legend: **[V]** read in decompiled code / dumped from the ELF; **[G]** guess (naming or meaning
inferred, not proven). VA = file offset + 0xFF000. "A" = attacker, "V" = victim. Player struct
offsets are decimal in charlogic.md and hex here (683 = 0x2ab, 684 = 0x2ac, 706 = 0x2c2, 804 = 0x324).

Main hit routine: **0x144678 `apply_hit(A, V)`** [V], called from 0x1442c8 (per frame, after
collision) for each fighter whose collision record has hit bits 0x380 set. When both hit on the same
frame, the higher scaled damage [0x2c2] wins; on a tie the one further into its motion is processed
first, and both are processed when they are within 50 frames of each other.
Helper functions (all [V]): 0x1460b0 guard dispatch, 0x146160 crouch guard, 0x146348 stand guard,
0x146848 guard reaction, 0x145d90 reaction lookup, 0x1454f8 normal hit, 0x1458b0 knockdown/launch,
0x146e40 hitstun, 0x146fc0 guard stun, 0x147160 hitstop, 0x147278 knockback velocity, 0x191c98
damage and KO.

## 0. Corrections to charlogic.md

| item | was | is |
|---|---|---|
| COMMON motion ids | `global_id` in moves_common.json | **COMMON id g = json `index` g** (the json `global_id` is 1 too high for COMMON only). Checked against 4 code constants: 0x208 VFX_TD_NORMAL, 0x13e->0x13f VFX_DD_NORMALDOWN->_R, the 0x4f4e68 down set. Character banks are correct. [V] |
| type 3 byte 1 `reaction` [0x2ab] | hit reaction id | **attacking limb id**: indexes the sphere mask table 0x4c8778; 0x4c8748 swaps left/right limbs when mirrored [V] |
| reaction selection | - | **type 3 `flags` u32@12 [0x324] & 0x7f** = reaction table index (values above 0x42 count as 0) [V] |
| type 3 u8@3 [0x2ae] | ? | hit-effect / knockback class: indexes a 0x30-byte runtime table at 0x874810 (launch angle, force multipliers). 10 = throw clash. [V use, G content] |
| type 4 u16 x3 [0x2ca,0x2cc,0x2ce] | ? | stun overrides: guard stun, hit stun, counter-hit stun (0 = compute) [V] |
| type 4 i16 [0x2d2..0x2e0] | frame numbers | per-outcome overrides: 0x2d2/0x2d4/0x2d6/0x2d8 set A's recovery_end after hit, CH, guard, crouch hit (0x144598); 0x2da/0x2dc/0x2de/0x2e0 hitstop overrides for guard, normal, CH, crouch (0x147160) [V] |
| type 3 u16@8 [0x2c6] | ? | stun option bits: 1 = no lower clamp, 2 = clamp to the move length, 4/8 = guard stun from the per-level table [V] |

## 1. Per-frame order (one fight frame) [V where noted]
1. Advance motions and timelines. State bits in V+0x20 come mostly from timeline records 4/5 [V].
2. Collision (0x119cd0, then 0x11a210 and 0x11a020): build 26 body spheres per fighter. The
   attacking set is mask `0x4c8778[limb]`, active only while `hit_start <= frame` and the motion
   flags have 0x4000 (attack) [V]. Sphere-sphere tests run in 0x22b2c8 and 0x22b180.
3. Filter (0x143f90): stop if A's attack bit (+0x2c & 2) is already consumed (one hit per
   attack), if V is in a no-hit state, or if the hit level does not fit V's state. Level 1 misses
   a crouching V (V+0x18 & 0x10). Levels 3/5/6 hit a lying V only under special flags. Level 8
   (throw) needs V not crouching and not airborne. Level 7 never hits a V whose level is 5. [V]
4. Resolve (0x1442c8 calls 0x144678), then apply damage (0x191c98).

## 2. Hit detection: simplest faithful approximation
- True model [V]: spheres on 26 bones. Radii per fighter are at collision struct +900 (26 f32),
  copied each frame to +0x3ec. They are ×1.3 when V+0x20 & 0x800, the attack spheres are ×A[0x358],
  and sphere 3 is ×1.2 when +0x18 & 0x10. The limb masks (bit n = sphere n) are below. Where the
  base radii come from (character data) was not traced.
- Approximation for a browser engine [G]: on every frame in `[hit_start, hit_end]` (inclusive
  start; hit_end is exclusive in 0x18def0 `frame < hit_end`), test the limb bone positions of A's
  animation against V's bone capsule. Use a radius of about 0.10-0.15 m per limb sphere and
  0.15-0.25 m for the torso. Fall back to `distance(A,V) <= reach`, with reach taken from the
  limb's maximum extension in the motion. Type 11 distances only change **damage** by distance
  (0x18f7c8), not reach. Type 2 f32 values are motion movement, not reach [G].
- A hits at most once per attack activation (bit +0x2c&2 is cleared on contact) [V].

Limb mask table 0x4c8778 (limb id: sphere bitmask) [V]:
`0:0 1:0x32 2:0x604 3:0xe0 4:0x1c00 5:0x1e0 6:0x3c00 7:0xf8000 8:0x3e00000 9:0xf8000 10:0x3e00000 11:0xf8000 12:0x3e00000 13:0x3ff0 14:0xfc000 15:0x3f00000 16:0x7 17:0x8 18:0x104001 19:0xe 20:0x7 21:0x3ffc000 22:0xe0 23:0x1c00 24:0x1f0 25:0x3e00 26:0x3ffc000 27:0xe38000 28:0xfc1f0 29:0x3f03e00 30:0x32 31:0x604 32:0x104001 33:0x21e 34:0x3ffc000 35:0x3ff0 36:0x3ff0 37:0xfffffff 38:0x10403f 39:0x10460f 40:0x101e0 41:0x403c00 42:0x107ff1`
Mirror swap 0x4c8748 (id -> id when the attacker is mirrored) [V]: 1<->2, 3<->4, 5<->6, 7<->8, 9<->10,
11<->12, 14<->15, 22<->23, 24<->25, 28<->29, 30<->31, 38<->39, 40<->41, 43<->44; the rest map to themselves.
Pairs 3/4 (0xe0/0x1c00) and 5/6 are the two arms; 7..12 are the legs [G naming].

## 3. Outcome decision in 0x144678 [V]
Globals: `lvl = A[0x2ac]` (hit level), `fl = A[0x324]` (attack flags), `dmg = A[0x2c2]`
(already scaled: `dmg = base*(100+s8 A[0x196])/100` when A[0x196] != 0, 0x1922c0; A[0x196] is
probably a handicap or power option [G]).

```
if V.col.flags & 0x780 (throw clash): class=10, dmg=0, fl=0x29
if 8 <= lvl <= 10 (throw / catch):   mark A as throwing (+0x2c|=2), hit type 1, return (throw path, section 7)
if V.col.flags & 0x80 (both hit at once / clash): hit type 13, V motion = table[+08/+0c], stun via 0x146fc0
if V.col.flags & 0x200:              V motion = TSUNA_OKOSARE (0x11f)   [special]
if guard(A,V) handled: return              # section 4
type = 1 (normal)
if V in attack motion (V+800 & 0x4000) and V+0x20 & 1:       # V is mid-attack
    if !(V+0x20 & 4): type=3 COUNTER, dmg += dmg/2   (x1.5), CH flag 2
    else:             type=0x12 (minor CH), dmg += dmg/4 (x1.25), flag 0x800
if V+0x20 & 0x40 (airborne/juggled [G]): type = 6 (7 if counter)
if V+0x20 & 0x800 and lvl != 13 and lvl != 11: dmg /= 2          [V; bit meaning G: in the air after a launch]
if V+0x20 & 0xc00: dmg = round(dmg * A[0x35c])
if fl & (0x2000000|0x4000000|0x8000000) match V flags: type 0x10 (special reaction groups +28/+2c)
if V+0x20 & 0x40 or V.state==0x808xxxx: dmg = round(dmg*0.8)
if V.health <= dmg: KO: type 8 (9 if counter or V+0x20&0x400)
knockdown = V on ground/air states, or dmg >= 30 (0x386d40) unless fl&0x8000, or fl has any of
            0x40000000(+CH) 0x100000(+minor CH) 0x400 0x1000(+CH) 0x80 0x800, or KO
if knockdown: 0x1458b0 (launch; juggle counter V[0x264]++, V[0x266]+=dmg)
elif type==0x10: 0x1457e8 (stagger-type reaction, hitstun at least the motion length)
elif fl&0x800000 (V standing) / 0x1000000 (V crouching) / 0x40000000+CH / 0x100000+minorCH:
      0x146a50(.,.,2) = crumple / guard-crush style reaction (group +08/+0c)
else: 0x1454f8 normal hit
V[0x25c]++ (combo hits), V[0x25e]+=dmg ; then 0x191c98 applies damage
```

## 4. Guard [V]
V guard state byte V+0x2d is computed each frame (0x18def0): bit0 guarding, bit1 crouch guard,
bit2 auto. Guard holds when the guard button is held, V is not in an attack motion (or the motion
allows guarding), and V is not in stun (V+0x12 == 0 for motion-defined guard). Down held gives
crouch guard (pad 0x40). With the auto bit, levels 3, 5, 6 and 12 switch V to crouch guard. V cannot
guard when V+0x1ec & 1 (back turned to A).

| hit level | stand guard (0x146348) | crouch guard (0x146160) |
|---|---|---|
| 0, 1 high | blocked | **whiffs** (returns 1, no effect) |
| 2, 4 mid | blocked | **hit**, except: fl&0x400000 gives a guard-crush (0x146a50) when V.health > dmg (dmg/2 if fl&0x20000); fl&0x40000 gives a stagger guard (0x146d08); fl&0x20000 is blocked with half damage (0x146da8) |
| 3, 5, 12 low | **hit**, unless fl&0x40000 (stagger guard) or fl&0x200000 (guard-crush) | blocked (fl&0x10000 = unblockable; V+0x24&0x20 = low parry 0x146c70) |
| 6 | blocked unless V+0x24&0x10 | blocked |
| 7 | blocked | hit |
| 8, 10 | (throw path) | whiff |
| 9, 11 | (throw / down) | hit |
| any (stand) | fl&0x10000 = unblockable; fl&0x200000 = guard-crush; fl&0x80000 = stagger guard; V+0x24&0x10 = parry (0x146c70) | |

Guard reaction (0x146848, hit type 10): V plays table group +00 (stand) or +04 (crouch) [V].
Guard stun V+0x12 (0x146fc0) [V]:
```
if A[0x2ca] != 0: stun = A[0x2ca]
else if !(A[0x2c6]&8): stun = (dmg>=15 ? 10 : 6) + dmg*2/3
else: stun = (A.recovery_end - A.frame) - GT[lvl][A[0x2c6]&4 ? 0 : 1]
clamp: stun = max(stun,10); if !(A+0x20&0x80) stun = min(stun,26)
```
GT (0x4e3fa0, pairs per level 0..13): `0:(0,0) 1:(4,4) 2:(6,4) 3:(10,8) 4:(6,4) 5:(10,8) 6:(10,10) 7:(4,4) 8-10:(0,0) 11:(10,8) 12:(10,8) 13:(10,8)`
Frame advantage on guard = stun - (A.recovery_end - A.frame), so with the table path A is at -GT.
A gets no special motion on guard. It keeps playing its attack; the only change is the optional
recovery override from type 4 [0x2d6] (0x144598). Guard damage is 0, except 0x146da8 (half) and
guard-crush with the half-damage flag.

## 5. Reaction motion selection (0x145d90) [V]
`tbl = ptr[0x386fe0 + 4*(fl & 0x7f)]` (67 tables, each 20 groups of 4 s32 COMMON motion ids).
Overrides before the group switch: V+0x20&0x8000000 uses 0x4f4da8 {VFX_SUI_AGR_DW_F x2, _B x2};
V+0x20&0x10000000 uses 0x4f4db8 {SA_DOWN_B x2, SA_DOWN_BR x2}; V+0x24&0x40 uses 0x4f4dc8
{SUI_DWZZ_F x2, _B x2} (special states, probably water or stun [G]).

Group by hit type (stand = V+0x20 bit 0x2000 clear, crouch = set [V use, G name]):

| hit type (A+0x115) | group stand / crouch |
|---|---|
| 10 guard | +00 / +04 (+04 when V crouch-guards) |
| 13 clash / guard-crush | +08 / +0c |
| 11, 12 stagger guard / half-damage guard | +10 / +14 |
| 1, 0x12 normal | +18 / +1c |
| 3, 4, 5 counter | +20 / +24 |
| 0x10 special | +28 / +2c |
| 2 knockdown (A+0x10c & 2 = counter: +38/+3c) | +30 / +34 |
| 14 ground hit (lvl 11/13 on a lying V) | table 25 (0x4f1928) +30, column 0 (or 2 if V+0x20&0x800000 or V+0x18&0x200) |
| 15 hit while lying / in down state | +40, column as for 14 |
| 6, 7 airborne | +44 |
| 8 KO | +48 |
| 9 KO (counter or lying) | +4c |

Column (types other than 14/15): `c = (fl&0x100 ? 1:0) + (V+0x1ec&1 ? 2:0)`, then `c ^= 1` if A is
mirrored (A+0x31a&0x10), and `c ^= 1` if V is mirrored (V+0x31a&8). Columns 2/3 are "hit in the
back" (the names carry _B_/BK). Bit 0 is the left/right side of the hit.
Post-fixups: id 0x208 (VFX_TD_NORMAL) becomes 0x4f4e68[k] {VFX_TD_NORMAL, VFX_SD_NORMAL,
VFX_AIR_DOWN_UT, VFX_AD_NORMAL_R}, where k = crouch?1:0, or by height (V.y - floor <=
fighter param +0x28 gives 1) when airborne; +2 if V+0x20&0x800000. Id 0xca (SY_HI_B_DOWN_UT)
becomes k=2, or 3 when the height is <= 0.65. Id 0x13e becomes 0x13f under the same flags.
The motion request is `V+0x60 = id | kind<<24` (kind 7 hit, 8 knockdown, 0xa guard, 0xd clash,
0x11 stagger) [V]. A large id (65662/65663 in table 0) is not a motion: low 13 bits = id [G].

The full tables are in the appendix.

## 6. Hitstun, hitstop, knockback [V]
Hitstun V+0x12 (0x146e40, normal and knockdown):
```
s = (CH ? A[0x2ce] : A[0x2cc]); if V crouching and A[0x2d0]: s = A[0x2d0]
if s && !(A[0x2c6]&2): return s
s = dmg*4/5 + 8
if V+0x20&0x400 (down) or (V+0x20&0x40000 and lvl==11): return s
rem = A.recovery_end - A.frame
if A[0x2c6]&2: s = max(s, A.recovery_end - A.hit_start)
else: s = min(s, rem+6); if !(A[0x2c6]&1) && !(A+0x20&0x80): s = max(s, rem-2)
```
So **hit advantage is clamped to [-2, +6]** unless overridden by type 4 [V].
Hitstop (0x147160): `max(current, override or min(stun+3, 34))` frames; the override comes from
A[0x2da..0x2e0]. The game freezes both fighters (global 0x39099c) [V; freeze semantics G].
Knockback (0x147278): force = sqrt(dmg/30)*30*0.0025*class_mult. The velocity is split by the
attack angle A[0x2c8] + A facing and set in V+0x220..0x228, damped by fighter weight (param
+0x10 *0.17 + 20). Launch vertical speed on knockdown comes from the class angle minus
0x600*(juggle hits-1) after 3 hits, clamped to ±0x3e00 [V].

## 7. Damage, health, KO, throws
- Health V+0x10 (s16); max V+0xec comes from an option table at 0x4fdd10: **161, 181, 201, ... 401**
  (index = energy option) [V]. Training mode (game mode 1) uses 9999 [V]. The default option index
  was not found; arcade 200 means **201** is likely [G].
- Damage applied (0x191c98) [V]: `d = V[0x256]`. If juggle hits V[0x264] >= 4: `d = round(d *
  0.8^(hits-3))`. `health -= d`; if V+0x24&0x200 (cannot die), health = max(health, 1). When health
  <= 0: health = 0, V+0x18 |= 0x400 (KO), a round-end flag (0x315e4c |= 0x28) is set, and A+400 |=
  0x80000. Totals: V+0x258 damage taken, A+0x25a damage dealt.
- Counter hit ×1.5 (×1.25 late), airborne-launched ×0.5, the 0.8 case, distance damage (type 11),
  and handicap scaling are covered above [V].
- Throws [V for the data path, G for the flow]: an attack with lvl 8..10 that touches only sets A
  "throw connected" (A+0x115=1, +0x10c=1). The throw motion's type 6 record then gives
  `victim_motion` (V plays it, a *_YA motion whose type 7 record sets V[0x2b5]=1) and `damage`
  (same scaling as 0x1922c0, also added to A[0x188]). Throws can be escaped only through the
  branch lists (not decoded). A throw clash (both throw on the same frame, V.col&0x780) gives class
  10, zero damage, a hit type 13 reaction (group +08/+0c) on both, and the winner by
  priority 0x18c (0x1442c8) [V].
- Knockdown and rise: knockdown reactions (groups +30..+3c) chain through their own next_motion
  (type 0) records to VFX_TA_DOWN_* or lying motions. Rises are VFX_DS_* (DS = rise in place) and
  VFX_DT_* (direction) / RISE_KI_* (rising kick). They are picked by the CTRL/input layer, not by
  0x144678 [G].

## 8. Movement and round flow
- Round time option table 0x4fdcf8: **900, 1800, 2700, 3600, 7200** (frames: 15/30/45/60/120 s at
  60 fps) [V values, G unit]. Energy option at 0x4fdd10 (above). Round count is in option byte
  0x56fac8 (+2) + 1 [V]; the default is likely 3 rounds to win (best of 5) [G].
- Ring-out, walk/dash speeds and push separation were **not** decoded. The walk/dash motions
  (VFX_TA_WALKF, VFX_TA_DASHF, ...) carry their displacement in the animation root plus type 2/8
  records (type 8 `push` f32 x3 [844,848,560] is the best candidate for the push/separation
  impulse) [G]. A practical approach: take the speed from the motion root translation and keep the
  fighters at least 2 x torso radius apart [G].
- 0x11a020 uses 1.2 (0x316314) as a fighter distance threshold for collision handling [V value].

## 9. Open
- The meaning of most V+0x20 / +0x18 / +0x24 state bits is inferred from use ([G] in the text).
- The class table 0x874810 is runtime (BSS): its source data was not traced.
- The throw input/escape flow, ring-out, and default option values were not traced.

## Appendix A. Reaction table usage over all MOTHEAD attack records [V]
| idx | uses | example attack |
|---|---|---|
| 0 | 272 | AOI_FRMK_PU |
| 1 | 177 | AOI_KI_00 |
| 2 | 14 | BLK_MDR2_BR |
| 3 | 72 | PAI_KPK |
| 4 | 61 | AOI_PP_CHOP |
| 6 | 12 | BLK_KWN_BK_MKI |
| 7 | 106 | AI_JU_KI_S_00_TSU |
| 8 | 23 | PAI_LSTEP_SKI |
| 9 | 41 | AI_SY_PU_SYO_L2 |
| 10 | 88 | AI_SY_KI_SYO_L2 |
| 11 | 39 | AOI_TAIDO_KICK |
| 12 | 103 | AI_SY_KI_CYC_00_M |
| 14 | 10 | JEF_TA_IKAKU_P |
| 15 | 2 | AKI_YOKETETU |
| 16 | 3 | KAG_TP_462 |
| 17 | 19 | AOI_WHAND |
| 18 | 26 | RYOUSHI |
| 19 | 4 | JEF_WFP_101_VF3_03 |
| 20 | 17 | AOI_TA_BK_MOUKO |
| 21 | 5 | RM_LKRPLP |
| 22 | 171 | AI_TATE_PU_00 |
| 24 | 24 | AOI_DWN_CHOP |
| 25 | 28 | AIDA_021_MISS |
| 27 | 73 | AIDA_031_MISS |
| 29 | 42 | AI_TA_KAWARA |
| 31 | 11 | PAI_SK_KI_L |
| 32 | 35 | AOI_HIJI_ROLL |
| 33 | 4 | JEF_TRN_PU_02 |
| 34 | 27 | DMY_PAI_TA_KI_BROLL_ROT |
| 36 | 1 | VFX_ST_CM_SKP_DHAMMER |
| 37 | 6 | SHU_TA_CM_UMAKICK |
| 39 | 1 | TS_PU_SYO_L_WN |
| 40 | 8 | DUR_PU_YOUHOU |
| 41 | 3 | TB_012 |
| 42 | 2 | AK_GU_HAZUSHI |
| 43 | 20 | B_UPPERKNEE |
| 45 | 16 | AOI_TA_KI_MK_VFX |
| 46 | 23 | PAI_TA_KI_LL_B |
| 47 | 2 | KAG_SYO_KKT |
| 48 | 13 | CMN_KAKATOOTOSHI_MUE |
| 49 | 1 | KAG_GA_HAPA |
| 50 | 1 | AOI_PU_KASANE_1 |
| 51 | 1 | AOI_PU_LOWATK |
| 52 | 20 | PAI_MEI_OI_P_B4 |
| 54 | 5 | LAU_LYOKE_MDPU |
| 58 | 1 | AKI_TA_MOUKO_TC |
| 59 | 4 | JAC_NEW_MOT01 |
| 60 | 1 | AK_TA_KBK_HANDS |
| 61 | 1 | KABE_ATK_3 |
| 64 | 2 | BLK_FA_LB_K |
| 65 | 2 | PAI_MEI_OI_P_B3B |
| 66 | 1 | WOL_BODY |

#### Reaction table 0 (VA 0x4ef9e8) - used by 272 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_TA_PU_00 (297) | VF3_GU_TA_PU_01 (298) | VF3_GU_TA_PU_01 (298) | VF3_GU_TA_PU_00 (297) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +14 type 11/12 crouch | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +18 normal hit stand (1, 0x12) | K_UFYARA1 (123) | K_UFYARA1 (123) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +1c normal hit crouch (1) | K_UFYARA1 (123) | K_UFYARA1 (123) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +20 counter hit stand (3/4/5) | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +24 counter hit crouch | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +28 special 0x10 stand | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +2c special 0x10 crouch | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 65662 (65662) | 65663 (65663) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 1 (VA 0x4efb28) - used by 177 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_TA_KI_L (295) | VF3_GU_TA_KI_R (296) | VF3_GU_TA_KI_R (296) | VF3_GU_TA_KI_L (295) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | K_ULG_YORO (131) | K_URG_YORO (133) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | AT_SRCHU (18) | S_SLCHU (253) | VFX_SYA_YORO_MDL (392) | VFX_SYA_YORO_MDR (394) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | SY_HI_R_JAK (219) | SY_HI_L_JAK (215) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +1c normal hit crouch (1) | SY_HI_R_JAK (219) | SY_HI_L_JAK (215) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +20 counter hit stand (3/4/5) | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +24 counter hit crouch | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +28 special 0x10 stand | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 2 (VA 0x4efc68) - used by 14 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VF3_H_H_PU_L_00 (748) | VF3_H_H_PU_R_00 (749) | K_UBYARA1 (107) | K_UBYARA1 (107) |
| +1c normal hit crouch (1) | VF3_H_H_PU_L_00 (748) | VF3_H_H_PU_R_00 (749) | K_UBYARA1 (107) | K_UBYARA1 (107) |
| +20 counter hit stand (3/4/5) | SY_HI_F_JAK (209) | SY_HI_F_JAK (209) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +24 counter hit crouch | SY_HI_F_JAK (209) | SY_HI_F_JAK (209) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +28 special 0x10 stand | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 3 (VA 0x4efda8) - used by 72 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_MAWASHI_L (361) | VFX_GUTA_MAWASHI_R (362) | VFX_GUTA_MAWASHI_R (362) | VFX_GUTA_MAWASHI_L (361) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) |
| +08 guard-crush stand (type 13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +14 type 11/12 crouch | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +18 normal hit stand (1, 0x12) | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +1c normal hit crouch (1) | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +20 counter hit stand (3/4/5) | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +24 counter hit crouch | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +28 special 0x10 stand | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +2c special 0x10 crouch | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +30 knockdown stand (2) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +34 knockdown crouch (2) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +38 knockdown CH stand | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +3c knockdown CH crouch | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +48 KO (8) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +4c KO (9) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |

#### Reaction table 4 (VA 0x4efee8) - used by 61 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLP_YORO (730) | VFX_MDLP_YORO (730) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 5 (VA 0x4f0028) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | S_SLJAK (257) | AT_SRJAK (21) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +18 normal hit stand (1, 0x12) | SY_MD_R_JAK (242) | SY_MD_L_JAK (240) | SY_MD_B_JAK (233) | SY_MD_B_JAK (233) |
| +1c normal hit crouch (1) | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +20 counter hit stand (3/4/5) | SY_MD_R_ZURE (243) | SY_MD_L_ZURE (241) | SY_MD_B_YORO (234) | SY_MD_B_YORO (234) |
| +24 counter hit crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 6 (VA 0x4f0168) - used by 12 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +14 type 11/12 crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +18 normal hit stand (1, 0x12) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +2c special 0x10 crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 65849 (65849) | 65849 (65849) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 7 (VA 0x4f02a8) - used by 106 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +14 type 11/12 crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +18 normal hit stand (1, 0x12) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +2c special 0x10 crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 65849 (65849) | 65849 (65849) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 8 (VA 0x4f03e8) - used by 23 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_TA_KI_L (295) | VF3_GU_TA_KI_R (296) | VF3_GU_TA_KI_R (296) | VF3_GU_TA_KI_L (295) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) |
| +08 guard-crush stand (type 13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +14 type 11/12 crouch | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +18 normal hit stand (1, 0x12) | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +1c normal hit crouch (1) | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +20 counter hit stand (3/4/5) | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +24 counter hit crouch | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +28 special 0x10 stand | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +2c special 0x10 crouch | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +30 knockdown stand (2) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +34 knockdown crouch (2) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +38 knockdown CH stand | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +3c knockdown CH crouch | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +48 KO (8) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +4c KO (9) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |

#### Reaction table 9 (VA 0x4f0528) - used by 41 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | K_LFG_YORO (93) | K_LFG_YORO (93) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | S_SLJAK (257) | AT_SRJAK (21) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +18 normal hit stand (1, 0x12) | VF3_H_L_PU_00 (752) | VF3_H_L_PU_00 (752) | VF3_TU_YR_BK_GE_SP (307) | VF3_TU_YR_BK_GE_SP (307) |
| +1c normal hit crouch (1) | VF3_AK_H_L_PU_02 (292) | VF3_AK_H_L_PU_02 (292) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | SY_LO_F_JAK (224) | SY_LO_F_JAK (224) | VF3_TU_YR_BK_GE_SP (307) | VF3_TU_YR_BK_GE_SP (307) |
| +24 counter hit crouch | VF3_AK_H_L_PU_02 (292) | VF3_AK_H_L_PU_02 (292) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | SY_LO_F_KOKERU (226) | SY_LO_F_KOKERU (226) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 10 (VA 0x4f0668) - used by 88 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | K_LFLG_YORO (95) | K_LFRG_YORO (98) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | AT_SRCHU (18) | S_SLCHU (253) | VFX_SYA_YORO_MDL (392) | VFX_SYA_YORO_MDR (394) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VF3_H_L_KI_L_00 (750) | VF3_H_L_KI_R_00 (751) | VF3_H_L_KI_R_00 (751) | VF3_H_L_KI_L_00 (750) |
| +1c normal hit crouch (1) | VF3_H_L_KI_L_01_N (300) | VF3_H_L_KI_R_01_N (301) | VF3_SY_YR_BK_GE_L (304) | VF3_SY_YR_BK_GE_R (305) |
| +20 counter hit stand (3/4/5) | SY_LO_R_JAK (230) | SY_LO_L_JAK (227) | SY_LO_L_JAK (227) | SY_LO_R_JAK (230) |
| +24 counter hit crouch | VF3_H_L_KI_L_01_N (300) | VF3_H_L_KI_R_01_N (301) | VF3_SY_YR_BK_GE_L (304) | VF3_SY_YR_BK_GE_R (305) |
| +28 special 0x10 stand | VFX_TS_LL_KUZURE (523) | VFX_TS_LL_KUZURE (523) | VFX_TS_LL_KUZURE (523) | VFX_TS_LL_KUZURE (523) |
| +2c special 0x10 crouch | VFX_TS_LL_KUZURE (523) | VFX_TS_LL_KUZURE (523) | VFX_TS_LL_KUZURE (523) | VFX_TS_LL_KUZURE (523) |
| +30 knockdown stand (2) | VFX_TD_RL_NORMAL (522) | VFX_TD_LL_NORMAL (519) | VFX_TD_LL_NORMAL (519) | VFX_TD_RL_NORMAL (522) |
| +34 knockdown crouch (2) | VFX_TD_RL_NORMAL (522) | VFX_TD_LL_NORMAL (519) | VFX_TD_LL_NORMAL (519) | VFX_TD_RL_NORMAL (522) |
| +38 knockdown CH stand | VFX_TD_RL_NORMAL (522) | VFX_TD_LL_NORMAL (519) | VFX_TD_LL_NORMAL (519) | VFX_TD_RL_NORMAL (522) |
| +3c knockdown CH crouch | VFX_TD_RL_NORMAL (522) | VFX_TD_LL_NORMAL (519) | VFX_TD_LL_NORMAL (519) | VFX_TD_RL_NORMAL (522) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_RL_NORMAL (522) | VFX_TD_LL_NORMAL (519) | VFX_TD_LL_NORMAL (519) | VFX_TD_RL_NORMAL (522) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 11 (VA 0x4f07a8) - used by 39 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | K_LFG_YORO (93) | K_LFG_YORO (93) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | K_LFG_YORO (93) | K_LFG_YORO (93) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_LO_F_KOKERU (226) | SY_LO_F_KOKERU (226) | SY_LO_F_KOKERU (226) | SY_LO_F_KOKERU (226) |
| +14 type 11/12 crouch | SY_LO_F_KOKERU (226) | SY_LO_F_KOKERU (226) | SY_LO_F_KOKERU (226) | SY_LO_F_KOKERU (226) |
| +18 normal hit stand (1, 0x12) | SY_LO_F_JAK (224) | SY_LO_F_JAK (224) | SY_LO_B_JAK (221) | SY_LO_B_JAK (221) |
| +1c normal hit crouch (1) | SY_LO_F_JAK (224) | SY_LO_F_JAK (224) | SY_LO_B_JAK (221) | SY_LO_B_JAK (221) |
| +20 counter hit stand (3/4/5) | SY_LO_F_KOKERU (226) | SY_LO_F_KOKERU (226) | SY_LO_B_TYU (223) | SY_LO_B_TYU (223) |
| +24 counter hit crouch | SY_LO_F_KOKERU (226) | SY_LO_F_KOKERU (226) | SY_LO_B_TYU (223) | SY_LO_B_TYU (223) |
| +28 special 0x10 stand | SY_LO_F_KOKERU (226) | SY_LO_F_KOKERU (226) | SY_LO_B_TYU (223) | SY_LO_B_TYU (223) |
| +2c special 0x10 crouch | SY_LO_F_KOKERU (226) | SY_LO_F_KOKERU (226) | SY_LO_B_TYU (223) | SY_LO_B_TYU (223) |
| +30 knockdown stand (2) | 65637 (65637) | 65637 (65637) | 65758 (65758) | 65758 (65758) |
| +34 knockdown crouch (2) | 65637 (65637) | 65637 (65637) | 65758 (65758) | 65758 (65758) |
| +38 knockdown CH stand | 65637 (65637) | 65637 (65637) | 65758 (65758) | 65758 (65758) |
| +3c knockdown CH crouch | 65637 (65637) | 65637 (65637) | 65758 (65758) | 65758 (65758) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 65637 (65637) | 65637 (65637) | 65758 (65758) | 65758 (65758) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 12 (VA 0x4f08e8) - used by 103 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +14 type 11/12 crouch | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +18 normal hit stand (1, 0x12) | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +1c normal hit crouch (1) | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +20 counter hit stand (3/4/5) | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +24 counter hit crouch | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +28 special 0x10 stand | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +2c special 0x10 crouch | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +30 knockdown stand (2) | SY_LO_R_KAI_AO (231) | SY_LO_L_KAI_AO (228) | SY_LO_L_KAI_AO (228) | SY_LO_R_KAI_AO (231) |
| +34 knockdown crouch (2) | SY_LO_R_KAI_AO (231) | SY_LO_L_KAI_AO (228) | SY_LO_L_KAI_AO (228) | SY_LO_R_KAI_AO (231) |
| +38 knockdown CH stand | SY_LO_R_KAI_AO (231) | SY_LO_L_KAI_AO (228) | SY_LO_L_KAI_AO (228) | SY_LO_R_KAI_AO (231) |
| +3c knockdown CH crouch | SY_LO_R_KAI_AO (231) | SY_LO_L_KAI_AO (228) | SY_LO_L_KAI_AO (228) | SY_LO_R_KAI_AO (231) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | SY_LO_R_KAI_AO (231) | SY_LO_L_KAI_AO (228) | SY_LO_L_KAI_AO (228) | SY_LO_R_KAI_AO (231) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 13 (VA 0x4f0a28) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) |
| +08 guard-crush stand (type 13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +14 type 11/12 crouch | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +18 normal hit stand (1, 0x12) | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +1c normal hit crouch (1) | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +20 counter hit stand (3/4/5) | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +24 counter hit crouch | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +28 special 0x10 stand | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +2c special 0x10 crouch | SY_LO_R_KOKERU (232) | SY_LO_L_KOKERU (229) | SY_LO_L_KOKERU (229) | SY_LO_R_KOKERU (232) |
| +30 knockdown stand (2) | SY_LO_R_KAI_AO (231) | SY_LO_L_KAI_AO (228) | SY_LO_L_KAI_AO (228) | SY_LO_R_KAI_AO (231) |
| +34 knockdown crouch (2) | SY_LO_R_KAI_AO (231) | SY_LO_L_KAI_AO (228) | SY_LO_L_KAI_AO (228) | SY_LO_R_KAI_AO (231) |
| +38 knockdown CH stand | SY_LO_R_KAI_AO (231) | SY_LO_L_KAI_AO (228) | SY_LO_L_KAI_AO (228) | SY_LO_R_KAI_AO (231) |
| +3c knockdown CH crouch | SY_LO_R_KAI_AO (231) | SY_LO_L_KAI_AO (228) | SY_LO_L_KAI_AO (228) | SY_LO_R_KAI_AO (231) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | SY_LO_R_KAI_AO (231) | SY_LO_L_KAI_AO (228) | SY_LO_L_KAI_AO (228) | SY_LO_R_KAI_AO (231) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 14 (VA 0x4f0b68) - used by 10 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_MAWASHI_L (361) | VFX_GUTA_MAWASHI_R (362) | VFX_GUTA_MAWASHI_R (362) | VFX_GUTA_MAWASHI_L (361) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) |
| +08 guard-crush stand (type 13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +14 type 11/12 crouch | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +18 normal hit stand (1, 0x12) | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +1c normal hit crouch (1) | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +20 counter hit stand (3/4/5) | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +24 counter hit crouch | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +28 special 0x10 stand | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +2c special 0x10 crouch | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +30 knockdown stand (2) | 65656 (65656) | 65649 (65649) | 65649 (65649) | 65656 (65656) |
| +34 knockdown crouch (2) | 65656 (65656) | 65649 (65649) | 65649 (65649) | 65656 (65656) |
| +38 knockdown CH stand | 65656 (65656) | 65649 (65649) | 65649 (65649) | 65656 (65656) |
| +3c knockdown CH crouch | 65656 (65656) | 65649 (65649) | 65649 (65649) | 65656 (65656) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +48 KO (8) | 65656 (65656) | 65649 (65649) | 65649 (65649) | 65656 (65656) |
| +4c KO (9) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |

#### Reaction table 15 (VA 0x4f0ca8) - used by 2 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_MAWASHI_L (361) | VFX_GUTA_MAWASHI_R (362) | VFX_GUTA_MAWASHI_R (362) | VFX_GUTA_MAWASHI_L (361) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) |
| +08 guard-crush stand (type 13) | VFX_FL_YORO (756) | VFX_FR_YORO (757) | VFX_FL_YORO (756) | VFX_FR_YORO (757) |
| +0c guard-crush crouch (13) | VFX_FL_YORO (756) | VFX_FR_YORO (757) | VFX_FL_YORO (756) | VFX_FR_YORO (757) |
| +10 type 11/12 stand | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +14 type 11/12 crouch | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +18 normal hit stand (1, 0x12) | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +1c normal hit crouch (1) | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +20 counter hit stand (3/4/5) | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +24 counter hit crouch | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +28 special 0x10 stand | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +2c special 0x10 crouch | K_UFLYARA2 (115) | K_UFRYARA2 (121) | K_UFRYARA2 (121) | K_UFLYARA2 (115) |
| +30 knockdown stand (2) | 65649 (65649) | 65656 (65656) | 65656 (65656) | 65649 (65649) |
| +34 knockdown crouch (2) | 65649 (65649) | 65656 (65656) | 65656 (65656) | 65649 (65649) |
| +38 knockdown CH stand | 65649 (65649) | 65656 (65656) | 65656 (65656) | 65649 (65649) |
| +3c knockdown CH crouch | 65649 (65649) | 65656 (65656) | 65656 (65656) | 65649 (65649) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +4c KO (9) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) |

#### Reaction table 16 (VA 0x4f0de8) - used by 3 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_TACKLE_GUARD (401) | VFX_TACKLE_GUARD (401) | VFX_TACKLE_GUARD (401) | VFX_TACKLE_GUARD (401) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | K_ULG_YORO (131) | K_URG_YORO (133) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | AT_SRCHU (18) | S_SLCHU (253) | VFX_SYA_YORO_MDL (392) | VFX_SYA_YORO_MDR (394) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | SY_HI_R_JAK (219) | SY_HI_L_JAK (215) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +1c normal hit crouch (1) | SY_HI_R_JAK (219) | SY_HI_L_JAK (215) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +20 counter hit stand (3/4/5) | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +24 counter hit crouch | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +28 special 0x10 stand | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 17 (VA 0x4f0f28) - used by 19 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLP_YORO (730) | VFX_MDLP_YORO (730) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLP_YORO (730) | VFX_MDLP_YORO (730) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | S_SLJAK (257) | AT_SRJAK (21) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +18 normal hit stand (1, 0x12) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 18 (VA 0x4f1068) - used by 26 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | S_SLJAK (257) | AT_SRJAK (21) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +18 normal hit stand (1, 0x12) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +30 knockdown stand (2) | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 19 (VA 0x4f11a8) - used by 4 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | S_SLJAK (257) | AT_SRJAK (21) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +18 normal hit stand (1, 0x12) | K_UFYARA1 (123) | K_UFYARA1 (123) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_UFYARA1 (123) | K_UFYARA1 (123) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | K_UFYARA1 (123) | K_UFYARA1 (123) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | K_UFYARA1 (123) | K_UFYARA1 (123) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | 66081 (66081) | 66081 (66081) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | 66081 (66081) | 66081 (66081) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 20 (VA 0x4f12e8) - used by 17 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | S_SLJAK (257) | AT_SRJAK (21) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +18 normal hit stand (1, 0x12) | SY_MD_R_JAK (242) | SY_MD_L_JAK (240) | SY_MD_B_JAK (233) | SY_MD_B_JAK (233) |
| +1c normal hit crouch (1) | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +20 counter hit stand (3/4/5) | SY_MD_R_ZURE (243) | SY_MD_L_ZURE (241) | SY_MD_B_YORO (234) | SY_MD_B_YORO (234) |
| +24 counter hit crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +30 knockdown stand (2) | 66081 (66081) | 66081 (66081) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | 66081 (66081) | 66081 (66081) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | 66081 (66081) | 66081 (66081) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | 66081 (66081) | 66081 (66081) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 21 (VA 0x4f1428) - used by 5 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | SY_HI_F_JAK (209) | SY_HI_F_JAK (209) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +1c normal hit crouch (1) | SY_HI_F_JAK (209) | SY_HI_F_JAK (209) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +20 counter hit stand (3/4/5) | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +24 counter hit crouch | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +28 special 0x10 stand | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | 66022 (66022) | 66022 (66022) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | 66022 (66022) | 66022 (66022) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | 66022 (66022) | 66022 (66022) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | 66022 (66022) | 66022 (66022) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 66022 (66022) | 66022 (66022) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 22 (VA 0x4f1568) - used by 171 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +1c normal hit crouch (1) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +20 counter hit stand (3/4/5) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +24 counter hit crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +28 special 0x10 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +2c special 0x10 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 23 (VA 0x4f16a8) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_TA_KI_L (295) | VF3_GU_TA_KI_R (296) | VF3_GU_TA_KI_R (296) | VF3_GU_TA_KI_L (295) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +1c normal hit crouch (1) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +20 counter hit stand (3/4/5) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +24 counter hit crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +28 special 0x10 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +2c special 0x10 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | K_UFYARATEN (129) | K_UFYARATEN (129) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 24 (VA 0x4f17e8) - used by 24 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +1c normal hit crouch (1) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +20 counter hit stand (3/4/5) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +24 counter hit crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | 131096 (131096) | 131096 (131096) | 131607 (131607) | 131607 (131607) |
| +34 knockdown crouch (2) | 131096 (131096) | 131096 (131096) | 131607 (131607) | 131607 (131607) |
| +38 knockdown CH stand | 131096 (131096) | 131096 (131096) | 131607 (131607) | 131607 (131607) |
| +3c knockdown CH crouch | 131096 (131096) | 131096 (131096) | 131607 (131607) | 131607 (131607) |
| +40 hit while lying (15) | 131096 (131096) | 131096 (131096) | 131607 (131607) | 131607 (131607) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 131323 (131323) | 131323 (131323) | 131324 (131324) | 131324 (131324) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 25 (VA 0x4f1928) - used by 28 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +1c normal hit crouch (1) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +20 counter hit stand (3/4/5) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +24 counter hit crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | 131843 (131843) | 131843 (131843) | 131607 (131607) | 131607 (131607) |
| +34 knockdown crouch (2) | 131843 (131843) | 131843 (131843) | 131607 (131607) | 131607 (131607) |
| +38 knockdown CH stand | 131843 (131843) | 131843 (131843) | 131607 (131607) | 131607 (131607) |
| +3c knockdown CH crouch | 131843 (131843) | 131843 (131843) | 131607 (131607) | 131607 (131607) |
| +40 hit while lying (15) | 131843 (131843) | 131843 (131843) | 131607 (131607) | 131607 (131607) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 131323 (131323) | 131323 (131323) | 131324 (131324) | 131324 (131324) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 26 (VA 0x4f1a68) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +1c normal hit crouch (1) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +20 counter hit stand (3/4/5) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +24 counter hit crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | 131851 (131851) | 131851 (131851) | 131852 (131852) | 131852 (131852) |
| +34 knockdown crouch (2) | 131851 (131851) | 131851 (131851) | 131852 (131852) | 131852 (131852) |
| +38 knockdown CH stand | 131851 (131851) | 131851 (131851) | 131852 (131852) | 131852 (131852) |
| +3c knockdown CH crouch | 131851 (131851) | 131851 (131851) | 131852 (131852) | 131852 (131852) |
| +40 hit while lying (15) | 131851 (131851) | 131851 (131851) | 131852 (131852) | 131852 (131852) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 131323 (131323) | 131323 (131323) | 131324 (131324) | 131324 (131324) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 27 (VA 0x4f1ba8) - used by 73 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_JU_PU_01 (293) | VF3_GU_JU_PU_01 (293) | VF3_GU_JU_PU_01 (293) | VF3_GU_JU_PU_01 (293) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | S_SLJAK (257) | AT_SRJAK (21) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +18 normal hit stand (1, 0x12) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +30 knockdown stand (2) | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +34 knockdown crouch (2) | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +38 knockdown CH stand | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +3c knockdown CH crouch | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |
| +48 KO (8) | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +4c KO (9) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |

#### Reaction table 28 (VA 0x4f1ce8) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +1c normal hit crouch (1) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +20 counter hit stand (3/4/5) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +24 counter hit crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) |
| +34 knockdown crouch (2) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) |
| +38 knockdown CH stand | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) |
| +3c knockdown CH crouch | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) |
| +48 KO (8) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) |
| +4c KO (9) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) |

#### Reaction table 29 (VA 0x4f1e28) - used by 42 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | SYAGAME (196) | SYAGAME (196) | SYAGAME (196) | SYAGAME (196) |
| +1c normal hit crouch (1) | SYAGAME (196) | SYAGAME (196) | SYAGAME (196) | SYAGAME (196) |
| +20 counter hit stand (3/4/5) | SYAGAME (196) | SYAGAME (196) | SYAGAME (196) | SYAGAME (196) |
| +24 counter hit crouch | SYAGAME (196) | SYAGAME (196) | SYAGAME (196) | SYAGAME (196) |
| +28 special 0x10 stand | SYAGAME (196) | SYAGAME (196) | SYAGAME (196) | SYAGAME (196) |
| +2c special 0x10 crouch | SYAGAME (196) | SYAGAME (196) | SYAGAME (196) | SYAGAME (196) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |
| +48 KO (8) | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +4c KO (9) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |

#### Reaction table 30 (VA 0x4f1f68) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +1c normal hit crouch (1) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +20 counter hit stand (3/4/5) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +24 counter hit crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 31 (VA 0x4f20a8) - used by 11 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) |
| +04 guard crouch (type 10, crouch guard) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | VFX_SMYARA (731) | VFX_SMYARA (731) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +1c normal hit crouch (1) | VFX_SMYARA (731) | VFX_SMYARA (731) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +20 counter hit stand (3/4/5) | VFX_SMYARA (731) | VFX_SMYARA (731) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +24 counter hit crouch | VFX_SMYARA (731) | VFX_SMYARA (731) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +28 special 0x10 stand | VFX_SMYARA (731) | VFX_SMYARA (731) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +2c special 0x10 crouch | VFX_SMYARA (731) | VFX_SMYARA (731) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 32 (VA 0x4f21e8) - used by 35 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) |
| +04 guard crouch (type 10, crouch guard) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +2c special 0x10 crouch | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 33 (VA 0x4f2328) - used by 4 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_TA_KI_L (295) | VF3_GU_TA_KI_R (296) | VF3_GU_TA_KI_R (296) | VF3_GU_TA_KI_L (295) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | SY_HI_R_FURIMU (218) | SY_HI_L_FURIMU (214) | SY_HI_L_FURIMU (214) | SY_HI_R_FURIMU (218) |
| +1c normal hit crouch (1) | SY_HI_R_FURIMU (218) | SY_HI_L_FURIMU (214) | SY_HI_L_FURIMU (214) | SY_HI_R_FURIMU (218) |
| +20 counter hit stand (3/4/5) | SY_HI_R_FURIMU (218) | SY_HI_L_FURIMU (214) | SY_HI_L_FURIMU (214) | SY_HI_R_FURIMU (218) |
| +24 counter hit crouch | SY_HI_R_FURIMU (218) | SY_HI_L_FURIMU (214) | SY_HI_L_FURIMU (214) | SY_HI_R_FURIMU (218) |
| +28 special 0x10 stand | SY_HI_R_FURIMU (218) | SY_HI_L_FURIMU (214) | SY_HI_L_FURIMU (214) | SY_HI_R_FURIMU (218) |
| +2c special 0x10 crouch | SY_HI_R_FURIMU (218) | SY_HI_L_FURIMU (214) | SY_HI_L_FURIMU (214) | SY_HI_R_FURIMU (218) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 34 (VA 0x4f2468) - used by 27 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | K_UFLFOTO (110) | K_UFRFOTO (117) | K_UFRFOTO (117) | K_UFLFOTO (110) |
| +14 type 11/12 crouch | K_UFLFOTO (110) | K_UFRFOTO (117) | K_UFRFOTO (117) | K_UFLFOTO (110) |
| +18 normal hit stand (1, 0x12) | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +1c normal hit crouch (1) | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +20 counter hit stand (3/4/5) | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +24 counter hit crouch | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +28 special 0x10 stand | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | 66051 (66051) | 66051 (66051) | 66050 (66050) | 66050 (66050) |
| +34 knockdown crouch (2) | 66051 (66051) | 66051 (66051) | 66050 (66050) | 66050 (66050) |
| +38 knockdown CH stand | 66051 (66051) | 66051 (66051) | 66050 (66050) | 66050 (66050) |
| +3c knockdown CH crouch | 66051 (66051) | 66051 (66051) | 66050 (66050) | 66050 (66050) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 66051 (66051) | 66051 (66051) | 66050 (66050) | 66050 (66050) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 35 (VA 0x4f25a8) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) | VFX_GUTA_CL_ACT (356) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VFX_TS_LL_KUZURE (523) | VFX_TA_RL_KUZURE (459) | VFX_TS_LL_KUZURE (523) | VFX_TA_RL_KUZURE (459) |
| +1c normal hit crouch (1) | VFX_TS_LL_KUZURE (523) | VFX_TA_RL_KUZURE (459) | VFX_TS_LL_KUZURE (523) | VFX_TA_RL_KUZURE (459) |
| +20 counter hit stand (3/4/5) | VFX_TS_LL_KUZURE (523) | VFX_TA_RL_KUZURE (459) | VFX_TS_LL_KUZURE (523) | VFX_TA_RL_KUZURE (459) |
| +24 counter hit crouch | VFX_TS_LL_KUZURE (523) | VFX_TA_RL_KUZURE (459) | VFX_TS_LL_KUZURE (523) | VFX_TA_RL_KUZURE (459) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | VFX_TD_RL_NORMAL (522) | VFX_TD_LL_NORMAL (519) | VFX_TD_LL_NORMAL (519) | VFX_TD_RL_NORMAL (522) |
| +34 knockdown crouch (2) | VFX_TD_RL_NORMAL (522) | VFX_TD_LL_NORMAL (519) | VFX_TD_LL_NORMAL (519) | VFX_TD_RL_NORMAL (522) |
| +38 knockdown CH stand | VFX_TD_RL_NORMAL (522) | VFX_TD_LL_NORMAL (519) | VFX_TD_LL_NORMAL (519) | VFX_TD_RL_NORMAL (522) |
| +3c knockdown CH crouch | VFX_TD_RL_NORMAL (522) | VFX_TD_LL_NORMAL (519) | VFX_TD_LL_NORMAL (519) | VFX_TD_RL_NORMAL (522) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_RL_NORMAL (522) | VFX_TD_LL_NORMAL (519) | VFX_TD_LL_NORMAL (519) | VFX_TD_RL_NORMAL (522) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 36 (VA 0x4f26e8) - used by 1 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +1c normal hit crouch (1) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +20 counter hit stand (3/4/5) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +24 counter hit crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_TA_CH_YOROKE90 (406) | VFX_TA_CH_YOROKE90 (406) | VFX_TA_CH_YOROKE90 (406) | VFX_TA_CH_YOROKE90 (406) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 37 (VA 0x4f2828) - used by 6 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +1c normal hit crouch (1) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +20 counter hit stand (3/4/5) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +24 counter hit crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_TA_CH_YOROKE90 (406) | VFX_TA_CH_YOROKE90 (406) | VFX_TA_CH_YOROKE90 (406) | VFX_TA_CH_YOROKE90 (406) |
| +30 knockdown stand (2) | 66082 (66082) | 66082 (66082) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | 66082 (66082) | 66082 (66082) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | 66082 (66082) | 66082 (66082) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | 66082 (66082) | 66082 (66082) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 66082 (66082) | 66082 (66082) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 38 (VA 0x4f2968) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +1c normal hit crouch (1) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +20 counter hit stand (3/4/5) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +24 counter hit crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 39 (VA 0x4f2aa8) - used by 1 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_TA_YORO_MDB (497) | VFX_TA_YORO_MDB (497) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_SYA_YORO_MDB (388) | VFX_SYA_YORO_MDB (388) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +1c normal hit crouch (1) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +20 counter hit stand (3/4/5) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +24 counter hit crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +28 special 0x10 stand | AGO2 (1) | AGO2 (1) | AGO2 (1) | AGO2 (1) |
| +2c special 0x10 crouch | AGO2 (1) | AGO2 (1) | AGO2 (1) | AGO2 (1) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 40 (VA 0x4f2be8) - used by 8 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +1c normal hit crouch (1) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +20 counter hit stand (3/4/5) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +24 counter hit crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +28 special 0x10 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +2c special 0x10 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | K_UFYARATEN (129) | K_UFYARATEN (129) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | K_UFYARATEN (129) | K_UFYARATEN (129) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | K_UFYARATEN (129) | K_UFYARATEN (129) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 41 (VA 0x4f2d28) - used by 3 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDB (497) | VFX_TA_YORO_MDB (497) |
| +0c guard-crush crouch (13) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDB (388) | VFX_SYA_YORO_MDB (388) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +1c normal hit crouch (1) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +20 counter hit stand (3/4/5) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +24 counter hit crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +28 special 0x10 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +2c special 0x10 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 42 (VA 0x4f2e68) - used by 2 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VF3_AK_GU_HAZUSARE (291) | VF3_AK_GU_HAZUSARE (291) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VF3_AK_GU_HAZUSARE (291) | VF3_AK_GU_HAZUSARE (291) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +14 type 11/12 crouch | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +18 normal hit stand (1, 0x12) | K_UFYARA1 (123) | K_UFYARA1 (123) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +1c normal hit crouch (1) | K_UFYARA1 (123) | K_UFYARA1 (123) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +20 counter hit stand (3/4/5) | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +24 counter hit crouch | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +28 special 0x10 stand | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +2c special 0x10 crouch | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 65662 (65662) | 65663 (65663) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 43 (VA 0x4f2fa8) - used by 20 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | K_UFYARA2 (124) | K_UFYARA2 (124) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +14 type 11/12 crouch | K_UFYARA2 (124) | K_UFYARA2 (124) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +18 normal hit stand (1, 0x12) | SLEEPYARA_K (755) | SLEEPYARA_K (755) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | SLEEPYARA_K (755) | SLEEPYARA_K (755) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | SLEEPYARA_K (755) | SLEEPYARA_K (755) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | SLEEPYARA_K (755) | SLEEPYARA_K (755) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | K_UFYARA2 (124) | K_UFYARA2 (124) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +2c special 0x10 crouch | K_UFYARA2 (124) | K_UFYARA2 (124) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 65662 (65662) | 65663 (65663) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 44 (VA 0x4f30e8) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | K_UFLFOTO (110) | K_UFRFOTO (117) | K_UFRFOTO (117) | K_UFLFOTO (110) |
| +14 type 11/12 crouch | K_UFLFOTO (110) | K_UFRFOTO (117) | K_UFRFOTO (117) | K_UFLFOTO (110) |
| +18 normal hit stand (1, 0x12) | SY_MD_F_FUTTOBI (235) | SY_MD_F_FUTTOBI (235) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +1c normal hit crouch (1) | K_MFYARA1 (104) | K_MFYARA1 (104) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +20 counter hit stand (3/4/5) | K_MFYARA1 (104) | K_MFYARA1 (104) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +24 counter hit crouch | SY_MD_F_FUTTOBI (235) | SY_MD_F_FUTTOBI (235) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +28 special 0x10 stand | SY_MD_F_FUTTOBI (235) | SY_MD_F_FUTTOBI (235) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +2c special 0x10 crouch | SY_MD_F_FUTTOBI (235) | SY_MD_F_FUTTOBI (235) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 45 (VA 0x4f3228) - used by 16 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +24 counter hit crouch | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 65849 (65849) | 65849 (65849) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 46 (VA 0x4f3368) - used by 23 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | K_UFYARA3 (125) | K_UFYARA3 (125) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | K_UFYARA3 (125) | K_UFYARA3 (125) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +1c normal hit crouch (1) | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +20 counter hit stand (3/4/5) | K_UFYARA3 (125) | K_UFYARA3 (125) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +24 counter hit crouch | K_UFYARA3 (125) | K_UFYARA3 (125) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +28 special 0x10 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +2c special 0x10 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 47 (VA 0x4f34a8) - used by 2 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_JU_PU_01 (293) | VF3_GU_JU_PU_01 (293) | VF3_GU_JU_PU_01 (293) | VF3_GU_JU_PU_01 (293) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | K_UFYARA3 (125) | K_UFYARA3 (125) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | K_UFYARA3 (125) | K_UFYARA3 (125) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | S_SLJAK (257) | AT_SRJAK (21) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +18 normal hit stand (1, 0x12) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | K_UFYARA3 (125) | K_UFYARA3 (125) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | K_UFYARA3 (125) | K_UFYARA3 (125) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +30 knockdown stand (2) | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +34 knockdown crouch (2) | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +38 knockdown CH stand | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +3c knockdown CH crouch | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |
| +48 KO (8) | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +4c KO (9) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |

#### Reaction table 48 (VA 0x4f35e8) - used by 13 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | K_UFYARA3 (125) | K_UFYARA3 (125) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | K_UFYARA3 (125) | K_UFYARA3 (125) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | K_UFLFOTO (110) | K_UFRFOTO (117) | K_UFRFOTO (117) | K_UFLFOTO (110) |
| +14 type 11/12 crouch | K_UFLFOTO (110) | K_UFRFOTO (117) | K_UFRFOTO (117) | K_UFLFOTO (110) |
| +18 normal hit stand (1, 0x12) | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +1c normal hit crouch (1) | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +20 counter hit stand (3/4/5) | K_UFYARA3 (125) | K_UFYARA3 (125) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +24 counter hit crouch | K_UFYARA3 (125) | K_UFYARA3 (125) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +28 special 0x10 stand | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | 66051 (66051) | 66051 (66051) | 66050 (66050) | 66050 (66050) |
| +34 knockdown crouch (2) | 66051 (66051) | 66051 (66051) | 66050 (66050) | 66050 (66050) |
| +38 knockdown CH stand | 66051 (66051) | 66051 (66051) | 66050 (66050) | 66050 (66050) |
| +3c knockdown CH crouch | 66051 (66051) | 66051 (66051) | 66050 (66050) | 66050 (66050) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |
| +48 KO (8) | 66051 (66051) | 66051 (66051) | 66050 (66050) | 66050 (66050) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 49 (VA 0x4f3728) - used by 1 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) |
| +04 guard crouch (type 10, crouch guard) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) |
| +08 guard-crush stand (type 13) | KAG_YA_HAPA (758) | KAG_YA_HAPA (758) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | KAG_YA_HAPA (758) | KAG_YA_HAPA (758) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | KAG_YA_HAPA (758) | KAG_YA_HAPA (758) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | KAG_YA_HAPA (758) | KAG_YA_HAPA (758) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | KAG_YA_HAPA (758) | KAG_YA_HAPA (758) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | KAG_YA_HAPA (758) | KAG_YA_HAPA (758) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | KAG_YA_HAPA (758) | KAG_YA_HAPA (758) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +2c special 0x10 crouch | KAG_YA_HAPA (758) | KAG_YA_HAPA (758) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 50 (VA 0x4f3868) - used by 1 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) |
| +04 guard crouch (type 10, crouch guard) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) |
| +08 guard-crush stand (type 13) | AOI_YA_KSN (1474) | AOI_YA_KSN (1474) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | AOI_YA_KSN (1474) | AOI_YA_KSN (1474) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | AOI_YA_KSN (1474) | AOI_YA_KSN (1474) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | AOI_YA_KSN (1474) | AOI_YA_KSN (1474) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | AOI_YA_KSN (1474) | AOI_YA_KSN (1474) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | AOI_YA_KSN (1474) | AOI_YA_KSN (1474) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | AOI_YA_KSN (1474) | AOI_YA_KSN (1474) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +2c special 0x10 crouch | AOI_YA_KSN (1474) | AOI_YA_KSN (1474) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 51 (VA 0x4f39a8) - used by 1 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) |
| +08 guard-crush stand (type 13) | K_LFYARA3ITA (787) | K_LFYARA3ITA (787) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | K_LFYARA3ITA (787) | K_LFYARA3ITA (787) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | K_LFYARA1ITA (786) | K_LFYARA1ITA (786) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_LFYARA1ITA (786) | K_LFYARA1ITA (786) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | K_LFYARA3ITA (787) | K_LFYARA3ITA (787) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | K_LFYARA3ITA (787) | K_LFYARA3ITA (787) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | K_LFYARA3ITA (787) | K_LFYARA3ITA (787) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +2c special 0x10 crouch | K_LFYARA3ITA (787) | K_LFYARA3ITA (787) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 52 (VA 0x4f3ae8) - used by 20 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_MAWASHI_L (361) | VFX_GUTA_MAWASHI_R (362) | VFX_GUTA_MAWASHI_R (362) | VFX_GUTA_MAWASHI_L (361) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) | VFX_GUSY_CL_ACT_B (349) |
| +08 guard-crush stand (type 13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | K_UFLG_YORO (112) | K_UFRG_YORO (119) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | SY_HI_L_TYU (216) | SY_HI_R_TYU (220) |
| +14 type 11/12 crouch | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | SY_HI_L_TYU (216) | SY_HI_R_TYU (220) |
| +18 normal hit stand (1, 0x12) | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +1c normal hit crouch (1) | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +20 counter hit stand (3/4/5) | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | SY_HI_L_FURIMU (214) | SY_HI_R_FURIMU (218) |
| +24 counter hit crouch | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | SY_HI_L_FURIMU (214) | SY_HI_R_FURIMU (218) |
| +28 special 0x10 stand | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | SY_HI_L_TYU (216) | SY_HI_R_TYU (220) |
| +2c special 0x10 crouch | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | SY_HI_L_TYU (216) | SY_HI_R_TYU (220) |
| +30 knockdown stand (2) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +34 knockdown crouch (2) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +38 knockdown CH stand | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +3c knockdown CH crouch | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +48 KO (8) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |
| +4c KO (9) | VFX_TD_RH_KIRIMOMI (521) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_LH_KIRIMOMI (517) | VFX_TD_RH_KIRIMOMI (521) |

#### Reaction table 53 (VA 0x4f3c28) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +1c normal hit crouch (1) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +20 counter hit stand (3/4/5) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +24 counter hit crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_TA_CH_YOROKE90 (406) | VFX_TA_CH_YOROKE90 (406) | VFX_TA_CH_YOROKE90 (406) | VFX_TA_CH_YOROKE90 (406) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | 66082 (66082) | 66082 (66082) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | 66082 (66082) | 66082 (66082) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 66082 (66082) | 66082 (66082) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 54 (VA 0x4f3d68) - used by 5 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) |
| +04 guard crouch (type 10, crouch guard) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +2c special 0x10 crouch | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 55 (VA 0x4f3ea8) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | SY_HI_F_JAK (209) | SY_HI_F_JAK (209) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +1c normal hit crouch (1) | SY_HI_F_JAK (209) | SY_HI_F_JAK (209) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +20 counter hit stand (3/4/5) | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +24 counter hit crouch | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +28 special 0x10 stand | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | SY_HI_F_TYU (211) | SY_HI_F_TYU (211) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | 66022 (66022) | 66022 (66022) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | 66022 (66022) | 66022 (66022) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 66022 (66022) | 66022 (66022) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 56 (VA 0x4f3fe8) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_TA_KI_L (295) | VF3_GU_TA_KI_R (296) | VF3_GU_TA_KI_R (296) | VF3_GU_TA_KI_L (295) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | K_ULG_YORO (131) | K_URG_YORO (133) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | AT_SRCHU (18) | S_SLCHU (253) | VFX_SYA_YORO_MDL (392) | VFX_SYA_YORO_MDR (394) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | SY_HI_R_JAK (219) | SY_HI_L_JAK (215) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +1c normal hit crouch (1) | SY_HI_R_JAK (219) | SY_HI_L_JAK (215) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +20 counter hit stand (3/4/5) | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +24 counter hit crouch | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +28 special 0x10 stand | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 57 (VA 0x4f4128) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_TA_KI_L (295) | VF3_GU_TA_KI_R (296) | VF3_GU_TA_KI_R (296) | VF3_GU_TA_KI_L (295) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | K_ULG_YORO (131) | K_URG_YORO (133) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | AT_SRCHU (18) | S_SLCHU (253) | VFX_SYA_YORO_MDL (392) | VFX_SYA_YORO_MDR (394) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | SY_HI_R_JAK (219) | SY_HI_L_JAK (215) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +1c normal hit crouch (1) | SY_HI_R_JAK (219) | SY_HI_L_JAK (215) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +20 counter hit stand (3/4/5) | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VF3_TU_YR_BK_JO_L (308) | VF3_TU_YR_BK_JO_L (308) |
| +24 counter hit crouch | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VF3_SY_YR_BK_CH_L (302) | VF3_SY_YR_BK_CH_L (302) |
| +28 special 0x10 stand | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | SY_HI_R_TYU (220) | SY_HI_L_TYU (216) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 58 (VA 0x4f4268) - used by 1 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) |
| +04 guard crouch (type 10, crouch guard) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +1c normal hit crouch (1) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +20 counter hit stand (3/4/5) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +24 counter hit crouch | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +28 special 0x10 stand | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +2c special 0x10 crouch | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 59 (VA 0x4f43a8) - used by 4 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) |
| +04 guard crouch (type 10, crouch guard) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +1c normal hit crouch (1) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +20 counter hit stand (3/4/5) | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +24 counter hit crouch | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +28 special 0x10 stand | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +2c special 0x10 crouch | MD_FUTTOBI_HALF (609) | MD_FUTTOBI_HALF (609) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 60 (VA 0x4f44e8) - used by 1 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | S_SLJAK (257) | AT_SRJAK (21) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +18 normal hit stand (1, 0x12) | SY_MD_R_JAK (242) | SY_MD_L_JAK (240) | SY_MD_B_JAK (233) | SY_MD_B_JAK (233) |
| +1c normal hit crouch (1) | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +20 counter hit stand (3/4/5) | SY_MD_R_ZURE (243) | SY_MD_L_ZURE (241) | SY_MD_B_YORO (234) | SY_MD_B_YORO (234) |
| +24 counter hit crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +30 knockdown stand (2) | 66081 (66081) | 66081 (66081) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | 66081 (66081) | 66081 (66081) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | 66081 (66081) | 66081 (66081) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | 66081 (66081) | 66081 (66081) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |
| +48 KO (8) | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +4c KO (9) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |

#### Reaction table 61 (VA 0x4f4628) - used by 1 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) | VFX_GUTA_CM_ACT_B (358) |
| +04 guard crouch (type 10, crouch guard) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) | VFX_TA_CM_HAZURE (408) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +14 type 11/12 crouch | SY_UP_F_JAK (249) | SY_UP_F_JAK (249) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +18 normal hit stand (1, 0x12) | SYAGAME (196) | SYAGAME (196) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +1c normal hit crouch (1) | SYAGAME (196) | SYAGAME (196) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +20 counter hit stand (3/4/5) | SYAGAME (196) | SYAGAME (196) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +24 counter hit crouch | SYAGAME (196) | SYAGAME (196) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +28 special 0x10 stand | SYAGAME (196) | SYAGAME (196) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +2c special 0x10 crouch | SYAGAME (196) | SYAGAME (196) | VFX_TA_CM_TOBI_YARARE_R (412) | VFX_TA_CM_TOBI_YARARE_R (412) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 62 (VA 0x4f4768) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_JU_PU_01 (293) | VF3_GU_JU_PU_01 (293) | VF3_GU_JU_PU_01 (293) | VF3_GU_JU_PU_01 (293) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | S_SLJAK (257) | AT_SRJAK (21) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | K_UFRYARA2 (121) | K_UFRYARA2 (121) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +18 normal hit stand (1, 0x12) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | K_UFRYARA2 (121) | K_UFRYARA2 (121) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +30 knockdown stand (2) | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +34 knockdown crouch (2) | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +38 knockdown CH stand | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +3c knockdown CH crouch | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |
| +48 KO (8) | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +4c KO (9) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |

#### Reaction table 63 (VA 0x4f48a8) - unused
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +14 type 11/12 crouch | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +18 normal hit stand (1, 0x12) | SLEEPYARA_K (755) | SLEEPYARA_K (755) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +1c normal hit crouch (1) | SLEEPYARA_K (755) | SLEEPYARA_K (755) | SY_HI_B_JAK (203) | SY_HI_B_JAK (203) |
| +20 counter hit stand (3/4/5) | SLEEPYARA_K (755) | SLEEPYARA_K (755) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +24 counter hit crouch | SLEEPYARA_K (755) | SLEEPYARA_K (755) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +28 special 0x10 stand | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +2c special 0x10 crouch | K_UFYARA2 (124) | K_UFYARA2 (124) | SY_HI_B_TYU (205) | SY_HI_B_TYU (205) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 65662 (65662) | 65663 (65663) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 64 (VA 0x4f49e8) - used by 2 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) | VFX_GUTA_CH_ACT (354) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLP_YORO (730) | VFX_MDLP_YORO (730) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | YARARE_BK (899) | YARARE_BK (899) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | YARARE_BK (899) | YARARE_BK (899) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +2c special 0x10 crouch | VFX_SY_RM_YARARE (399) | VFX_SY_LM_YARARE (398) | VFX_SY_LM_YARARE (398) | VFX_SY_RM_YARARE (399) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 65662 (65662) | 65663 (65663) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |

#### Reaction table 65 (VA 0x4f4b28) - used by 2 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +14 type 11/12 crouch | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) | VFX_TA_CH_YA_PUNCH (405) |
| +18 normal hit stand (1, 0x12) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) |
| +1c normal hit crouch (1) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) |
| +20 counter hit stand (3/4/5) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) |
| +24 counter hit crouch | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) |
| +28 special 0x10 stand | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) |
| +2c special 0x10 crouch | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) | CMN_NEW_MOT04 (840) |
| +30 knockdown stand (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |
| +48 KO (8) | VFX_DW_JU_PU_L (342) | VFX_DW_JU_PU_L (342) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) |
| +4c KO (9) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN (309) | VFX_AD_TATAKI_DOWN_B (620) | VFX_AD_TATAKI_DOWN_B (620) |

#### Reaction table 66 (VA 0x4f4c68) - used by 1 attacks
| group | col0 side A | col1 side B | col2 back A | col3 back B |
|---|---|---|---|---|
| +00 guard stand (type 10) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) | VF3_GU_LKI_00 (294) |
| +04 guard crouch (type 10, crouch guard) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) | VFX_GUSY_CL_ACT (348) |
| +08 guard-crush stand (type 13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_TA_YORO_MDF (499) | VFX_TA_YORO_MDF (499) |
| +0c guard-crush crouch (13) | VFX_MDLK_YORO (729) | VFX_MDLK_YORO (729) | VFX_SYA_YORO_MDF (390) | VFX_SYA_YORO_MDF (390) |
| +10 type 11/12 stand | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +14 type 11/12 crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +18 normal hit stand (1, 0x12) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +1c normal hit crouch (1) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +20 counter hit stand (3/4/5) | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +24 counter hit crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +28 special 0x10 stand | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_TU_YR_BK_CH_M (306) | VF3_TU_YR_BK_CH_M (306) |
| +2c special 0x10 crouch | K_MFYARA1 (104) | K_MFYARA1 (104) | VF3_SY_YR_BK_CH_M (303) | VF3_SY_YR_BK_CH_M (303) |
| +30 knockdown stand (2) | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +34 knockdown crouch (2) | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +38 knockdown CH stand | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +3c knockdown CH crouch | 65905 (65905) | 65905 (65905) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +40 hit while lying (15) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) | VFX_DD_NORMALDOWN (318) |
| +44 airborne hit (6/7) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +48 KO (8) | 65849 (65849) | 65849 (65849) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |
| +4c KO (9) | VFX_TD_NORMAL (520) | VFX_TD_NORMAL (520) | SY_HI_B_DOWN_UT (202) | SY_HI_B_DOWN_UT (202) |


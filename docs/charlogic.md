# charlogic: VF4 per-character gameplay data

Module: `src_charlogic.rs` (copy to `src/charlogic.rs`, add `mod charlogic;`). Builds and passes
5 unit tests in `proj/`; the ignored test `real_files` parses every real file and wrote the
sample JSON in `out/` (run: `VF4_FS=<fs> VF4_ELF=<SLUS_203.23> VF4_CHARLOGIC_OUT=<dir> cargo test charlogic::tests::real_files -- --ignored`).

Legend: **[V]** verified (ELF code read and/or byte-exact over all files), **[C]** consistent
with known moves but not proven, **[G]** guess / unnamed.

## 1. Global motion ids and banks [V]

ELF table at file 0x416450 (VA 0x515450), 20 entries of 16 bytes:
`{ptr motdat_mask name, ptr smooth name (or 0), ptr mothead name, u16 first_id, u16 end_id}`.
Hard-coded in `MOTION_BANKS`. Global motion id `g` in bank B is name index `g - B.first`
(e.g. AKIRA = 0x395..0x49b, 262 names). `MOTDAT_MASK_COMMON` holds 916 names (incl. leading
"NULL") = ids 1..0x394. Per-character mapping of SMOOTH files comes from the same table
(AYU uses smooth_blk). Character ids (order of per-character ELF tables, e.g. cttr pointers at
VA 0x39dd38): 0 Akira, 1 Sarah, 2 Lau, 3 Shun, 4 Jeffry, 5 Pai, 6 Jacky, 7 Kage, 8 Lion,
9 Wolf, 10 Aoi, 11 Lei-Fei (BOZ), 12 Vanessa (BLACK/AYU), 13 Dural, 14 Ayu, 15 Test, 16 Sample.

## 2. MOTHEAD_<BANK>.BIN

Loader/relocator: ELF 0x184580. [V]
- u32 offsets, one per motion (same order as MOTDAT_MASK names), terminated by 0xffffffff.
  COMMON's table has 5411 entries = the whole global id space (only the first 916 non-zero).
  Total motion headers over all 19 files: 5411, all parse.
- Motion header (20 bytes): `u32 flags` (copied to player+800), `u32 flags2` (byte 1 copied to
  player+682 by 0x184730), `ptr setup_list`, `ptr timeline`, `ptr branch_list` (0 = none).
- setup_list / timeline: `{ptr record, u32 type}` pairs, terminated by ptr 0.
- branch_list: `{ptr S, u32 param}` pairs; `S = {u32 cond, u32 mask, u32 value, ptr refs}`,
  refs = 0-terminated list of pointers into the shared data pool (the area after the offset
  table, which also holds all records). Consumer at 0x195444 not decoded: exported raw.

### 2.1 Setup list (executed once at motion start, 0x18f340, jump table VA 0x390858, 37 types)
Record sizes = minimum spacing over all files, matching the highest offset each handler reads [V].
Player-struct targets in brackets (offsets into the 0x5b fighter struct).

| type | size | JSON kind | fields |
|---|---|---|---|
| 0 | 6 | next_motion | 3 x u16 motion ids [738,740,742] [V layout], timeline type 0 writes 738 too |
| 1 | 6 | attack_window | `hit_start` u16 [746], `hit_end` u16 [748], `recovery_end` i16 [750] [V layout]. Defaults at motion start (0x18f0d0): 746=1, 748=750=744=motion length (from 0x18ee28). Names [C]: jab (AKI_PU_00_VFX) 12/14/24, Tetsuzankou 13/15/63 |
| 2 | 24 | move_params | u8 [+46], u16 x3 [754,756,758], f32 @12 [832], @16 added to [840] and scaled into [560], @20 [836] [G names] |
| 3 | 16 | attack | `attr` u8 [44], `reaction` u8 [683] (remapped through table VA 0x4c8748 when mirrored, so a hit-reaction id) [V], `hit_level` u8 [684] [C], u8@3 [686], u8@4 [687], `damage` i16@6 [708] [V: passed through 0x1922c0 = value*(100+player[406])/100 into 706], u16@8 [710], `angle` i16@10 [712, negated when mirrored] [G], `flags` u32@12 [804] |
| 4 | 36 | frame_windows | u16 x3 [714..718] = the victim's lock (frames without control) on **guard** @0, **hit** @2, **counter hit** @4 (Evolution F+0x2b2/4/6, `smd_attack_sub` 0x1ff860; read by `set_dc_GUARD` 0x1f6650 / `set_dc_HIT` 0x1f68b0 into the victim's F+0x12, which counts down one per frame; 0 = computed there from the damage) [V, PCSX2], f32@8 [856] (default 1.2), f32@12 [860] (default 1.0), i16 @0x10 / @0x12 / @0x14 / @0x16 (F+0x2bc / 2be / 2c0 / 2c2) = the attacker's own recovery end when the attack is **guarded** / **hits** / **counter-hits** / hits a victim with F+0x20 & 0x1000000, -1 = keep `recovery_end` (section 2.1.0) [V code, PCSX2], 5 x i16 @0x18..0x22 frame numbers, default -1 [G]; all nine clamped to `recovery_end` - 1 |
| 6 | 14 | throw | `victim_motion` u16 (global id) [V: AK_BACK_NA -> AK_BACK_YA etc.], `damage` i16@2 (same scaling fn, also added to [392]) [C], u16@4 adds to [762], i16@6 [694] (-1 = use hit_start), u16@10 [696], u16@12 [698] |
| 7 | 8 | thrown | u16 x4 [758,762,694,696], sets [693]=1 (seen on *_YA victim motions) |
| 8 | 16 | push | u16 [766], f32 x3 [844,848,560] |
| 9 | 8 | a9 | u16 [768], u16 [770], f32 [852] |
| 10 | 12 | link | u32, u32, u32 global motion id (resolved) [C]; record pointer stored at [868] |
| 11 | 16 | damage_by_distance | `damage_a` u8@0, `damage_b` u8@2, `dist_a` f32@4, `dist_b` f32@8, `dist_c` f32@12: damage interpolated by the distance to the opponent at motion start (handler 0x18f7c8; Evolution `smd_dist_damage` 0x1ff580, rule in section 2.1.1) [V, PCSX2] |
| 12 | 12 | a12 | u16 x4 [772..778], u8@8 [690], u16@10 [780] |
| 13 | 8 | attack_flags | u32 [808], u32 [816] |
| 14,24,25 | 4 | flags | u32 to [812], [36], [40] |
| 15,22,23,26 | 2 | | u16 to [762], [752], [764], [918] |
| 16 | 8 | a16 | u8 [473], u16 [702], u8 [691], u16 [704] |
| 17 | 8 | a17 | u32 [820], u16 [782] |
| 19,20,34 | 16,48,12 | raw | handler stores the record pointer ([876],[880],[884]) |
| 21 | 8 | a21 | f32 [828], u16 [700] |
| 27,35 | 4 | | u16 pairs [786,788], [790,792] |
| 28,29 | - | | no data read (set flag bits) |
| 30 | 8 | a30 | 2 x f32 (vector op on [568]) |
| 31,32,33 | 2,2,4 | | side flag, OR into [914], f32 [864] |
| 5,36 | - | | handler is a no-op |

**Evolution** (`smd_tbl` 0x3e8800, 44 handlers named by the symbols) inserts `smd_sabaki` at 30, so VF4's 30..36
are its 31..37 [V: VF4's 30 = Evolution's `smd_ringout`, 32 `smd_kao_muke`, 33 `smd_smooth` (OR into F+0x392 = VF4
[914]), 34 `smd_ride_on`]. `parse_mothead_evo` decodes them: 30 `sabaki` (12 bytes, section 2.1.2), 31 `ringout`
(2 f32: F+0x21c outward speed, F+0x220 = f32_4 x the global 0x738470 upward), 32 `kao_muke`, 33 `smooth`,
34 `ride_on`, 36 `kabe_damage` (2 x s16 -> F+0x300 / F+0x302: the wall hit's damage / light 1 or heavy 2, collision.md
9), 38 `mc_kind`, 39 `rot_num`; 35, 37, 40 read nothing. Types 0..29 keep VF4's numbering; among them 12 =
`smd_ukemi` (`a12`: s16 x4 @0..6 -> F+0x2ee..0x2f4, s16 @0xa -> F+0x2f6, s8 @8 -> F+0x29a, F+0x120 = 1), 13 =
`smd_kaesare` (`attack_flags`: flags_a -> F+0x31c the attack's catch class, flags_b -> F+0x324), 14 = `smd_kaeseru`
(`flags14` -> F+0x320 the catch mask), 16 = `smd_gacha` (`a16`: u8 @0 -> F+0x1c1 mash flags, u16 @2 -> F+0x2a6 the
escape motion, s8 @4 -> F+0x29b mashes needed, s16 @6 -> F+0x2a8 its first frame; section 2.1.3), 25 `smd_kind3`
(-> F+0x28).

#### 2.1.0 Advantage (Evolution, PCSX2-checked; tests/evo_ps2_moves.json "advantage")
The attack connects on its frame `c` (= `hit_start` when the opponent is in reach then; 1-based motion frame
c + 1 in F+0xa); the victim's F+0x12 is set to the type 4 lock (guard / hit / counter: counter only when the victim
was in an attack of its own; a string's later hits on a victim in hit stun are normal hits) and it acts again on
the frame after the lock reaches 0, i.e. `c + lock + 1` frames from the attacker's frame 0. The attacker can act
(guard, the next move) from frame `recovery_end + 1` (type 1); its motion keeps playing to its end otherwise, and
crouching waits for the motion's end. So advantage = `lock - (recovery_end - c)`, where `recovery_end` is replaced by the type 4 record's own value for
the result when that is not -1 (`rcc_attack_result_follow2` 0x1fa3c0 sets the attacker's F+0x2d8 = max(value, its
frame + 1); result bits F+0x3c: 0x20 guarded -> @0x10, 1 with the victim's F+0x20 & 0x1000000 -> @0x16, 2 counter
-> @0x14, 0x81 hit -> @0x12, checked in that order, a -1 falling through to the next: a counter hit with @0x14 = -1
takes the hit's @0x12 [PCSX2: Aoi's K, Vanessa's 6P, Wolf's 2K, Jeffry's 6P]; motions 0x469 / 0x46a: @0x12 on 0x80 only) [V code, PCSX2: Sarah's jab SAR_TA_PU_00NEW
11/23 with @0x12 = @0x14 = 22: guard +1, hit +5, counter +8; Pai's and Kage's jabs have the same]: jab (AKI_PU_01_VFX / MUE_TA_PUNCH_S,
12/24, locks 13/17/20) guard +1, hit +5, counter +8; Brad's MUE_TA_CMB_P6P (9/28, 14/14/20) -5. With the type 4 value
0 (hit / counter; type 4 @6 instead when the victim's F+0x20 has 0x1000000 and it is non-zero) set_dc_HIT computes it
from the damage the victim just took (F+0x23c; a counter hit deals the attack's damage x 3 / 2 [PCSX2: Lei-Fei's jab 12 -> 18,
lock 22]): `lock = D * 4 / 5 + 8` (C division), + the s16 at 0x737848 when the
global flags 0x737f90 have 0x8000000 [V, PCSX2: Akira KOBOKU 23 -> 26]; then, unless those flags have 0x20000 or
0x20000000, the victim's F+0x20 has 0x400 (or 0x40000 with the attack's F+0x294 = 11) or the attacker's F+0x2ae
has bit 1 (then `max(lock, F+0x2d8 - F+0x2d4)`), it is clamped to `t - 2 ..= t + 6` with `t = F+0x2d8 - F+0xa`
(the attacker's VF4 [752] minus its frame; the low bound skipped when F+0x2ae bit 0 or F+0x20 & 0x80) [V code, the
clamp not seen on the PS2 yet].

Without a type 4 record (Dural's P and K) the motion keeps `set_mot_dat`'s defaults (0x1ffd38: locks 0, recoveries
-1). A guard lock of 0 is `set_dc_GUARD`'s own: `(D < 15 ? 6 : 10) + 2D / 3` (D = the victim's F+0x23c, the attack's
damage; C division), or `t - ` the s16 pair at 0x548b10 + 4 x s8 0x732650 (by F+0x2ae & 4) when the attacker's
F+0x2ae has 8; less `min(2 (n - 2), 8)` when the attacker's motion is n >= 3 times in its last 16 (F+0x25e..); + 6 for
the caller's flag; + the s16 0x737848 under the global 0x8000000; then 10..=26 (only >= 10 when the victim's F+0x20 has
0x80) [V code, PCSX2: Pai's K 20 -> 23, Aoi's K 25 -> 26, Lion's 2K 12 -> 14, Dural's 6P 19 -> 22, P 10 -> 12]. A
non-zero guard lock is used as it is. A hit that does not knock down **staggers** (`rcc_attack_hit_sub` 0x1f9e10 -> `rcc_yoroke`
0x1f6a80, which sets the lock by `set_dc_GUARD`, not `set_dc_HIT`) when the type 3 flags have 0x80_0000 and the
victim's F+0x18 lacks 0x10 (standing, attacking), or 0x100_0000 and F+0x18 has 0x10, or 0x4000_0000 on a full counter,
or 0x10_0000 on a minor one [V code, PCSX2: Shun's 4K SHN_TA_KI_4K, flags 0x1c0802d, locks 24 / 28 / 30: 24 on hit and
counter hit, -29 each; the 0x100_0000-only mids (Brad's, Sarah's 6P) take the hit lock on the standing dummy]. A knockdown sets the lock too (`rcc_set_down` stores
`set_dc_HIT`'s value: Akira's K 25 -> 28, Jeffry's K, 6K), but it does not count down while the victim flies
(VFX_TD_NORMAL), counts down while it lies (VFX_DD_KAMAE: 27 -> 9 over its 19 frames) and is 0 when it rises
(VFX_DT_SONOBA, at DD_KAMAE frame 20 whatever is left): the victim's return is the knockdown's own, no advantage
[PCSX2, vf4conv7; the lying count-down vf4conv8, py/trace8.py]. A move that ends in a stance where G does nothing (Lei-Fei's K BOZ_LHSKI_HAISIKI ->
BOZ_KAMAE_HAISIKI) is free all the same at `recovery_end + 1`: a P tapped from before comes out then (the input history
replays) [PCSX2: frame 48 = 47 + 1, -2 / +1 / -6]. A motion whose branch list moves it on to a follow motion is free after that
motion's `recovery_end` [PCSX2: Kage's 6P KAG_NEW_HIJI goes to KAG_NEW_HIJI_N on its frame 16, free 16 + 23 frames
in, 2 later than its own 37]. A throw's whole damage is its type 6 damage plus the timeline type 15 (`pp_ex_damage`)
damages of its victim motion [PCSX2: all 16 fighters' P+G throws, tests/evo_ps2_moves.json "throws"; Shun's and
Dural's DRP_062 0 + 10 + 10 + 10 + 20]. A reversal (a catch motion with setup type 25 flags 0x0200_0000 and a type 6 record) deals
that, plus half the damage of the attack it caught: `decide_en_command` 0x20c314 sets both fighters' F+0x170 = the
caught attack's F+0x2aa >> 1, `smd_nage` adds the type 6 damage to the catcher's F+0x170, `act_rc_nagerare_main`
deals it [PCSX2, vf4conv7: Aoi's, Akira's, Pai's, Kage's 4P+K / 1P+K / 2P+K / 6P+K / 3P+K on the dummy's P, elbow, 2P,
9 of 9; Pai's sabaki 5 + 5].

#### 2.1.1 Type 11, damage by distance (Evolution `smd_dist_damage` 0x1ff580; VF4 0x18f7c8) [V code, PCSX2-checked]
Runs in the setup list after the type 3 record (in every motion that has both, type 3 comes first), so
`D` = the attack's damage (type 3 `damage`, low byte, F+0x2ac in Evolution). `d` = F+0x1e0 (VF4 [508]): the
horizontal distance between the two fighters' positions, `sqrt(dx^2 + dz^2)` of F+0x8c/+0x94, written by
`rob_info_sub` 0x20e160 (task `rob_info`, which runs after `rob_control` in the frame: the value is the previous
frame's); it keeps its old value while the distance is <= 0.05, and is 1.5 when the opponent is not active.
```
(n, Dn) = (dist_a, damage_a); (f, Df) = (dist_c, D)            # two end points
if dist_c < dist_a: swap so that n < f   ->  (n, Dn) = (dist_c, D), (f, Df) = (dist_a, damage_a)
if   d <  n: dmg = Dn
elif d >  f: dmg = Df
else:
    if damage_b != 0:                                             # a middle point
        if dist_b <= d: (n, Dn) = (dist_b, damage_b) else: (f, Df) = (dist_b, damage_b)
    dmg = trunc_f32(f32(Dn) + f32(Df - Dn) * (d - n) / (f - n))   # f32 ops in this order; EE cvt.w.s truncates
F+0x2aa (damage dealt) = dmg; then if F+0x17e (s8 percent, 0 normally) != 0: dmg = dmg * (100 + pct) / 100 (C
integer division, toward zero) -- the same scaling as type 3's.
```
58 motions carry it. Two shapes: Akira's palms (MOUKO, BYAKKO, TETUZAN, KBK: near = the attack's damage, far
`dist_a` 1.5-1.55 = `damage_a`, a middle point) and the spinning / sliding kicks (`dist_a` 1.4 near = `damage_a`
20-30, `dist_c` 2.0-2.6 far = the attack's damage, no middle point). PCSX2 (Akira AKI_SY_PU_MOUKO, D 35, 22 @ 1.55,
30 @ 0.9, 35 @ 0.85): d 2.02 -> 22, 1.40 -> 23, 1.33 -> 24, 1.21 -> 26, 1.15 -> 26, all as above. Dural's K+G
(DUR_TA_SKI_L_C, D 50, 30 @ 1.4, 50 @ 2.0; vf4conv8, `re/py/dist2.py`, d = F+0x1e0 on the motion's first frame):
d 2.014 -> 50, 1.9375 -> 47, 1.6356 -> 37, 1.2936 / 1.2009 / 0.8375 / 0.8302 -> 30, the dummy's damage taken equal.

#### 2.1.2 Reversals, sabaki, parries (Evolution) [V code, PCSX2-checked]
Where a hit goes (`rcc_attack_hit` 0x1f9f20, attacker A, victim V): V guarding (F+0x31 & 1) -> the guard checks
(`rcc_check_guard_ta` / `_sy`, which call the reversal check for crouch-guarded 0x2000_0000-class attacks with the mask
0x2200_0000); else V's F+0x24 & 0x400 -> `rcc_kaeshi_check` 0x1f72e0 (a reversal), else F+0x24 & 0x80_0000 ->
`rcc_sabaki_check` 0x1f7030 (a sabaki), else the hit (`rcc_attack_hit_sub`). The attack's classes: type 13 flags_a
(A F+0x31c) bits 1 punch, 2 crouching punch, 4 kick, 8 middle kick, 0x10 low / rising kick, 0x20 elbow, 0x40 knee,
0x80 spin kick, 0x200 back-roll kick, 0x400 / 0x800 down attacks, 0x1000 palms, 0x80_0000 jumping attacks, bit 31
the attack's side [names from the motions carrying them]; its level from type 3 `hit_level` (A F+0x294): 3, 5, 6, 11,
12 low 0x0400_0000, 2, 4, 13 mid 0x0200_0000, others high 0x0100_0000.
- **Reversal** (`rcc_kaeshi_check`): V's mask F+0x320 (type 14 of the catch motion, e.g. DMY_WOLF_BPK_MISS
  0x0100_000e) == 0x4000_0000 catches all; else it needs mask & level and mask & class; not when V is Wolf (id 9),
  the class has 4 (kick) and V's health is under 21; mask & 0x0800_0000: V must crouch (F+0x1d0 & 1) and with 0xc00
  A's facing F+0xe against V F+0x1dc at least 0x5800 apart; else V must stand, within +-0x2800 when 0xc00. Then
  F+0x280 = the matched bits (| 0x8000_0000 by the side), F+0x284 = A F+0x324, and `decide_en_command` 0x20be30 picks
  the catch motion (2.1.0's damage rule). The catch motions (DMY_*_MISS: type 1 1 / 11 / 30, a type 3 attr 6
  "attack" with no damage) catch while their frame F+0xa (1-based, read after the game frame of the contact) is at
  most 10 [PCSX2 vf4conv8, `re/py/rev2.py`: Vanessa 10 / 7 caught, 11 hit (vf4conv7); Wolf 7 / 3 caught, 11 hit;
  Brad's MUE_TA_KN_BLOCK (1 / 22) 13, 9, 5 caught]. Inputs: Vanessa 4P+K / 1P+K, Wolf 4P+K (high, mask 0xe: crouching
  punch, kick, middle kick), 1P+K (mid), 2P+K (WLF_LOW_P_CUT, low), Brad 1P+K (MUE_TA_KN_BLOCK, mid, mask 0x8c). Measured
  [the dummy guarding all with its counterattack sequence CM_P 0x4a9420 overwritten in RAM by the attack]:
  Vanessa 4P+K on Sarah's jab -> ONIHEI_TAFU_NA / _YA, 55 = 10 + 40 + 10 / 2; Wolf 1P+K on Sarah's 3K
  (SAR_TA_KI_NEWMDL, 0x8_0008) -> WLF_SRS_NA_VF3_M_TSU, 47 = 40 + 0 + 14 / 2, on her 6K (a knee, 0x40_0040) no catch
  (hit, 22 / 27); Wolf 2P+K on her 2P -> K_KM_WR_N / _Y; Wolf 4P+K on her K (SAR_TA_KI_NAMA) -> WLF_CAPCH_NA / _YA
  (145 frames; its own timeline type 15 @1 = 20 lands on Wolf's F+0x244); Brad 1P+K on Goh's 3K (JDK_TA_KI_TOME) ->
  MUE_KN_BLOCK_L_N / _Y, 36 = 5 + 20 + 22 / 2, on Goh's knee (JDK_TA_KN_UPKNEE) no catch.
- **Stance parries** (`arc_kaeseru_set_check` 0x20b870, while the stance request F+0x60 is 0x0100_0000): Jacky (6)
  and Vanessa (12) with F+0x53c == 0 get F+0x24 |= 0x400, mask 0x0300_0001 (high / mid punches); Lei-Fei (11) with
  F+0x53c == 2 and not F+0x20 & 1: 0x0700_0023 [PCSX2: Vanessa's BLACK_TA_KAMAE and Jacky's idle read F+0x24 0x400,
  F+0x320 0x0300_0001]. Aoi's 4P+K+G (AOI_TENCHI_KAMAE_ST, type 14 0x034d_0000, F+0x24 0x80_8000) caught Sarah's jab
  -> AIFC_011_NA / _YA, damage 0 (its type 6 0; no half damage) [PCSX2].
- **Sabaki** (`rcc_sabaki_check`, F+0x24 & 0x80_0000: set and cleared by the sabaki motion's own timeline types 25 /
  26 (`pp_set_mk2` / `pp_clr_mk2`, bit 23), e.g. AKI_HIKA_GAIMON frames 8..16, AOI_GA_TUKI 7..19; `smd_sabaki` sets
  F+0x28 |= 0x8000): V's motion's type 30 records `{mask, motion_a, motion_b, side, follow}` in order, the first
  with mask & A's class and mask & level: its motion = motion_b when (A's class bit 31) xor (A F+0x306 & 8, negated
  when `side` == 1 and V F+0x306 & 8) else motion_a; a motion with a type 6 record is V's throw (V F+0x68 =
  0x0500_0000 | id), else A plays it (A F+0x68 = 0x0700_0000 | id) with the lock F+0x12 = its length
  (`get_motion_length`) and no throw for as long (`actSetNagerenaiTimer`); `follow` != 0 -> V F+0x68 = follow
  (also when the motion is 0). [PCSX2, tests/evo_ps2_moves.json "sabaki": Akira 4P+K+G AKI_SBK_UNPEI and 3P+K+G
  AKI_HIKA_GAIMON on Brad's jab -> SY_TE_L_TYU (lock 52), GAIMON on his 2P -> SHIRIMOTI (63); Aoi 64P AOI_GA_TUKI on
  Sarah's 3K -> KICK_YOROKE_M (60), on her knee -> HIZA_YOROKE_M (59), 236P+K AOI_TA_PU_MUKURO on her jab ->
  DMY_SY_TE_R_TYU_YORO (52) then its follow AOI_TA_SB_MUKURO; Goh 46P+K JDK_TA_PU_FBODY on the knee -> HIZA_YOROKE_M
  (59), 43P+K JDK_MOVE_TA_2PSBK on her 2P -> DMY_SY_TE_R_TYU_YORO (52); the sabaki's own attack lands after (Akira 15,
  Aoi 10 / 21, Goh 23). Lei-Fei 236P+K BOZ_KOCHOSYO, Lion 214P LIO_JAPU1, Pai 6,4P PAI_SAK_ATK and Vanessa 4,6K
  BLK_D_SBK_PARING on Sarah's jab -> SY_TE_R_TYU (52); Lion's on her knee -> HIZA_YOROKE_M (59), on her 3K ->
  MID_KICK_YOROKE (60); Vanessa 4,3P+K AKI_DASH_SABAKI2 on her 2P -> SY_TE_R_TYU. No catch when the class misses
  the masks (UNPEI on Brad's middle kick MUE_TA_KI_STOP_S
  0x8008_0008: hit) or the attack lands after the window (Goh's 3P+K, window 1..10, on Sarah's elbow at her
  frame 14). Brad's jab and 2P took motion_a, Sarah's motion_b: the side rule above.]
- **The side and the mirror bit** [PCSX2 vf4conv9, `re/py/req9.py`: both fighters' motions requested through F+0x68 at
  set frames; fixture rows with the measured bits]: F+0x306 & 8 is the fighter's mirrored playback (a motion request with
  0x8000 sets it: Kage F+0x306 0x40 -> 0x58 / 0x78), so motion_b goes with an attack whose class has bit 31 played
  unmirrored, or one without bit 31 played mirrored: Kage's KAG_SABA_KI_00 on Sarah's jab (0x8001_0001) -> SY_TE_R_TYU,
  on her SAR_TA_PU_STR (0x0001_0001) or her mirrored jab -> SY_TE_L_TYU; the user's own mirror counts only in a side 1
  record: Shun's SHN_TA_PU_SBK_T (side 1, motion_a 0x91b1 = SHN_TA_PU_SBK_T_N mirrored, motion_b 0x11b1) on her jab ->
  his throw SHN_TA_PU_SBK_T_N / her _Y, played mirrored (both 0x78) when he was. A motion id with 0x8000 is the motion
  mirrored. Also measured: Sarah's SAR_KI_F on her 2P -> SHIRIMOTI (63), SAR_KI_RE_1 on the jab -> SY_TE_R_TYU (52), on
  the K -> KICK_YOROKE_M (60); Shun's SHN_HAT_A_01 at his frames 46 / 50 (window 40..53) -> SY_TE_R_TYU, at 54 hit;
  Kage's KAG_GA_HAPA (14..18), KAG_RENKEI_02 (10..16), KAG_SABA_KI_00 (8..16) -> SY_TE_R_TYU, on the K -> KICK_YOROKE_M.
  Inputs: KAG_SABA_KI_00 and SAR_KI_F / SAR_KI_RE_1 / SHN_TA_PU_SBK_T are CTRL `motion` ops (ctrl_kag 9216, ctrl_sar 6408 /
  2900, ctrl_sh8 3564); JEF_NOMO and KAG_RENKEI_02 are in no CTRL script (another motion's branch, or unused by the pad).
- **Wolf's catch** [PCSX2]: DMY_WOLF_BPK_MISS on Sarah's K -> WLF_CAPCH_NA / _YA, 151 frames, then she lies
  (VFX_DD_KAMAE_WN); her damage counter 50, Wolf's 20 (the catch's timeline type 15). P, K, P+G, 6 / 4 / 2 + P+G, P+K
  pressed during it change nothing: the catch has no follow-ups (it is a throw, type 6, with no branch list).
- **Stance parries, measured** [PCSX2]: Vanessa idle in BLACK_TA_KAMAE took Sarah's jab -> BLK_PAR_UDE_R_NA_1 / _YA_1,
  _2, _3 (no damage); Jacky idle -> JAC_RP_SABAKI_NA / _YA; Kage's P+K+G stance (KAG_KAMAE_0, mask 0x0300_0001 but
  no F+0x24 0x400) and Vanessa walking forward were hit.

#### 2.1.3 Stagger escape, ukemi (Evolution) [V code]
- **Stagger** (`act_rc_yoroke` 0x2073a0, phases in F+5): 0 starts the stagger motion (F+0x210 / 0x218 = 2 x the
  push F+0x204); 1 plays to frame F+0x2d6 - 1; 2 holds that frame while `F+0x2d8 - F+0x12` (the lock left) is at most
  it; 3 plays on, and ends (F+0x60 = 0) when the lock is 0 and the frame reaches F+0x2d8. Escape: an input the CTRL
  VM classes 0x0b in F+0x67 (`decide_my_command` 0x20c9f8) with F+0x1c1 & 2: the lock F+0x12 -= 3 (not below 0)
  when F+0x1c1 & 8, else the motion frame += 3; each counts in F+0x1c0. With F+0x1c1 set by type 16
  (`smd_gacha`: flags, escape motion F+0x2a6, mashes needed F+0x29b, first frame F+0x2a8), phase 3 switches to the
  escape motion once F+0x1c0 >= F+0x29b and the frame >= F+0x2a8 (and the lock is 0 or flags & 1 clear). 58 throw
  victim motions carry type 16 (flags 2 or 4, no escape motion).
- **Ukemi** (`rct_sub_ukemi` 0x1f3340, `act_rc_ukemi` 0x206e70): the down / thrown motions' type 12 (`smd_ukemi`,
  F+0x120 = 1, s16 @0 / @2 -> F+0x2ee / 0x2f0, e.g. VFX_TD_LL_NORMAL 1 / 32, 999 = none) open it. Nothing while
  F+0x121 runs. F+0x120 flags f: f & 2 and f & 4, or (without f & 2) the pad's P+K+G (0x730c98 & 7 == 7) with f &
  0x20, then f & 4: request F+0x64 = 0x0f01_0000 + the stick (0x730c90: up 1, down 2, forward 3, back 4, none 0);
  f & 0x20 with f & 0x10: 0x0f03_0000 + s16 `0x56b56a`[F+0x29a x 0x30 + (damage F+0x244 >= 61) x 0x18 bytes]; f & 0x20
  alone: 0x0f00_0000 and f |= 2; else F+0x121 = 40 (a press out of time locks ukemi out for 40 frames).
- Training: FreeTrn +5 (parameter 6) the dummy's ukemi direction (`entUkemiDirMode`), +9 (parameter 16) its stagger
  mashing (`cpu_gacha_mode`).
- PCSX2 (vf4conv8, `re/py/trace8.py`, Akira's K on the dummy, normal hit): FreeTrn +5 = 0 the dummy lands
  (VFX_TD_NORMAL frame 63 -> 81), lies VFX_DD_KAMAE 20 frames, rises VFX_DT_SONOBA; 1 -> VFX_UKM_AOMUKE_FR, 2 and 4 ->
  VFX_UKM_AOMUKE_L (rolls to z -1.5), 3 -> VFX_UKM_AOMUKE_R (z +1.5), each starting on the landing frame (where without ukemi
  VFX_TD_NORMAL jumps from its frame 47 to 63), 38 frames after the knockdown began, the lock set to 0. Shun's 4K stagger (K_UFYARA3, lock 23): the dummy's mashes
  (+9 = 0 or 2) come once its F+0x20 has 0x8_0000 (lock 4 left); each adds 3 frames to the motion (F+0x1c1 & 8
  clear: the lock still runs out one per frame), so it ends sooner; with +9 = 1 no mash.
- **Ground hits** (type 3 `hit_level` 11) [PCSX2]: Akira's 8P stomp (SKZSH_NG, 25) on the lying dummy (DD_KAMAE frame
  17) at its frame hit_start + 1 -> ELBO_ITA_LD, damage 25, lock 28 = set_dc_HIT's 25 x 4 / 5 + 8 (type 4 locks 0),
  then lying again; his 3P (AKI_DWN_SOUKA, 12) on the dummy rising (VFX_DT_SONOBA frame 7) -> ELBO_ITA_N, 12,
  lock 17 = 12 x 4 / 5 + 8.

Summary per motion (`frame_data`): `hit_start`, `hit_end`, `recovery_end` (type 1), `damage`,
`hit_level` (first type 3), `throw_damage`, `throw_victim_motion` (type 6).
Over all banks: 1643 motions carry an attack record, 625 a throw record; hit_start <= hit_end
everywhere.

Hit level codes (type 3 byte 2) [C, from motion names]: 1 high (jabs, PU_00), 2 mid,
3 low (UNDER, SYO_L), 11 down attack (DWN_SOUKA, SEK_DA stomps). Others unnamed: 4 (jump/knee
kicks), 5 (rising/low spin), 6 (crouching *SY_PU*), 7 (back-turned URA), 8 (throw starts,
catches), 0, 9, 12, 13. Code at 0x1af220 special-cases levels 1 and 7.
Frame numbers are raw motion frame indices; whether "startup" = hit_start or hit_start+1 is not
proven.

### 2.2 Timeline (per frame, loop at 0x190328, jump table VA 0x3908f0, 43 types)
Each record starts with i16 `frame`; it fires once when the current frame (player+10) reaches it.
Decoded: 0 `random_branch` (i8 modulus, i8 threshold, u32 motion -> [738]|0x8000) [V layout];
1 `sound` (calls se 0x16f7d8 with id) [C]; 2 `sound2` (0x16f8a8) [G]; 3 add to [762];
4/5 set/clear bit in [32]; 6 toggle side; 7 set flags 0xc00; 8 `impulse` (angle + 2 f32,
writes velocity at [168]); 9 `sound_rumble` (sound + 0x109730) [G]; 10 state byte [47];
11 [768]/[852]; 12 [18]; 13 `trail` (hand flags, f32, end frame) [G]. Types 14..42 exported with
`raw` bytes (sizes from spacing, [V] sizes only as upper bound).

## 3. CTRL_*.BIN / CTTR_*.BIN (CPU controller bytecode)

Relocator 0x197eb8 [V]: u32 section bounds list terminated by 0, then one pad word. Each
section `[a,b)`: 7 u32 entry offsets (an offset equal to the pad word position = unused), u32
header word (4, Jacky 8, extra sections 0), then instructions to `b`. Instruction word low
byte = signed opcode; size and pointer operands per opcode from table VA 0x516060 (`ctrl_op_shape`).
**Verification:** linear decode of all 35 files ends exactly on every section end, every entry
point is an instruction start, and all 7305 pointer operands (incl. cross-section jumps of the
extra sections in BLACK/BOZ/KAGE/SARAH/SHUN) land on instruction starts.
Interpreter: 0x19b268, handler table VA 0x390b58 (ops 0..74). Names read from handlers:
0 ret, 1 call, 2 `motion` (writes global motion id to player+92, yields; resolved to names),
3 motion+end, 4..9 pad ops (u16 imm: low byte button mask, 0x100/0x200/0x400/0x800 direction
selectors), 10/11 push_call, 12 call_table, 13 wait (byte imm), 19 goto, 20 test state==arg,
21 if state==arg goto, 24 3-way branch on direction, 25 set timer, 41 if state&mask goto.
Others exported as `op` + args. The 7 entry roles, and CTRL vs CTTR purpose, are unknown [G:
CTTR likely the training/trial variant; CTTR_RYO exists].

## 4. SMOOTH_<CHAR>.BIN [V layout, G meaning]
17664 bytes = 276 x 4x4 f32 (row-major as stored, translation at 12..14, all 276 affine with
element 15 = 1 in all 14 files). Matrices come in left/right mirrored pairs 23 apart (0..22 vs
23..45). Use not traced (loaded via bank table field +4).

## 5. Training data
- Command lists in the ELF [V]: VA 0x3e2ad0 holds 14 list pointers (by character id), then 14
  end pointers, then 13 counts (entries + 1). Each list = `{ptr name, ptr command}` pairs, null
  terminated. Strings use markup `<CMD_xx>`, `<KNG_E>`, `<BR>`; `command_plain` strips it.
  Dural's list is empty. Sizes: Akira 78, Sarah 110, Lau 85, Shun 141, Jeffry 107, Pai 123,
  Jacky 123, Kage 118, Lion 94, Wolf 103, Aoi 108, Lei-Fei 113, Vanessa 178.
- `CMTR_<CHR>.DEMO` [V]: `{u32 id, u32 offset}` table ending `{0,0}`; each entry is
  `{u32 pad, u32 frames}` steps ending `{0,0}`. id = 0x20 + index into that character's command
  list (checked: Akira id 0x43 "3K+G 6P 466P+K" plays 3K+G, 6P, 4,6,6,6P+K). Pad bits: G 1,
  P 2, K 4, forward 0x10, back 0x20, down 0x40, up 0x80. `frames` bit 31 is an unknown flag.
- `CHECKCOMMAND_<CHR>.BIN`: same id table; bodies exported as u32 words (not decoded; same token
  style as the MOTHEAD data pool, e.g. 0x15, 0x210|n<<16, 0x2ea).
- `TRAINING/*.DEF` are EUC-JP text tables (not handled here).

## 6. API

```rust
pub const CHAR_IDS: [&str; 17];
pub struct MotionBank { key, smooth: Option<&str>, first: u32, end: u32 }
pub const MOTION_BANKS: [MotionBank; 19];
pub fn bank_first_id(key: &str) -> Option<u32>;
pub fn parse_motion_names(mask: &[u8]) -> Result<Vec<String>>;
pub struct GlobalMotionNames; fn new(); fn add(first: u32, names: Vec<String>); fn get(id) -> Option<&str>;
pub fn parse_mothead(data: &[u8], names: &[String], first_id: u32, all: &GlobalMotionNames) -> Result<Value>;
pub fn parse_ctrl(data: &[u8], all: &GlobalMotionNames) -> Result<Value>;     // CTRL and CTTR
pub fn parse_smooth(data: &[u8]) -> Result<Value>;
pub fn parse_training_command_lists(elf: &[u8]) -> Result<Value>;
pub fn parse_demo(data: &[u8], moves: Option<&Value>) -> Result<Value>;      // moves = lists["characters"][id]["moves"]
pub fn parse_checkcommand(data: &[u8]) -> Result<Value>;
pub fn training_char_id(suffix: &str) -> Option<usize>;                      // "AKI" -> 0
pub fn pad_notation(bits: u32) -> String; pub fn plain_command(s: &str) -> String; pub fn hit_level_name(u8) -> &str;
```

Integration snippet (inside the converter, after files are available by name):

```rust
let mut g = charlogic::GlobalMotionNames::new();
let mut banks = Vec::new();
for b in charlogic::MOTION_BANKS.iter() {
    let n = charlogic::parse_motion_names(&read(&format!("MOTDAT_MASK_{}.BIN", b.key))?)?;
    g.add(b.first, n.clone()); banks.push((b, n));
}
let lists = charlogic::parse_training_command_lists(&elf_bytes)?;   // SLUS_203.23 from the disc
write("gameplay/command_lists.json", &lists);
for (b, n) in &banks {
    let mut v = json!({"bank": b.key, "mothead": charlogic::parse_mothead(&read(&format!("MOTHEAD_{}.BIN", b.key))?, n, b.first, &g)?});
    if let Some(s) = b.smooth { v["smooth"] = charlogic::parse_smooth(&read(&format!("SMOOTH_{s}.BIN"))?)?; }
    write(&format!("gameplay/{}.json", b.key.to_lowercase()), &v);
}
// CTRL_*/CTTR_*: parse_ctrl(data, &g) -> gameplay/ctrl_<x>.json
// TRAINING/CMTR_<S>.DEMO: parse_demo(data, Some(&lists["characters"][training_char_id(S)]["moves"]))
```
Gallery manifest: one "gameplay" item per character linking `gameplay/<bank>.json` (moves
table: name, frame_data), its ctrl/cttr JSON, demo JSON and command list slice.

## 7. Open questions
- Meaning of most player-struct targets (attr, u8_3/u8_4 of attack, frame_windows, flags words),
  timeline types 14..42, branch_list consumer (0x195444), CHECKCOMMAND / data-pool token set.
- CTRL op semantics beyond the listed ones, meaning of the 7 entry points and of the state
  values tested by ops 20/21/41 (player+88).
- SMOOTH usage (likely blending/IK poses; 23 x 12 layout is a guess).
- Throw damage: type 6 damage looks low (Akira back throw 25); real damage may be split with
  victim-side records.

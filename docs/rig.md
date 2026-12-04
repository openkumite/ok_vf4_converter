# VF4 character rig (task: rig)

Goal: given a decoded motion and frame, produce joint transforms for the character models so
motions can be baked into glTF animations. Status: done for the body rig (all 22 engine-driven
joints, plus a guessed rigid attachment for the `j_ex_*` cloth bones). Verified visually by skinning
the converted Akira GLB with the computed matrices (walk, stance, attack) and numerically
(IK targets reached, Rust matches the Python prototype).

All addresses are VAs in `SLUS_203.23`. Disassembly: r2 `mips.gnu`; VU0 macro ops (COP2) decoded
with my own helper (`vu.py`), which was essential: the matrix library keeps the current matrix in
vf20..vf23.

## 1. IMPORTANT: motion.rs channel names are wrong for mixed masks

`motion.rs` names a node's channels by ascending mask bit (bit1 "rx", bit2 "ry", bit3 "rz",
bit4 "tx", bit5 "ty", bit6 "tz") in stream order. The engine's channel binder (`0x1853d0`) reads
the stream for mask bits in DESCENDING order and binds:

| mask bit | node field | meaning |
|---|---|---|
| 0x40 (bit6) | +76 | translation x |
| 0x20 (bit5) | +80 | translation y |
| 0x10 (bit4) | +84 | translation z |
| 0x08 (bit3) | +88 | rotation x |
| 0x04 (bit2) | +92 | rotation y |
| 0x02 (bit1) | +96 | rotation z |

(+76..+84 are evaluated into node+8..+16 by `0x187108`; +88..+96 into s16 angles node+2..+6 by
`0x187180`, value * 10430.378.) So the k-th stream channel of a node has the semantics of the k-th
present bit in descending order. Bits 0 (scale) and 7 are never read by the body binder.

Consequences:
- Pure rotation (bits 1-3) or pure translation (bits 4-6) nodes: names happen to be right.
- Full mask (bits 1-6): JSON "rx,ry,rz,tx,ty,tz" are really t.x,t.y,t.z,r.x,r.y,r.z.
  Example AKIRA_TA_WALKF node 46: JSON "ry" (1.01..1.08) is the pelvis height, JSON "rz"
  (-0.01 .. -1.20) is forward travel along -Z.
- Partial masks: e.g. root node 0 in the walk has only bit4, i.e. translation z, not x.

`rig::NodeChannels::from_named` does the remap. The JSON written by the converter and the
gallery's curve labels should be fixed (suggest: change `motion.rs` to emit channels in engine
order with engine names, i.e. iterate bits 6..1 and name 6/5/4 = tx/ty/tz, 3/2/1 = rx/ry/rz;
the stream order is unchanged so byte-exact parsing still holds). Only 2 records (COMMON
`K_KM_HORI`, `K_KM_WR_E_YA`) carry scale (bit 0) on node 42/43; their placement in the stream
relative to the engine order is unverified, they are dropped.

## 2. Matrix conventions (engine)

- Current matrix = rows vf20..vf23 (row-vector convention, v' = v * M). Local operations
  prepend: translate `0x228290` (row3 += x*row0+y*row1+z*row2), multiply `0x227e20`
  (M = A * M), rotX/Y/Z `0x227ff0/0x228050/0x2280b0` with (sin, cos) from a VU0 micro routine
  (`0x22aa80` sin, `0x22a570` cos, both call the same routine and take the low/high word).
- Push/pop: `0x2298a8(0)` push copy, `0x229938` push + identity, `0x229870(1)` pop; store `0x227920`,
  load `0x227d6c`, store translation row `0x227be0`.
- Euler: `0x101720(rx, ry, rz)` calls rotZ, rotY, rotX in that order, each prepended, so in
  column-vector (glTF) form `R = Rz(z) * Ry(y) * Rx(x)` (X applied first). Quaternion
  `q = qz * qy * qx`. Angles are s16, 65536 = 2 pi (`0x38c90fdb`).
- World axes: Y up, metres, character faces -Z, left side at -X. The engine's frames are the same
  frames as the MTX1 bind matrices (checked: STN_MUNE/k_mune local +X up, k_waki_l offset
  (-0.069,0,-0.067) in chest frame equals bind delta (-0.067,-0.069,0); k_asi -> k_toe offset
  (0.122,0.126,0) equals bind delta (0,-0.123,-0.125)). Hence skin matrix = world * invBind with
  MTX1 used unchanged.

## 3. Node definitions and the tree

Per skeleton type a table of 47 x 40-byte node definitions:

| off | type | meaning |
|---|---|---|
| 0 | u32 | flags (below) |
| 4 | u32 | IK side: nonzero = positive bend angle (`0x186f20`) |
| 8 | f32[3] | bone offset T (translation in parent frame) |
| 20 | f32[3] | rest rotation (only applied with flag 0x200; no body node has it) |
| 32 | i32 | child count |
| 36 | u8* | child node list |

13 tables, list at `0x4c8368` (8 bytes each: ptr, count 47). Table 0 = `0x4e4150`. The character
info record (`0x4c9c30 + 232*id`, name ptr inside) byte 45 picks the table (`0x198598` sets
obj+1204): AKIRA 0, SARAH 4, LAU 5, SHUN 12 (second SHUN entry 8), JEFFRY 2, PAI 3, JACKY 0,
KAGE 0, LION 6, WOLF 7, AOI 9, BOZE 0, BLACK 10, DURAL 1, AYU 10, TEST 4. Tables differ only in
offsets (and bit31 of flags, which is a "no push, last child" optimisation and does not change
results). Table 0 lengths equal Akira's MTX1 exactly (upper arm 0.272, forearm 0.272, thigh 0.39,
shin 0.44, spine 0.389). Embedded in `rig::SKELETON_T`.

Tree (children lists from the tables; same for all 13):

```
0 root (T, R animated)
 46 pelvis offset (T animated only)
  1 pelvis (R animated)          -> no named joint, matrix slot 1
   2 (R)                         -> spine base
    3 STN_MUNE  aim +X at target 44
     44 chest point  T=def(0.389,0,0)
      4 (T=def, R)  5 j_kubi aim at target 45   45 head point T=def(0.21)
      7 k_mune (R)
      8 k_waki_l (T=def, R)  9 (T=def, R)  10 j_kata_l IK-upper  11 j_ude_l IK-lower (T=def)
          41 wrist point (T=def)   12 k_te_l (T=def, R) [+ tekubi_l]   13 hand-shape scalar
      16 k_waki_r ... 17, 18 j_kata_r, 19 j_ude_r, 40, 20 k_te_r [+ tekubi_r], 21
   25 k_kosi (R)
    26 (T=def, R)  27 j_momo_l IK-upper  28 j_sune_l IK-lower (T=def)  43 ankle point, 30 k_asi_l (T=def,R)  31 k_toe_l (T=def,R)
    33 (T=def, R)  34 j_momo_r ... 35 j_sune_r, 42, 37 k_asi_r, 38 k_toe_r
```

Flags used by the final pass `0x186468` (recursive over the tree): 0x100 translate by def T;
0x200 rotate by def R; 0x400 translate by animated T; 0x800 rotate by animated R; 0x1000 store
matrix to slot; 0x8000 load stored matrix (node 1); 0x02004000 skip (nodes 0, 46, already folded
into node 1's matrix by pass 1); 0x80 with 0x01000000 = aim, 0x00800000 = IK upper,
0x00200000 = IK lower; 0x0c000000 = also write the tekubi wrist frame; 0x10000000 = node 13/21
hold a hand-shape scalar (`obj+1224/1240`), not a transform; bit31 = no push/pop.

Unused by the body rig: nodes 6, 14, 15, 22, 23, 24, 29, 32, 36, 39 (node 24 is animated in
body motions but nothing reads it here), rotation channels of 40-46 (the walk has constant
(0,-0.024,-0.1) there), animated rotation of nodes 3, 5, 10, 11, 18, 19, 27, 28, 34, 35 (fully
replaced by aim/IK).

## 4. Solver

Targets 40-46: translation channels, in root (node 0) space: `p = W0 * t` (`0x185cb0`,
`0x185d58` load node 0's matrix and transform). 40 = right wrist, 41 = left wrist, 42 = right
ankle, 43 = left ankle, 44 = chest (spine aim), 45 = head/gaze aim, 46 = pelvis position.

- Aim (`0x186ea0`): v = target in parent-local coordinates (`0x219f80`, rigid inverse);
  local = Rz(atan2(v.y, v.x)) * Ry(atan2(-v.z, |v.xy|)); +X points at the target, no pole.
- Two-bone IK (`0x185d58` upper, `0x185ea0` lower, same in `0x186468`): v and d = |v| in the
  frame of the upper joint's parent (nodes 9/17/26/33 are animated and orient the bend plane;
  there is no pole vector). a = def[lower].T.x, b = def[target].T.x.
  cosA = (a^2+d^2-b^2)/(2ad), cosC = (a^2+b^2-d^2)/(2ab), both clamped to [-1,1].
  upper = Aim(v) * Rz(sU * A), lower = T(def[lower]) * Rz(atan2(sL*sinC, -cosC)) = Rz(sL*(pi-C)),
  where s = +1 if def side word != 0 else -1 (arms: upper -1, lower +1; legs: upper +1, lower -1).
- Wrist twist (`0x186c0c`): wrist = W[lower] * T(def[hand]); hand = wrist * R(hand angles);
  tekubi = wrist * Rx(atan2(|z.z|, z.y) - pi/2), z = third column of the hand rotation
  (constant (0,0,1) at `0x515ba0` transformed by the hand rotation).

Engine runs three passes (`0x185860` FK+IK recording angles with `0x187028`, `0x185f70` FK of
recorded angles writing reached target positions, `0x186468` final). For one motion without
blending they reduce to the single pass implemented here (the final pass re-aims at reached
positions, which lie on the same rays).

Not reproduced (gameplay-only): motion blending/transitions (buffers node+60..+72,
`0x189ee0`, obj+914 flags), head look-at at the opponent (`0x188820`, node 5), ground/height
adjust (`0x1862d0`, obj+960..), leg target ground offsets and limb override targets
(obj+1056+36k, `0x186660..`), world placement (`0x183980`: slot * root placement; position
obj+120, facing obj+12).

Slots and names (31 matrices, obj+72): slot -> node table `0x5153f0`, slot -> name `0x515410`
into the 87-name table `0x40ad60`; `0x183640` binds node matrix pointers; `0x183980` copies slot
matrices into obj+80[name index] after applying world placement.

## 5. Verification

- `rig.py` (prototype) + `draw.py` stick figures: `out/walk.png`, `out/kamae.png`.
- `skin.py` deforms the converted Akira GLB vertices with world * inverse(bind) and splats them:
  `out/walk_skin.png` (AKIRA_TA_WALKF frames 0/11/22/33), `out/kamae_skin.png`
  (COMMON AK_SY_KAMAE), `out/ponken_skin.png` (AKI_SP_PU_PONKEN double palm). All show a coherent
  character, guard up, feet on the ground line, no mesh tearing.
- Walk numbers: pelvis travels 0 -> -1.12 m (Z) over 40 frames, 42 planted at (0.15,0.14,-0.37) for
  frames 0-20 while 43 swings forward, then 43 planted at z -0.84..-0.91 while 42 swings; knees bend
  forward (-Z) and elbows point down/back in every sampled frame.
- `remap` accepts every motion in AKIRA/COMMON/JEFFRY/PAI/EP (2 COMMON records with scale noted).
- Rust: `cargo test rig::` (4 tests): matches the Python prototype to 2 mm on all 22 joints
  (walk frame 20), IK end effectors reach targets, all matrices rigid, channel remap, Hermite,
  local TRS chain reproduces world matrices.

Unverified / guessed:
- `EX_ATTACH` (j_ex_03..14 cloth bones follow k_waki / j_sune / j_momo): the engine drives them
  with separate secondary-motion code not analysed.
- sin/cos assignment of the VU0 routine is inferred from naming; the renders (knee and elbow
  directions, foot orientation) would be mirrored/broken if it were swapped.
- Skeleton table choice per character model folder (`skeleton_for_model`) is by name; MTX1 of
  some characters differs slightly from the table (e.g. BLK shin 0.473 in MTX1 vs 0.449 in
  table 10, Jeffry 0.502 vs 0.462). The engine uses the table; small stretch is expected and
  matches the game.

## 6. Public API (`src_rig.rs`, module `rig`)

```rust
pub type Mat = [f32; 16];                    // glTF column-major
pub type Key = (u16, f32, f32, f32);         // frame, value, in, out
pub const SKELETON_T: [[[f32; 3]; 47]; 13];
pub const DRIVEN: [(&str, Option<usize>); 22];
pub const EX_ATTACH: [(&str, &str); 12];
pub fn skeleton_for(character: &str) -> usize;          // motion-file label -> table
pub fn skeleton_for_model(ch_dir: &str) -> usize;       // "CH_AKI" -> table
pub fn eval_keys(keys: &[Key], frame: f32) -> f32;
pub struct NodeChannels { pub nodes: Vec<[Option<Vec<Key>>; 6]>, pub frames: u32 }
impl NodeChannels { pub fn from_named<'a>(frames: u32, chans: impl IntoIterator<Item=(u8, &'a str, Vec<Key>)>) -> Self }
pub struct Posed { pub nodes: [Mat; 47], pub tekubi_l: Mat, pub tekubi_r: Mat }  // .joint(name)
pub fn pose_world(skel: usize, ch: &NodeChannels, frame: f32) -> Posed;
pub struct JointIn<'a> { pub name: &'a str, pub inv_bind: Mat, pub parent: Option<usize> }
pub struct Trs { pub t: [f32; 3], pub r: [f32; 4] /* x,y,z,w */, pub s: [f32; 3] }
pub fn joint_worlds(joints: &[JointIn], posed: &Posed) -> Vec<Mat>;
pub fn pose(skel: usize, ch: &NodeChannels, frame: f32, joints: &[JointIn]) -> Vec<Trs>;
pub fn fix_quat_continuity(track: &mut [[f32; 4]]);
pub fn decompose(m: &Mat) -> ([f32; 3], [f32; 4], [f32; 3]);
pub fn inverse(m: &Mat) -> Mat; pub fn mul(a: &Mat, b: &Mat) -> Mat; pub fn euler(r: [f32; 3]) -> Mat;
```

## 7. Integration snippet

```rust
// model: crate::model::Model with joints (name, inv_bind); parents = the hierarchy you write in the GLB
let joints: Vec<rig::JointIn> = model.joints.iter().enumerate()
    .map(|(i, j)| rig::JointIn { name: &j.name, inv_bind: j.inv_bind, parent: parents[i] }).collect();
let skel = rig::skeleton_for_model("CH_AKI");
for (name, m) in &set.motions {                       // crate::motion::MotionSet
    let ch = rig::NodeChannels::from_named(m.frames, m.channels.iter().map(|c| {
        (c.node, c.kind, c.keys.iter().map(|k| (k.frame, k.value, k.tin, k.tout)).collect())
    }));
    let fps = 30.0;
    let n = ((m.frames - 1) as f32 * fps / 60.0).floor() as usize + 1;
    let frames: Vec<Vec<rig::Trs>> = (0..n).map(|i| rig::pose(skel, &ch, i as f32 * 60.0 / fps, &joints)).collect();
    // per joint: times i/fps, translation channel (t), rotation channel (r, run fix_quat_continuity),
    // optionally drop joints whose track is constant. One glTF animation per motion name.
}
```

Suggested outputs: `models/<char>/<model>_<set>.glb` or a separate animation-only GLB per motion set
sharing the model's node names; gallery manifest item per motion with `{character, motion,
frames, glb, animation_index}` so the viewer can play it on the model. Motion sets: character file
(e.g. AKIRA) plus COMMON entries prefixed with that character's code (AK_*).

Hierarchy note: the current GLB parents were inferred from names (o_* objects under k_toe_l etc.).
For animation, a cleaner choice is the engine tree from section 3 mapped onto names:
a "root" node (node 0) and a "pelvis" node (46 + 1) with k_kosi and STN_MUNE as siblings under
the pelvis (the spine is NOT a child of k_kosi in the engine); STN_MUNE -> k_mune -> j_kubi, k_waki_* ->
j_kata_* -> j_ude_* -> tekubi_* / k_te_*; j_momo_* -> j_sune_* -> k_asi_* -> k_toe_*. `pose` works
with any parent array because it derives locals from world matrices.

## Files

- `src_rig.rs` (also `proj/src/rig.rs`, `mod rig;` added to `proj/src/main.rs`), tests pass.
- `rig.py`, `draw.py`, `skin.py`, `mtx.py`, `deftab.py` (dumps `skeletons.json` from the ELF), `vu.py`
  (VU0 macro disassembler post-filter for r2 output).
- `out/*.png` sample renders.

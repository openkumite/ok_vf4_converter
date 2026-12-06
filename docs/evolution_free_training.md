# Evolution Free Training (SLUS-20616)

`parse_free_training_evo` exports typed definitions under
`gameplay/modes.json.free_training`. The older symbol-prefix export omitted
these local LibWindow objects, leaving the engine without their menu rows.

The 48-byte definitions at 0x4c0740 and 0x4c0800..0x4c09b0 contain the
origin, content size, row pointer/count and horizontal centering flag.
Rows are 8-byte pairs. Kinds 0/2 are actions, 1 is static text, and 3/4
reference choice descriptors. Choice counts occupy the low byte of the
descriptor word at +12. Export text and choice IDs, not mutable PS2 pointers.
IDs index the separately converted `ui/text/trn_free.json` strings.

The character-state lists at 0x4baf70 have 12-byte entries containing a
pointer and count. They include character-specific stances beyond Standing,
Crouching, Jumping and Fighting. Export all lists even while the engine's
special stance behavior remains unfinished. The real-disc UI test checks
the root actions, CPU choice IDs, dimensions, character lists and truncation.

The engine also consumes existing CPU command sequences: CM_JUMP is Up for
one frame, then Up+K for 51 frames; CM_YOKE_U is neutral for two frames then
Up for one. These are controller sequences, not animation shortcuts.

For native jump physics, act_rc_jump (0x20a0e0) uses character bytes +0xc
and +0xd, already exported as `jump_airtime_frames` and
`small_jump_airtime_frames` in physics.json. At takeoff it anchors to the
previous posed hips, not the raw animation root. It derives initial vertical
velocity from gravity, flight duration and the MOTHEAD landing height.
rob_coma_control (0x201900) synchronizes animation to remaining flight time,
including the pause at the small jump's frame 21. Runtime implementations
must reproduce these as native gameplay rules; they do not execute PS2 code.

2026-12-06 PCSX2 reference: Brad's 53-frame small-jump cycle in TRA1 has
takeoff at motion frame 9, four samples of frame 21, a repeated frame 28,
landing at frame 35 and the next displayed frame 37. The engine fixture
records motion frame, airborne status and anchor/hips height each frame.
These measurements cover this jump, not every directional or attack jump.

`edge_positions` exports the two vectors at 0x4badc0: (-3.6,4,0) and
(-1.8,4,0). frtrPositionSetting (0x32d770) applies X offsets 0,-1,-2,-1
for rings 1..4. The CPU-edge command mirrors/swaps these vectors. Live
TRA1 menu selection confirmed both resulting pairs and +90/-90 degree
facing. Save stores places, facing and camera, and rejects busy/airborne
fighters; restore initializes fresh fighters rather than restoring attacks.

The `command_icons` map exports the twelve P/K/G, direction and plus sprite
rectangles from 0x543ac0 (four floats per entry) into SCROLL/_TRA_COM_PKG.
`lwdDispCommandTex` at 0x1be360 uses this table. The renderer must preserve
`<CMD_...>` tags and draw these images; removing the tags also removes the
actual command from the Counterattack menu and help text. `<BR>` is a line
break, not a removable styling tag.

Counterattacks use getter 0x332380 index 17, byte 0x8fce4f. The execution
routine is `entReversalMode` (0x2d4640), entered after guarding with reactions
3/4 and ordinary standing/crouching states. It waits until fewer than six
lock frames remain, then supplies controller sequences from the existing
CPU export. Choices are None, a normal attack-table selection, CM_P
(CM_BPK for Vanessa), CM_DP, the standing/crouching-opponent throw tables,
and `trn_cpu_mid_waza_fast_tbl` / `trn_cpu_mid_waza_slow_tbl`. The original
has additional Vanessa offensive-stance overrides and a dash guard-cancel
prelude for some crouching characters; those are not yet reproduced by the
engine's ordinary-state implementation.

PCSX2 reference, 2026-12-06: AKI P guarded by MUE in TRA1, starting positions
X=-0.45/+0.45, all seven counter choices captured. Brad's fixed commands
produce MUE_TA_PUNCH_S, MUE_SY_PUNCH, MUE_TA_PU_BODYHOOK and MUE_TA_KN_KNEE.
The displayed guard reaction starts two frames before the actual lock is
set. Compare counter timing from lock onset, not that anticipatory animation:
13 lock frames, then the first attacking frame 14 frames after lock onset.
The engine now recognizes buffered inputs on the frame control releases a
zero lock, removing its former extra idle frame. Menu confirmation returns
to CPU settings at the Counterattacks row; Back cancels a highlighted choice.

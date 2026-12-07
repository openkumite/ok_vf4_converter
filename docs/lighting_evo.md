# Evolution lighting and fence presentation notes

SLUS-20616, VA = file offset + 0xFFF80. These notes distinguish decoded
behavior from the current native approximation.

## Static lighting

`set_stage_light` (0x28EA90) selects separate STAGE_LIGHT and ROB_LIGHT blocks.
`el_set_light_info` (0x28D770) halves infinite-light diffuse/specular colours;
the global ambient is not halved. `El3D_put_light_env` (0x3AA400) copies the
first three diffuse colours and ambient into the normal-light colour matrix
at 0x924220. Its entries are floats, not fixed-point integers.

`El3D_dc_vert_func_id_get` (0x39A830) selects different vertex paths according
to the source colour/normal/UV flags. Normals plus COLOR_0 select normal light;
normals without colour select material light. The normal-light implementation
at 0x3AC3E0 computes three clamped NdotL values, multiplies the colour matrix,
clamps the resulting RGB factors to one, then multiplies the incoming byte
colour. Alpha is preserved. Material ambient/diffuse are not used on this path.

A live PCSX2 Castle capture on 2026-12-06, slot 7, gave these columns at
0x924220:

| Column | R | G | B |
| --- | --- | --- | --- |
| Light 0 | .7 | .7 | .7 |
| Light 1 | .3 | .45 | .6 |
| Light 2 | 0 | 0 | 0 |
| Ambient | 0 | .05 | .05 |

This agrees with STAGE_LIGHT SN_CAS's diffuse values 1.4/1.4/1.4 and
.6/.9/1.2, ambient 0/.05/.05. The OpenKumite regression checks the corresponding
factors when facing each opposite light. This is a calculation check, not a
complete pixel-matched stage comparison.

PS2 vertex RGB is neutral at 128, and may reach 255. glTF COLOR_0 is restricted
to [0,1], so the converter writes RGB/255 and node extra `color_scale=255/128`.
Native import restores the range. Alpha keeps its existing 128-neutral scale.
For scenery without vertex colours the material's diffuse and ambient ratio
are retained; the material cache distinguishes these from vertex-coloured
objects using the same texture ID.

Material specular, point/spot attenuation and special effect passes are not
implemented by this initial static-lighting repair. In particular NYC's
ROB_LIGHT contains ambient only because `nyc_light_ctrl` (0x27EED0) and
`rob_search_lightx2` (0x27D990) build per-character lights at runtime. These
depend on fighter position, camera angles and search-light state; substituting
a brighter global preset would not reproduce the original.

## Breakable fences

`efc_rom_fence_roots` (0x44E208) and `efc_yam_fence_roots` (0x44EEA8) point to
24 panels and 24 posts. A 0x24-byte entry has xyz at +0, signed yaw at +0xC,
display group at +0x10, remnant group at +0x14, remnant yaw at +0x1E and
runtime flags at +0x20. `efc_fence_def_disp` (0x279440) draws effect bank 1,
which is EVOEF2, using display-group numbers rather than mesh indices.

The panel hides when broken. A shared post hides when both adjoining panels
are broken. Rail remnants follow the adjoining break flags, with an extra
rotation on one side and an X mirror on the other. `gameplay/fences.json`
exports placements and group IDs; OpenKumite binds them to its collision
segments by panel position, since its internal side numbering differs.

These objects use `eobj_alphalight_put` (0x2670A0) and the sorted
`disp_effect_fence` pass (0x267AD0). The original also substitutes distant
opaque meshes: Rome panel/post groups 167/169 in EVOEF2 become groups 680/681
in EVOEF; Great Wall 0/168 become 323/324. OpenKumite currently uses the
camera-distance alpha pass already checked for NYC, without this distance
mesh substitution. Exact Rome/Great Wall alpha comparison, flying debris and
the authored breaking animations remain pending.


## Castle surface effect (decoded, not yet ported)

The missing snow floor is a separate procedural pass, not a static-stage
lighting failure. `init_snow_grd_data` (0x289070) initializes 71 by 71 points
from x,z=-5 with spacing 1/7. Initial height is 4.21 + .08*sin(.95565*z)
(the exact instruction constants should be retained). The authored depression
table at 0x553180 maps a 101-column index to the 71-column grid and adjusts
height relative to the floor from 0x450990. `snow_grd_coli_ball` (0x287500)
lowers affected points under body spheres, with a six-tick contact gate and
per-step displacement cap at 0x450E18; neighboring points are queued for
normal/color updates. `ps2_grd_disp` (0x285D90) draws this separate surface
with per-vertex RGBA, using texture `_STG__efcas_tex01` (name 0x5572F0).
The falling snow uses `_STG__efcas_kemu03` (0x557302) and a separate 800-triangle
pass. These paths remain pending; do not replace them with a brighter floor
material or claim the current Castle comparison matches the original.

## New York fighter search lights (2026-12-07)

`dynamic_lights.json` exports the two source positions (-20,20,9) and
(18,20,10), RGB (1,1.1,1.4), angular spread 75 degrees, gain 3.5, and
back-facing colour limit 2 directly from the initializer's float constants.
The instruction forms are checked before extraction.

`rob_search_lightx2` (0x27D990) uses the motion centre F+0x8C and camera yaw
(camera+0x3A). The wrapped short yaw difference divided by 32768 is d.
Ambient is multiplied by 1 - d*d/2. Each light's colour is
`3.5 * (RGB/2 + (2 - max(RGB/2)) * d*d)`. Its direction rotates by
75*d degrees, quantized to a short angle; elevation is adjusted using
F+0x166. Although two directions are computed, nyc_light_ctrl installs only
the first in each fighter's slot 1 (0x27F6D8..0x27F6F4).
The other slots retain the stage defaults. Shadow direction is the
unrotated vector from source to motion centre (0x27F344 / 0x27F4A4),
independent of the camera-facing colour/direction adjustment.

Live NYC VS Goh/Brad samples agree for ambient, RGB and direction through
idle, walking, evasion and crouching. For that isolated reference, the next
stage request at 0x737898 was set to NYC before normal stage loading; no
lighting code or light values were patched. The engine fixture records the
source and the small sampling tolerance for movement across adjacent ticks.
Building search-beam volumes, helicopter passes and animated scenery
point/spot lights are separate paths, not covered by this fighter-light export.

### Authored stage programs and beams

The extended dynamic-light export decodes all seven SI tables at 0x43dda0.
Each channel retains its default and frame/incoming-tangent/outgoing-tangent/
value keys; tangents are in seconds. The decoder handles empty BSS pointers
without accidentally reading ELF debug data. Program 0 is Aquarium's two
moving point lights, 2 New York's red beacons, 3 its building beam directions,
and 6 Arena's three searchlights. Programs 1, 4 and 5 are retained for the
separate fixed-building and Rome event dispatch paths.

New York also exports the original beam length (32), draw offset (-0.9),
scenery emitter locations, beacon corner/phase parameters and effect groups
3/4 and 74/75. Arena uses EVOEF_ARE groups 128/129. These are authored effect
meshes, including their transparency and additive materials.

Runtime samples at four program times match the reconstructed red curve to
1e-5. Original tilt F+0x166 uses the preceding pose's rotating hip matrix
(slot 1/node 1), followed by nlRotateRY(matrix[0].y); the translation-only
motion-centre node 46 cannot supply this angle. Four Goh poses agree to two
short-angle units with that extra frame of delay.

Temple now exports display groups [0,1,3] normally and [3,4,5] in training:
group 3 is the receiver drawn after the original reflection capture. Native
planar reflection targets are a renderer reconstruction, not exported PS2
framebuffer data. Original mirmap glass, rippled-water compositing and Rome's
event-triggered light dispatch remain separate parity work.

### Shallow-water surface

`dynamic_lights.json.water` extracts `init_new_wave` (0x1e1220),
`calc_wave2` (0x1e0850), `init_wave2` (0x1e0b00) and `add_wave2`
(0x1e0f80): 46x46, origin -4, spacing 8/45, height 4.3, damping .985,
Courant .25, impulse radius .1 and depth -.1. Contacts at 0x5480f0
select 11 joint slots; the export resolves names through 0x46fcb0 and
retains sphere radii. `calc_wave2` displays the undamped new height but
stores its .985-damped value for the following update. Its boundaries
are fixed. The display colour set at 0x1e0654 is (128,136,144,40).
WAV display groups now distinguish normal [0,1,3,4] and training [0,3,4,5];
group 3 is the pool-bottom refraction source, not the water surface.
The native renderer reconstructs moving geometry and planar reflections;
the VU refraction/distorted-UV pass remains unverified.

## Additional rendering data (2026-12-07)

GLB material extras now retain the original `specular` RGB and `spec_power`
for material-lit scenery only. The COLOR_0 normal-light path does not inherit
these material coefficients. `El3D_apply_material_light` 0x39d5b8..0x39d610
uses a squared reflected-eye lobe; other material paths are still being audited.

`dynamic_lights.json` now includes `rome`: eight variants from 0x4532f0,
base sky 671, initial variant 4, lightning bolt object/short-angle/scale/position
records, the terminated afterimage group sequence at 0x459910, and ten intact
statue groups from 0x459190. `efc_thunder_ctrl` 0x28bea0 and
`efc_thunder_disp` 0x28bca0 supply timing and draw order. Point-light program 4
matches 20 PINE samples from the original; statue event program 5 remains to
be connected to its destruction controller. Do not conflate intact statue
rendering with destruction support.

The native renderer's planar glass and water refraction are high-level
reconstructions. Their optical coefficients/blending and curved mirror-map
surfaces still need matched PS2 validation. New York's helicopter curves are
already in `motion/ep.json` (HELI*/HELISPOT*), but original event enable rules
must also be respected; drawing them unconditionally would not be parity.

## Destruction and secondary motion follow-up

`parse_rome_thunder` now decodes the ten 0x50-byte statue records at 0x459190:
intact/broken groups, trigger position, duration, fragment mask, and the original
48-byte effect sequence records. The eleven motion bindings at 0x44ff80 map EP
curves to display groups and placement offsets. The 0x55f7b0 effect rig has 32
independent children of root 0; humanoid IK must not be applied. ROM fence panel
and post animations use EP 37/38, YAM 35/36, with the original skipped nodes.

`secondary.json` exports the executable's 48 `osage3_tbl_CH_*` tables and each
costume's 24-byte parameter records. Parameter shorts +0/+2 mean axis order
(0..3) and angular bound, not two independent bounds; zero bound is unrestricted
(`make_axis_matrix3`, 0x2b55e0). +4/+8/+12 hold pull, drag and additional gravity;
+16/+18 hold initial Y/Z angles. Jeffry and Wolf intentionally have pull values
near 100, so a validator must not reject them as corrupt.

Default accessory OSGT files add 135 chains, including Lau's nine-joint braid.
OSGT offsets are relative to the payload after its 16-byte header; +0 is the
null-terminated chain-pointer table. Opcodes 1/2/3/0/4 encode root, collision,
link and terminal links as in the executable tables. Link +8 selects the global
joint-name slot; +12 selects the owning costume's parameter record. The native
engine resolves names against the converted rig. Accessory chains replace any
body chain using the same joints. Extra-costume BSS defaults and nondefault
Quest-item parameter patches are not claimed to match the original runtime.

`export_fences ELF OUTPUT [EXTRACTED_FILES]` refreshes fences, dynamic lights and
secondary metadata atomically. Passing the extracted VF4FILES directory includes
accessories; full `assemble::gameplay` reads them directly from the disc. Retail
regressions cover statue/fence bindings, body chains, and Lau's accessory chain.

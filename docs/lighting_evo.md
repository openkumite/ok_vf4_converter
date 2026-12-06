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

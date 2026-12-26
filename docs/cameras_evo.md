# Evolution authored cameras

SLUS_206.16: `pose_sicam_tbl` at 0x421330 has 288 pointers to
16-byte records: channel-pointer table, half-float defaults, float start/end
time, flags. Eight channels are eye XYZ, target XYZ, roll degrees, FOV degrees.
Each non-null channel points to a u16 count and a u32 key pointer at +4.
Eight-byte keys contain i16 frame, half incoming tangent, half outgoing
tangent, half value. `calc_curve_value16_camera` (0x2a9580) evaluates cubic
Hermite in seconds (key frame /60), clamping outside the key interval.

`vfx_winner_pose_tbl` at 0x570490 has ten (u16 motion, i16 camera) pairs
per character, in executable character order. Camera -1 requests the
procedural camera. `rob_winner_pose_init` selects the default first three
poses or button-dependent alternatives. `calc_si_camera` type 2 mirrors
local X and transforms both eye and target through F+0x3d8. The game samples
the previous elapsed time plus track start before incrementing elapsed.

Export: gameplay/cameras.json. The engine performs high-level interpolation;
no guest instructions execute. Disc-backed tests cover table identities,
key ordering and truncated input. Live camera-work comparison lives in
OpenKumite tests/evo_ps2_winner_camera.json. The VF4 arenas (stage 33 on)
film 37 of the poses with tracks of their own, chosen by change_pose_camera
(0x215260): `old_cameras`, by the number of the track they replace.

`flights` are the 115 tracks of `stage_sicam_tbl` (0x435b40), in the world's
frame: the camera over the empty arena before a fight (game_stage_disp
0x22c110, 240 frames). Each stage has four, one picked at random
(game_stage_disp_init 0x222590): stages.json `flights`, from the row of
`stg_cam_tbl` (0x43bd80) that the stage's record names at +0x38. Two keys on
one frame are a cut.

Pack format 11 additionally exports all 202 `nagerare_sicam_tbl` tracks
(0x3f9c40) as `throws`. Signed key times are preserved: some authored
tracks begin before frame zero. Timeline type 17 (`pp_si_camera`,
0x1fddc0) is eight bytes, containing frame, paired camera index, bank and
end frame; type 16 resets to the normal camera. The former four-byte
fallback truncated the bank and end frame. Bank 1 uses twice the event
index plus the native screen-side/mirror variant. Throw curves transform
through the receiving fighter's model, clamp the target to the stage floor
and the eye to at least one metre above it. Basic throws without camera
events retain the procedural tracking camera.

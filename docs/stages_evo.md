# Evolution's stages: what the pack's `gameplay/stages.json` holds

SLUS_206.16, by symbol (RE.md). **[V]** read from the ELF / checked in RAM, **[G]** a guess.

## Stage numbers [V]
`stage_info` 0x45b9e0: 47 entries of 16 bytes `{name, 1, record, 0}`; the index is the stage number the game keeps
in `stage_no` 0x79eb60 (ROME 0, NYC 1, CAS 2, AQUARIUM 3, YAM 4, UMI 5, WAV 6, TRA1..4 7..10, EDT 11, DDF 12, DEBUG1
13, DEBUG2 14, DURAL 15, DJO 16, GARDEN 17, VIP 18, HBR 19, CAV 20, NOH 21, ARE 22, BAN 23, VF1_01..09 24..32, the
old (VF4) versions 33..46). The record (`stage_tbl_<code>`, 0x50 bytes): +0 name, +8 sound record, +0xc effect table,
+0x10 fighter places, +0x14 fog, +0x24 ring-out motion table (collision.md 9), +0x28 ring centre (x, y, z).
`debug_stage_name` 0x45a2f0 (by stage number) names its block in STAGE_LIGHT.DEF (`SN_ROM`, `SN_VF01`, `SN_ROM_OLD`):
stages.json `light`; `code` is that name without `SN_` (VF0n -> VF1_0n), the key of collision.json's
`stage_collision` (the old versions' from PS2_<code>.MRG's ST_<code>_COL.BIN, as `<code>_OLD`).

stages.json `fog`: the record's +0x14 (`stage_fog_<code>`: u16 on, r, g, b, f32 start, end, density; `null` when off),
which `stage_fog_init` 0x290240 takes. STAGE_LIGHT.DEF's `STAGE_FOG` rows are VF4's: only the old versions agree with
them, and the running game never applies them.

## Ring kinds (from the collision, collision.md 4) [V]
| kind | stages | |
|---|---|---|
| wall | AQUARIUM, HBR, CAV, ARE (5.0 / 6.0 m, 6 m high), TRA1 glass (5.05, 3.1 m) | no ring-out |
| fence | WAV (4.0, fixed 0x1200, 1.8 m); NYC, CAS, TRA2 (6.0 / 5.95, 1.8 m) | NYC, CAS, TRA2: the four 2 m corners have no fence (`open_corners`) |
| breakable_fence | ROME (5.85), DJO, YAM (6.0), TRA3 (5.95): 24 segments, 1.8 m, flag 1 | a segment group breaks (collision.md 9) |
| open | UMI, NOH, GARDEN, BAN, DURAL (8.2), VIP (7.2), TRA4 (8.0), VF1_01..08 (8.2), VF1_09 (16) | ring-out at the edge |
The old versions keep their stage's kind (stages.json).

## Sound [V]
The record's +8 (`sound_stg_<code>`, current_stgsnd 0x8653f0): s16 +0 bank [G], +2 music, +4 ambient [G], +6 the wall
hit sound, +8 the wall break sound (snd_req_rob_act: rob sound flags 0x400 / 0x2000, the wall-hit effect's 0x400 /
0x2000 of collision.md 4.4), +0xc / +0x10 / +0x14 ambient callbacks. Music (`flag_sound` 0x2cd5c0): an id >= 0xc81
-> `se_ps2_add_list`[id - 0xc81], else `snd_name_tbl`[id] +0xc: `(a0, a1)` for `sound_req_ps2`; a0 0x7ffe streams
`adx_filename_5060`[2 a1] (`adx/<name>.adx`; [2 a1 + 1] `adx50/`, the 50 Hz one) = VF4STRMS/ADX/<NAME>.ADX. Training
stages (7..10) play `chara_to_stage_bgm`[the player's character] (Goh, Brad: -1 -> a random one of the first 13).

## Effects (floor kinds) [V names, G meaning]
stages.json `effects`: the `*_init` functions of the stage's effect table (`effect_stg_<code>_tbl`, up to -1). The
floor's look and sound come from them: CAS snow (`efc_snow_*`, footprints kept by `restore_snow_grd`), UMI sand
(`efc_sand_*`), WAV water (`efc_splash_*`), DJO dust (`effps2DjoDust*`), BAN rain (`efc_rain_*`), YAM breakable tiles
and fence (`efc_yam_break_*`, `tile_break_req`), GARDEN / NOH leaves; ROM / DJO / YAM / ARE / TRA fences (`efc_*_fence_*`).

## VS stage select [V]
`select_stage_data_tbl` 0x43e360: 24 entries `{u8 flags, u8 stage, u8 ?, u8 old version (0xff none), label}`;
`select_old_stage` picks the old version. Stage 3 flags = VS stages (HBR, SUI, ARE, CAV, YAM, DJO, ROM, WAV, NYC, CAS,
UMI, NOH, BAN, GDN, DURAL), 0 = VF1 and the training rooms.

## The old versions' models [V files]
Evolution keeps VF4's stages whole: `STAGE/PS2_<code>.MRG_GZ` (model, bank, collision, effects) for ARE BAN CAS CAV
DJO DUR GDN HBR NOH NYC ROM SUI UMI YAM. The pack writes their models as `stages/<code>_old.glb` (manifest code
`<code>_OLD`, as stages.json and collision.json name them), so their music is packed too.

## Checked on PCSX2 (vf4conv9)
In the arcade's first fights (re/py/arc9.py: `save_enemy_type` 0..3 -> NOH, ROME, AQUARIUM, CAS, each course's first
pair of `cpu_mode_data_tbl`): `stage_no` and `current_stgsnd` are the record's (ROME sound_stg_rom 0x54d880), its music id
(+2) 81 / 75 / 87 / 39 and wall sound (+6) 899 / - / 875 / 911 as stages.json's; ring-outs and wall hits: collision.md 9.
The old versions (vf4conv11, re/py/arc11.py: the stage written into the arcade courses' first pair): OLD ROME (33),
OLD NYC (34) and OLD NOH (44) load with their own sound records, music 3207 / 3208 / 3219 (`colosseum`, `city`,
`shrine`.adx through `se_ps2_add_list`) and wall sounds 899 / 883 / none, as stages.json's.

## Camera-distance fence pass [V, disassembly]
`disp_stage_fence` 0x291270–0x2913dc chooses the group in
`fence_groups.normal/free_training`. NYC, CAS, SUI, WAV, TRA1, HBR, CAV,
CAS_OLD, SUI_OLD, HBR_OLD, CAV_OLD and ARE_OLD use group 0; TRA2 and
NYC_OLD use group 1. SUI uses group 5 in Free Training (main mode 3,
submode 4–6). Other stages have no static fence group in this pass.
ROM/YAM's separate effect fences are not static stage groups.
The alpha-light opacity is distance dependent, including for opaque posts;
it cannot be inferred from a material's texture alpha or glTF alpha mode.

## Mode-dependent geometry [V, disassembly]
`display_groups.normal/free_training` includes both normal and static fence
groups for NYC, CAS, SUI, UMI, DJO, GDN, NOH, CAS_OLD and UMI_OLD.
`disp_stage` dispatches through 0x557c80. SUI's normal groups 0/1/2 are
replaced by 3/4/5 in Free Training; using the training set in a normal match
selects the wrong aquarium enclosure. DJO similarly changes 1/2 to 3,
GDN 0/1 to 2, and NOH 0 to 2. NYC adds group 2; CAS adds group 3;
CAS_OLD replaces group 1 with 3; UMI/UMI_OLD add group 1.
The field is null for stages whose additional effect, reflection or dynamic
flag passes need separate treatment. It is not a complete rendering recipe.

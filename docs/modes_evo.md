# Evolution's game modes: what the disc holds (notes for later phases)

Notes (job vf4conv8, 2026-12-04): where each mode's data and logic live in SLUS_206.16 (symbols from its `.symtab`,
RE.md) and on the disc. **[V]** read from the ELF / files, **[G]** guess. The pack's `gameplay/modes.json` (format
`vf4evo_modes`, job vf4conv10, `charlogic::parse_modes_evo`) holds the data objects below by symbol name in four
groups (`items`, `quest`, `training`, `menu`), as `cpu_ai.json` does: u32 words, a word pointing at a written
object's start given as its name, one pointing at a C string as `{"str": ...}` (the menu labels).

## Main menu [V]
`sMainSel_*` 0x550270.. (0x30-byte nodes: id, next, first child, ..., label string at +0x20): ARCADE (children
AOI COURSE, SARAH COURSE, PAI COURSE, LION COURSE, EXIT), VS, KUMITE (shown as QUEST), TRAINING (COMMAND, FREE,
TRIAL: TUTORIAL / TACTICS / CHALLENGE / MISSION, GUIDE), REPLAY, OPTIONS (SETTINGS: GAME, SOUND, CONTROLLER,
SCREEN, WALLPAPER; SAVE SYSTEM FILE; RESULT; INIT PLAYER DATA; SPECIAL). Callbacks `mainsel_callback_<node>_*`.
Layout / sprites: docs/menu_mainsel.md (VF4's; Evolution's tree above differs).

## Arcade [V]
`cpu_mode_data_tbl` 0x43de80: 4 courses x 11 (character id, stage id) byte pairs, the course = `save_enemy_type`
0x737078 & 3 (the menu's course [G: rows 0..3 start with Aoi, Sarah, Pai, Lion]), the stage number `chapter`
0x737788 (0..9 read by `game_mask_init` 0x22ce38 into `next_chara` / `next_stage`; >= 10 ends;
`game_next_stage_arcade` 0x2274e0). Character ids as charlogic.md, stage
ids = the stage list 0x45b9e8 order (ROME 0, NYC 1, CAS 2, AQUARIUM 3, YAM 4, UMI 5, ..., DURAL 15, DJO 16,
GARDEN 17, VIP 18, HBR 19, CAV 20, NOH 21, ARE 22, BAN 23):

| course | opponents 1..10, then Dural on DURAL |
|---|---|
| 0 Aoi | Aoi NOH, Shun CAV, Brad NYC, Wolf ARE, Sarah ROME, Jeffry UMI, Akira DJO, Lau BAN, Goh GARDEN, Lei-Fei YAM |
| 1 Sarah | Sarah ROME, Jacky NYC, Goh DJO, Vanessa HBR, Kage GARDEN, Aoi NOH, Jeffry UMI, Lion CAS, Brad CAV, Pai AQUARIUM |
| 2 Pai | Pai AQUARIUM, Jeffry UMI, Akira DJO, Lau BAN, Lion CAS, Goh NYC, Brad CAV, Vanessa HBR, Kage GARDEN, Wolf ARE |
| 3 Lion | Lion CAS, Brad BAN, Wolf ARE, Lei-Fei YAM, Goh GARDEN, Sarah ROME, Jacky NYC, Shun CAV, Aoi NOH, Akira DJO |

The CPU: the rewritten AI (RE.md, `cpu_*_mode`, `enemy_init_main` 0x2e5c40 with `cpu_rate_tbl` 0x4b5c50 and
`rank_diff_tbl` 0x5808d0 by `chapter`; tests/evo_ps2_cpu.json). Ending: `trans_ending_buffer`, `check_total_time_for_dural`.

## Quest (internal name Kumite) [V names, G meaning]
`kumite_init` / `kumite_main` 0x22d5c0; the world is the "Virtua Arcade" layer `lva_*` / `va_*` / `vam_*` / `vat_*`
(about 260 functions, 0x2ff000..0x31e100): map of arcades (`lva_map_*`), tournaments (`lva_taikai_*`, rules, matches,
qualifying), NPC players (`va_npc_data` 0x584980, `va_npc_go_pattern` 0x5848a0, `npc_name_tbl` 0x4b9ae0;
**520 NPC files `VF4FILES/LVA_NPC_<n>.BIN`** (~3.4 KB each: per-player data, the first bytes per-character
levels [G]), `LVA_NPC.MRG(_GZ)` (name textures, `vam_npcmrg_fname`)), the player's rank (`dan`, `uper_10_dan_tbl_level`,
`COD_set_quest_dan`), arcade points (`calc_ranking_and_my_tenpo_point`), quest conditions (88 `quest_1_*` /
`quest_2_*` / `event_quest_*` checks, e.g. `event_quest_100_kumite_player_win`), items (`item_all` 0x48ee40,
`req_rob_option_*`; fighters.rs reads the defaults), the player card (`card_*`, colour codes: RE.md costume
colours). Saved on the memory card (`MEDIA_CD0/MC_*` templates, misc.md 5).

## VS [V names]
`mainsel_callback_vs_*`, `vs_result_init` / `_disp`, `game_vs_retry`, `clear_vs_wins`; needs pad 2 (both pads
through the pad cheat, RE.md). Stage / character select: docs/menu_selector.md (VF4's).

## Training [V]
- FREE: settings `FreeTrn` 0x8fce40 (RE.md; `trnGetParameter` 0x332380 maps parameter n to its byte: 0 +2,
  4 +3 reaction, 5 +4, 6 +5 ukemi direction (`entUkemiDirMode`), 7 the fight CPU level, 8 +0 CPU state,
  9 +6, 10 +0xa, 11 +7, 12 +0xb, 14 +0xd, 15 +8 (`entRiseMode`), 16 +9 stagger mashing (`cpu_gacha_mode`),
  17 +0xf counterattack); the dummy plays CPU sequences through `Cpu` 0x4b5e08 (`ent*Mode`); ring type
  0x8fbbc0 -> `TrnStage` 0x4ba7a0 = stages 7, 9, 10, 8 (TRA1, TRA3, TRA4, TRA2; `trnGetTrainingStage`).
- COMMAND: `OTHER/CMTR_<chr>.BIN` (moves, demo pad steps; FORMATS.md, parsed), `CMTRCC_<chr>.BIN` (the input
  check bytecode, `cmtr_analyze_callback`), state `CmdTrn` 0x8fc400; the dummy's behaviour per row: the row's
  u16 at +0x10 (e.g. 0x113 / 0x123 / 0x133 for the reversal rows: attack high / mid / low [G]) -> `entCmdTrn*Mode`.
- TRIAL: `Trial*` (tutorial / tactics / challenge), `mission_*` (`trnMissionStage` 0x8fd5a0), per-trial enemy
  control `EnemyCtrl_Try*`.
- GUIDE: `trnGuideSelector*`.

## Replay
`replay_data` 0x738600 (pad record), `vp_*` (replay playback modes), memory-card `MC_REPLAY_*`.

## Costume items (customisation) [V tables, G meanings marked]
- `item_all` 0x48ee40: 16 bytes per character (fighters order, 16): +0 the add list's size in bytes (0x5a0 = 120
  entries), +4 `item_<chr>_add`, +8 / +0xc the 1P / 2P costume's default list `item_<costume>_def` (fighters.rs
  `default_items`: 4 positions ATAM, FACE, JOHA, KAHA of `{s8 kind (< 0 none), ptr item}`).
- `item_<chr>_add`: 12-byte entries `{u32 flags, ptr 1P item, ptr 2P item}`; flags 0xffffff = an empty slot, else
  byte 0 = the body position [G: 0 ATAM .. 3 KAHA], bytes 1-2 [G: availability]. Every item a player can put on.
- `item_<costume>_<position><nn>` (0x18-byte records, 0x20 apart; position atam / face / joha / kaha): +0 u8 kind, +1..3 the
  item's colour bytes (0xff = none; `set_item_color`), +4 u16 index, +6 u16 category (0x6c ATAM, 0x6e JOHA, 0x6f
  KAHA); two layouts: +8 a pointer (cloth `osp_ITM_*` / `cp_<chr>`) and the file number at +0x14, or +8 small,
  +0xc -1 and the file number at +0x10 (the default lists' kind 0 / not 0). The model is the costume archive
  `CH_<chr>/<costume>_<POSITION>_<nn>.MRG` (`makeOptFname` 0x2be340: `opt_fname_charname`, `opt_fname_bodypos`).
- Quest prizes [G]: `item_rate_<chr>_tbl` pairs `{add-list index, rate}` ending -1 (Akira: 8 40, 10 30, 31 50, ...),
  `item_ball_tbl`, `msn_item_tbl` / `msn_item_rate_tbl`, `mission_item_give_tbl`, `mission_money_give_tbl`,
  `scramble_prize_item`. Item names: `FTX_US/ITEMNAME_<CHAR>.FTS` (pre-rendered strings, not decoded).
- The pack (pack.rs): each costume's body alone (`fighters/<dir>_<n>_body.glb`) and every item of its add list and
  defaults (`fighters/items/<item>.glb` + `.rig.json`, manifest costume `items`), recoloured as the costume, on the
  body's joints. Rigid items (the +0xc -1 layout, 816 of 1457) have no skin: their vertices are in the space of the
  joint the record's +8 names (an index into the joint names 0x46fcb0: ATAM / FACE 3 j_kubi; JOHA 1 STN_MUNE, 2
  k_mune, 5 / 6 / 10 / 11 an arm, 14 k_kosi; KAHA 14 k_kosi or a leg): `assemble::pin_rigid` puts them into the
  bind pose on that joint (before, the default BO2_JOHA_00 sat at the origin). [V PCSX2 vf4conv11: Akira's 1P default
  list (0x473220, data) pointed at ATAM_04 + FACE_03 before the training character select: the PS2 draws the
  slicked hair and the sunglasses on the head as our merge does, review/vf4conv11/{ps2,ours}/item_*.png]
- Not read yet: the items' own colour bytes (+1..3, `set_item_color`; the pack recolours items as the costume).

## Quest data in modes.json [V names]
`va_npc_data` (520 x 40-byte NPC records [G]), `va_npc_go_pattern`, `npc_name_tbl`, `vam_level_tbl`, `vam_wdcmn`,
`vam_shopitem_fname`, `vam_spmovie_info`, the file names `vam_*_fname`, `quest_2_reach_level_tbl` /
`quest_2_reach_win_tbl`, `rank_char_tbl(_ne)`, `mission_one_*`. The rest of Quest is code (`lva_*` / `va_*` / `vam_*`
functions) and the per-NPC files `LVA_NPC_<n>.BIN`.

## Training data in modes.json [V names]
`TrnStage` (ring type -> stage 7, 9, 10, 8), `trn_*` (combo lists `trn_combo_data_<chr>`, their strings, the CPU's
`trn_cpu_*` tables), `trial*` (trial menu categories, tutorial / tactics / challenge data), `missionconfig*`,
`mission_title*`. Free training's settings block `FreeTrn` is RAM (above).

## Native-port follow-up (2026-12-06)

Live retail Evolution confirms that ARCADE goes directly to character selection;
its stored course submenu is not the normal entry flow. Treat the earlier menu
interpretation as data inventory, not a verified user flow. The function named
`check_total_time_for_dural` is called from stage sound loading; its name alone
is not evidence for a Dural unlock rule.

`parse_cpu_ai_evo` now also exports `rank_parameters`: 31 rows of three u16
`delays` and eight byte `rates`, matching `enemy_init_main` / `enm_rank_set`.
The generic `objects.cpu_rate_tbl.words` is retained for compatibility but drops
the last two bytes of the 434-byte symbol. Use the typed export for full rows.
Every row is checked against live reference measurements in
`tests/evo_ps2_cpu_ranks.json`; rank 30 ends with rates 255 and 240.

All 128 FTX_US FTS files are now exported as `ui/text/<stem>.json` and `.png`.
The JSON retains full-width Unicode glyph keys and strings, including inline
layout markup. Unassigned two-byte character codes map losslessly to U+F0000
plus the original big-endian code (e.g. custom Training icons). Atlas pages are
256x256 stacked vertically; callers must use each font's runtime cell dimensions.
This supersedes the earlier note that item-name strings were not decoded.

## Main menu presentation metadata (2026-12-06)

`modes.json.main_menu` now exports the MainSel sound requests directly from
validated SLUS_206.16 instruction operands. These requests bypass `snd_name_tbl`:
move 0x802, confirm 0x903, submenu/back 0x900, entrance 0x904, list restore 0x807,
and title-to-menu mask 0x806. Each resolves to a bank, set and sequence in
`audio/se.json`. The mask request belongs to `mainsel_mode_mask_init` (0x225fd0),
not the main-menu exit. List restore is exported separately; it is not an
unconditional exit cue.

Character selector move/confirm use system bank set 0, sequences 0/1, resolved
from `cursor_se` at 0x54c7e8 and the `vfx_sel_chara_sub` request at 0x23c238 via
`snd_name_tbl` (sound ids 926/925). MainSel music is stream 41, PS2_TOP.
`presentation_hz` is 60. `additive_images` identifies HIKARI: its dark, opaque
atlas background is intended for additive RGB composition, not alpha-over.
The image bytes remain intact; the native renderer applies that blend.

Disc-backed UI tests validate these requests and reject a changed MainSel
instruction or truncated executable. They supplement the existing selector,
font/window and texture tests; this metadata does not implement missing modes.

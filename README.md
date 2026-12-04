# ok_vf4_converter

Converts your own Virtua Fighter 4 Evolution disc (PlayStation 2, USA SLUS-20616) into a pack of its fighters, stages,
motions, move data, pictures, sounds and movies for OpenKumite (an open-source 3D fighting game engine, a separate
project), and **vf4conv**, a research tool that converts every asset of the disc into modern formats with a local
HTML5/three.js gallery to browse them (`--features cli`). Virtua Fighter 4 Evolution in OpenKumite is an alpha.

> **Unofficial.** ok_vf4_converter is not affiliated with, endorsed or sponsored by SEGA. Virtua Fighter is a
> trademark of SEGA Corporation. This repository contains no game data: you need your own legally obtained disc,
> which the converter reads on your computer. Do not ask for, or share, disc images or converted files.

It reads Virtua Fighter 4 USA (SLUS-20323) and Virtua Fighter 4 Evolution USA (SLUS-20616) and refuses any other disc
(`src/version.rs`, from `SYSTEM.CNF`); OpenKumite's pack is made from Evolution. Images: everything
`ok_converter_common::disc` opens (.iso, .cue/.bin, .chd, ... also inside .zip / .7z), or a folder of the disc's
files. Evolution's MRG archives are opened by `src/mrg.rs`; their members appear as files of their own.

## OpenKumite's pack

This crate is also `ok_vf4_converter`, the converter OpenKumite embeds: its Game data screen converts the Evolution
disc on the desktop (`pack::convert`). The same from the command line:

    cargo build --release --features cli
    ./target/release/vf4conv pack "Virtua Fighter 4 Evolution.iso" pack/

The pack's layout and its format number are described at the top of `src/pack.rs`.

Tests on real discs: `T_VF4EVO=<Evolution image> T_VF4=<VF4 image or folder> cargo test --release` (unset: skipped;
set: a missing or wrong disc fails). `sh check.sh` runs formatting, clippy, the tests and cargo deny, as CI does.

## License

MIT (`LICENSE`). `gallery/vendor/` holds three.js and its add-ons, MIT, (c) the three.js authors.

## vf4conv

Rust CLI that converts Virtua Fighter 4 (PS2, SLUS-20323) disc assets into modern formats and builds an offline HTML5 gallery.

## Usage

```sh
cargo build --release --features cli
./target/release/vf4conv list    "Virtua Fighter 4 (USA)/Virtua Fighter 4 (USA).cue"
./target/release/vf4conv convert "Virtua Fighter 4 (USA)/Virtua Fighter 4 (USA).cue" -o vf4_out [--raw] [--all-palettes] [--wav] [--no-ffmpeg] [--only models,textures]
./target/release/vf4conv serve vf4_out --port 8080   # open http://127.0.0.1:8080/
```

Accepts `.cue`, raw `.bin` (MODE2/2352 or MODE1/2352) or a 2048-byte `.iso`. ffmpeg is optional: with it, audio becomes Opus `.ogg` and video becomes H.264 `.mp4`. Without it, the output is `.wav` audio and raw `.m1v` video plus `.wav` audio.

| Flag | Effect |
|---|---|
| `--raw` | Also dump every extracted file to `<out>/raw/` |
| `--all-palettes` | Export all 16 costume colour palettes of multi-palette textures |
| `--wav` | Keep the lossless WAV next to each OGG |
| `--only` | Comma-separated subset: textures, images, models, audio, sfx, video, fonts, motion, screens, gameplay, data |

## Output

Every one of the 4,003 files on the disc converts to something; none are left raw.

The gallery opens on four game-level views; the per-asset views are behind "All assets":

- **Fighters:** 14 characters shown as 3D models in their fighting stance. Each is assembled as the game shows it: body plus the default costume items from `ROB_OPTION.DEF`, with run-time variants (expression faces, alternate hands, eyelash and hair-tail sets) reduced to the default. Opening a fighter gives both costumes, the fighter's own moves (face, dummy, test and mirrored helper motions hidden) grouped as Stance, Attacks (with damage, hit level and startup from the move data), Throws, Movement, Intros and wins, Reactions and Other, starting in the stance, the select-screen portrait and the command list. Files: `fighters/<code>_<costume>.glb`.
- **Arenas:** 17 stages (the stage model only; effect files hold props the game places at run time), named as on the stage-select screen and opened from a ringside camera at the collision ring height, with a collision overlay and the option to place a fighter in the ring in their fighting stance. Palace (mirror floor) and Island (water) have fighting surfaces the game draws at run time; those are rebuilt from the ring collision and marked as such. Files: `arenas/<code>.glb`.
- **Game Menu:** a playable recreation of the front end (`gallery/menu_demo.js`): SEGA / AM2 / CRI logos, intro movie, title, the main menu (all items and sub-menus, rippling water wallpaper, LCD dial with its message cycle and clock, typed descriptions, announcer per item) Arcade character select (portraits, names, profile, timer, cursor animation, confirm flash), VS mode for two players (split select screen, P1 red / P2 blue, then stage select with previews and the stage name / size / fence labels), then NOW LOADING and the match in the Fight tab (Arcade: you against the CPU; VS: two players). It runs on a fixed 60 Hz tick and follows the game's own logic, decompiled from SLUS_203.23 (`docs/menu_mainsel.md`, `docs/menu_selector.md`). Positions, colours, fonts and timings were checked frame by frame against the real game running in PCSX2: mean error per pixel is about 3-5/255 on the title, main menu, sub-menus and select screen, about the noise level of the reference video. Controller port 1: arrows / WASD, Enter (Cross and Start), Z / Space (Cross), X / Esc (Triangle). Port 2: I J K L, U (Cross), O (Triangle), B (Start). Gamepads 1 and 2 also work. VS mode and stage select follow the decompiled selector code; the arcade screens were also checked against the real game, VS could not be recorded with one pad so it is not frame-verified.
- **Fight:** a real match on the game's data (`gallery/fight.js`). Pick both fighters, who controls each (player or CPU), the stage and the CPU strength (the game's Level 1-5 option and arcade stage 1-14), or start a match from the Game Menu. CPU vs CPU plays a console match on its own.
  - **CPU:** a port of the game's arcade CPU (the "ENEMY" task, `docs/cpu_ai.md`, `gallery/cpu_ai.js`) with its difficulty tables, decision priorities and per-character action tables of pad sequences (`gameplay/cpu_ai.json`). Its pad goes through the same command recognizer as a player's.
  - **Commands:** every fighter runs the game's own command recognizer, the `CTRL_<CHAR>.BIN` bytecode over a 64-frame input history (`docs/ctrl_vm.md`, `gallery/ctrl_vm.js`), so the full move lists, strings, throws, dashes and evades work as in the game. Class-coded requests resolve through the per-character basic motion tables (`gameplay/basic_motions.json`).
  - **Rules:** hit, guard, counter-hit, stun, knockdown, juggle and throw outcomes follow the decompiled hit routine (`docs/fight_rules.md`). Victim motions come from the game's 67 reaction tables (`gameplay/reactions.json`), and frame data from `MOTHEAD`.
  - **Presentation:** fighters, stages, motions (the shared COMMON reactions, walks, guards and rises are baked per fighter as `anims_<set>_common.glb`), HUD pieces from `DSP_INGAME`, READY / GO / K.O. from `DSP_MESSAGE`, announcer, stage music, hit sounds and win quotes. Ring sizes and fences are the ones the stage select labels show.
  - **Controls:** 1P arrows or WASD, J / Z = Guard, K / X = Punch, L / C = Kick. 2P numpad 4 6 8 5, 1 = Guard, . = Punch, Enter = Kick. Gamepads: Square = Guard, Triangle = Punch, Circle = Kick, Cross = Punch + Kick.
  - **Collision:** the game's 26 body spheres per fighter on named joints, with per-character radii, a swept sphere test every frame, attack spheres chosen by the attacking limb, the body push with its direction frozen inside 1.2 m, the 8 m leash, fence push and wall-hit reactions, and ring-out from the low body spheres (`docs/collision.md`, `gameplay/collision.json`).
  - **Physics:** root motion on the ground, gravity 9.8 x 1.1 m/s^2, launches from the 14 knockback classes with angle and energy scaled by the victim's weight, juggle angle decay, landing synced to the motion's landing frame, ground knockback decaying at 0.4 per frame, state-dependent turn rates, and hitstop as a counter rather than a freeze (`docs/physics.md`, `gameplay/physics.json`).
  - **Not modelled yet:** ukemi (tech rolls), stagger escape, breakable fences, fence-top ring-outs, the 4th button and move-specific cancel lists. In CPU vs CPU the game's idle-pad rule raises both CPUs to level 30 after about 5 seconds, as the original code does.
- **Stage blending:** quads whose 16-bit indices also parse as 8-bit are decoded by real-triangle count (this restored skyline bands, nets and billboards in every arena); stages keep their `grid*` objects; GS ALPHA 0x48 passes (lamp halos, light reflections) are exported as `*_add` materials that the gallery draws unlit and additive.
- **Mirror surfaces:** the Library floor, the Island sea and the Aquarium glass are run-time reflections in the game; the converter rebuilds the surface from the ring collision and the gallery renders it as a planar mirror (three.js `Reflector`, vendored), so the room and the fighters reflect.
- **Dural** is rendered with her sphere map as a matcap (the PS2 picks those texels by view-space normal), giving the chrome (costume 1) and silver (costume 2) look.

| Folder | Content | Source formats |
|---|---|---|
| `models/` | `.glb` with embedded PNG textures, skins and material colours; per-character `anims_<set>.glb` with every motion baked to glTF animations (30 fps) | `LNK0`/`GMB1` (characters, stages; the `.lnk_gz` revisions the game loads), `EMB1` (`.PLY`), memory-card icons `.ICO` |
| `textures/` | PNG per bank entry (`_gz` folders for `.TEX_GZ` banks) | `TEX2`/`TEX1` banks |
| `images/` | PNG | `.PTI`, raw `.TEX`, `.GZ`, `.VQM`, `.LZX` select sheets, `.NTX` opponent names, `.GS`, `.PIC`, `.PVR`, credit scrolls, animated sequences (`MOV_SEL`, `SEF_HOROGRAPH`) |
| `screens/` | composited UI screens (one PNG per layout state), atlases and layout JSON | `.DSX`/`.DSA`/`.DSP` 2D layouts |
| `audio/`, `sfx/` | `.ogg`/`.wav` | CRI ADX (bit-exact with ffmpeg); `.SP2` bank samples |
| `music/` | rendered sequences (`.ogg`) plus `.mid` and bank JSON | `.SP2` MIDI songs and SE sequences (character-select music) |
| `video/` | `.mp4` | Sofdec `.SFD` |
| `fonts/` | atlas PNG + glyph JSON | `.FTX`, `.GF` (JIS X 0208 bitmap fonts) |
| `motion/` | one JSON per motion set: every channel's keyframes (value + Hermite tangents), node names | `MOTDAT_MASK_*.BIN` indexed by `MOTDAT_EP.BIN` |
| `gameplay/` | move tables (frame data, damage, hit level, events), CPU AI scripts, command lists, training demo inputs | `MOTHEAD_*`, `CTRL_*`/`CTTR_*`, `SMOOTH_*`, `CHECKCOMMAND_*`, `.DEMO`, command text in the executable |
| `collision/` | stage collision `.glb` + JSON | `ST_*_COL.BIN` |
| `stage_fx/` | effect textures and placement JSON | `STAGE/EF_*_DAT.BIN` |
| `memcard/` | pre-made save data (titles as PNG, recorded inputs and replays as JSON) | `MEDIA_CD0/MC_*` |
| `data/` | UTF-8 text and JSON | `.DEF`, `.GID`, `.DS` vibration envelopes, build scripts |
| `system/` | boot config, IOP module list with versions, executable metadata and strings | `SYSTEM.CNF`, `.IRX`, `IOPRP*.IMG`, `SLUS_203.23` |
| `manifest.json`, `index.html`, `app.js`, `vendor/` | Gallery (three.js r160 vendored, works offline) with model viewer and animation player, screens, motion curves, music, game data | |

Detailed format specifications, evidence (executable addresses) and open questions for each area are in `docs/`.

## Format notes

- **Disc:** ISO9660. `VF4FILES.CVM` and `VF4STRMS.CVM` are CRI ROFS containers holding an ISO9660 volume at offset `0x1800`.
- **GMB1/EMB1 objects:** each object has a header `{cmd, pos, nrm, uv, col}` followed by a command stream.
  - `0x0e`: skin weight sets (4 x bone/weight).
  - `0x0b`: material index into the model's material table (header `+4`, 32-byte records ending at `0x01234567`), which points at an entry of the paired `.tex_gz`/`.tex` bank or gives a flat colour.
  - `0x0c`: GS register.
  - `0x02`-`0x05`: per-batch counts for position, normal, UV and colour.
  - `0x0d`: primitives. Kinds `6`/`8` are triangle strips, `7`/`9` are triangle fans. Indices are u8 or u16, detected per block.
- **Vertex streams:** characters use pos/nrm/uv as float4 each; stages use float4/float3/float2 plus RGBA8. The position's w holds the weight-set index.
- **MTX1:** named inverse-bind matrices. Their memory layout already matches glTF. The joint hierarchy is inferred from AM2 bone names (kosi, mune, kubi, kata, ude, te, momo, sune, asi), and extra bones attach to the nearest core bone.
- **TEX2:** the entry flag selects bpp. `0x40` means 16 palettes. CLUTs are stored linear (not CSM1-swizzled). A `{u16 w, u16 h}` pair sits between the palette and the pixels.
- **Hands:** character bodies end at the wrist. Each costume's `SHAPE_<code>_TE` holds 8 right-hand meshes in hand-joint space, from fist (`_00`) to open hand (`_07`); the left hand is their mirror image. Motion nodes 13 (left) and 21 (right) carry a hand-shape scalar (stored by the engine at object offsets 1224/1240, `0x186e04`): 0.2 is a fist (boxing stances), lower values open the hand (Aoi 0.04, Lei-Fei 0.03-0.07). The converter maps it linearly to the 8 shapes; the endpoints are confirmed by the data, the in-between mapping is inferred. Fighters carry the 8 shapes per hand as scale-switched groups under `k_te_l`/`k_te_r`, and every animation has step tracks choosing the shape per frame.
- **Cloth:** the game simulates cloth and hair (`d_*` ribbons, `j_ex_*` cloth chains); the files hold them sticking straight out. The converter approximates gravity: `d_*` ribbons are rotated to hang from their attachment end, and helper-bone cloth pieces (bones sharing vertices) are rotated as one about the end nearest the body when the animations are baked. The result is a static drape, not a simulation.
- **Rigid parts and helper bones:** objects named after a joint are rigid on it (some, like hands, store vertices in that joint's space). `j_ex_*` hair and cloth bones hang from the body bone they share the most skin weight with.
- **Primitives:** kinds 6/8 are triangle strips, 7/9 triangle fans. Texture alpha is transparency only when the draw runs with GS `ALPHA_1 = 0x44`; skin textures carry a gloss factor in alpha for an additive pass and are opaque. `CLAMP_1` gives repeat or clamp per draw.
- **Motion records** (`MOTDAT_MASK_*.BIN`, decoder in `src/motion.rs`):
  - `u32 frames` (60 fps), then `(u8 node, u8 mask)` pairs ending at mask 0. Mask 0x40/0x20/0x10 = translation xyz, 0x08/0x04/0x02 = rotation xyz (radians), 0x01 = scale xyz; a node's channels are stored from the highest bit down.
  - Per-channel interior key counts (`u8` after an `0xff` marker, or `u16`), interior frame numbers (`u16` when frames >= 256), 2-bit key codes, then half floats.
  - Key codes: 0 = value 0, 1 = value, 2 = (tangent, value), 3 = (in tangent, out tangent, value). Interpolation is cubic Hermite over time in seconds, so tangents are per second (taken from the game's evaluator at `0x182bf0` in `SLUS_203.23`).
  - `MOTDAT_EP.BIN` holds 6 section offsets per motion name for all 19 files (5,411 names), then its own 49 stage-prop motions. Names can share a record; `DMY_*` names point at fallback records.
  - Node names come from two tables in the executable (matrix slot to motion node, matrix slot to joint name): node 25 = `k_kosi`, 27/28/30/31 = left `momo`/`sune`/`asi`/`toe`, 34/35/37/38 = right, 8/10/11/12 and 16/18/19/20 = arm chains, 3/5/7 = spine and neck. Nodes 40-46 are IK targets (42/43 are the ankles).

## Known gaps

- **Animations:** character banks are baked; of the shared `COMMON` set (916 motions) the gameplay subset (stances, walks, dashes, evades, guards, hit reactions, downs, rises, throw victims) is baked per fighter and the rest is exported as curves only. Gameplay-time rig features are not reproduced: motion blending, look-at toward the opponent, ground adjustment and grab overrides. The `j_ex_*` cloth bones follow a guessed driver (`docs/rig.md`).
- **Textures:** material table resolution covers every model. Costume palette selection uses palette 0 (the stock colours); other palettes are exported with `--all-palettes`.
- **Screens:** layouts have no timing data and many HUD pieces are positioned by game code at run time, so some screens show pieces at the screen centre (`docs/layout.md`).
- **Game data:** many move-event fields are only partly named; see the verified/guessed markers in `docs/charlogic.md`. The memory-card checksum and button bit mapping are unknown (`docs/misc.md`).
- **Music:** the SE-sequence fade command and some instrument bytes are inferred (`docs/sp2seq.md`).

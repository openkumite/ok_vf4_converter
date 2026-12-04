# sp2seq: VF4 .SP2 sound banks, sequences, MIDI export and software synth

Module: `src_sp2seq.rs` (copy to `src/sp2seq.rs`, add `mod sp2seq;`). Deps: anyhow, serde_json, `crate::util`.
Tested in `proj/` (`cargo test --release sp2seq`; set `SP2_DIR=<fs/SOUND>` to run over the real
files, `SP2_OUT=<dir>` to also write outputs, `SP2_MIN_SE=<sec>` to choose which SE sequences to render).

## Summary of findings

* All 36 `fs/SOUND/*.SP2` are a concatenation of a Sony SCEI `.bd` + `.hd` + `.sq` triple.
  No other file on disc holds IECS data (grep of the whole extracted fs).
* Two kinds of bank exist:
  * **Music banks (2 files)**: `SE_STAGE_SEA.SP2`, `SE_STAGE_TEMPLE.SP2`. hd = Vers Head Vagi Smpl Sset Prog,
    sq = Vers Sequ Midi Song. These hold real MIDI sequences (stage ambience/jingle).
  * **SE banks (34 files)**: every other file. hd = Vers Head Vagi Setb, sq = Vers Sequ Sesq.
    Sesq is Sony's sound-effect sequence format. Most SE sequences just key on one timbre (or an L/R
    pair). But `BG_VFX_SELECTOR.SP2` and `BG_VFX_SELECTOR2.SP2` hold the **character-select BGM**.
    It is built from long sample segments (2.4 s intro, then 19.2 s / 38.4 s blocks) that are
    scheduled by Sesq timing and faded out with a ramp command. Rendered, it gives 175 s tracks.
* The game loads the IOP modules `MODHSYN.IRX`, `MODSESQ.IRX` and `MODMIDI.IRX` (strings in
  SLUS_203.23), which are the Sony hardware-synth, SE-sequencer and MIDI-sequencer modules for this format.
  I did not extract or disassemble the IRX files (they sit in the .bin ISO, not in the CVM).

## File layout (verified: `0x10 + bd + hd + sq == file size` for all 36 files)

```
0x00 u32 bd_size   u32 hd_size   u32 sq_size   u32 0
0x10 bd: PS-ADPCM samples (bd_size bytes). Vagi offsets are relative to 0x10.
     Each sample = 16-byte zero frame, data frames, end frame (flag 1 or 3), then a "xx 07 77.." pad frame.
0x10+bd_size  hd chunks, then sq chunks, all "IECS" + reversed 4CC tag + u32 chunk_size (incl. padding).
```
The existing `audio::decode_sp2` uses body base 0x20. That works only because every sample starts with a
zero frame, so the 0x10 error skips exactly that frame. The correct base is 0x10.

Indexed chunks share one pattern: `+0x0C u32 max_index`, `+0x10 u32 offset[max_index+1]`
(relative to chunk start, 0xFFFFFFFF = empty slot).

### hd chunks
| chunk | layout |
|---|---|
| Vers (0x10) | `u32 0, u16 0, u16 2` (version 2.0?) |
| Head (0x40) | +0x0C hd_size, +0x10 bd_size, +0x14 Prog, +0x18 Sset, +0x1C Smpl, +0x20 Vagi, +0x24 Setb chunk offsets (relative to hd start, -1 = absent), rest 0xFF |
| Vagi | entry 8 bytes: `u32 bd_offset, u16 sample_rate, u8 attr (bit0 = looped), u8 0xFF`. Rates seen: 11018 11025 15989 16000 22050 32000 44100 |
| Smpl | entry 0x2A bytes: `u16 vag; u8 vel_low, vel_crossfade, vel_high; u8 vel_follow_pitch, center, curve; u8 vel_follow_amp, center, curve; u8 base_note (+11); s8 detune; u8 pan (0x40 = centre, 0/0x7F hard L/R); u8 group; u8 priority; u8 volume (+16); u8 reserved 0xFF; u16 ADSR1 (+18); u16 ADSR2 (+20); 5 x (s8 key_follow, u8 center) for AR DR SR RR SL (+22); 4 x u16 LFO delay/fade (+32); u8 lfo_attr (+40); u8 spu_attr (+41)` |
| Sset | entry: `u8 vel_curve, u8 vel_low, u8 vel_high, u8 n_samples, u16 sample_index[n]` |
| Prog | program header 0x24 bytes: `u32 split_table_offset (rel. to program, =0x24); u8 n_splits; u8 split_size (0x14); u8 volume; u8 pan; s8 transpose; s8 detune; s8 key_follow_pan; u8 kfp_center; u8 attr; u8 0xFF; then LFO params (2 waves, phases, u16 cycles 0x64, s16 depths 0x80..)`. Split 0x14 bytes: `u16 sset; u8 key_low; u8 crossfade(?); u8 key_high; u8 split_number; u16 bend_low; u16 bend_high; s8 kf_pitch, u8 center; s8 kf_amp, u8 center; s8 kf_pan, u8 center; u8 volume; u8 pan; s8 transpose; s8 detune` |
| Setb | one block (offset table has 1 entry in all files). Block: `u32 0, u32 0x1C, u32 0x08, u16 entry_size (0x32), u8 max_entry, u8 0xFF`, then timbres of 0x32 bytes: `u16 vag; u8 0; u8 volume (+3); u8 pan (+4); s8 +5 (values -6..+3, used as a semitone transpose: GUESS); u8 +6; u8 +7 (0..0x14, unknown); u8 0; u8 priority 0x0A (+9); FF FF; u8 1; u8 +13 (0x0F/1F/2F/3F, unknown); u16 ADSR1 (+14); u16 ADSR2 (+16); then constant LFO/key-follow defaults (64 00 64 00 80 00 80 00 0A 0A ... 3C 3C ... FF 00)` |

Sample sets with 2 samples (SEA) layer the same VAG twice with pan 0 and 0x7F. That makes a
pseudo-stereo spread.

### sq chunks
| chunk | layout |
|---|---|
| Sequ (0x20) | +0x0C sq_size, +0x10 Song, +0x14 Midi, +0x18 Sesq chunk offsets (rel. to sq start; -1 absent) |
| Midi | indexed; block: `u32 data_offset (=6, rel. to block); u16 division (480)`; then event data |
| Song | indexed; 20 bytes, e.g. `a0 7f 00 a0 21 78 a0 00 00 a0 11 00 a1 00 03 a0 7f 7f 00 00`. Meaning unknown (looks like `a0 param value` settings and `a1 00 nn`), kept raw in JSON |
| Sesq | `+0x0C u32 max_set; +0x10 u32 0x10; +0x14 u8 vol, u8 pan, u16 1000; +0x18 2 x 0xFFFFFFFF; +0x20 u32 set_offset[max_set+1]`. Set: `u32 max_seq; u32 0x0C; u8 vol, u8 pan, u16 1000; u32 0xFFFFFFFF; +0x10 u32 seq_offset[max_seq+1]` (**relative to the Sesq chunk**, not the set). Sequence: `u32 header_len (0x10); u8 volume; u8 pan; u16 ticks_per_second (1000); u32 data_len; u32 0`, then commands |

**Midi event data (Sony compressed SMF)**: standard delta-time + running-status MIDI, with two differences:
1. Note-off `8n` carries only the key byte (no velocity).
2. If the last data byte of a channel message has bit 7 set, the bit is cleared and the next event follows
   **without a delta-time** (delta 0). Example: `00 c0 80 c1 81 c2 82 ff 51 03 07 a1 20 00 90 29 ed 2e 34 00 ...`
   is program 0/1/2 on channels 0/1/2, tempo, then note-on 0x29 vel 0x6D, note-on 0x2E vel 0x34 ...
   Meta events (`ff type len data`) use normal deltas.

**Sesq commands**: `varlen delta` then:
* `a0 bank timbre vel`: key on Setb timbre (bank is always 0). `vel 0` means key off (used in STANDS 0/4).
* `b0 bank timbre ctrl varlen(dur) value`: ramp controller `ctrl` of a playing timbre to `value` over `dur`
  ticks. Only `ctrl 7` with `value 0` is seen: a fade-out (BG_VFX: fade over the final 19.2 s segment).
  This reading is a GUESS that fits the data.
* `ff`: end. Only 0xA0/0xB0/0xFF occur (364 + 7 commands across 293 sequences, all end exactly at data_len).

## Evidence / verification
* Every chunk chain walks from hd start to EOF exactly. All indexed tables, Setb blocks and Sesq sequences
  parse, and every sequence ends exactly at its declared length. Every Sesq timbre reference is valid.
* Midi: both blocks parse to `ff 2f 00`, and the remaining bytes up to chunk end are only 00/FF padding. Note
  on/off are balanced per channel and key. Timing: TEMPLE is exactly 8.000 s and SEA 41.99 s at 480 tpqn
  and 120 bpm (whole bars). The 6 TEMPLE notes (48 60 72 84 96 108) hit the base notes of the 6 split
  samples exactly. The exported .mid files re-parse with an independent strict SMF reader, and `file`
  identifies them as SMF format 0.
* Sesq timing: tick = 1 ms (u16 1000). BG_VFX segment VAG lengths (2.40 s, 19.2 s, 38.4 s at 22050/44100 Hz)
  match the gaps between key-ons exactly (2400, 19200, 38400 ticks).
* Loops: only 2 looped VAGs exist on the disc: SE_STAGE_BUILDING2 vag 2 and SE_STAGE_STANDS vag 4 (crowd
  ambience). Vagi attr bit0 = 1 exactly for those. The frame flags agree: 6 = loop start, 2 = loop body,
  3 = loop end. Every other sample is one-shot (flag 1).
* Renders (48 kHz stereo, no clipping, no normalisation needed except STANDS 1/0 x0.96). Measured with
  `wavstat.py`:
  * SE_STAGE_TEMPLE_midi0: 8.24 s, RMS 0.032, 6 voices.
  * SE_STAGE_SEA_midi0: 42.7 s, RMS 0.035, 174 voices, steady level, L/R correlation 0.87.
  * BG_VFX_SELECTOR_se0_0 / se0_1: 175.2 s stereo, RMS 0.16, peak 0.79, L/R correlation 0.58 (real stereo pairs).
  * BG_VFX_SELECTOR2_se0_0 / se0_1: 175.2 s mono (44.1 kHz segments), RMS 0.18, peak 0.90.
  * All 293 SE sequences render non-silent (test with `SP2_MIN_SE=0`).

## Synth model
Output is 48 kHz (the SPU2 rate), so the ADSR runs once per output sample, as the hardware does.
* Pitch: step = vag_rate / 48000 * 2^(semitones/12), where semitones = key - base_note + program
  transpose + split transpose + detunes / 128. The detune unit is a guess; all detunes are 0 on disc.
  SE: native rate plus the Setb +5 byte as semitones. Interpolation is linear (the real SPU uses
  Gaussian interpolation).
* ADSR: SPU/SPU2 envelope (rate/step/counter model as in common emulators). ADSR1 = attack exp bit 15, attack rate bits 14-8,
  decay rate bits 7-4 (x4, exponential), sustain level bits 3-0 ((n+1)*0x800); ADSR2 = sustain exp bit15,
  sustain decrease bit14, sustain rate bits 12-6, release exp bit5, release rate bits 4-0 (x4).
* Gain: product of program, split, sample and velocity, each divided by 127 (SE: sequence volume x
  timbre volume x velocity). Channel CC7 and CC11 are applied too. Pan: sum of offsets from 0x40,
  linear law with unity at centre. Velocity curves, LFOs, key-follow and pitch bend are ignored (none
  of them are active in the data).
* A voice ends when its envelope reaches 0 or a one-shot sample ends. Looped samples loop until key-off.
  Rendering continues at most `tail_max` (30 s) after the last event, with a 50 ms fade if voices are
  cut. The mix is scaled down only when the peak would pass `normalize_to`.

## Unknown / guessed
* Song chunk semantics; Setb bytes +5 (transpose guess), +6, +7, +13; Smpl `vel_crossfade` and split
  `crossfade` usage; split bend range units; meaning of Sesq set-level vol/pan and of the 0x10/0x0C/0x1C/0x08 header words.
* Whether both BG_VFX sequences (0 and 1) are alternatives or play together. They look like two
  arrangements of the same segments (different order), so each is rendered separately.
* The ramp command reading (fade to `value` over `dur`).

## Public API
```rust
pub const OUT_RATE: u32;                                  // 48000
pub fn parse_sp2(d: &[u8]) -> Result<Sp2Bank>;            // all chunks, decoded VAGs (+loop points)
pub fn decode_vag_frames(d: &[u8]) -> (Vec<i16>, Option<usize>, Option<usize>); // pcm, loop_start, loop_end
pub fn parse_sq_midi_data(d: &[u8], start: usize, end: usize) -> Result<(Vec<MidiEvent>, usize)>;
pub fn midi_to_smf(m: &SqMidi) -> Vec<u8>;                // SMF format 0
pub fn render_midi(b: &Sp2Bank, midi_idx: usize, o: &RenderOpts) -> Result<Rendered>;
pub fn render_se(b: &Sp2Bank, seq_idx: usize, o: &RenderOpts) -> Result<Rendered>; // index into b.se_seqs
pub fn bank_json(b: &Sp2Bank) -> serde_json::Value;       // chunks, vags (rate, loop), samples, ssets, programs, timbres, sequences
pub fn wav_bytes(rate: u32, ch: u16, s: &[i16]) -> Vec<u8>;
pub fn export_bank(d: &[u8], stem: &str, o: &RenderOpts, min_se_seconds: f32) -> Result<Vec<(String, Vec<u8>)>>;
// Rendered { rate, samples (stereo i16), peak_before, gain, voices_started, notes_unmapped } + duration(), rms(), to_wav()
// Sp2Bank { bd_size, hd_size, sq_size, chunks, vags, samples, ssets, programs, timbres, midis, songs, se_seqs }
```

## Suggested integration (main.rs, next to the existing `audio::decode_sp2` call at the SP2 branch)
```rust
// per .SP2 file `d`, output dir `dir`, stem e.g. "SE_STAGE_SEA"
for (name, bytes) in sp2seq::export_bank(&d, &stem, &sp2seq::RenderOpts::default(), 3.0)? {
    write_file(&dir.join(&name), &bytes)?;
    // gallery: .wav -> audio item "music: <stem> <seq>" (optionally ogg via ffmpeg like other audio);
    //          .mid -> download link next to its .wav; .json -> metadata link on the bank card
}
```
With `min_se_seconds = 3.0` this produces 9 media files: 2 MIDI songs (.mid + .wav), the 4 selector BGM
renders, and STANDS 0/4. Plain one-shot SFX are already covered by the per-sample export. Optionally,
also switch per-sample loop info to `Vag::loop_start/loop_end` (only the 2 crowd loops are affected).

## Files
* `src_sp2seq.rs`: module (tests: Sony MIDI decoding, VAG loop flags, ADSR timing, varlen, real-file sweep).
* `out/`: per-bank JSON for all 36 banks, `SE_STAGE_{SEA,TEMPLE}_midi0.{mid,wav}`,
  `BG_VFX_SELECTOR{,2}_se0_{0,1}.wav`, `SE_STAGE_STANDS_se0_4.wav`.
* `chunks.py`, `flags.py`, `sesq.py`, `setb.py`, `wavstat.py`: exploration and verification scripts.

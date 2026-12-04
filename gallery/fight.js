// Playable Virtua Fighter 4 match in the browser, built from the game's own data:
//  - fighters, arenas and motions converted from the disc (glTF), root motion taken from the hip track
//  - frame data (active frames, recovery, damage, hit level, reactions) from MOTHEAD_<CHAR>.BIN
//  - the CPU opponent runs the game's own CTRL_<CHAR>.BIN bytecode (cpu_vm.js, docs/ctrl_vm.md)
//  - HUD and round messages drawn from DSP_INGAME / DSP_MESSAGE layouts, announcer from se_system
//
// Everything runs on a fixed 60 Hz tick like the game. Test hooks: window.__fight.

import * as THREE from 'three';
import { loadDsx, loadImg, Sound } from './menu_demo.js';
import { Rules } from './fight_rules.js';
import { CpuAi } from './cpu_ai.js';
import { CtrlVm, resolveRequest } from './ctrl_vm.js';
import { Commands } from './fight_input.js';
import { Collision } from './fight_collision.js';

const SND = 'sfx/vf4files/sound/';
const ADX = 'audio/vf4strms/adx/';
const W = 512, H = 448;
const FPS = 60;
const ROUND_TIME = 30;
const WINS_NEEDED = 2;
// movement physics (docs/physics.md): gravity 9.8*1.1/3600 m/frame^2 [V]
export const PHYS = { g: 0.002994445 };

// select-screen order (also the HUD face / name plate frame order)
const ORDER = ['AKI', 'SAR', 'LAU', 'SHN', 'JEF', 'PAI', 'JAK', 'KAG', 'LIO', 'WOL', 'AOI', 'BOZ', 'BLK', 'DUR'];
const MUSIC = { WAV: 'new_stage', ARE: 'arena', CAV: 'cave', NYC: 'city', CAS: 'castle', UMI: 'island', NOH: 'shrine', HBR: 'harbor',
  SUI: 'aquarium', YAM: 'temple', DJO: 'gymnasium', ROM: 'colosseum', BAN: 'greatwall', GDN: 'garden' };
// victory lines streamed after a round win (audio/vf4strms/adx/vo_<char>_1p_NN)
const WIN_VO = {"akira":["vo_akira_1p_22","vo_akira_1p_23","vo_akira_1p_24","vo_akira_1p_26","vo_akira_1p_28","vo_akira_1p_29","vo_akira_1p_32","vo_akira_1p_33","vo_akira_1p_73"],"aoi":["vo_aoi_1p_15","vo_aoi_1p_16","vo_aoi_1p_17","vo_aoi_1p_20","vo_aoi_1p_21","vo_aoi_1p_22","vo_aoi_1p_29","vo_aoi_1p_31","vo_aoi_1p_37","vo_aoi_1p_47"],"black":["vo_black_1p_39","vo_black_1p_40","vo_black_1p_41","vo_black_1p_42","vo_black_1p_43","vo_black_1p_43_2","vo_black_1p_44","vo_black_1p_45","vo_black_1p_46","vo_black_1p_47","vo_black_1p_49","vo_black_1p_50"],"boze":["vo_boze_1p_24","vo_boze_1p_26","vo_boze_1p_28","vo_boze_1p_29","vo_boze_1p_30","vo_boze_1p_31","vo_boze_1p_32","vo_boze_1p_35"],"jacky":["vo_jacky_1p_14","vo_jacky_1p_15","vo_jacky_1p_16","vo_jacky_1p_17","vo_jacky_1p_18","vo_jacky_1p_20","vo_jacky_1p_21","vo_jacky_1p_24","vo_jacky_1p_25","vo_jacky_1p_32"],"jeffry":["vo_jeffry_1p_16","vo_jeffry_1p_16_2","vo_jeffry_1p_17","vo_jeffry_1p_17_2","vo_jeffry_1p_18","vo_jeffry_1p_19","vo_jeffry_1p_22","vo_jeffry_1p_23","vo_jeffry_1p_26","vo_jeffry_1p_28","vo_jeffry_1p_29_2","vo_jeffry_1p_29_3"],"kage":["vo_kage_1p_01","vo_kage_1p_02","vo_kage_1p_03","vo_kage_1p_04","vo_kage_1p_52","vo_kage_1p_53","vo_kage_1p_57","vo_kage_1p_63","vo_kage_1p_64","vo_kage_1p_69"],"lau":["vo_lau_1p_17","vo_lau_1p_18","vo_lau_1p_19","vo_lau_1p_21","vo_lau_1p_22","vo_lau_1p_23","vo_lau_1p_26","vo_lau_1p_29","vo_lau_1p_32","vo_lau_1p_37"],"lion":["vo_lion_1p_16","vo_lion_1p_17","vo_lion_1p_18","vo_lion_1p_19","vo_lion_1p_20","vo_lion_1p_21","vo_lion_1p_22","vo_lion_1p_26","vo_lion_1p_28","vo_lion_1p_30"],"pai":["vo_pai_1p_16","vo_pai_1p_17","vo_pai_1p_18","vo_pai_1p_20","vo_pai_1p_21","vo_pai_1p_22","vo_pai_1p_23","vo_pai_1p_26","vo_pai_1p_27"],"sarah2":["vo_sarah2_1p_01","vo_sarah2_1p_02","vo_sarah2_1p_16","vo_sarah2_1p_17","vo_sarah2_1p_18","vo_sarah2_1p_20","vo_sarah2_1p_21","vo_sarah2_1p_22","vo_sarah2_1p_26","vo_sarah2_1p_29"],"shun":["vo_shun_1p_13","vo_shun_1p_16","vo_shun_1p_17","vo_shun_1p_18","vo_shun_1p_20","vo_shun_1p_21","vo_shun_1p_22","vo_shun_1p_23","vo_shun_1p_25"],"wolf_po":["vo_wolf_po_1p_01","vo_wolf_po_1p_15","vo_wolf_po_1p_17","vo_wolf_po_1p_19","vo_wolf_po_1p_20_1","vo_wolf_po_1p_22","vo_wolf_po_1p_23","vo_wolf_po_1p_26","vo_wolf_po_1p_28","vo_wolf_po_1p_35","vo_wolf_po_1p_36"]};
// CTRL file per motion bank (command recognizer bytecode)
const CTRL = { AKIRA: 'akira', AOI: 'aoi', AYU: 'black', BOZ: 'boz', DURAL: 'dural', JACKY: 'jacky', JEFFRY: 'jeffry', KAGE: 'kage',
  LAU: 'lau', LION: 'lion', PAI: 'pai', SARAH: 'sarah', SHUN: 'shun', WOLF: 'wolf' };

// ====================================================================== input
// Pad bits as the game stores them (CMTR demo files): G 1, P 2, K 4, forward 0x10, back 0x20, down 0x40, up 0x80.
export const PAD = { G: 1, P: 2, K: 4, F: 0x10, B: 0x20, D: 0x40, U: 0x80 };
const KEYMAP = [
  // port 1: arrows / WASD to move, J = Guard, K = Punch, L = Kick (also Z X C)
  { ArrowLeft: 'L', ArrowRight: 'R', ArrowUp: 'U', ArrowDown: 'D', KeyA: 'L', KeyD: 'R', KeyW: 'U', KeyS: 'D',
    KeyJ: 'G', KeyK: 'P', KeyL: 'K', KeyZ: 'G', KeyX: 'P', KeyC: 'K' },
  // port 2: numpad 4 6 8 2 (or 5 as down) to move, numpad 7 8 9 row... kept simple: I J K L style on the numpad
  { Numpad4: 'L', Numpad6: 'R', Numpad8: 'U', Numpad5: 'D', Numpad2: 'D', Numpad1: 'G', Numpad0: 'G', NumpadDecimal: 'P', NumpadEnter: 'K' },
];

class Pads {
  constructor() {
    this.keys = [new Set(), new Set()];
    this.down = (e) => {
      for (let p = 0; p < 2; p++) if (KEYMAP[p][e.code]) { this.keys[p].add(KEYMAP[p][e.code]); e.preventDefault(); }
    };
    this.up = (e) => { for (let p = 0; p < 2; p++) if (KEYMAP[p][e.code]) this.keys[p].delete(KEYMAP[p][e.code]); };
    addEventListener('keydown', this.down);
    addEventListener('keyup', this.up);
    this.forced = [null, null];
  }
  dispose() { removeEventListener('keydown', this.down); removeEventListener('keyup', this.up); }
  // raw screen-relative state for a port: {l, r, u, d, g, p, k}
  read(port) {
    if (this.forced[port] != null) return this.forced[port];
    const s = { l: false, r: false, u: false, d: false, g: false, p: false, k: false };
    for (const k of this.keys[port]) s[k.toLowerCase()] = true;
    const gp = navigator.getGamepads ? [...navigator.getGamepads()].filter(Boolean)[port] : null;
    if (gp) {
      const b = (i) => gp.buttons[i] && gp.buttons[i].pressed;
      const ax = gp.axes[0] || 0, ay = gp.axes[1] || 0;
      s.l ||= b(14) || ax < -0.5; s.r ||= b(15) || ax > 0.5; s.u ||= b(12) || ay < -0.5; s.d ||= b(13) || ay > 0.5;
      // PS2 VF4 default: Square Guard, Triangle Punch, Circle Kick, Cross Punch+Kick
      s.g ||= b(2); s.p ||= b(3) || b(0); s.k ||= b(1) || b(0);
    }
    return s;
  }
}

// ====================================================================== fighter

const LIMBS = ['k_te_l', 'k_te_r', 'k_asi_l', 'k_asi_r', 'k_toe_l', 'k_toe_r', 'j_ude_l', 'j_ude_r', 'j_sune_l', 'j_sune_r', 'k_waki_l', 'k_waki_r'];
const tmpA = new THREE.Vector3(), tmpB = new THREE.Vector3(), tmpC = new THREE.Vector3();

class Fighter {
  constructor(eng, side, item, gltf, clips, data) {
    this.eng = eng; this.side = side; this.item = item; this.data = data;
    this.code = item.code; this.bank = item.animations.set;
    this.root = new THREE.Group();
    this.root.add(gltf.scene);
    this.model = gltf.scene;
    this.mixer = new THREE.AnimationMixer(gltf.scene);
    this.clips = clips;
    this.bones = {};
    gltf.scene.traverse((o) => { if (o.name && !this.bones[o.name] && (o.isBone || o.type === 'Object3D' || o.type === 'Group')) this.bones[o.name] = o; });
    this.kosi = this.bones.k_kosi;
    this.kosiY = this.kosi ? this.kosi.position.y : 1;
    this.pos = new THREE.Vector3();
    this.yaw = 0;
    // [G] the game plays motions mirrored on its default side (MOTHEAD side flags, mirrored reaction
    // remap): seen from the side camera the left fighter shows its chest, as in the game's footage
    this.mirror = true;
    this.vel = new THREE.Vector3(); this.ex = 0; this.air = false; this.gmul = 1; this.launch = null; this.juggle = 0;
    this.model.scale.x = -1;
    this.hp = Rules.MAX_HP;
    this.wins = 0;
    this.mot = null;
    this.state = 'stand';
    this.pad = 0; this.padPrev = 0;
    this.hitDone = false;
    this.timer = 0;
    this.stun = 0;
    this.counter = false;
    this.cpu = null;
    // root track sampler per clip (hip x/z in the fighter's own frame)
    this.rootTracks = new Map();
  }
  // motion lookup by name: own bank first, then COMMON
  info(name) { return this.data.byName.get(name) || null; }
  has(name) { return this.clips.has(name); }
  rootAt(clip, t, out) {
    let tr = this.rootTracks.get(clip);
    if (tr === undefined) {
      const k = clip.tracks.find((x) => x.name === 'k_kosi.position');
      tr = k ? k.createInterpolant() : null;
      this.rootTracks.set(clip, tr);
    }
    if (!tr) return out.set(0, 0, 0);
    const v = tr.evaluate(Math.min(t, clip.duration));
    return out.set(v[0], 0, v[2]);
  }
  // start a motion; opts: loop, blend (frames), state, onEnd
  play(name, opts = {}) {
    const clip = this.clips.get(name);
    if (!clip) return false;
    const prev = this.mot;
    const act = this.mixer.clipAction(clip);
    act.reset();
    act.setLoop(opts.loop ? THREE.LoopRepeat : THREE.LoopOnce, Infinity);
    act.clampWhenFinished = true;
    act.enabled = true;
    act.setEffectiveWeight(1);
    const blend = opts.blend ?? 5;
    if (prev && prev.act !== act && blend > 0) { act.crossFadeFrom(prev.act, blend / FPS, false); }
    else if (prev && prev.act !== act) prev.act.stop();
    act.play();
    const info = this.info(name);
    const fd = (info && info.frame_data) || {};
    const len = Math.max(1, Math.round(clip.duration * FPS) + 1);
    this.mot = { name, clip, act, f: 0, len, info, fd, loop: !!opts.loop, onEnd: opts.onEnd || null, t: 0,
      attack: info && info.attack ? info.attack : null, throwRec: info && info.throwRec ? info.throwRec : null };
    this.rootPrev = this.rootAt(clip, 0, new THREE.Vector3());
    this.mot.air = this.airParams(info);
    if (!this.air) this.gmul = 1;
    this.hitDone = false;
    if (opts.state) this.state = opts.state;
    if (info && info.timeline) this.timeline = info.timeline.slice(); else this.timeline = null;
    return true;
  }
  // advance one game frame: motion time, root motion, timeline events
  // air parameters of the current motion (setup type 2, docs/physics.md 4.1)
  airParams(info) {
    const r = info && info.setup && info.setup.find((x) => x.type === 2);
    if (!r) return null;
    return { flags: r.u8_0 || 0, takeoff: r.u16_2 ?? -1, landWin: r.u16_4 || 0, landFrame: Math.max(r.u16_6 || 0, r.u16_4 || 0),
      landH: r.f32_12 || 0, gmul: 1 + (r.f32_16 || 0), vmul: r.f32_20 || 0 };
  }
  // frames until the root reaches floor + landing height (0x191ad0) [V]
  framesToLand(floor) {
    const a = PHYS.g * this.gmul, h = (this.mot.air ? this.mot.air.landH : 0);
    const y = this.pos.y - (floor + h), b = this.vel.y - a / 2;
    if (a <= 0) return 99;
    return Math.max(0, Math.round((b + Math.sqrt(Math.max(0, b * b + 2 * a * y))) / a));
  }
  // one game frame: motion time (with the air sync), root motion on the ground, velocity (0x18e188)
  tick() {
    const m = this.mot;
    if (!m) return;
    const floor = this.eng.match ? this.eng.match.floorY : 0;
    let step = 1;
    if (this.air && m.air && m.f > m.air.landWin && this.vel.y < 0) {
      const rem = m.air.landFrame - m.f, n = this.framesToLand(floor);
      step = rem < n ? 0 : rem > n ? 1.5 : 1;
    }
    m.f += step;
    let t = m.f / FPS;
    let wrapped = false;
    if (m.loop) { if (t > m.clip.duration) { t = t % Math.max(1e-3, m.clip.duration); wrapped = true; } }
    else t = Math.min(t, m.clip.duration);
    m.t = t;
    const now = this.rootAt(m.clip, t, tmpA);
    const d = tmpB;
    if (wrapped) {
      const end = this.rootAt(m.clip, m.clip.duration, tmpC);
      d.copy(end).sub(this.rootPrev);
      const st = this.rootAt(m.clip, 0, new THREE.Vector3());
      d.add(now).sub(st);
    } else d.copy(now).sub(this.rootPrev);
    this.rootPrev.copy(now);
    if (!m.loop && m.f > m.len + 1) d.set(0, 0, 0);
    if (this.mirror) d.x = -d.x;
    d.applyAxisAngle(THREE.Object3D.DEFAULT_UP, this.yaw);
    // on the ground the anchor follows the animation root; in the air the root is the anchor [V]
    if (!this.air) this.pos.add(d);
    // launch: take off on the reaction's take-off frame (0x195978 state 1) [V]
    if (this.launch && !this.air && m.air && m.air.takeoff >= 0 && m.f >= m.air.takeoff) this.takeOff(floor);
    // velocity: Euler with gravity in the air, decaying slide on the ground (0.4/frame, 0.6 when down) [V]
    const v = this.vel;
    if (this.air) {
      this.pos.add(v);
      v.y -= PHYS.g * this.gmul;
      if (v.y < 0 && this.pos.y <= floor + (m.air ? m.air.landH : 0) + 0.1) this.land(floor);
    } else if (v.x || v.z || this.ex) {
      this.pos.x += v.x + this.ex; this.pos.z += v.z;
      const k = ['down', 'landed', 'rising'].includes(this.state) ? 0.6 : 0.4;
      v.x *= k; v.z *= k; this.ex *= k;
      if (Math.abs(v.x) + Math.abs(v.z) + Math.abs(this.ex) < 1e-5) { v.x = v.z = 0; this.ex = 0; }
    }
    if (this.timeline) {
      const f0 = Math.floor(m.f - step), f1 = Math.floor(m.f);
      for (const ev of this.timeline) if (ev.frame > f0 && ev.frame <= f1) this.eng.timelineEvent(this, ev);
    }
    if (!m.loop && m.f >= m.len - 1 && m.onEnd) { const cb = m.onEnd; m.onEnd = null; cb(); }
  }
  takeOff(floor) {
    // the root becomes the anchor; launched bodies start at least LAUNCH_MIN above the floor [V]
    const hip = this.kosi ? this.kosi.position.y : this.kosiY;
    this.pos.y += hip;
    if (this.launch) this.pos.y = Math.max(this.pos.y, floor + (this.launchMin || 1.0));
    this.air = true;
    if (this.launch) { this.vel.copy(this.launch); this.ex = 0; }
    this.launch = null;
    this.gmul = this.mot.air ? this.mot.air.gmul : 1;
  }
  land(floor) {
    this.air = false;
    this.pos.y = floor;
    this.vel.y = 0;
    // the animation jumps to the motion's landing frame (0x18d860) [V]
    if (this.mot && this.mot.air && this.mot.air.landFrame > this.mot.f) this.mot.f = this.mot.air.landFrame;
    if (this.state === 'falling') this.state = 'landed';
    if (this.downAfterLanding) { const f = this.downAfterLanding; this.downAfterLanding = null; this.eng.rules.down(this.eng, this, f); return; }
    this.rootPrev.copy(this.rootAt(this.mot.clip, Math.min(this.mot.f / FPS, this.mot.clip.duration), new THREE.Vector3()));
  }
  // apply pose for rendering (fixed dt keeps actions in step with the game frame)
  pose(dt) {
    if (!this.mot) return;
    // actions run on their own clock; resync the active one to the game frame
    this.mixer.update(dt);
    this.mot.act.time = this.mot.t;
    this.mixer.update(0);
    this.placeRoot();
  }
  placeRoot() {
    if (this.kosi) { this.kosi.position.x = 0; this.kosi.position.z = 0; if (this.air) this.kosi.position.y = 0; }
    this.root.position.copy(this.pos);
    this.root.rotation.y = this.yaw;
    this.root.updateMatrixWorld(true);
  }
  // bone positions for this game frame (hit tests run between render frames)
  syncPose() {
    if (this.mot) { this.mot.act.time = this.mot.t; this.mixer.update(0); }
    this.placeRoot();
  }
  // distance to the ring edge in a direction relative to facing: 0 front, 1 back, 2 left, 3 right
  edgeDist(i) {
    const R = this.eng.match && this.eng.match.ring;
    if (!R) return 99;
    const fw = this.forward(new THREE.Vector3());
    const dir = [fw, fw.clone().negate(), new THREE.Vector3(fw.z, 0, -fw.x), new THREE.Vector3(-fw.z, 0, fw.x)][i] || fw;
    let t = 99;
    for (const [c, dc] of [[this.pos.x, dir.x], [this.pos.z, dir.z]]) {
      if (dc > 1e-6) t = Math.min(t, (R.half - c) / dc); else if (dc < -1e-6) t = Math.min(t, (-R.half - c) / dc);
    }
    return t;
  }
  facingTo(o) { return Math.atan2(-(o.pos.x - this.pos.x), -(o.pos.z - this.pos.z)); }
  forward(out) { return out.set(-Math.sin(this.yaw), 0, -Math.cos(this.yaw)); }
  world(name, out) {
    const b = this.bones[name];
    if (!b) return null;
    return b.getWorldPosition(out);
  }
  get frame() { return this.mot ? this.mot.f : 0; }
  get motionId() { return this.mot && this.mot.info ? this.mot.info.id : 0; }
  get motionName() { return this.mot ? this.mot.name : ''; }
}

// ====================================================================== data

async function loadMoves(bank, cache) {
  const key = bank.toLowerCase();
  if (!cache.has(key)) cache.set(key, fetch(`gameplay/moves_${key}.json`).then((r) => r.json()));
  return cache.get(key);
}

function indexMotions(list, byName, byId) {
  for (const m of list) {
    const rec = { name: m.name, id: m.global_id, flags: parseInt(m.flags, 16) || 0, frame_data: m.frame_data || null, timeline: m.timeline || null, setup: m.setup || [] };
    for (const s of rec.setup) {
      if (s.kind === 'attack' && !rec.attack) rec.attack = s;
      if (s.kind === 'throw' && !rec.throwRec) rec.throwRec = s;
      if (s.kind === 'attack_window') rec.window = s;
      if (s.kind === 'next_motion') rec.next = s;
    }
    if (!byName.has(m.name)) byName.set(m.name, rec);
    if (m.global_id != null && !byId.has(m.global_id)) byId.set(m.global_id, rec);
  }
}

// ====================================================================== engine

export async function mountFight(root, { items, loader, addMirror, preset = null, onExit = null } = {}) {
  const fighters = ORDER.map((c) => items.find((x) => x.type === 'fighter' && x.code === c)).filter(Boolean);
  const arenas = items.filter((x) => x.type === 'arena' && MUSIC[x.code]).sort((a, b) => (a.order ?? 99) - (b.order ?? 99));
  const el = (tag, attrs = {}, ...kids) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) { if (k === 'class') e.className = v; else if (k.startsWith('on')) e.addEventListener(k.slice(2), v); else if (v != null) e.setAttribute(k, v); }
    for (const k of kids.flat()) if (k != null) e.append(k.nodeType ? k : document.createTextNode(k));
    return e;
  };
  const opt = (v, t, sel) => { const o = el('option', { value: v }, t); if (sel) o.selected = true; return o; };
  const sel = (name, list, def) => el('select', { class: 'mnode', 'aria-label': name }, ...list.map(([v, t]) => opt(v, t, v === def)));
  const p1Sel = sel('Player 1 fighter', fighters.map((f) => [f.code, f.name]), preset?.p1 || 'AKI');
  const p2Sel = sel('Player 2 fighter', fighters.map((f) => [f.code, f.name]), preset?.p2 || 'LAU');
  const p1Ctl = sel('Player 1 control', [['human', 'Player (keyboard / pad 1)'], ['cpu', 'CPU']], preset?.p1ctl || 'cpu');
  const p2Ctl = sel('Player 2 control', [['cpu', 'CPU'], ['human', 'Player (numpad / pad 2)']], preset?.p2ctl || 'cpu');
  const stSel = sel('Stage', arenas.map((a) => [a.code, a.name]), preset?.stage || 'NYC');
  // CPU strength as the game sets it: skill option (Level 1..5) and the arcade stage counter
  const skSel = sel('CPU level', [0, 1, 2, 3, 4].map((i) => [String(i), `Level ${i + 1}`]), String(preset?.skill ?? 2));
  const agSel = sel('Arcade stage', Array.from({ length: 14 }, (_, i) => [String(i), `Stage ${i + 1}${i === 13 ? ' (final)' : ''}`]), String(preset?.cpuStage ?? 7));
  const startBtn = el('button', { class: 'btn on' }, 'Fight');
  const info = el('span', { class: 'muted small' }, '');
  const bar = el('div', { class: 'fightbar' },
    el('label', {}, '1P ', p1Sel, ' ', p1Ctl), el('label', {}, '2P ', p2Sel, ' ', p2Ctl), el('label', {}, 'Stage ', stSel),
    el('label', {}, 'CPU ', skSel, ' ', agSel), startBtn);
  const view = el('div', { class: 'fightview' });
  const help = el('div', { class: 'muted small fighthelp' },
    'Keyboard 1P: arrows or WASD move, J / Z = Guard, K / X = Punch, L / C = Kick. 2P: numpad 4 6 8 5 move, 1 = Guard, . = Punch, Enter = Kick. ',
    'Gamepads: Square = Guard, Triangle = Punch, Circle = Kick, Cross = Punch + Kick. CPU fighters run the game\'s own CPU bytecode.');
  const wrap = el('div', { class: 'fight' }, bar, view, el('div', { class: 'fightfoot' }, info), help);
  root.append(wrap);

  const renderer = new THREE.WebGLRenderer({ antialias: true });
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.setPixelRatio(Math.min(2, devicePixelRatio));
  const hud = document.createElement('canvas'); hud.width = W; hud.height = H; hud.className = 'fighthud';
  view.append(renderer.domElement, hud);
  const hctx = hud.getContext('2d');
  const camera = new THREE.PerspectiveCamera(34, W / H, 0.05, 5000);
  const resize = () => {
    const r = view.getBoundingClientRect();
    renderer.setSize(r.width, r.height, false);
    camera.aspect = r.width / Math.max(1, r.height); camera.updateProjectionMatrix();
  };
  const ro = new ResizeObserver(resize); ro.observe(view);

  const sound = new Sound();
  const pads = new Pads();
  const moveCache = new Map();
  const [MSG, ING] = await Promise.all([loadDsx('dsp_message'), loadDsx('dsp_ingame_e')]);
  const barImg = await loadImg('screens/vf4files/dsp_ingame_e/atlas_00_gam_con_bar.png');
  try { Rules.reactions = await (await fetch('gameplay/reactions.json')).json(); } catch { Rules.reactions = null; }
  let physData = null;
  try { physData = await (await fetch('gameplay/physics.json')).json(); } catch { physData = null; }
  let colData = null;
  try { colData = await (await fetch('gameplay/collision.json')).json(); } catch { colData = null; }
  let cpuData = null;
  try { cpuData = await (await fetch('gameplay/cpu_ai.json')).json(); } catch { cpuData = null; }
  let basicData = null;
  try { basicData = await (await fetch('gameplay/basic_motions.json')).json(); } catch { basicData = null; }
  const sparks = [];

  let scene = null, match = null, alive = true, raf = 0, acc = 0, last = performance.now(), cleanup = [];
  let paused = false;

  const disposeScene = () => {
    cleanup.forEach((f) => f()); cleanup = [];
    if (scene) scene.traverse((o) => { if (o.geometry) o.geometry.dispose(); [o.material].flat().forEach((m) => { if (m) { for (const k in m) if (m[k] && m[k].isTexture) m[k].dispose(); m.dispose(); } }); });
    scene = null; match = null;
  };

  async function loadFighter(item, costume) {
    const a = item.animations;
    const file = (item.costumes[costume] || item.costumes[0]).file;
    const [g, own, com, mv, mc] = await Promise.all([
      loader.loadAsync(file), loader.loadAsync(a.file), a.common ? loader.loadAsync(a.common) : Promise.resolve({ animations: [] }),
      loadMoves(a.set, moveCache), loadMoves('common', moveCache),
    ]);
    const clips = new Map();
    for (const c of com.animations) clips.set(c.name, c);
    for (const c of own.animations) clips.set(c.name, c);
    const byName = new Map(), byId = new Map();
    indexMotions(mv.mothead.motions, byName, byId);
    indexMotions(mc.mothead.motions, byName, byId);
    return { g, clips, data: { byName, byId, bank: a.set, idle: a.idle_clip } };
  }

  // ring size and fence type as the stage select labels show them (DSP_SELECTOR layer 7): full width in
  // metres; 'open' rings can be lost by ring-out, fences (high or breakable) hold the fighters in
  const RINGS = { ROM: [12, 'breakable'], NYC: [12, 'fence'], CAS: [12, 'fence'], SUI: [10, 'high'], YAM: [12, 'breakable'],
    UMI: [14, 'open'], WAV: [8, 'fence'], DJO: [12, 'breakable'], GDN: [14, 'open'], HBR: [10, 'high'], CAV: [12, 'high'],
    NOH: [14, 'open'], ARE: [10, 'high'], BAN: [14, 'open'] };
  async function ringOf(arena, floorY) {
    const k = RINGS[arena.code];
    if (k) return { half: k[0] / 2, walls: k[1] !== 'open', kind: k[1] };
    return ringFromCollision(arena, floorY);
  }
  // fallback: floor extent near ring height from the stage collision
  async function ringFromCollision(arena, floorY) {
    const r = { half: 7, walls: false };
    if (!arena.collision) return r;
    try {
      const c = (await loader.loadAsync(arena.collision)).scene;
      c.updateMatrixWorld(true);
      let mx = 0, wall = 0;
      const v = new THREE.Vector3();
      c.traverse((o) => {
        if (!o.isMesh) return;
        const p = o.geometry.attributes.position;
        for (let i = 0; i < p.count; i++) {
          v.fromBufferAttribute(p, i).applyMatrix4(o.matrixWorld);
          if (Math.abs(v.y - floorY) < 0.15) mx = Math.max(mx, Math.abs(v.x), Math.abs(v.z));
          if (v.y > floorY + 0.8 && v.y < floorY + 6) wall++;
        }
      });
      if (mx > 2) r.half = Math.min(mx, 20);
      r.walls = wall > 8;
    } catch { /* keep defaults */ }
    return r;
  }

  async function start(cfg) {
    disposeScene();
    p1Sel.value = cfg.p1; p2Sel.value = cfg.p2; p1Ctl.value = cfg.p1ctl; p2Ctl.value = cfg.p2ctl; stSel.value = cfg.stage;
    if (cfg.skill != null) skSel.value = String(cfg.skill);
    if (cfg.cpuStage != null) agSel.value = String(cfg.cpuStage);
    info.textContent = 'Loading fighters and stage...';
    const p1i = fighters.find((f) => f.code === cfg.p1), p2i = fighters.find((f) => f.code === cfg.p2);
    const arena = arenas.find((a) => a.code === cfg.stage) || arenas[0];
    scene = new THREE.Scene();
    scene.background = new THREE.Color(0x000000);
    scene.add(new THREE.HemisphereLight(0xffffff, 0x404050, 1.6));
    const dl = new THREE.DirectionalLight(0xffffff, 1.4); dl.position.set(2, 4, 3); scene.add(dl);
    const [ag, f1, f2] = await Promise.all([loader.loadAsync(arena.file), loadFighter(p1i, 0), loadFighter(p2i, cfg.p1 === cfg.p2 ? 1 : 0)]);
    if (!alive) return;
    scene.add(ag.scene);
    const floorY = typeof arena.floor_y === 'number' ? arena.floor_y : 0;
    if (addMirror) addMirror(ag.scene, arena, floorY, cleanup);
    const ring = await ringOf(arena, floorY);
    const eng = engine;
    const A = new Fighter(eng, 0, p1i, f1.g, f1.clips, f1.data);
    const B = new Fighter(eng, 1, p2i, f2.g, f2.clips, f2.data);
    scene.add(A.root, B.root);
    engine.cpuShared = null;
    match = { cfg, arena, floorY, ring, f: [A, B], round: 1, phase: 'intro', pt: 0, time: ROUND_TIME * FPS, msg: null, frame: 0,
      log: [], winner: -1, slow: 0, ctl: [cfg.p1ctl, cfg.p2ctl], ready: false, hs: 0 };
    A.opp = B; B.opp = A;
    const CHAR_ID = { AKI: 0, SAR: 1, LAU: 2, SHN: 3, JEF: 4, PAI: 5, JAK: 6, KAG: 7, LIO: 8, WOL: 9, AOI: 10, BOZ: 11, BLK: 12, DUR: 13 };
    for (const F of [A, B]) {
      F.opp = F === A ? B : A;
      F.charId = CHAR_ID[F.code];
      F.female = [1, 5, 10, 12, 14].includes(F.charId);
      // the character's basic motions: stance, guard, walk, dash, evade (gameplay/basic_motions.json)
      const bt = basicData && basicData.characters[F.charId] && basicData.characters[F.charId].tables[0];
      F.basic = bt ? bt.map((id) => basicData.names[id] || null) : [];
      // every fighter runs the game's command recognizer; a CPU only supplies the pad
      try { F.vm = new CtrlVm(await (await fetch(`gameplay/ctrl_${CTRL[F.bank]}.bin.json`)).json(), F); } catch (e) { console.warn('ctrl', e); }
      if (match.ctl[F.side] === 'cpu' && eng.cpuData) F.cpu = new CpuAi(F, eng, { skill: cfg.skill ?? 2, stage: cfg.cpuStage ?? 7 });
      else F.cmd = new Commands(F, eng);
    }
    if (!alive) return;
    if (colData) { match.col = new Collision(colData, arena.code); for (const F of [A, B]) match.col.attach(F); }
    engine.resetRound(true);
    match.ready = true;
    sound.bgm(ADX + MUSIC[arena.code] + '.ogg');
    info.textContent = `${p1i.name} vs ${p2i.name} | ${arena.name}`;
  }

  // -------------------------------------------------------------------- game rules glue
  const engine = {
    sound, rules: Rules,
    get match() { return match; },
    // seeded generator so CPU fights replay identically for a given seed
    seed: 1,
    rand() { let t = (this.seed = (this.seed + 0x6d2b79f5) | 0); t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; },
    hitFx(A, V, dmg, counter, down) {
      sound.play(SND + (dmg >= 25 || down ? 'se_fd/002.ogg' : dmg >= 15 ? 'se_fd/001.ogg' : 'se_fd/000.ogg'), 0.9);
      const p = V.world('k_mune', new THREE.Vector3()) || V.pos.clone();
      sparks.push({ p, t: 0, big: dmg >= 25 || down, counter });
    },
    guardFx(A, V) {
      sound.play(SND + 'se_fd/003.ogg', 0.8);
      const p = V.world('k_mune', new THREE.Vector3()) || V.pos.clone();
      sparks.push({ p, t: 0, guard: true });
    },
    playSe(path, vol = 1) { sound.play(SND + path, vol); },
    timelineEvent(F, ev) { Rules.timelineEvent(engine, F, ev); },
    // a motion request word from the recognizer -> a move of this fighter
    request(F, word) {
      const r = resolveRequest(F, word);
      const name = !r ? null : r.basic != null ? F.basic[r.basic] : (F.data.byId.get(r.id)?.name || null);
      match.log.push(`${F.code} req ${word.toString(16)} ${name || '-'}`);
      if (match.log.length > 200) match.log.splice(0, 100);
      if (name && F.has(name)) F.request = { name, cancel: true, move: r.basic != null };
    },
    stance(F, blend = 6) {
      const n = Rules.stanceMotion(F);
      F.play(n, { loop: true, blend, state: F.crouch ? 'crouch' : 'stand' });
    },
    resetRound(first) {
      const m = match;
      const [A, B] = m.f;
      const gap = Rules.START_GAP / 2;
      A.pos.set(0, m.floorY, gap); B.pos.set(0, m.floorY, -gap);
      A.yaw = A.facingTo(B); B.yaw = B.facingTo(A);
      for (const F of m.f) {
        F.out = false; F.knock = 0; F.vel.set(0, 0, 0); F.ex = 0; F.air = false; F.launch = null; F.juggle = 0; F.target = null; if (F.col) F.col.fresh = true;
        F.hp = Rules.MAX_HP; F.hpTrail = null; F.lastHp = null; F.crouch = false; F.stun = 0; F.timer = 0; F.state = 'stand'; F.mot = null; F.mixer.stopAllAction();
        F.cpu && F.cpu.reset(); F.cmd && F.cmd.reset(); F.vm && F.vm.reset();
        const intro = first && Rules.introMotion(F);
        if (intro) F.play(intro, { blend: 0, state: 'intro' }); else engine.stance(F, 0);
      }
      m.phase = first ? 'intro' : 'ready'; m.pt = 0; m.time = ROUND_TIME * FPS; m.winner = -1; m.slow = 0;
    },
  };

  engine.cpuData = cpuData;
  engine.phys = physData;

  // -------------------------------------------------------------------- camera
  const cam = { pos: new THREE.Vector3(), look: new THREE.Vector3(), init: false, dir: new THREE.Vector3(1, 0, 0) };
  function updateCamera(snap) {
    const [A, B] = match.f;
    const mid = tmpA.copy(A.pos).add(B.pos).multiplyScalar(0.5);
    const axis = tmpB.copy(B.pos).sub(A.pos); axis.y = 0;
    const dist = axis.length();
    if (dist > 1e-3) axis.divideScalar(dist); else axis.copy(cam.dir);
    // keep 1P on the left: screen right = axis; ease the direction so cross-ups turn the camera smoothly
    cam.dir.lerp(axis, snap ? 1 : 0.06).normalize();
    const fwd = tmpC.set(0, 1, 0).cross(cam.dir).normalize();
    const back = 3.2 + dist * 0.75;
    const want = new THREE.Vector3().copy(mid).addScaledVector(fwd, -back); want.y = match.floorY + 1.35;
    const look = new THREE.Vector3().copy(mid); look.y = match.floorY + 0.95;
    if (match.phase === 'intro') {
      // slow orbit around the ring while the fighters strike their entry poses
      const a = match.pt / 240 * 1.2 - 0.6;
      const r = 4.4;
      want.copy(mid).add(new THREE.Vector3(Math.sin(a) * r, 0, Math.cos(a) * r).applyAxisAngle(THREE.Object3D.DEFAULT_UP, Math.atan2(fwd.x, fwd.z) + Math.PI));
      want.y = match.floorY + 1.1 + match.pt / 240 * 0.4;
    }
    if (snap || !cam.init) { cam.pos.copy(want); cam.look.copy(look); cam.init = true; }
    else { cam.pos.lerp(want, 0.12); cam.look.lerp(look, 0.15); }
    camera.position.copy(cam.pos); camera.lookAt(cam.look);
  }

  // -------------------------------------------------------------------- tick
  function tick() {
    const m = match;
    if (!m || !m.ready) return;
    m.frame++;
    const [A, B] = m.f;
    // input / CPU
    const fighting = m.phase === 'fight';
    for (const F of m.f) {
      F.padPrev = F.pad;
      F.dist = F.pos.distanceTo(F.opp.pos);
      if (F.cpu) F.pad = fighting ? F.cpu.step(m) : 0;
      else if (F.cmd) F.pad = F.cmd.read(pads.read(F.side));
      // command recognition (CTRL bytecode): a request starts on this frame
      if (F.vm) {
        const locked = !fighting || !['stand', 'crouch', 'walk', 'guard', 'dash', 'attack', 'throw', 'move'].includes(F.state);
        const req = F.vm.frame(F.pad, { busy: !Rules.free(F), locked });
        if (req) engine.request(F, req.id);
      }
    }
    for (const F of m.f) { Rules.control(engine, F, fighting); Rules.turn(engine, F); }
    if (m.hs > 0) m.hs--;
    for (const F of m.f) F.tick();
    Rules.resolve(engine, m);
    // phase flow
    m.pt++;
    switch (m.phase) {
      case 'intro':
        if (m.pt === 1) for (const F of m.f) { const v = Rules.introVoice(F); if (v) setTimeout(() => alive && sound.play(SND + v), F.side * 900); }
        if (m.pt > 240 || (m.pt > 60 && pads.read(0).p)) {
          // entry poses travel; everyone returns to the start marks for READY
          const [P, Q] = m.f; const gap = Rules.START_GAP / 2;
          P.pos.set(0, m.floorY, gap); Q.pos.set(0, m.floorY, -gap);
          P.yaw = P.facingTo(Q); Q.yaw = Q.facingTo(P);
          for (const F of m.f) engine.stance(F, 0);
          m.phase = 'ready'; m.pt = 0; updateCamera(true);
        }
        break;
      case 'ready':
        if (m.pt === 1) { m.msg = { L: MSG[17], f: 0 }; sound.play(SND + 'se_system/016.ogg'); }
        if (m.pt === 80) { m.msg = { L: MSG[18], f: 0 }; sound.play(SND + 'se_system/006.ogg'); }
        if (m.pt === 100) { m.phase = 'fight'; m.pt = 0; }
        break;
      case 'fight':
        if (m.pt === 30) m.msg = null;
        if (m.time > 0) m.time--;
        if (m.time === 0) endRound('time');
        break;
      case 'ko':
        if (m.pt === 150) {
          const w = m.winner;
          if (w >= 0) {
            const F = m.f[w]; const win = Rules.winMotion(F); if (win) F.play(win, { blend: 8, state: 'win' });
            const vo = WIN_VO[{ AYU: 'black', BOZ: 'boze', SARAH: 'sarah2', WOLF: 'wolf_po' }[F.bank] || F.bank.toLowerCase()];
            if (vo && vo.length) sound.play(ADX + vo[Math.floor(engine.rand() * vo.length)] + '.ogg');
          }
          m.msg = w < 0 ? { L: MSG[0], f: 0 } : null;
        }
        if (m.pt === 330) {
          if (m.f.some((F) => F.wins >= WINS_NEEDED)) { m.phase = 'over'; m.pt = 0; m.msg = { L: MSG[9], f: 0 }; }
          else { m.round++; engine.resetRound(false); updateCamera(true); }
        }
        break;
      case 'over':
        if (m.pt === 420) { for (const F of m.f) F.wins = 0; m.round = 1; engine.resetRound(true); updateCamera(true); }
        break;
    }
    if (m.msg) m.msg.f = Math.min(m.msg.f + 1, m.msg.L.n - 1);
    // HUD timers run on game frames: damage trail, bar flash, hit sparks
    for (const F of m.f) {
      if (F.lastHp !== F.hp) { if (F.lastHp != null && F.hp < F.lastHp) F.trailWait = 30; F.lastHp = F.hp; }
      if (F.hpTrail == null || F.hpTrail < F.hp) F.hpTrail = F.hp;
      else if (F.trailWait > 0) F.trailWait--;
      else F.hpTrail = Math.max(F.hp, F.hpTrail - 1.2);
      if (F.flash > 0) F.flash--;
    }
    for (let i = sparks.length - 1; i >= 0; i--) if (++sparks[i].t > 12) sparks.splice(i, 1);
    updateCamera(false);
  }

  function endRound(why) {
    const m = match;
    if (m.phase !== 'fight') return;
    const [A, B] = m.f;
    let w = -1;
    if (why === 'time') w = A.hp > B.hp ? 0 : B.hp > A.hp ? 1 : -1;
    else w = why.winner;
    m.winner = w;
    if (w >= 0) m.f[w].wins++;
    m.phase = 'ko'; m.pt = 0;
    const perfect = w >= 0 && m.f[w].hp === Rules.MAX_HP;
    if (why === 'time') { m.msg = { L: MSG[3], f: 0 }; }
    else if (why.ringout) { m.msg = { L: MSG[13], f: 0 }; sound.play(SND + 'se_system/019.ogg'); }
    else { m.msg = { L: perfect ? MSG[2] : MSG[1], f: 0 }; sound.play(SND + 'se_system/019.ogg'); m.slow = 40; }
  }
  engine.endRound = endRound;

  // -------------------------------------------------------------------- HUD
  const faceFrame = (F) => ORDER.indexOf(F.code) + (F.side ? 14 : 0);
  function drawHud() {
    hctx.clearRect(0, 0, W, H);
    if (!match) return;
    const m = match;
    const [A, B] = m.f;
    // health bars: from the arrow caps to the centre console, emptied from the centre outwards. The
    // bar atlas holds four 8-texel colour bands (green life, red damage trail, tan, orange low life)
    const bar = (F, x0, x1) => {
      const y = 33, h = 14, W0 = Math.abs(x1 - x0), dir = Math.sign(x1 - x0);
      const fr = Math.max(0, F.hp) / Rules.MAX_HP;
      const tr = Math.max(0, F.hpTrail ?? F.hp) / Rules.MAX_HP;
      hctx.fillStyle = 'rgba(0,0,0,0.7)'; hctx.fillRect(Math.min(x0, x1), y, W0, h);
      const seg = (band, a, b) => {
        if (b <= a || !barImg) return;
        const px = dir > 0 ? x0 + a * W0 : x0 - b * W0;
        hctx.drawImage(barImg, band * 8 + 1, 0, 6, 16, px, y, (b - a) * W0, h);
      };
      hctx.imageSmoothingEnabled = true;
      seg(1, fr, tr);
      seg(fr > 0.25 ? 0 : 3, 0, fr);
      if (F.flash > 0) { hctx.fillStyle = `rgba(255,255,255,${F.flash / 14})`; hctx.fillRect(Math.min(x0, x1), y, W0, h); }
    };
    bar(A, 32, 216); bar(B, 480, 296);
    ING[1].draw(hctx, 0);
    // timer in the lens
    const t = Math.ceil(m.time / FPS);
    const s = String(Math.min(99, t)).padStart(2, '0');
    for (let i = 0; i < 2; i++) ING[7].draw(hctx, +s[i], { x: 232 + i * 24 - 4, y: 30 - 8, s: 0.75 });
    // faces and names
    ING[2].draw(hctx, faceFrame(A), { x: 24, y: 50 });
    ING[2].draw(hctx, faceFrame(B), { x: 360, y: 50 });
    // round wins: lamps beside the console
    for (let i = 0; i < WINS_NEEDED; i++) {
      ING[6].draw(hctx, A.wins > i ? 0 : 12, { x: 200 - i * 18, y: 60 });
      ING[6].draw(hctx, B.wins > i ? 0 : 12, { x: 312 + i * 18, y: 60 });
    }
    // hit sparks at the victim's chest [G look]
    for (let i = sparks.length - 1; i >= 0; i--) {
      const s = sparks[i];
      const q = s.p.clone().project(camera);
      if (q.z > 1) continue;
      const x = (q.x * 0.5 + 0.5) * W, y = (-q.y * 0.5 + 0.5) * H, k = s.t / 12;
      const r = (s.big ? 46 : 30) * (0.4 + k);
      const g = hctx.createRadialGradient(x, y, 0, x, y, r);
      const c = s.guard ? '120,170,255' : s.counter ? '255,90,60' : '255,230,150';
      g.addColorStop(0, `rgba(255,255,255,${1 - k})`); g.addColorStop(0.35, `rgba(${c},${(1 - k) * 0.9})`); g.addColorStop(1, `rgba(${c},0)`);
      hctx.globalCompositeOperation = 'lighter'; hctx.fillStyle = g; hctx.beginPath(); hctx.arc(x, y, r, 0, 7); hctx.fill();
      hctx.strokeStyle = `rgba(255,255,255,${(1 - k) * 0.8})`; hctx.lineWidth = 2;
      for (let a = 0; a < 8; a++) { const t = a * Math.PI / 4 + s.t * 0.05; hctx.beginPath(); hctx.moveTo(x + Math.cos(t) * r * 0.3, y + Math.sin(t) * r * 0.3); hctx.lineTo(x + Math.cos(t) * r, y + Math.sin(t) * r); hctx.stroke(); }
      hctx.globalCompositeOperation = 'source-over';
    }
    if (m.msg) m.msg.L.draw(hctx, m.msg.f);
    if (m.phase === 'fight' || m.phase === 'ko') {
      hctx.font = '10px system-ui, sans-serif'; hctx.fillStyle = 'rgba(255,255,255,0.6)'; hctx.textAlign = 'left';
      hctx.fillText(`Round ${m.round}`, 238, 92);
    }
  }

  // -------------------------------------------------------------------- loop
  const DT = 1 / FPS;
  function frame(now) {
    if (!alive) return;
    raf = requestAnimationFrame(frame);
    const dt = Math.min(0.1, (now - last) / 1000); last = now;
    if (!match || !match.ready || paused) { if (match && match.ready) renderer.render(scene, camera); return; }
    acc += dt;
    let n = 0;
    while (acc >= DT && n < 4) {
      if (match.slow > 0) { match.slow--; if (match.slow % 3) { acc -= DT; n++; continue; } }
      tick(); acc -= DT; n++;
    }
    if (acc > DT) acc = 0;
    render();
  }
  function render() {
    for (const F of match.f) F.pose(DT);
    renderer.render(scene, camera);
    drawHud();
  }
  raf = requestAnimationFrame(frame);

  startBtn.onclick = () => {
    sound.ctx.resume();
    start({ p1: p1Sel.value, p2: p2Sel.value, p1ctl: p1Ctl.value, p2ctl: p2Ctl.value, stage: stSel.value, skill: +skSel.value, cpuStage: +agSel.value });
  };
  if (preset && preset.autostart) startBtn.onclick();

  // test hooks: deterministic stepping
  window.__fight = {
    start: (cfg) => start({ p1: 'AKI', p2: 'LAU', p1ctl: 'cpu', p2ctl: 'cpu', stage: 'NYC', skill: 2, cpuStage: 7, ...cfg }),
    pause: (v = true) => { paused = v; },
    step: (n = 1) => { if (!match || !match.ready) return; for (let i = 0; i < n; i++) tick(); render(); },
    press: (port, s) => { pads.forced[port] = s; },
    request: (side, name) => { match.f[side].request = { name }; },
    seed: (n) => { engine.seed = n; },
    state: () => match && {
      phase: match.phase, round: match.round, time: match.time, frame: match.frame, ring: match.ring,
      f: match.f.map((F) => ({ code: F.code, hp: F.hp, wins: F.wins, state: F.state, motion: F.motionName, frame: F.frame,
        pos: [+F.pos.x.toFixed(3), +F.pos.z.toFixed(3)], y: +F.pos.y.toFixed(3), air: F.air, yaw: +F.yaw.toFixed(3), pad: F.pad, cpu: F.cpu ? F.cpu.debug() : null, vm: F.vm ? F.vm.trace.slice(-5) : null })),
      log: match.log.slice(-20),
    },
    // world positions of named bones, relative to the fighter (x = own right, z = forward)
    bones: (side, names) => {
      const F = match.f[side]; const fw = F.forward(new THREE.Vector3()); const rt = new THREE.Vector3(-fw.z, 0, fw.x);
      const o = {};
      for (const n of names) { const p = F.world(n, new THREE.Vector3()); if (p) { p.sub(F.pos); o[n] = [+p.dot(rt).toFixed(3), +p.y.toFixed(3), +p.dot(fw).toFixed(3)]; } }
      return o;
    },
    canvas: renderer.domElement, hud,
  };

  return () => {
    alive = false; cancelAnimationFrame(raf); ro.disconnect(); pads.dispose(); disposeScene();
    sound.stopMusic(0.2); setTimeout(() => sound.ctx.close(), 400);
    renderer.dispose(); wrap.remove();
    if (window.__fight && window.__fight.canvas === renderer.domElement) delete window.__fight;
  };
}

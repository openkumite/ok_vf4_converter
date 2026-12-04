// The arcade CPU opponent: port of the game's "ENEMY" task (per-frame run 0x1abf40 -> 0x1ac218),
// following docs/cpu_ai.md and checked line by line against the decompiled functions (sense 0x1ac4a0,
// decide 0x1ad648, handlers table 0x3995e0, seq_step 0x1ad440). Each frame it senses the situation,
// walks the game's priority chain of decisions (rand8 rolls against the difficulty table), runs the
// current state's handler and plays a canned pad sequence from the character's action tables
// (gameplay/cpu_ai.json). The pad it returns goes through the same command recognizer (ctrl_vm.js) as a
// human's, in the same frame: the task list is MAKE_OLD, ENEMY, AI_CORE, CONTROL (0x4c21e0..0x4c226c),
// so the CPU writes C+0x28 before the pad sampler 0x198d80 reads it (no extra frame of latency) [V].
// Pad bits: G 1, P 2, K 4, 0x10 toward the opponent, 0x20 away, 0x40 down, 0x80 up.
//
// Fighter fields the game reads are rebuilt from the engine in view(); the ones the engine does not
// model are marked [G] there. All randomness comes from eng.rand (seeded), so CPU-vs-CPU replays.

// ctx+4 flag bits (0x1ac8a0) [V bits; names G]
const READY = 0x40000000, ACTIVE = 0x20000000, SELF_BUSY = 0x80000000;
const SELF_LYING = 0x4, SELF_40000 = 0x8, SELF_20 = 0x10, SELF_4000 = 0x40, UKEMI_WINDOW = 0x100,
  BEING_THROWN = 0x800, SELF_FREE = 0x1000, SELF_STAGGERED = 0x2000, PUNISH_OK = 0x8000, OPP_NEW_MOTION = 0x10000,
  OPP_ATTACK_ACTIVE = 0x20000, OPP_THROWING = 0x40000, OPP_THROW_STARTUP = 0x80000, OPP_18_8 = 0x100000, OPP_LYING = 0x200000,
  OPP_20 = 0x400000, OPP_RECOVERING = 0x1000000, OPP_BACK_TURNED = 0x2000000, OPP_VULNERABLE = 0x4000000, OPP_8000 = 0x8000000,
  SELF_BACK_TURNED = 0x10000000;
// ctx+0x14 sequence flags
const IDLE = 0x80000000, STARTED = 0x40000000, PLAYING = 0x20000000;
const CHARS = ['akira', 'sarah', 'lau', 'shun', 'jeffry', 'pai', 'jacky', 'kage', 'lion', 'wolf', 'aoi', 'leifei', 'vanessa', 'dural'];
const ANG = 65536 / (2 * Math.PI); // radians -> game angle units (0x10000 = 360 deg)
const s16 = (v) => ((v << 16) >> 16);
const u32 = (v) => v >>> 0;
const hex = (s) => (typeof s === 'string' ? parseInt(s, 16) : s) || 0;
const setupOf = (info, type) => (info && info.setup && info.setup.find((s) => s.type === type)) || null;

// game world x axis: the game separates the fighters along x with 1P on the low side; the engine starts
// them on z with 1P at +z, so game x ~ engine -z [G]. Used for the left/right choices (evade, walls).
const gx = (F) => -F.pos.z;

// fighter facts the CPU reads (docs/cpu_ai.md section 3), computed from the engine's fighter
function view(F, eng) {
  const m = F.mot, info = m && m.info, fd = (m && m.fd) || {};
  const st = F.state;
  const len = m ? m.len : 1;
  // F+0xa motion frame; looping motions restart their frame like the game's next-motion chain
  const frame = m ? (m.loop ? m.f % Math.max(1, len) : m.f) : 0;
  const atk = info && info.attack;
  // F+0x2ea/0x2ec/0x2ee: defaults at motion start are 1 / length / length (0x18f0d0) [V]
  const hitStart = fd.hit_start ?? 1, hitEnd = fd.hit_end ?? len, rec = fd.recovery_end ?? len;
  const hflags = info ? u32(info.flags) : 0; // F+0x320 MOTHEAD header flags [V]
  // F+0x20 state bits: the engine's states mapped to the game's bits, plus the MOTHEAD timeline
  // set/clear bit records (types 4/5) that have fired so far in this motion [V source, G mapping]
  let b20 = 0;
  if (!eng.rules.free(F)) b20 |= 1;
  if (st === 'falling' || st === 'air' || F.air) b20 |= 0x40;
  // 0xc00 = lying (timeline type 7); 0x800 (knock-down phase, blocks H2/H3) is kept only while landing [G]
  if (st === 'landed') b20 |= 0xc00; else if (st === 'down') b20 |= 0x400;
  if (st === 'down' && (F.downT ?? 99) <= 20) b20 |= 0x1000; // [G] "may get up now"
  if (st === 'hitstun' || st === 'blockstun') b20 |= 0x200; // [G] stun bit of the 0x21008200 advantage mask
  if (st === 'throw' && F.throwHit) b20 |= 0x100000;
  if (st === 'thrown') b20 |= 0x200000;
  if (st === 'hitstun' && /YORO|KUZURE/.test(F.motionName)) b20 |= 0x1000000;
  if (info && info.timeline && m) {
    for (const ev of info.timeline) {
      if (ev.frame > m.f || (ev.type !== 4 && ev.type !== 5) || ev.bit == null) continue;
      if (ev.type === 4) b20 |= 1 << ev.bit; else b20 &= ~(1 << ev.bit);
    }
    b20 = u32(b20);
  }
  // F+0x12: stun frames left; while lying the engine's down timer plays that role [G]
  const stun = st === 'down' ? (F.downT || 0) : (F.stun || 0);
  // F+0x1ec bit 0: back turned = |toward-opponent angle - facing| > 0x4800 (0x11d0e8) [V]
  const dAng = F.opp ? s16(Math.round(angleDiff(F.facingTo(F.opp), F.yaw) * ANG)) : 0;
  // throws: the thrower keeps its motion in the engine, so count frames from the connect [G]
  const throwFrame = (b20 & 0x100000) && F.lastContact != null ? eng.match.frame - F.lastContact : frame;
  return {
    F, id: info ? info.id : -1, frame, len, hitStart, hitEnd, rec, hflags, b20, stun, dAng, throwFrame,
    level: atk ? atk.hit_level : 0, // F+0x2ac
    aflags: atk ? hex(atk.flags) : 0, // F+0x324 type 3 flags
    attr: atk ? (atk.attr || 0) : 0, // F+0x2c byte = type 3 attr (bits 4 / 8 read by the CPU) [V charlogic]
    rev: hex(setupOf(info, 13) && setupOf(info, 13).flags_a), // F+0x328 = type 13 u32 [808] [V charlogic]
    st24: hex(setupOf(info, 24) && setupOf(info, 24).flags), // F+0x24 = type 24 u32 [36]
    st28: hex(setupOf(info, 25) && setupOf(info, 25).flags), // F+0x28 = type 25 u32 [40]
    crouch: !!F.crouch, // F+0x18 & 0x10
    back: F.backTurned != null ? !!F.backTurned : Math.abs(dAng) > 0x4800,
    hp: F.hp, x: gx(F),
    contact: F.lastContact != null && F.lastContact === eng.match.frame - 1, // own attack touched last collision pass
  };
}

// frames until a fighter can act, as 0x11ce38 computes them for F+0x18a [V]
function remainPassive(V) { const r = s16(V.hitEnd - V.frame); return r < 1 ? V.stun : Math.max(r, V.stun); }
function remainActive(V) {
  if (!(V.hflags & 0x4000)) return remainPassive(V);
  return V.frame < V.hitStart ? V.hitStart - V.frame : V.rec - V.frame;
}
// F+0x18a of `S` (positive = S recovers later); non-zero only while one fighter is in a stun-like
// state (+0x20 & 0x21008200) and both are busy. Fighter 1 is preferred as the "stunned" side [V]
function frameAdv(S, P) {
  const mask = 0x21008200;
  if (!((S.b20 | P.b20) & mask) || !(S.b20 & P.b20 & 1)) return 0;
  const [f0, f1] = S.F.side === 0 ? [S, P] : [P, S];
  const [X, Y] = (f1.b20 & mask) ? [f1, f0] : [f0, f1];
  const d = s16(remainPassive(X) - remainActive(Y));
  return X === S ? d : s16(-d);
}

// F+0x1f0: which throw classes are possible right now (0x11d558) [V], reduced to the bits the CPU
// tests (& 0x107: 1 front, 2 vs crouching, 4 vs back, 0x100 from own back). Throw range = the
// character parameter *(F+0x34)+0x18, here the engine's throw reach [G].
function throwable(S, P, hitstop, dist, range) {
  let v = 0;
  const blocked = (S.b20 | P.b20) & 0x10300000 || (P.st24 & 0x40)
    || ((S.b20 & 0x40000) && !(S.b20 & 0x10000) && (S.hflags & 0x4000) && (S.b20 & 0x4002));
  // the airborne (0x80) and lying (0x40) classes only produce bits outside 0x107
  if (!blocked && !(S.b20 & 0x40) && !(P.b20 & 0x40) && (P.b20 & 0x440) !== 0x400 && dist <= range) {
    let b = 0;
    const d = S.dAng;
    if (d >= 0x5c00 || d < -0x5bff) b = 2; else if (Math.abs(d) <= 0x2400) b = 1;
    const e = P.dAng, k = 0x2000;
    if (e >= k && e <= 0x8000 - k) b |= 4; else if (e >= k - 0x8000 && e <= -k) b |= 8; else if (Math.abs(e) > 0x8000 - k) b |= 0x10;
    if (P.crouch || (P.b20 & 0x8000000)) b |= 0x20;
    if ((P.hflags & 0x44000) === 0x44000 && (P.b20 & 0x4002)) b = 0;
    else if ((P.b20 & 0x40000) && P.frame < P.rec && !(P.st24 & 0x8000)) b = 0;
    if (b & 2) v = b === 2 ? 0x100 : b === 0x22 ? 0x200 : 0;
    else v = { 1: 1, 5: 0x10, 9: 0x40, 0x11: 4, 0x21: 2, 0x25: 0x20, 0x29: 0x80, 0x31: 8 }[b] || 0;
    if (v && (P.rev & 0x10000000) && (b & 1)) v = 1;
  }
  // during hitstop only stagger follow-ups survive, unless the opponent's motion has +0x24 & 0x8000
  if (hitstop > 0) {
    if (P.b20 & 0x1000000) v = (P.st24 & 0x8000 ? v : 0) | (v === 1 ? 0x10000000 : v === 2 ? 0x20000000 : 0);
    else if (!(P.st24 & 0x8000)) v = 0;
  }
  return v;
}

export class CpuAi {
  constructor(F, eng, opts = {}) {
    this.F = F; this.eng = eng;
    this.skill = opts.skill ?? 2; this.stage = opts.stage ?? 7;
    this.data = eng.cpuData;
    // globals shared by both CPU contexts (0x3995a0..0x3995d8): a CPU-vs-CPU match drives them twice a frame [V]
    this.shared = eng.cpuShared || (eng.cpuShared = { downLock: 0, wake: 0, wakeIdx: 0, phaseTick: 0, stuck: 0, prevState: 0, idle: 0, revT: 0, revRoll: 0 });
    this.reset();
  }
  // per-round init 0x1abda8: histories cleared, cooldowns 8/8/0, READY, sequence cleared [V]
  reset() {
    Object.assign(this, { flags: READY, prevFlags: 0, state: 0, phase: 0, atkCool: 8, thrCool: 8, grdCool: 0,
      hist: new Array(16).fill(0), known: new Array(8).fill(0), thrHist: new Array(16).fill(0), thrKnown: new Array(8).fill(0),
      s130: 0, seq: null, seqKey: null, si: 0, rem: 0, seqf: IDLE, pad: 0, prevOppId: null });
    this.level = this.data.level_table[0][0];
    this.trace = [];
  }
  // FUN_001b1190: low byte of rand() [V]; FUN_0022a840 = rand() 0..0x7fffffff
  rand8() { return Math.floor(this.eng.rand() * 256) & 0xff; }
  randInt() { return Math.floor(this.eng.rand() * 0x80000000); }
  get char() { return CHARS[this.F.charId] || 'akira'; }

  // ---------------------------------------------------------------- sequences (section 1.1)
  seqStart(key) { // 0x1b1078
    const s = key && this.data.sequences[key];
    this.seq = s ? s.steps : []; this.seqKey = key; this.si = 0; this.rem = 0; this.pad = 0; this.seqf = STARTED;
  }
  fixed(name) { this.seqStart(this.data.fixed[name]); }
  seqClear() { this.seq = null; this.seqf = IDLE; this.pad = 0; this.si = this.rem = 0; } // 0x1ac4f8
  seqStep() { // 0x1ad440
    if (!(this.seqf & (STARTED | PLAYING))) { this.seqClear(); return; }
    let i;
    if (this.seqf & STARTED) { this.seqf = u32((this.seqf & ~STARTED) | PLAYING); i = this.si; }
    else { if (this.rem) { this.rem--; return; } i = ++this.si; }
    if (i > 25 || !this.seq || i >= this.seq.length || !this.seq[i][1]) { this.seqClear(); return; }
    this.pad = this.seq[i][0]; this.rem = this.seq[i][1] - 1;
  }
  get idle() { return !!(this.seqf & IDLE); }
  pick(t, limit) { // 0x1b10a8: uniform over the list (or its first `limit` entries)
    const l = this.data.char_tables[t] && this.data.char_tables[t][this.char];
    if (!l || !l.length) return;
    const n = limit ? Math.min(limit, l.length) : l.length;
    let i = this.rand8() % n; if (i >= n) i = 0;
    this.seqStart(l[i]);
    this.trace.push(`${t} ${l[i]}`); if (this.trace.length > 20) this.trace.shift();
  }
  ready() { this.state = 0; this.s130 = 0; this.flags = u32(this.flags | READY); } // 0x1ac4d0
  enter(u, n) { this.flags = u32((u & ~READY) | ACTIVE); this.state = n; this.s130 = 0; return this.flags; } // 0x1b11b0

  // ---------------------------------------------------------------- one frame -> pad word (0x1ac218)
  step() {
    const eng = this.eng, F = this.F, O = F.opp, m = eng.match, sh = this.shared;
    if (F.hp < 1 || O.hp < 1) { this.pad = 0; return 0; }
    this.frame = m.frame; this.dist = F.dist ?? F.pos.distanceTo(O.pos);
    // global hitstop counter 0x39099c (eng.match.hs); older engines paused fighters with F.freeze
    this.hitstop = m.hs ?? Math.max(F.freeze || 0, O.freeze || 0);
    const S = view(F, eng), P = view(O, eng);
    S.adv = frameAdv(S, P);
    this.S = S; this.P = P;
    this.record(S, P);
    this.sense(S, P);
    // think_and_output 0x1ad220
    sh.prevState = this.state;
    this.decide(S, P);
    sh.stuck = this.state === sh.prevState ? sh.stuck + 1 : 0; // counted before the handler runs [V]
    if (this.flags & ACTIVE) this.run(this.state, S, P);
    this.seqStep();
    const pad = this.pad;
    if (sh.stuck > 179) this.ready();
    if (sh.revT) sh.revT--;
    return pad;
  }

  // opponent move memory 0x1adaa0 / 0x1adbe8 / 0x1adea0 (4.6)
  record(S, P) {
    const learn = (hist, known, id) => {
      hist.pop(); hist.unshift(id);
      for (const v of new Set(hist)) {
        if (!v || hist.filter((x) => x === v).length < 2 || known.includes(v)) continue;
        known.pop(); known.unshift(v);
      }
    };
    if (P.contact && P.id >= 0) learn(this.hist, this.known, P.id);
    if ((P.b20 & 0x100000) && (S.b20 & 0x200000) && P.throwFrame === 1 && P.id >= 0) learn(this.thrHist, this.thrKnown, P.id);
  }

  // level 0x1ac520, flags 0x1ac8a0, cooldowns 0x1ac780, effective values 0x1ac4a0
  sense(S, P) {
    const d = this.data, sh = this.shared, F = this.F;
    // level
    let level = d.level_table[this.skill][Math.min(this.stage, 15)];
    // idle counter: the opponent's *physical* pad (0x8433ac) is 0; a CPU opponent's port is idle [V]
    const oppPhys = P.F.cpu ? 0 : (P.F.pad || 0);
    sh.idle = oppPhys === 0 || (oppPhys & 0x2000) ? sh.idle + 1 : 0;
    if (sh.idle > 599) level = 30;
    level = Math.min(30, Math.max(0, level));
    this.level = level;
    const PR = d.level_params[level];
    this.base = PR;
    // situation flags 0x1ac8a0
    const old = this.flags;
    this.prevFlags = old;
    let f = old & 0x60010200;
    // flags 1 / 2 (F+0x18 & 8 / & 0x80) and 0x100000 (opp+0x18 & 8) are not modelled by the engine [G]
    if (S.b20 & 0xc00) f |= SELF_LYING;
    if (S.b20 & 0x40000) f |= SELF_40000;
    if (S.b20 & 0x20) f |= SELF_20;
    if (S.b20 & 0x4000) f |= SELF_4000;
    if (!(S.b20 & 1)) f |= SELF_FREE;
    if (S.b20 & 0x1000000) f |= SELF_STAGGERED;
    if (F.state === 'landed') f |= UKEMI_WINDOW; // F+0x118 & 0x25: falling, touching down, inside the window [G]
    S.throwable = throwable(S, P, this.hitstop, this.dist, this.eng.rules.THROW_R ?? 1.05);
    if (S.throwable & 0x107) {
      if (!(P.hflags & 0x4040)) f |= PUNISH_OK;
      if ((P.hflags & 0x4000) && P.hitEnd < P.frame && this.hitstop < 8 && S.adv <= -8 && !(P.hflags & 0x40)) f |= PUNISH_OK;
    }
    if (this.prevOppId !== null && P.id !== this.prevOppId) f = (f & ~0x200) | OPP_NEW_MOTION;
    this.prevOppId = P.id;
    if (P.hflags & 0x4000) f |= (P.b20 & 0xc000) || P.frame > P.hitEnd + 1 ? OPP_RECOVERING : OPP_ATTACK_ACTIVE;
    if (P.st24 & 0x100) f |= OPP_VULNERABLE;
    if (P.b20 & 0x100000) { f |= OPP_THROWING; if (P.throwFrame < 11 && (S.b20 & 0x200000)) f |= BEING_THROWN; }
    if (P.b20 & 0xc00) f |= OPP_LYING;
    if (P.b20 & 0x20) f |= OPP_20;
    if (P.back) f |= OPP_BACK_TURNED;
    if (S.back) f |= SELF_BACK_TURNED;
    if (P.b20 & 0x8000) f |= OPP_8000;
    if ((P.st28 & 0x40000000) && !(P.hflags & 0x104000) && (P.frame <= P.hitStart - 2 || P.frame <= P.hitEnd - 2)) f |= OPP_THROW_STARTUP;
    if ((S.b20 & 1) && S.frame < S.rec - 5) f |= SELF_BUSY;
    // cooldowns 0x1ac780: the guard re-roll timer re-arms OPP_NEW_MOTION while it is 0 [V]
    if (this.grdCool === 0) f |= OPP_NEW_MOTION; else this.grdCool--;
    f = u32(f);
    this.flags = f;
    // effective values 0x1ac4a0
    const e = { atk: PR.p_attack, thr: PR.p_throw, grd: PR.p_guard, eva: PR.p_evade, rev: PR.p_reversal, evc: PR.evade_counter, stg: PR.p_stagger_escape, uke: PR.p_ukemi };
    this.eff = e;
    if (this.stage > 1) { // 0x1acf38
      sh.phaseTick++;
      if ((f & 0x200004) || sh.phaseTick % 180 === 0) this.phase = this.randInt() % 3;
      if (this.phase === 0) { e.atk = d.aggressive_p_attack[this.skill]; this.atkCool = 0; }
    }
    if (!(f & SELF_BUSY) && !(this.seqf & PLAYING)) this.seqf = u32(this.seqf | IDLE);
    let atk = e.atk, thr = e.thr;
    if (f & OPP_VULNERABLE) { atk += 0x30; thr += 0x30; }
    if (f & OPP_RECOVERING) atk += 0x20;
    if (f & 0x800090) atk += 0x10;
    if (sh.downLock) atk = 0xff;
    const losing = S.hp < P.hp && P.hp > 100;
    if (losing) { atk += 0x20; thr += 0x20; }
    e.atk = Math.min(255, atk); e.thr = Math.min(255, thr);
    if (f & OPP_VULNERABLE) { this.thrCool = 0; this.atkCool = 0; }
    let grd = (e.grd + (F.juggle ?? F.combo ?? 0) * level * 8) & 0xffff; // F+0x25c combo hits taken
    if (losing) grd = (grd + 0x20) & 0xffff;
    e.grd = Math.min(255, grd);
  }

  // priority chain 0x1ad648 (4.3); H functions take and return the local flags word
  decide(S, P) {
    let u = this.flags;
    if (this.abort(P)) return;
    const R = () => u & READY;
    if (!(u & SELF_BUSY)) {
      for (const h of [11, 5, 1, 10, 8]) { if (R()) u = this.H(h, u, S, P); }
      if (this.stage >= 2) { if (R()) u = this.H(13, u, S, P); }
      else if (this.eng.match.time > 1500 && R()) u = this.H(15, u, S, P);
      for (const h of [6, 12, 4, 3, 9, 2, 14]) { if (R()) u = this.H(h, u, S, P); }
    } else {
      for (const h of [11, 10]) { if (R()) u = this.H(h, u, S, P); }
      if (this.stage < 2) { if (R()) u = this.H(8, u, S, P); }
      else if (R()) { u = this.H(13, u, S, P); if (R()) u = this.H(8, u, S, P); }
      u = this.H(12, u, S, P); // runs even when not READY [V]
      if (R()) u = this.H(4, u, S, P);
      if (R()) u = this.H(7, u, S, P);
    }
    this.flags = u32(u);
  }
  // 0x1b0f78: the opponent's attack touched (hit / guard) within 2.1 m, or a throw is landing on us
  abort(P) {
    const reset = () => { this.grdCool = this.atkCool = this.thrCool = 0; this.ready(); this.seqClear(); };
    if (P.contact) { if (this.dist <= 2.1) { reset(); return true; } return false; }
    if (this.flags & BEING_THROWN) reset();
    return false;
  }
  H(n, u, S, P) {
    const e = this.eff, d = this.dist, r = () => this.rand8();
    switch (n) {
      case 1: if (!(u & 0x4080) && d > 2.6) u = this.enter(u, 1); break;
      case 2: // 0x1aeb40
        if (this.atkCool !== 0) { this.atkCool--; break; }
        if (!(P.b20 & 0x40800) && d <= 2.6 && !(S.b20 & 0x40000)) {
          if (r() < e.atk) { if (!(P.b20 & 0xc0) || P.hitEnd < P.frame || !(P.hflags & 0x4000)) u = this.enter(u, 2); }
          else this.atkCool = this.base.atk_cooldown >> 2;
        }
        break;
      case 3: // 0x1ae9e0
        if (this.thrCool !== 0) { this.thrCool--; break; }
        if (!(u & SELF_BACK_TURNED) && !(u & OPP_18_8) && this.hitstop === 0 && !(S.b20 & 0x40000) && !(P.b20 & 0x40800)
          && !(P.hflags & 0x40800) && ((u & PUNISH_OK) || !(this.frame & 1)) && !(u & OPP_LYING) && d <= 1.5) {
          if (r() > e.thr) this.thrCool = this.base.throw_cooldown >> 2;
          else { this.thrCool = this.base.throw_cooldown; u = this.enter(u, 3); }
        }
        break;
      case 4: // 0x1ae860
        if ((u & OPP_NEW_MOTION) && (u & OPP_ATTACK_ACTIVE) && !(u & 0x84000) && d <= 3.0) {
          if (r() < e.grd) u = this.enter(u, 4);
          else { u = u32(u & ~OPP_NEW_MOTION); this.flags = u; this.grdCool = this.base.guard_cooldown; }
        }
        break;
      case 5: if (u & SELF_BACK_TURNED) u = this.enter(u, 5); break;
      case 6: // 0x1ae6a0: the s8 evade counter is reloaded every frame (48..240), so this never fires in arcade play
        if ((u & OPP_NEW_MOTION) && !(u & 0x4000) && d <= 2.6) {
          e.evc = (e.evc - 1) & 0xff;
          if (e.evc !== 0xff) break;
          if (this.flags & OPP_ATTACK_ACTIVE) { if (r() < e.eva) { e.evc = this.base.evade_counter; u = this.enter(u, 6); } }
          else if (this.walls().some((w) => w <= 2.0) && (P.b20 & 0x40c00) && r() < e.eva) u = this.enter(u, 6);
        }
        break;
      case 7: if ((u & SELF_STAGGERED) && r() < e.stg) u = this.enter(u, 7); break;
      case 8: if ((S.b20 & 0x800) && !(u & SELF_40000)) u = this.enter(u, 8); break;
      case 9: if (P.b20 & 0x1000000) u = this.enter(u, 9); break;
      case 10: { // 0x1ae3a0
        const c = this.F.charId;
        if ((u & 0x4d) || ![0, 5, 7, 9, 10, 12].includes(c) || !(u & OPP_ATTACK_ACTIVE) || (P.rev & 0x180)) break;
        const sh = this.shared;
        if (c === 0) { // Akira: the threshold follows the level, the roll is kept for 30 frames
          const B = this.data.reversal_base[this.skill];
          e.rev = Math.trunc(B * 0.8 * this.level * 0.0333 + B * 0.2) & 0xff;
          if (sh.revT === 0) { sh.revRoll = r(); sh.revT = 30; }
        } else sh.revRoll = r();
        if (e.rev <= sh.revRoll || d >= 1.7 || P.frame >= P.hitStart || P.hitStart - P.frame > 11) break;
        if (P.frame !== 1) u = this.enter(u, 10);
        break;
      }
      case 11: if ((u & UKEMI_WINDOW) && r() < e.uke) u = this.enter(u, 11); break;
      case 12: // 0x1ae238
        if (u & BEING_THROWN) {
          if (this.stage >= 3 && this.thrKnown.includes(P.id)) u = this.enter(u, 12);
          else if (r() < e.rev) u = this.enter(u, 12);
        } else if ((u & OPP_THROW_STARTUP) && this.stage > 3) u = this.enter(u, 12);
        break;
      case 13: // 0x1ae088
        if (this.known.includes(P.id)) {
          const a = this.data.aggressive_p_attack[this.skill];
          this.phase = 4; e.atk = a; e.eva = a >> 1; e.grd = a; this.grdCool = 0;
          u = this.enter(u, 13);
        }
        break;
      case 14: { // 0x1aeca8: turn back toward the opponent
        if ((u & 0x2000080) || (S.b20 & 0x40000)) break;
        const a = S.dAng;
        if (((a + 0x1553) & 0xffff) > 0x2aa6 && a < 0x6aa4 && a > -0x6aa4) u = this.enter(u, 14);
        break;
      }
      case 15: // 0x1ae1a8
        if (P.level === 8 || P.level === 9) break;
        if ((P.attr & 4) && (P.st24 & 0x8000)) this.ready();
        else if (u & OPP_ATTACK_ACTIVE) u = this.enter(u, 15);
        break;
    }
    return u;
  }

  // wall / ring-edge distances F+0x154 / 0x158 / 0x15c: rays at facing + 90, 180, 270 deg (0x11ca00);
  // with the game's evade convention these are the right side, the back and the left side [G side]
  walls() {
    const F = this.F;
    if (!F.edgeDist) return [99, 99, 99];
    return [F.edgeDist(3), F.edgeDist(1), F.edgeDist(2)];
  }

  // state handlers, table 0x3995e0 (4.4, 4.5)
  run(st, S, P) {
    const f = this.flags, d = this.dist, fr = this.frame, sh = this.shared;
    switch (st) {
      case 0: this.ready(); break;
      case 1: // 0x1b0490 approach: dash then walk (Lei-Fei in stance: G)
        if (this.s130 === 0) { this.fixed(this.F.charId === 11 && (S.st24 & 0x400) ? 'guard1' : 'approach'); this.s130 = 1; }
        else if (d <= 2.6 || this.idle) { this.seqClear(); this.ready(); }
        break;
      case 2: this.attack(S, P); break;
      case 3: this.close(S, P); break;
      case 4: this.guard(S, P); break;
      case 5: // 0x1b0388
        if (d < 2.1 && (!(f & OPP_ATTACK_ACTIVE) || P.hitEnd - P.frame > 15) && this.rand8() < this.eff.atk) { this.pick('T4_back_turned'); this.s130 = 1; this.state = 2; }
        else { this.fixed('tap_f'); this.ready(); }
        break;
      case 6: this.evade(S, P); break;
      case 7: this.ready(); if (!(this.seqf & (STARTED | PLAYING))) this.fixed(fr & 1 ? 'tap_f' : 'tap_b'); break;
      case 8: { // 0x1af948 wake-up
        if (!(S.b20 & 0xc00) && !(f & SELF_LYING)) { sh.wake = 0; this.ready(); break; } // +0x5b != 9: not lying [G]
        const W = this.data.lists.wakeup;
        if (S.stun < 1) {
          if (this.idle && sh.wake === 1) { sh.wakeIdx = d < 2.1 ? this.rand8() & 7 : fr % 4; sh.wake = 2; this.seqStart(W[sh.wakeIdx]); }
        } else if (sh.wake === 0 && (S.b20 & 0x1000)) { sh.wakeIdx = this.rand8() & 3; this.seqStart(W[sh.wakeIdx]); sh.wake = 1; }
        else if (this.idle) this.fixed('wake_tap');
        break;
      }
      case 9: // 0x1af8b0
        if (this.s130 !== 0) { if (this.idle) { this.seqClear(); this.ready(); } break; }
        if (d > 1.8) { this.fixed('dash_in'); break; }
        this.s130 = 1; this.pick('T6_vs_stagger');
        break;
      case 10: this.ready(); if (this.idle) this.reversal(S, P); break;
      case 11: if (f & UKEMI_WINDOW) this.seqStart(this.data.lists.ukemi[fr % 3]); else { this.ready(); this.seqClear(); } break;
      case 12: // 0x1af350
        if (this.idle) {
          if (!(f & OPP_THROW_STARTUP)) { this.seqStart(this.data.lists.throw_escape[fr % 12]); if (P.frame > 10) { this.ready(); this.seqClear(); } }
          else { this.ready(); if ([1, 7, 9, 12].includes(P.F.charId)) this.fixed('dP2'); }
        }
        break;
      case 13: this.anticipate(S, P); break;
      case 14: this.fixed('guard1'); this.ready(); break;
      case 15: // 0x1b1338
        this.seqClear(); this.ready();
        if (d <= 1.8 && (P.hflags & 0x4000) && P.frame < P.hitStart && !(this.flags & SELF_BUSY) && this.idle && P.hitStart - 4 < P.frame) this.fixed('kick1');
        break;
    }
  }

  // 0x1b0568 state 2
  attack(S, P) {
    const f = this.flags, d = this.dist, sh = this.shared;
    if (this.s130 !== 0) { if (this.idle && !(f & SELF_BUSY)) { sh.downLock = 0; this.seqClear(); this.ready(); } return; }
    if (f & SELF_BUSY) return;
    const [lo, hi] = this.data.down_attack_window[this.char] || [1.2, 2.2];
    if (!this.idle) return;
    let T;
    if ((f & (OPP_8000 | OPP_ATTACK_ACTIVE)) === OPP_ATTACK_ACTIVE) {
      if (!(f & OPP_VULNERABLE) || d > 1.8) { this.evade(S, P); return; }
      T = 'T1_quick';
    } else T = 'T0_attack';
    if (P.crouch && (f & OPP_ATTACK_ACTIVE)) T = 'T8_vs_crouch'; else if (S.crouch) T = 'T9_from_crouch';
    if (f & OPP_RECOVERING) {
      const left = s16(s16(P.rec - P.frame) - S.stun);
      if (left < 6) T = (!(this.frame & 1) || d > 1.5) ? 'T1_quick' : !P.crouch ? 'T2_throw' : 'T0_attack';
      else if (P.crouch && (f & OPP_ATTACK_ACTIVE)) T = 'T8_vs_crouch';
      else if (S.crouch) T = 'T9_from_crouch';
      else T = 'T0_attack';
    } else if ((f & OPP_BACK_TURNED) && this.rand8() < 0x20) T = 'T7_vs_back';
    this.pick(T); this.atkCool = this.base.atk_cooldown;
    const hip = this.hipHeight(P.F);
    if ((f & OPP_LYING) && !(P.b20 & 0x1000) && lo <= hip + 0.15 && hip + 0.15 <= hi) { this.atkCool = 0; sh.downLock = 1; this.pick('T5_down_attack'); }
    if (this.stage === 0 && sh.idle < 600) this.pick('T0_attack', d < 1.8 ? 5 : 8);
    if (hip > hi) this.seqClear();
    this.s130++;
  }
  // opp+0x88: the opponent's hip (root) height, compared with DOWN[char] + stage reference height
  // *(*(0x450ea8)+0x54), whose runtime value is unknown. Here: hip height above the floor + 1.0 for
  // the "too high, drop the move" test (standing hips 0.9..1.1 stay under hi = 2.2) and + 1.15 for the
  // window test so a lying body (hip 0.14..0.2 m in the engine) is inside lo = 1.2..1.3 [G offsets].
  hipHeight(F) {
    const p = F.world && F.world('k_kosi', this._v || (this._v = F.pos.clone()));
    return (p ? p.y - F.pos.y : 1.0) + 1.0;
  }

  // 0x1b0b48 state 3
  close(S, P) {
    const f = this.flags;
    if (this.s130 !== 0) {
      if (!(f & OPP_BACK_TURNED) || (P.F.dist ?? this.dist) > 1.5) { if (!(this.seqf & PLAYING)) { this.seqClear(); this.ready(); } return; }
      this.seqClear(); this.ready(); this.pick('T7_vs_back');
      return;
    }
    if (!(P.b20 & 0xc000)) {
      if (P.frame < P.rec - 10) return; // wait for the opening
      if (!(P.hitEnd < P.frame) && (P.hflags & 0x4000)) return;
    }
    let T;
    if (!P.back) {
      if (!P.crouch) T = 'T2_throw';
      else T = S.adv < -9 || (this.hitstop < 13 && !(f & OPP_ATTACK_ACTIVE)) ? 'T3_vs_crouch_fast' : 'T8_vs_crouch';
    } else T = P.crouch ? 'T7_vs_back' : 'T2_throw';
    this.pick(T);
    this.thrCool = this.base.throw_cooldown; this.s130++;
  }

  // 0x1b0db0 state 4
  guard(S, P) {
    const f = this.flags;
    if ((f & OPP_THROW_STARTUP) || !(f & OPP_ATTACK_ACTIVE) || !(f & OPP_NEW_MOTION)) { this.ready(); return; }
    if ((P.attr & 4) && (P.st24 & 0x8000)) { // the attack is over: punish
      this.ready();
      if (this.dist > 1.5) this.attack(S, P); else this.close(S, P);
      return;
    }
    if (P.hitEnd < P.frame) this.ready(); // stay guarded this frame
    this.seqClear();
    const L = P.level;
    if (L === 1) this.fixed(this.stage > 3 || this.frame % 10 === 0 ? 'crouch_guard7' : 'guard7');
    else if (L === 3 || L === 5 || L === 6 || L === 12) this.fixed('crouch_guard7');
    else this.fixed('guard7');
  }

  // 0x1b0098
  evadePick(S, P) {
    if (S.hflags & 0x200) { this.flags = u32(this.flags | OPP_NEW_MOTION); this.enter(this.flags, 4); this.guard(S, P); return; }
    const af = P.aflags, fr = this.frame;
    if (!(af & 0x300)) {
      if (this.rand8() % 11 > 5) this.fixed(fr & 1 ? 'evade_up_PKG' : 'evade_down_PKG');
      else this.fixed(fr & 1 ? 'evade_up' : 'evade_down');
      return;
    }
    const s = 0; // opp+0x31a & 0x10 (open/closed stance side, toggled by timeline type 6): not modelled [G]
    const leftOrEq = S.x <= P.x;
    const up = (af & 0x100) ? (leftOrEq ? !!s : !s) : (leftOrEq ? !s : !!s);
    if (up) this.fixed(fr & 1 ? 'evade_up_PKG' : 'evade_up');
    else this.fixed(fr & 1 ? 'evade_down_PKG' : 'evade_down');
  }

  // 0x1afb68 state 6 (also the tail of state 2 when the opponent attacks)
  evade(S, P) {
    const fr = this.frame;
    if (this.flags & OPP_ATTACK_ACTIVE) {
      if (this.F.state === 'guard') { this.ready(); this.seqClear(); return; } // self+0x58 == stand guard request
      if (!this.idle) return;
      if (!((P.st28 & 0x40) || (P.attr & 8))) {
        if (P.hitStart - 10 <= P.frame && !(S.b20 & 0x4000000)) { this.ready(); if (this.rand8() < 0x40) this.evadePick(S, P); return; }
        if (fr & 1) { this.ready(); return; }
      }
      this.flags = u32(this.flags | OPP_NEW_MOTION); this.enter(this.flags, 4); this.guard(S, P);
      return;
    }
    if (P.b20 & 0x40) return;
    this.ready();
    // wall escape (4.5): a right, b back, c left; L = self on the game's left
    const [a, b, c] = this.walls();
    const na = a <= 2.0, nb = b <= 2.0, nc = c <= 2.0, L = S.x < P.x, oppLeftOrEq = P.x <= S.x;
    if (!na && !nb && !nc) { if (fr % 5 === 2) this.fixed('backdash'); else this.fixed(oppLeftOrEq ? 'evade_up' : 'evade_down'); }
    else if (na && !nc) this.fixed(oppLeftOrEq ? 'evade_down' : 'evade_up'); // a only, a and b
    else if (!na && nb && !nc) { const up = L ? c >= a : c < a; this.fixed(up ? 'evade_up' : 'evade_down'); } // b only
    else if (!na && nc) this.fixed(L ? 'evade_down' : 'evade_up'); // c only, b and c
    else { const k = fr % 4; if (k === 0) this.fixed('evade_up'); else if (k === 2) this.fixed('dash_in'); else if (k === 3) this.fixed('ufKG'); } // a and c, all
  }

  // 0x1af4a8 state 10 (f = opp+0x328)
  reversal(S, P) {
    const c = this.F.charId, fv = P.rev, fr = this.frame;
    if (c === 0 || c === 10) {
      if (fv & 0x50005) {
        if ((fv & 0x50000) && P.hitStart - P.frame >= 12 && (fr & 1) && P.frame !== 1) this.fixed(c === 0 ? 'rev_bPKG_fP' : 'rev_bPKG');
        else this.fixed('rev_bPK');
      } else if (fv & 0x12) { if (!(fv & 2)) this.fixed('rev_dPK'); else if (c === 0) this.fixed('rev_bPKG_fP'); }
      else if (fv & 0x680268) this.fixed('rev_dbPK');
    } else if (c === 5) {
      if (fv & 0x50005) this.fixed(fr & 1 ? 'rev_fPK' : 'rev_bPK'); else if (fv & 0x680068) this.fixed(fr & 1 ? 'rev_dfPK' : 'rev_dbPK');
    } else if (c === 12) {
      if (fv & 0x50005) this.fixed('rev_bPK'); else if (fv & 0x680068) this.fixed('rev_dbPK');
    } else if (c === 9) {
      if (fv & 0x40004) this.fixed(S.crouch ? 'crouch_guard7' : 'rev_bPK'); else if (fv & 0x80008) this.fixed('rev_dbPK');
    } else if (fv & 0x10001) this.fixed('rev_bPK');
  }

  // 0x1aede0 state 13: the opponent started a move it has landed on us before
  anticipate(S, P) {
    const adv = P.frame === 1 ? 0 : s16(P.hitStart - P.frame);
    this.ready();
    const f = this.flags;
    const bits = (P.st28 & 0x40) || (P.attr & 8);
    if (((f & OPP_VULNERABLE) && this.dist <= 1.8) || adv > 17 || (P.b20 & 0xc0) || S.adv <= -10) {
      // s130 is 0 after ready(), so only the first-frame branch is reachable
      if ((f & SELF_BUSY) || !this.idle) return;
      if (!(P.b20 & 0xc0) || P.hitEnd < P.frame) {
        const air = P.b20 & 0x40, act = f & OPP_ATTACK_ACTIVE;
        if (P.crouch && !act && !air) this.pick('T3_vs_crouch_fast');
        else this.pick(this.hitstop < 13 && !act && !air ? 'T9_from_crouch' : 'T1_quick');
      } else if (!(this.frame & 1)) this.evadePick(S, P);
      else this.fixed('guard10');
      this.s130++;
      return;
    }
    if ((f & SELF_BUSY) || !this.idle || P.hitEnd < P.frame) return;
    this.s130 = 1;
    switch (this.rand8() % 13) {
      case 0: case 1:
        if (S.b20 & 0x4000000) { this.fixed('dP2'); return; }
        if (!bits) { this.evadePick(S, P); return; }
        break;
      case 5: case 6: case 7:
        if (P.level === 1 || P.level === 7 || P.hitStart - P.frame > 13) { this.fixed('dP2'); return; }
        break;
      case 8: if (!bits) { this.fixed('evade_down_PKG'); return; } break;
      case 9: if (!bits) { this.fixed('evade_up_PKG'); return; } break;
    }
    this.flags = u32(this.flags | OPP_NEW_MOTION); this.enter(this.flags, 4); this.guard(S, P);
  }

  debug() { return { state: this.state, level: this.level, flags: this.flags.toString(16), seq: this.seqKey, pad: this.pad, trace: this.trace.slice(-4) }; }
}

function angleDiff(a, b) { let d = a - b; while (d > Math.PI) d -= 2 * Math.PI; while (d < -Math.PI) d += 2 * Math.PI; return d; }

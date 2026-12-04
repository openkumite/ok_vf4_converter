// Fight rules: how a fighter acts on its pad each frame, and how attacks resolve.
// Sources: docs/fight_rules.md (decompiled hit routine 0x144678 and helpers) and docs/charlogic.md
// (MOTHEAD setup records). [V] = as decoded from the game code, [G] = approximation where the game's
// own rule was not traced (body spheres, ring-out, rise timing).

import * as THREE from 'three';

const PAD = { G: 1, P: 2, K: 4, F: 0x10, B: 0x20, D: 0x40, U: 0x80 };
const v1 = new THREE.Vector3(), v2 = new THREE.Vector3(), v3 = new THREE.Vector3(), v4 = new THREE.Vector3();

// per-bank name prefixes of the character's own stance / intro / win motions
const PREFIX = { AKIRA: 'AKIRA', AOI: 'AOI', AYU: 'BLACK', BOZ: 'BOZ', DURAL: 'DUR', JACKY: 'JACKY', JEFFRY: 'JEF', KAGE: 'KAGE',
  LAU: 'LAU', LION: 'TOU', PAI: 'PAI', SARAH: 'SARAH', SHUN: 'SHN', WOLF: 'WOLF' };
const VOICE = { AKIRA: 'vo_akira', AOI: 'vo_aoi', AYU: 'vo_black', BOZ: 'vo_boze', JACKY: 'vo_jacky', JEFFRY: 'vo_jeffry', KAGE: 'vo_kage',
  LAU: 'vo_lau', LION: 'vo_lion', PAI: 'vo_pai', SARAH: 'vo_sarah', SHUN: 'vo_shun', WOLF: 'vo_wolf' };

// reaction groups in each table (gameplay/reactions.json, 0x145d90) [V]
const G = { guard: 0, crush: 2, sguard: 4, normal: 6, counter: 8, special: 10, down: 12, downCH: 14, lying: 16, air: 17, ko: 18, ko2: 19 };
// guard stun table GT per hit level (0x4e3fa0) [V]
const GT = [[0, 0], [4, 4], [6, 4], [10, 8], [6, 4], [10, 8], [10, 10], [4, 4], [0, 0], [0, 0], [0, 0], [10, 8], [10, 8], [10, 8]];
// knockdown reaction fix-ups (0x4f4e68): VFX_TD_NORMAL by stance / height [V]
const TD_SET = ['VFX_TD_NORMAL', 'VFX_SD_NORMAL', 'VFX_AIR_DOWN_UT', 'VFX_AD_NORMAL_R'];

const pick = (F, names) => names.find((n) => n && F.has(n)) || null;
const ownList = (F, re) => [...F.clips.keys()].filter((n) => re.test(n) && !/_KAO$/.test(n));
const typ4 = (info) => (info && info.setup && info.setup.find((s) => s.type === 4)) || null;

export const Rules = {
  MAX_HP: 201, // energy option table 161..401, default index -> 201 [V table, G default]
  START_GAP: 2.4, // [G] metres between fighters at round start
  BODY_R: 0.30, // [G] push-apart radius per fighter
  HIT_R: 0.26, // [G] limb sphere + body sphere radius (the game uses 26 bone spheres)
  reactions: null, // loaded table data

  // basic motion table roles (gameplay/basic_motions.json) with common fallbacks
  basic(F, i, ...fallback) { return pick(F, [F.basic && F.basic[i], ...fallback]); },
  stanceMotion(F) {
    if (F.crouch) return this.basic(F, 1, `${PREFIX[F.bank]}_SY_KAMAE`, 'VFX_SY_KAMAE') || F.data.idle;
    return this.basic(F, 0) || F.data.idle;
  },
  introMotion(F) { const l = ownList(F, /_TOJYO_[A-Z]$/); return l.length ? l[Math.floor(F.eng.rand() * l.length)] : null; },
  winMotion(F) { const l = ownList(F, /_SYORI_[A-Z]$/); return l.length ? l[Math.floor(F.eng.rand() * l.length)] : null; },
  introVoice(F) { const v = VOICE[F.bank]; return v ? `${v}/000.ogg` : null; },

  // free to act: stance, walking, crouching, guarding
  free(F) { return F.state === 'stand' || F.state === 'crouch' || F.state === 'walk' || F.state === 'guard' || F.state === 'dash'; },

  // one frame of control from the fighter's pad (fighter-relative bits)
  control(eng, F, fighting) {
    // stun timers count down every frame [V: V+0x12]
    if (F.stun > 0 && --F.stun === 0 && (F.state === 'hitstun' || F.state === 'blockstun')) {
      if (F.state === 'blockstun' && (F.pad & PAD.G)) F.state = 'guard'; else eng.stance(F, 4);
    }
    if (F.onDownTick) F.onDownTick();
    if (!fighting) return;
    const pad = F.pad;
    // a move request from the command parser or the CPU (cancel = inside the current move's branch window)
    const req = F.request; F.request = null;
    if (req && req.move) { if (this.free(F) && F.play(req.name, { blend: 3, state: 'move', onEnd: () => this.recover(eng, F) })) { F.crouch = false; return; } }
    else if (req && req.name && (this.free(F) || req.cancel)) { if (this.startMove(eng, F, req.name)) return; }
    if (!this.free(F)) return;
    const g = pad & PAD.G, d = pad & PAD.D, f = pad & PAD.F, b = pad & PAD.B;
    F.guarding = !!g;
    if (d) {
      if (!F.crouch) { F.crouch = true; if (!this.go(F, this.basic(F, g ? 10 : 2, 'VFX_TA_SY'), 'crouch', () => eng.stance(F, 4))) eng.stance(F, 4); }
      else if (g && F.state !== 'guard') { const n = this.basic(F, 7, 'GU_SY_00'); if (n) F.play(n, { loop: true, blend: 3, state: 'guard' }); }
      else if (!g && F.state === 'guard') eng.stance(F, 4);
      return;
    }
    if (F.crouch) { F.crouch = false; if (!this.go(F, this.basic(F, 3, 'VFX_SY_TA'), 'stand', () => eng.stance(F, 4))) eng.stance(F, 4); return; }
    if (g) { if (F.state !== 'guard') { const n = this.basic(F, 4, 'GU_TA_00'); if (!n || !F.play(n, { loop: true, blend: 3, state: 'guard' })) F.state = 'guard'; } return; }
    if (F.state === 'guard') { eng.stance(F, 4); return; }
    if (f || b) {
      const n = f ? this.basic(F, 14, 'VFX_TA_WALKF') : this.basic(F, 19, 'VFX_TA_WALKB');
      if (n && F.motionName !== n) F.play(n, { loop: true, blend: 6, state: 'walk' });
      return;
    }
    if (F.state === 'walk') eng.stance(F, 6);
  },
  // dashes and side steps (request class 2) [G motion choice]
  movement(eng, F, kind) {
    const P = PREFIX[F.bank], short = { AKIRA: 'AKI', JACKY: 'JAC', SARAH: 'SAR', SHUN: 'SHUN', LION: 'LIO', BOZ: 'BOZ', AYU: 'BL' }[F.bank] || P;
    const names = {
      dashF: [`${P}_TA_DASHF`, 'VFX_TA_DASHF'], dashB: [`${P}_TA_DASHB`, 'VFX_TA_DASHB'],
      stepL: [`${short}_YOKEDA_L`, 'YOKEDA_L', 'VFX_TA_YOKEL_TEST'], stepR: [`${short}_YOKEDA_R`, 'YOKEDA_R', 'VFX_TA_YOKER_TEST'],
    }[kind];
    const n = names && pick(F, names);
    if (!n) return false;
    F.crouch = false;
    return F.play(n, { blend: 3, state: 'move', onEnd: () => this.recover(eng, F) });
  },
  go(F, name, state, onEnd) { if (!name) return false; return F.play(name, { blend: 3, state, onEnd }); },

  // start a move by motion name; false if the fighter lacks it
  // facing (0x18e558 / 0x18e920): turn toward the opponent at a rate set by the state, deg/frame:
  // idle 12, guard 24, moving 8, attack recovery 2, none while an attack is active or in a reaction [V]
  turn(eng, F) {
    const O = F.opp;
    const dx = O.pos.x - F.pos.x, dz = O.pos.z - F.pos.z;
    if (Math.hypot(dx, dz) > 0.2) F.target = Math.atan2(-dx, -dz);
    if (F.target == null) return;
    const wrap = (a) => { while (a > Math.PI) a -= 2 * Math.PI; while (a < -Math.PI) a += 2 * Math.PI; return a; };
    let diff = wrap(F.target - F.yaw);
    F.backTurned = Math.abs(diff) > 0x4800 / 0x10000 * 2 * Math.PI;
    const st = F.state, m = F.mot, fd = (m && m.fd) || {};
    let rate = 0;
    if (F.air || ['hitstun', 'falling', 'landed', 'down', 'thrown', 'ko', 'win', 'intro'].includes(st)) rate = 0;
    else if (st === 'guard' || st === 'blockstun') rate = 24;
    else if (st === 'attack' || st === 'throw') rate = m && m.f >= (fd.recovery_end ?? m.len) ? 2 : 0;
    else if (st === 'move' || st === 'rising') rate = 8;
    else rate = 12;
    if (!rate || Math.abs(diff) <= 0x5b / 0x10000 * 2 * Math.PI) return;
    if (Math.abs(diff) > 0x4800 / 0x10000 * 2 * Math.PI) diff = wrap(diff - Math.PI); // stay back-turned [V]
    const stepR = rate * Math.PI / 180;
    F.yaw += Math.max(-stepR, Math.min(stepR, diff));
  },

  // knockback velocity 0x147278: E from damage and the attack's class, speed from the victim's weight [V]
  knock(eng, A, V, dmg, elev, eMul = 1) {
    const P = eng.phys;
    const atk = A.mot.info.attack;
    const cls = P ? P.knockback_classes.entries[(atk.u8_3 | 0) === 1 ? 0 : (atk.u8_3 | 0)] || P.knockback_classes.entries[0] : null;
    let E = Math.sqrt(Math.max(0, dmg) / 30) * 30 * 0.0025 * (cls ? cls.energy_mult : 0.7333) * eMul;
    const w = (P && P.characters.entries[V.charId] ? P.characters.entries[V.charId].weight_kg : 70);
    const speed = Math.sqrt(E / (w * 0.17 + 20));
    const ang = (atk.angle || 0) / 65536 * 2 * Math.PI * (A.mirror ? -1 : 1);
    const dir = A.forward(v2).applyAxisAngle(THREE.Object3D.DEFAULT_UP, ang);
    const h = speed * Math.cos(elev), vy = speed * Math.sin(elev);
    return { v: new THREE.Vector3(dir.x * h, vy, dir.z * h), cls, E };
  },

  startMove(eng, F, name) {
    const info = F.info(name);
    const fd = (info && info.frame_data) || {};
    const lvl = info && info.attack ? info.attack.hit_level : -1;
    const st = info && (info.attack || info.throwRec) ? (lvl >= 8 && lvl <= 10 ? 'throw' : 'attack') : 'move';
    if (!F.play(name, { blend: 2, state: st, onEnd: () => this.recover(eng, F) })) return false;
    if (!/_SY_|SYAGAMI|_SY$/.test(name) || /_SY_TA/.test(name)) F.crouch = false;
    F.mot.recEnd = fd.recovery_end ?? F.mot.len;
    F.throwHit = false;
    return true;
  },
  recover(eng, F) { if (F.state === 'attack' || F.state === 'throw' || F.state === 'move') eng.stance(F, 6); },

  // ------------------------------------------------------------------ per-frame resolution
  // order as 0x11993c: spheres, swept contacts, body push and leash, walls, ring-out, then hits from
  // the contacts found before any push (docs/collision.md section 1) [V]
  resolve(eng, m) {
    const [A, B] = m.f;
    const col = m.col;
    for (const F of m.f) { F.syncPose(); if (col) col.build(F, m.floorY); }
    if (!col) return;
    const { n, D } = col.sweep(A, B);
    const hitA = this.contact(A, B) && col.hits(A), hitB = this.contact(B, A) && col.hits(B);
    const dist = Math.hypot(A.pos.x - B.pos.x, A.pos.z - B.pos.z);
    col.push(A, B, n, D, dist);
    col.leash(A, B);
    for (const F of m.f) col.walls(eng, F);
    if (m.phase === 'fight') {
      for (const F of m.f) if (col.ringout(eng, F)) { eng.endRound({ winner: F.opp.side, ringout: true }); return; }
      // both attacks are tested before either applies; the bigger damage goes first (0x1442c8) [V]
      const order = [0, 1].filter((i) => (i ? hitB : hitA)).sort((i, j) => (m.f[j].mot.info.attack.damage || 0) - (m.f[i].mot.info.attack.damage || 0));
      for (const i of order) { const F = m.f[i]; if (F.state === 'attack' || F.state === 'throw') this.applyHit(eng, F, F.opp); }
    }
    for (const F of m.f) if (F.knock > 0) F.knock--;
  },

  // registration filter 0x143f90: live attack and the victim's state [V]
  contact(A, D) {
    const mot = A.mot;
    if (!mot || A.hitDone || (A.state !== 'attack' && A.state !== 'throw')) return false;
    const atk = mot.info && mot.info.attack;
    if (!atk) return false;
    const fd = mot.fd || {};
    const hs = fd.hit_start ?? 1, he = fd.hit_end ?? hs + 1;
    if (mot.f < hs || mot.f >= he) return false; // start inclusive, end exclusive [V]
    const lvl = atk.hit_level;
    if (D.state === 'down' || D.state === 'rising' || D.state === 'landed') { if (lvl !== 11 && lvl !== 13) return false; }
    else if (lvl === 11 || lvl === 13) return false;
    if (D.state === 'thrown' || D.state === 'ko' || D.out) return false;
    if (lvl >= 8 && lvl <= 10 && (D.crouch || D.state === 'falling' || D.state === 'air')) return false;
    return true;
  },

  // outcome of a hit (0x144678) [V]
  applyHit(eng, A, V) {
    const m = eng.match;
    const info = A.mot.info, atk = info.attack, fd = A.mot.fd || {};
    const lvl = atk.hit_level, fl = parseInt(atk.flags, 16) || 0;
    let dmg = atk.damage || 0;
    A.hitDone = true;
    // high attacks whiff over a crouching fighter [V]
    if ((lvl === 0 || lvl === 1) && V.crouch) { A.hitDone = false; return; }
    A.lastContact = m.frame; // hit record: hit, guard or throw connect on this frame
    if (lvl >= 8 && lvl <= 10) { A.throwHit = true; this.throwConnect(eng, A, V); return; }
    const t4 = typ4(info);
    if (this.guard(eng, A, V, lvl, fl, dmg, t4)) return;
    // counter hit: the victim is in an attack motion; full before its active frames end, minor after [V]
    let counter = 0;
    if (V.state === 'attack' || V.state === 'throw') {
      const vfd = V.mot.fd || {};
      counter = V.mot.f < (vfd.hit_end ?? 1e9) ? 2 : 1;
      dmg += counter === 2 ? Math.floor(dmg / 2) : Math.floor(dmg / 4);
    }
    const airborne = !!V.air || V.state === 'falling' || V.state === 'air';
    const lyingHit = V.state === 'landed' || V.state === 'down';
    if (airborne) dmg = Math.round(dmg * 0.8);
    const ko = V.hp <= dmg;
    const kd = (dmg >= 30 && !(fl & 0x8000)) || (fl & (0x400 | 0x80 | 0x800)) || ((fl & (0x40000000 | 0x1000)) && counter === 2)
      || ((fl & 0x100000) && counter === 1) || airborne || ko;
    const crouch = V.crouch;
    let group;
    if (ko) group = counter ? G.ko2 : G.ko;
    else if (airborne) group = G.air;
    else if (kd) group = (counter === 2 ? G.downCH : G.down) + (crouch ? 1 : 0);
    else if ((fl & 0x800000 && !crouch) || (fl & 0x1000000 && crouch)) group = G.crush + (crouch ? 1 : 0);
    else group = (counter === 2 ? G.counter : G.normal) + (crouch ? 1 : 0);
    let name = this.reactionName(A, V, fl, group, crouch, airborne);
    // juggle scaling from the 4th hit [V 0x191c98]
    V.combo = airborne ? (V.combo || 1) + 1 : 1;
    if (V.combo >= 4) dmg = Math.round(dmg * Math.pow(0.8, V.combo - 3));
    V.hp = Math.max(0, V.hp - dmg);
    V.flash = 10;
    V.crouch = false;
    // hitstun 0x146e40 [V]
    const rem = (A.mot.recEnd ?? fd.recovery_end ?? A.mot.len) - A.mot.f;
    let stun = (t4 && (counter === 2 ? t4.u16_4 : t4.u16_2)) || 0;
    const opt = atk.u16_8 || 0;
    if (!stun || (opt & 2)) {
      stun = Math.floor(dmg * 4 / 5) + 8;
      if (opt & 2) stun = Math.max(stun, (fd.recovery_end ?? 0) - (fd.hit_start ?? 0));
      else { stun = Math.min(stun, rem + 6); if (!(opt & 1)) stun = Math.max(stun, rem - 2); }
    }
    const down = kd || ko;
    if (!name || !V.has(name)) name = pick(V, down ? TD_SET : ['K_UFYARA1', 'VFX_TA_CM_YARARE']);
    V.play(name, { blend: 1, state: down ? 'falling' : 'hitstun', onEnd: () => { if (V.state === 'falling' || V.state === 'ko' || V.state === 'landed') this.down(eng, V, name); } });
    V.stun = down ? 0 : stun;
    // hitstop counter (no freeze: it only gates throws, escapes and the CPU) [V 0x147160]
    m.hs = Math.max(m.hs || 0, Math.min(stun + 3, 34));
    // the reaction starts facing the attacker (+0x2a4) [V]
    if (!airborne) V.yaw = V.facingTo(A) + (V.backTurned ? Math.PI : 0);
    // knockback / launch (0x1454f8, 0x1458b0, docs/physics.md 4.4) [V]
    const raw = atk.damage || 0;
    if (down) {
      const P = eng.phys, cls0 = null;
      V.juggle = (airborne ? (V.juggle || 0) : 0) + 1;
      const ov = P && P.motion_launch_override_type5.entries.find((e) => e.motion === name);
      let elev, eMul = 1, E0 = null;
      const k0 = this.knock(eng, A, V, raw, 0);
      const c = k0.cls;
      if (ov) { elev = ov.angle; E0 = ov.energy; }
      else if (lyingHit) { elev = c ? c.angle_down_hit : 10240; E0 = c ? c.down_hit_energy : 0.075; }
      else if (crouch) { elev = c ? c.angle_crouch : 8960; eMul = c ? c.launch_mult_crouch : 1.5; }
      else if (airborne) { elev = c ? c.angle_airborne : 12288; eMul = c ? c.launch_mult_airborne : 1.3; }
      else if (counter === 2) { elev = c ? c.angle_counter : 10752; eMul = c ? c.launch_mult_counter : 1.9; }
      else { elev = c ? c.angle_normal : 8960; eMul = c ? c.launch_mult_normal : 1.5; }
      if (!ov && V.juggle >= 2) {
        A.recent = A.recent || []; const n = A.recent.filter((x) => x === A.motionName).length;
        elev = Math.max(elev - 0x600 * n, -0x3e00);
      }
      if (V.juggle > 3) elev = Math.max(elev - 0x600 * (V.juggle - 1), elev < -0x3e00 ? 0 : -0x3e00);
      elev = Math.min(elev, 0x3e00);
      let k;
      if (E0 != null) { const w = P && P.characters.entries[V.charId] ? P.characters.entries[V.charId].weight_kg : 70; const sp = Math.sqrt(E0 / (w * 0.17 + 20)); const d2 = A.forward(v2); const a = elev / 65536 * 2 * Math.PI; k = new THREE.Vector3(d2.x * sp * Math.cos(a), sp * Math.sin(a), d2.z * sp * Math.cos(a)); }
      else k = this.knock(eng, A, V, raw, elev / 65536 * 2 * Math.PI, eMul).v;
      const vm = V.mot && V.mot.air && V.mot.air.vmul; if (vm) k.y *= vm;
      if (V.air) { V.vel.copy(k); V.launch = null; } else { V.launch = k; V.vel.set(0, 0, 0); }
      V.launchMin = P && P.characters.entries[V.charId] ? P.characters.entries[V.charId].launch_min_root_height : 1.0;
    } else {
      const k = this.knock(eng, A, V, raw, 0).v;
      V.vel.set(k.x, 0, k.z); V.ex = 2 * k.x; // e.x = 2*vx: the original's extra world-X slide [V]
    }
    A.recent = (A.recent || []).concat(A.motionName).slice(-16);
    V.knock = 20; V.wallHit = false; V.lastDmg = dmg; // knockback in progress: a fence contact becomes a wall hit
    eng.hitFx(A, V, dmg, counter, down);
    m.log.push(`${A.code} ${A.motionName} ${counter === 2 ? 'COUNTER ' : ''}hit ${dmg} -> ${V.code} ${name}${down ? ' (down)' : ''} stun ${V.stun}`);
    if (V.hp <= 0) eng.endRound({ winner: A.side });
  },

  // guard decision 0x1460b0 / 0x146160 / 0x146348 [V]; true when the attack was blocked
  guard(eng, A, V, lvl, fl, dmg, t4) {
    const guarding = (V.state === 'guard' || V.state === 'blockstun' || (this.free(V) && V.guarding)) && !V.backTurned;
    if (!guarding || (fl & 0x10000)) return false;
    const crouch = V.crouch;
    let blocked;
    if (!crouch) blocked = !(lvl === 3 || lvl === 5 || lvl === 12) && !(fl & 0x200000);
    else blocked = lvl === 3 || lvl === 5 || lvl === 12 || lvl === 6 || ((lvl === 2 || lvl === 4) && (fl & 0x20000));
    if (!blocked) return false;
    // guard stun 0x146fc0
    const fd = A.mot.fd || {};
    let stun = (t4 && t4.u16_0) || 0;
    const opt = (A.mot.info.attack.u16_8) || 0;
    if (!stun) {
      if (!(opt & 8)) stun = (dmg >= 15 ? 10 : 6) + Math.floor(dmg * 2 / 3);
      else stun = ((fd.recovery_end ?? 0) - A.mot.f) - (GT[lvl] || [0, 0])[opt & 4 ? 0 : 1];
      stun = Math.min(Math.max(stun, 10), 26);
    }
    if ((lvl === 2 || lvl === 4) && crouch && (fl & 0x20000)) V.hp = Math.max(1, V.hp - Math.floor(dmg / 2));
    const name = this.reactionName(A, V, fl, G.guard + (crouch ? 1 : 0), crouch, false);
    V.play(name && V.has(name) ? name : 'GU_TA_00', { blend: 1, state: 'blockstun' });
    V.stun = stun;
    eng.match.hs = Math.max(eng.match.hs || 0, Math.min(stun + 3, 34));
    const gk = this.knock(eng, A, V, dmg, 0, (fl & 0x20000) ? 0.5 : 1).v;
    V.vel.set(gk.x, 0, gk.z); V.ex = 2 * gk.x;
    eng.guardFx(A, V);
    eng.match.log.push(`${A.code} ${A.motionName} guarded by ${V.code} (stun ${stun})`);
    return true;
  },

  // reaction lookup 0x145d90 [V]
  reactionName(A, V, fl, group, crouch, airborne) {
    const R = this.reactions;
    if (!R) return null;
    const t = R.tables[(fl & 0x7f) > 0x42 ? 0 : (fl & 0x7f)] || R.tables[0];
    let col = (fl & 0x100 ? 1 : 0) + (V.backTurned ? 2 : 0);
    if (A.mirror) col ^= 1;
    if (V.mirror) col ^= 1;
    let id = t.groups[group][col];
    if (id >= 0x10000) id &= 0x1fff;
    let name = R.names[id] || null;
    if (id === 0x208) name = TD_SET[crouch ? 1 : 0];
    if (id === 0xca && airborne) name = TD_SET[2];
    return name;
  },

  // knockdown chain: reaction -> lying -> rise [G timing; rises are chosen by input / CPU in the game]
  down(eng, D, from) {
    if (D.air) { D.downAfterLanding = from || D.motionName; return; } // still falling: lie down on landing
    const faceDown = /UTU|_UT$/.test(from || '');
    const lie = pick(D, faceDown ? ['VFX_DD_NORMALDOWN_R', 'VFX_DD_NORMALDOWN'] : ['VFX_DD_NORMALDOWN', 'VFX_DD_KAMAE']);
    D.state = 'down'; D.combo = 0;
    if (lie) D.play(lie, { blend: 4, state: 'down' });
    if (D.hp <= 0) { D.onDownTick = null; return; }
    D.downT = 34 + Math.floor(eng.rand() * 20);
    D.onDownTick = () => {
      if (D.hp <= 0 || --D.downT > 0) return;
      D.onDownTick = null;
      if (eng.match.phase !== 'fight') return;
      const rise = pick(D, faceDown ? ['VFX_DS_UTUBUSE_RISEF', 'VFX_DS_SONOBA_R'] : ['VFX_DS_AOMUKE_RISEF', 'VFX_DS_SONOBA']);
      D.yaw = D.facingTo(D.opp);
      if (rise) D.play(rise, { blend: 4, state: 'rising', onEnd: () => eng.stance(D, 6) }); else eng.stance(D, 6);
    };
  },

  // throw connected: the type 6 record names the victim motion and damage [V data, G flow]
  throwConnect(eng, A, V) {
    const thr = A.mot.info.throwRec;
    if (!thr) { A.hitDone = false; return; }
    const vid = thr.victim_motion && typeof thr.victim_motion === 'object' ? thr.victim_motion.id : thr.victim_motion;
    const rec = A.data.byId.get(vid) || V.data.byId.get(vid);
    const name = rec && rec.name;
    // the victim plays the thrower's *_YA motion (borrowed from the thrower's set when needed)
    const clip = name && (V.clips.get(name) || A.clips.get(name));
    V.hp = Math.max(0, V.hp - (thr.damage || 0));
    V.crouch = false;
    if (clip) {
      if (!V.clips.has(name)) V.clips.set(name, clip);
      V.pos.copy(A.pos); V.yaw = A.yaw;
      V.play(name, { blend: 1, state: 'thrown', onEnd: () => this.down(eng, V, name) });
    } else {
      const n = pick(V, TD_SET);
      if (n) V.play(n, { blend: 1, state: 'falling', onEnd: () => this.down(eng, V, n) });
    }
    eng.hitFx(A, V, thr.damage || 0, 0, true);
    eng.match.log.push(`${A.code} throw ${A.motionName} -> ${V.code} ${name || '?'} ${thr.damage}`);
    if (V.hp <= 0) eng.endRound({ winner: A.side });
  },

  // MOTHEAD timeline records. [G] sound ids 704.. index the shared fight SE bank (se_fd); sound2 ids
  // index the character's voice bank (low byte = sample)
  timelineEvent(eng, F, ev) {
    // timeline type 7 sets the lying flags (0xc00) where a knocked-down body lands: no more juggles
    if (ev.kind === 'set_flags_c00' && F.state === 'falling') { F.state = 'landed'; return; }
    if (ev.kind === 'sound' || ev.kind === 'sound_rumble') {
      const i = (ev.sound_id ?? -1) - 704;
      if (i >= 0 && i < 61) eng.playSe(`se_fd/${String(i).padStart(3, '0')}.ogg`, 0.8);
    } else if (ev.kind === 'sound2') {
      const v = VOICE[F.bank], n = (ev.id ?? 0) & 0xff;
      if (v && (ev.id ?? 0) < 256 && eng.rand() < 0.7) eng.playSe(`${v}/${String(n).padStart(3, '0')}.ogg`, 0.9);
    }
  },
};

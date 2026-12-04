// Collision as the game does it (docs/collision.md, SLUS_203.23 0x11993c): 26 body spheres per
// fighter on named joints (per-character table, gameplay/collision.json), a swept sphere test per
// frame for hits and body contact, the body push with its frozen direction inside 1.2 m, the 8 m
// leash, wall push and wall-hit reactions, and ring-out from the low body spheres.
// [V] = as decoded, [G] = approximation.

import * as THREE from 'three';

const WALL_SET = [0, 1, 2, 3, 7, 8, 12, 13, 15, 16, 18, 19, 21, 22, 24, 25]; // 0x36db18f
const PROBE_SET = [0, 1, 2, 3, 6, 8, 11, 13, 15, 18, 19, 21, 24, 25]; // 0x32ca94f
const tmp = new THREE.Vector3();

export class Collision {
  constructor(data, stageCode) {
    this.data = data;
    this.limb = data.limbs.map((l) => parseInt(l.mask, 16) || 0);
    const K = data.constants;
    this.k = { base: K['push_k_base 0x3162fc'], lin: K['push_k_lin 0x316300'], quad: K['push_k_quad 0x316304'], pair: K['push_k_per_pair 0x316308'],
      lock: K['dir_lock_distance 0x316314'], leash: K['max_separation 0x3162f8'] };
    const sc = data.stage_collision[stageCode];
    const s = sc && sc.summary;
    // ring floor square, fence planes 0.2 m inside it (walls enabled = fenced stage) [V data]
    this.floor = s ? { x0: s.ring_floor.x[0], x1: s.ring_floor.x[1], z0: s.ring_floor.z[0], z1: s.ring_floor.z[1], y: s.ring_floor.y } : null;
    this.walled = !!(s && s.walls && s.walls.enabled > 0);
    this.wall = s && s.walls ? s.walls.plane_offset_max : null;
    const st = data.stages.find((x) => x.name.startsWith({ ROM: 'ROME', SUI: 'AQUARIUM', GDN: 'GARDEN' }[stageCode] || stageCode));
    const tab = st && data.ringout_motion_tables.find((t) => t.va === st.ringout_table);
    this.roTable = tab ? tab.main.map((x) => x.name) : null;
    this.dir = new THREE.Vector3(0, 0, 1);
  }

  // per-fighter sphere state; defs from the character's table (ids as charlogic.md, Ayu = 14)
  attach(F) {
    const c = this.data.characters[F.charId] || this.data.characters[0];
    F.col = {
      defs: c.spheres.map((s) => ({ node: F.bones[s.node] || F.bones.k_kosi, off: new THREE.Vector3(...s.offset), r: s.radius })),
      cur: Array.from({ length: 26 }, () => new THREE.Vector3()), prev: Array.from({ length: 26 }, () => new THREE.Vector3()),
      r: new Float32Array(26), atk: 0, contact: 0, fresh: true, weight: c.weight,
    };
  }

  // 0x119cd0 / 0x11a210: attack mask, centres (y clamped to the floor) and radii [V]
  build(F, floorY) {
    const C = F.col, m = F.mot, fd = (m && m.fd) || {}, info = m && m.info;
    const atk = info && info.attack;
    const live = atk && (F.state === 'attack' || F.state === 'throw') && m.f < (fd.hit_end ?? m.len);
    C.atk = live ? (this.limb[atk.reaction] || 0) : 0;
    const t4 = info && info.setup && info.setup.find((s) => s.type === 4);
    const amul = t4 && t4.f32_8 ? t4.f32_8 : 1.2;
    const launched = F.state === 'falling' || F.state === 'air';
    const tmpArr = C.prev; C.prev = C.cur; C.cur = tmpArr;
    for (let k = 0; k < 26; k++) {
      const d = C.defs[k];
      const c = C.cur[k].copy(d.off).applyMatrix4(d.node.matrixWorld);
      if (c.y < floorY) c.y = floorY + 0.0001;
      let r = d.r * (launched ? 1.3 : 1);
      if (C.atk & (1 << k) && m.f >= (fd.hit_start ?? 1)) r *= amul;
      if (k === 3 && F.crouch) r *= 1.2;
      C.r[k] = r;
    }
    if (C.fresh) { for (let k = 0; k < 26; k++) C.prev[k].copy(C.cur[k]); C.fresh = false; }
  }

  // 0x11a8f0: swept test of all 26 x 26 pairs; returns closest-approach distance D for the push [V]
  sweep(A, B) {
    const a = A.col, b = B.col;
    a.contact = b.contact = 0;
    let n = 0, D = 0;
    const d0 = new THREE.Vector3(), dv = new THREE.Vector3();
    for (let i = 0; i < 26; i++) for (let j = 0; j < 26; j++) {
      d0.subVectors(a.prev[i], b.prev[j]);
      dv.subVectors(a.cur[i], b.cur[j]).sub(d0);
      const aa = dv.dot(dv);
      if (aa === 0) continue;
      const bb = d0.dot(dv), R = a.r[i] + b.r[j], cc = d0.dot(d0) - R * R;
      if (bb * bb - aa * cc < 0) continue;
      if (cc > 0 && cc + 2 * bb + aa > 0 && (bb >= 0 || aa <= -bb)) continue;
      n++; a.contact |= 1 << i; b.contact |= 1 << j;
      if ((a.atk >> i) & 1 || (b.atk >> j) & 1) continue; // attack spheres never push
      const t = -bb / aa, dd = d0.dot(d0);
      const D2 = t <= 0 ? dd : t >= 1 ? dd + bb : dd + bb * t;
      D = Math.max(D, Math.sqrt(Math.max(0, D2)));
    }
    return { n, D };
  }

  // the live attack touched any of the opponent's spheres (0x143f90) [V]
  hits(A) { return !!(A.col.atk & A.col.contact); }

  // 0x11a020 + 0x11a3f8: body push; direction frozen inside 1.2 m so fighters do not swap sides [V]
  push(A, B, n, D, dist) {
    const flat = (F) => F.state === 'falling' || F.state === 'air' || F.state === 'thrown';
    if (dist > this.k.lock || A.frame === 1 || B.frame === 1) { this.dir.subVectors(A.pos, B.pos).setY(0); if (this.dir.lengthSq() > 1e-8) this.dir.normalize(); }
    if (D <= 0 || A.state === 'thrown' || B.state === 'thrown') return;
    const lying = (F) => F.state === 'down' || F.state === 'landed' || F.state === 'rising';
    const atk = (F) => F.state === 'attack' || F.state === 'throw';
    let who = 3;
    if (flat(A) || flat(B)) who = flat(A) ? (flat(B) ? 3 : 2) : 1;
    else if (atk(A) || atk(B)) who = atk(A) ? (atk(B) ? 3 : 2) : 1;
    else if (lying(A) || lying(B)) who = !lying(A) ? 1 : !lying(B) ? 2 : 3;
    let k = this.k.base;
    if (dist < 1.0) k += this.k.quad * (1 - dist) ** 2 + this.k.lin * (1 - dist) + this.k.pair * n;
    k = Math.min(1, Math.max(0.05, k));
    const P = this.dir.clone().multiplyScalar(who === 3 ? D * 0.5 : D).multiplyScalar(k);
    if (who & 1) A.pos.add(P);
    if (who & 2) B.pos.sub(P);
  }

  // 0x11ac50: fighters more than 8 m apart are pulled back together [V]
  leash(A, B) {
    const d = tmp.subVectors(B.pos, A.pos).setY(0);
    const len = d.length();
    if (len < this.k.leash) return;
    d.multiplyScalar((this.k.leash - len) / len);
    A.pos.addScaledVector(d, -0.5); B.pos.addScaledVector(d, 0.5);
  }

  // 0x11b5c4: fences push body spheres back inside; a fighter knocked into one plays a wall hit [V/G]
  walls(eng, F) {
    if (!this.walled || this.wall == null) return;
    const C = F.col, W = this.wall;
    let px = 0, pz = 0;
    for (const k of WALL_SET) {
      const c = C.cur[k], r = C.r[k];
      const ox = Math.abs(c.x) + r - W, oz = Math.abs(c.z) + r - W;
      if (ox > 0 && ox > Math.abs(px)) px = -Math.sign(c.x) * ox;
      if (oz > 0 && oz > Math.abs(pz)) pz = -Math.sign(c.z) * oz;
    }
    if (!px && !pz) return;
    F.pos.x += px; F.pos.z += pz;
    for (const c of C.cur) { c.x += px; c.z += pz; }
    if (F.vel) { F.vel.x = 0; F.vel.z = 0; }
    // wall hit while knocked back (F+0x18 & 0x10000): reaction by the side of the body that hits [V tables, G side]
    if (F.knock > 0 && !F.wallHit) {
      F.wallHit = true; F.knock = 0;
      const n = new THREE.Vector3(px, 0, pz).normalize(); // points into the ring
      const fw = F.forward(new THREE.Vector3());
      const right = new THREE.Vector3(-fw.z, 0, fw.x);
      const back = -fw.dot(n), side = right.dot(n);
      const q = back > 0.7 ? 0 : back < -0.7 ? 2 : side > 0 ? 3 : 1;
      const T = this.data.wall_hit_motions;
      const keys = Object.keys(T);
      const standing = F.state === 'hitstun' || F.state === 'blockstun';
      const tab = standing ? T[keys[0]] : T[keys[1]];
      const light = (F.lastDmg || 0) < 21;
      const row = tab['q' + q];
      const name = row && (standing ? row[light ? 0 : 1] : row[0]).name;
      if (name && F.has(name)) {
        const down = !standing;
        F.play(name, { blend: 1, state: down ? 'falling' : 'hitstun', onEnd: () => { if (down) eng.rules.down(eng, F, name); else eng.stance(F, 4); } });
        F.stun = standing ? F.mot.len : 0;
        eng.playSe('se_fd/004.ogg', 0.9);
        eng.match.log.push(`${F.code} wall hit ${name}`);
      }
    }
  }

  // 0x11c3b0: ring-out when a low body sphere is outside the ring floor (open stages) [V/G]
  ringout(eng, F) {
    if (this.walled || !this.floor || F.out) return false;
    const C = F.col, fl = this.floor;
    let hanging = false;
    for (const k of PROBE_SET) {
      const c = C.cur[k];
      if (c.x < fl.x0 || c.x > fl.x1 || c.z < fl.z0 || c.z > fl.z1) { if (c.y <= fl.y + C.r[k] + 0.3) hanging = true; }
    }
    if (!hanging) return false;
    F.out = true;
    const T = this.roTable;
    const down = ['falling', 'landed', 'down', 'rising', 'thrown'].includes(F.state);
    // facing the edge -> front entry, facing away -> back entry [V]
    const out = new THREE.Vector3(F.pos.x, 0, F.pos.z);
    if (Math.abs(out.x) > Math.abs(out.z)) out.set(Math.sign(out.x), 0, 0); else out.set(0, 0, Math.sign(out.z));
    const facing = F.forward(new THREE.Vector3()).dot(out) > 0;
    let name = null;
    if (T) name = down ? T[4] : T[facing ? 0 : 1];
    if (name && F.has(name)) {
      F.yaw = Math.atan2(-out.x, -out.z) + (facing ? 0 : Math.PI);
      F.play(name, { blend: 2, state: 'ko' });
    }
    eng.match.log.push(`${F.code} ring out ${name || ''}`);
    return true;
  }
}

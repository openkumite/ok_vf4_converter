// The game's move-command recognizer: CTRL_<CHAR>.BIN bytecode run every frame for each fighter
// (human or CPU) over a 64-frame input history, as decompiled in docs/ctrl_vm.md (interpreter
// 0x19b168, per-frame pipeline 0x198d80). Its output is a motion request; the fight engine starts
// that motion. List mode (cancel lists) and the timed scripts are not ported yet.

const RING = 64;
// pad bits as the game samples them: G 1, P 2, K 4; directions are side-relative here
// (0x10 = forward, 0x20 = back, 0x40 = down, 0x80 = up) with the selectors FWD = 0x10, BACK = 0x20
const FWD = 0x10, BACK = 0x20, D594 = 0x80, D596 = 0x40;
// hold-counter table 0x390c88 {counter index, acc mask, direction} [V]
const HOLD = [[0, 0, 0], [1, 8, 0], [2, 32, 0], [3, 128, 0], [4, 8192, 0], [5, 512, 0], [6, 2048, 0], [7, 32768, 0],
  [0, 2, 128], [0, 2, 64], [0, 2, 512], [0, 2, 256], [0, 2, 384], [0, 2, 640], [0, 2, 320], [0, 2, 576]];
const f32 = (u) => { const b = new DataView(new ArrayBuffer(4)); b.setUint32(0, u >>> 0, true); return b.getFloat32(0, true); };
const s16 = (v) => (v << 16) >> 16;
const expand = (m) => (m & 0xff) | (m & 0x100 ? FWD : 0) | (m & 0x200 ? BACK : 0) | (m & 0x400 ? D594 : 0) | (m & 0x800 ? D596 : 0);
const bitOf = (i) => (i < 8 ? 1 << i : i === 8 ? FWD : i === 9 ? BACK : i === 10 ? D594 : i === 11 ? D596 : 0);

function newEntry() {
  return { flags: 0, raw: 0, rel: 0, sticky: 0, newp: 0, held: 0, cnt: new Int16Array(9), dir: 0, events: 0, anyDir: 0 };
}

export class CtrlVm {
  // code: gameplay/ctrl_<char>.bin.json; F: fighter (engine object)
  constructor(code, F) {
    this.F = F;
    this.sections = code.sections.map((s) => {
      const at = new Map();
      for (const ins of s.code) at.set(ins.off, ins);
      return { ...s, at };
    });
    this.ring = Array.from({ length: RING }, newEntry);
    this.reset();
  }
  reset() {
    this.head = 0; this.n = 0;
    this.follow = null; this.resumeAt = 0; // C+0x70 / C+0x4c
    this.floor = -1; this.consumed = 0;
    this.prevHeld = 0; this.stored = 0; this.storeAge = 0;
    this.trace = [];
    for (const e of this.ring) Object.assign(e, newEntry());
  }
  get sec() { return this.sections[0]; }
  newest() { return (this.head - 1 + RING) % RING; }

  // ---------------------------------------------------------------- sampling (0x198eb0)
  sample(pad) {
    const prev = this.ring[this.newest()];
    const e = this.ring[this.head];
    const held = pad & 0xff;
    const abs = (held & FWD ? 0x100 : 0) | (held & BACK ? 0x200 : 0) | (held & D594 ? 0x400 : 0) | (held & D596 ? 0x800 : 0);
    e.raw = held;
    e.held = held | abs;
    e.newp = held & ~this.prevHeld;
    e.rel = this.prevHeld & ~held;
    // sticky: last horizontal / vertical kept while neutral
    let st = held;
    if (!(held & 0x30)) st |= prev.sticky & 0x30;
    if (!(held & 0xc0)) st |= prev.sticky & 0xc0;
    e.sticky = st;
    e.dir = e.held & 0x3c0;
    // hold counters: same dir, P, K, G, P+K, P+G, K+G, P+K+G
    const P = held & 2, K = held & 4, Gd = held & 1;
    const combos = [0, P && !K && !Gd, K && !P && !Gd, Gd && !P && !K, P && K && !Gd, P && Gd && !K, K && Gd && !P, P && K && Gd];
    e.anyDir = held & 0xf0 ? prev.anyDir + 1 : 0;
    e.cnt[0] = (held & 0xf0) && (held & 0xf0) === (prev.raw & 0xf0) ? prev.cnt[0] + 1 : (held & 0xf0 ? 1 : 0);
    let ev = 0;
    if (held & 0xf0) ev |= 1; else if (prev.raw & 0xf0) ev |= 2;
    const evb = [0, 4, 0x10, 0x40, 0x1000, 0x100, 0x400, 0x4000];
    for (let i = 1; i < 8; i++) {
      if (combos[i]) { e.cnt[i] = prev.cnt[i] + 1; ev |= evb[i]; }
      else if (prev.cnt[i] > 0 && !combos[i]) { e.cnt[i] = prev.cnt[i]; ev |= evb[i] << 1; if (prev.events & (evb[i] << 1)) e.cnt[i] = 0; }
      else e.cnt[i] = 0;
    }
    e.events = ev;
    // counters and direction keep their value on the release frame [V]
    if (ev & 2) { e.cnt[0] = prev.cnt[0]; e.dir = prev.dir; e.anyDir = prev.anyDir; }
    e.flags = this.F.crouch ? 0x10 : 0;
    this.prevHeld = held;
    this.head = (this.head + 1) % RING; this.n++;
    return e;
  }

  // ---------------------------------------------------------------- per frame (0x1998b0 / 0x199a18)
  // pad: side-relative bits. busy: in a motion that only a follow-up script may cancel.
  // Returns a request {id} or null.
  frame(pad, { busy, locked }) {
    const e = this.sample(pad);
    if (locked) { this.follow = null; this.resumeAt = 0; this.stored = 0; return null; }
    // press combining: a press is withheld one frame and merged with the next frame's presses
    let b = e.newp & 0xf;
    this.span = this.newest();
    if (this.stored) { b |= this.stored; this.stored = 0; this.span = this.storedAt; }
    else if (b && b !== 7 && b !== 0xf) { this.stored = b; this.storedAt = this.newest(); b = 0; }
    let script = this.follow;
    if (!busy && (!script || !this.resumeAt)) { if (!this.resumeAt) { script = null; this.follow = null; } }
    const entry0 = this.sec.entries[0];
    // resume a buffered follow-up when the motion reaches the stored frame
    if (this.follow && this.resumeAt) {
      const fr = this.F.frame + 1;
      if (fr < this.resumeAt && fr < this.fieldVal(0x2e8, 2)) return null;
      const at = this.follow; this.follow = null; const r = this.resumeAt; this.resumeAt = 0;
      return this.run(at, 0, true, r);
    }
    if (busy && !this.follow) return null;
    const scr = this.follow || entry0;
    // G handling (0x19a458): G alone, and P/K pressed while holding G (throws)
    if (b === 1) { const r = this.run(scr, 1); if (r) return r; }
    if ((e.raw & 1) && (b & 6) && !busy) { const r = this.run(scr, (b & 6) | 0x1000000); if (r) return r; }
    // triggers on the newest frame: releases, button presses, direction change (0x19a0d8)
    const ev = e.events & 0xa2aa;
    if (ev) { const r = this.run(scr, e.events | 0x8000000); if (r) return r; }
    if (b) { const r = this.run(scr, b); if (r) return r; }
    if ((e.dir) && ((e.newp | e.rel) & 0xf0)) { const r = this.run(scr, 0); if (r) return r; }
    return null;
  }

  // ---------------------------------------------------------------- one run (0x19b168)
  run(pc, acc, resumed = false) {
    const F = this.F;
    const v = { pc, acc, cur: this.newest(), sp: 0, window: 0, tol: 0, tolcnt: 0, req: null, stack: [] };
    const e = this.ring[v.cur];
    v.held = v.last = e.raw & 0xf0; v.press = e.newp & 0xf0; v.flagsnap = e.flags;
    const snap = () => ({ cur: v.cur, held: v.held, press: v.press, last: v.last, tol: v.tol, tolcnt: v.tolcnt, window: v.window, acc: v.acc, flagsnap: v.flagsnap });
    const base = snap();
    const restore = (s) => { v.cur = s.cur; v.held = s.held; v.press = s.press; v.last = s.last; v.tol = s.tol; v.tolcnt = s.tolcnt; v.window = s.window; v.flagsnap = s.flagsnap; };
    const fail = () => {
      if (v.sp > 0) { const f = v.stack[--v.sp]; v.pc = f.alt; if (f.type === 0) restore(f.s); return 0; }
      return 3;
    };
    const step = () => {
      if (v.window <= 0 || v.cur === this.floor) return fail();
      v.window--;
      v.cur = (v.cur - 1 + RING) % RING;
      const h = this.ring[v.cur];
      v.flagsnap = h.flags; v.held = h.raw & 0xf0;
      // frames inside the trigger's press-combine span keep their button presses
      const inSpan = ((this.newest() - v.cur + RING) % RING) <= ((this.newest() - this.span + RING) % RING);
      if (!inSpan && (h.newp & 6)) return fail(); // a P/K press older than the trigger aborts
      v.press = h.newp & 0xf0;
      return 0;
    };
    const accept = (n = 4) => { v.last = v.held; v.tol = v.tolcnt = 0; v.pc += n; return 0; };
    const mismatch = () => {
      if (v.held === v.last) return step();
      if (v.tol === 0) return fail();
      if (v.tol === v.last) { if (v.tolcnt < 1 || (v.held & ~v.tol)) return fail(); v.tolcnt--; v.tol = v.last = v.held; }
      else if (v.held === 0) v.last = 0;
      else if (v.held & ~v.tol) return fail();
      else { v.tol = v.last = v.held; v.tolcnt--; }
      return step();
    };
    const tgt = (a) => (a && typeof a === 'object' ? (a.target ?? a.id) : a);
    const num = (a) => (a && typeof a === 'object' ? (a.id ?? a.target ?? 0) : a) >>> 0;
    const request = (val) => { v.req = val >>> 0; };
    let guard = 0;
    const path = [];
    for (;;) {
      if (++guard > 4000) return null;
      path.push(v.pc);
      const ins = this.sec.at.get(v.pc);
      if (!ins) return null;
      const op = ins.op, im = ins.imm || [0, 0, 0], a = ins.args || [];
      const imm8 = (im[0] << 24) >> 24, imm16 = (im[1] | (im[2] << 8)) & 0xffff;
      const size = ins.size || this.opSize(op);
      let r = 0;
      switch (op) {
        case 0: r = 3; break;
        case 1: this.follow = tgt(a[0]); this.resumeAt = 0; r = 3; break;
        case 2: case 3: request(num(a[0])); this.lastOp = op; this.resumeAt = 0; r = op === 2 ? 1 : 2; break;
        case 4: { const t = expand(imm16); r = v.held === t ? accept() : mismatch(); break; }
        case 5: { v.tol = expand(imm16); v.tolcnt = imm8; v.pc += 4; if (!(v.held === v.last || !(v.held & ~v.tol))) r = fail(); break; }
        case 6: r = (v.held & bitOf(im[0])) ? accept() : mismatch(); break;
        case 7: r = !(v.held & bitOf(im[0])) ? accept() : mismatch(); break;
        case 8: { const t = expand(imm16); if (v.press === 0) r = step(); else if (v.press === t && v.held === t) r = accept(); else r = fail(); break; }
        case 9: if (v.press === 0) r = step(); else if (v.press & bitOf(im[0])) r = accept(); else r = step(); break;
        case 10: case 11: if (v.sp < 32) v.stack[v.sp++] = { type: op === 10 ? 0 : 1, alt: tgt(a[0]), s: snap() }; v.pc += 8; break;
        case 12: this.follow = tgt(a[0]); v.pc += 8; break;
        case 13: v.window = imm8; v.pc += 4; break;
        case 14: this.follow = v.pc + 4; this.resumeAt = 0x7fff; v.pc += 4; break;
        case 15: case 71: this.follow = null; this.resumeAt = 0; v.pc += 4; break;
        case 16: {
          const val = s16(this.fieldVal(num(a[0]), im[0]) + s16(imm16));
          v.pc += 8;
          if (F.frame + 1 < val) { this.follow = v.pc; this.resumeAt = val; r = v.req ? 1 : 4; }
          else { if (this.follow === v.pc) this.follow = null; }
          break;
        }
        case 17: { const val = s16(this.fieldVal(num(a[0]), im[0]) + s16(imm16)); v.pc += 8; if (val < F.frame + 1) r = fail(); break; }
        case 18: v.pc += 4; break;
        case 19: v.pc = tgt(a[0]); break;
        case 20: if ((v.acc >>> 0) === num(a[0])) v.pc += 8; else r = fail(); break;
        case 21: v.pc = (v.acc >>> 0) === num(a[0]) ? tgt(a[1]) : v.pc + 12; break;
        case 22: if ((v.acc >>> 0) < num(a[0])) r = fail(); else v.pc += 8; break;
        case 23: if ((v.acc >>> 0) > num(a[0])) r = fail(); else v.pc += 8; break;
        case 24: { const s = this.ring[v.cur].sticky; v.pc = s & FWD ? tgt(a[0]) : s & BACK ? tgt(a[1]) : tgt(a[2]); break; }
        case 25: v.pc += 4; break;
        case 26: v.pc += 12; break;
        case 27: case 28: case 29: case 30: {
          const who = op >= 29 ? F.opp : F;
          const val = this.field(who, num(a[0]), im[1]);
          const set = !!(val & (1 << im[0]));
          if ((op === 27 || op === 29) === set) v.pc += 8; else r = fail();
          break;
        }
        case 31: v.acc = this.field(F, num(a[0]), im[0]); v.pc += 8; break;
        case 32: this.store(F, num(a[0]), v.acc); v.pc += 8; break;
        case 33: v.acc = this.field(F.opp, num(a[0]), im[0]); v.pc += 8; break;
        case 34: v.pc += 8; break;
        case 35: if (F.dist > f32(num(a[0]))) r = fail(); else v.pc += 8; break;
        case 36: if (F.dist < f32(num(a[0]))) r = fail(); else v.pc += 8; break;
        case 37: if (this.field(F, 0x5a, 1) & im[0]) v.pc += 4; else r = fail(); break;
        case 38: r = fail(); break; // meter-gated moves (resource not modelled)
        case 39: if (v.acc & (1 << im[0])) v.pc += 4; else r = fail(); break;
        case 40: if (!(v.acc & (1 << im[0]))) v.pc += 4; else r = fail(); break;
        case 41: v.pc = (v.acc & num(a[0])) ? tgt(a[1]) : v.pc + 12; break;
        case 42: v.pc = (v.acc & num(a[0])) ? v.pc + 12 : tgt(a[1]); break;
        case 43: case 44: case 65: {
          const T = HOLD[im[0]] || HOLD[0], h = this.ring[v.cur];
          const c = h.cnt[T[0]] || 0, n = imm16;
          let ok;
          if (op === 65) ok = (v.acc & T[1]) && c > 0 && c <= n && (im[0] < 8 ? (im[0] !== 3 || c >= 2) : (c + n >= h.anyDir && h.dir === T[2]));
          else ok = (v.acc & T[1]) && n <= c && (im[0] < 8 || h.dir === T[2]);
          if (op === 43) { if (ok) v.pc += 4; else r = fail(); } else v.pc = ok ? tgt(a[0]) : v.pc + 8;
          break;
        }
        case 45: request(0x12000000 + num(a[0])); r = 5; break;
        case 46: request(num(a[0])); r = 1; break;
        case 47: v.pc += 8; break;
        case 48: if (F.opp.state === 'stand' || F.opp.state === 'walk' || F.opp.state === 'guard' || F.opp.state === 'attack' || F.opp.state === 'blockstun') v.pc += 4; else r = fail(); break;
        case 49: r = 4; break;
        case 50: if (this.ring[v.cur].cnt[0] < F.frame) r = fail(); else v.pc += 4; break;
        case 51: if ((F.drink || 0) >= imm8) v.pc += 4; else r = fail(); break;
        case 52: v.acc = num(a[0]); v.pc += 8; break;
        case 53: v.acc = (v.acc + num(a[0])) >>> 0; v.pc += 8; break;
        case 54: case 56: v.pc += 8; if (this.edge(op === 56 ? F.opp : F, im[0]) > f32(num(a[0]))) r = fail(); break;
        case 55: case 57: v.pc += 8; if (this.edge(op === 57 ? F.opp : F, im[0]) < f32(num(a[0]))) r = fail(); break;
        case 58: v.pc += 4; break;
        case 59: request(num(a[1])); this.follow = tgt(a[2]) || null; this.resumeAt = 0; r = 1; break;
        case 60: case 61: { const fem = !!F.female; if ((op === 60) === fem) { request(num(a[0])); r = 1; } else v.pc += 8; break; }
        case 62: if (F.charId === im[0]) { request(num(a[0])); r = 1; } else v.pc += 8; break;
        case 63: v.pc += 4; break;
        case 64: this.follow = null; this.resumeAt = 0; v.pc += 4; break;
        case 66: case 67: if (v.flagsnap & (1 << im[0])) v.pc += 4; else r = step(); break;
        case 68: v.pc = (F.motionId === s16(imm16)) ? tgt(a[0]) : v.pc + 8; break;
        case 69: if (this.ring[v.cur].sticky & bitOf(im[0])) v.pc += 4; else r = fail(); break;
        case 70: if (v.held & BACK) v.pc += 4; else r = fail(); break;
        case 72: v.pc += 4; break;
        case 73: case 74: v.pc += 8; break;
        default: return null;
      }
      if (r === 3 || r === 4) { if (v.req != null) break; return null; }
      if (r) break;
    }
    if (v.req == null) return null;
    if (this.trace.length > 40) this.trace.shift();
    this.trace.push(`${v.acc.toString(16)} -> ${v.req.toString(16)} via ${path.join(',')}`);
    return { id: v.req, keep: this.lastOp === 3, acc: v.acc >>> 0 };
  }
  opSize(op) { return [4, 8, 8, 8, 4, 4, 4, 4, 4, 4, 8, 8, 8, 4, 4, 4, 8, 8, 4, 8, 8, 12, 8, 8, 16, 4, 12, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 4, 8, 4, 4, 12, 12, 4, 8, 8, 8, 8, 4, 8, 4, 4, 8, 8, 8, 8, 8, 8, 4, 16, 8, 8, 8, 4, 4, 8, 4, 4, 8, 4, 4, 4, 4, 8, 8][op] || 4; }

  // fighter fields read by the scripts (offsets into the game's fighter struct) [V offsets, G values]
  field(F, off, size) {
    const m = F.mot, fd = (m && m.fd) || {}, len = m ? m.len : 0;
    switch (off) {
      case 8: return F.motionId || 0;
      case 10: return F.frame;
      case 0x12: return m && m.win12 != null ? m.win12 : len;
      case 0x18: return (F.crouch ? 0x10 : 0) | (F.side ? 0x20 : 0) | (F.hp <= 0 ? 0x400 : 0) | (F.female ? 0x4000 : 0);
      case 0x20: return (F.state === 'attack' && m && m.f < (fd.hit_end ?? 0) ? 1 : 0) | (F.state === 'attack' && m && m.f >= (fd.hit_end ?? 0) ? 4 : 0)
        | (F.state === 'falling' || F.state === 'air' ? 0x40 : 0) | (F.state === 'down' ? 0x400 : 0) | (F.crouch ? 0x2000 : 0);
      case 0x5a: return 0;
      case 0x10c: return F.throwHit ? 1 : 0;
      case 0x197: return F.ctr197 || 0;
      case 0x1ec: return F.backTurned ? 1 : 0;
      case 0x2e8: return len;
      case 0x2ea: return fd.hit_start ?? 1;
      case 0x2ec: return fd.hit_end ?? len;
      case 0x2ee: return fd.recovery_end ?? len;
      case 0x2f0: return m && m.win2f0 != null ? m.win2f0 : len;
      default: return 0;
    }
  }
  fieldVal(off, size) { return this.field(this.F, off, size); }
  store(F, off, val) { if (off === 0x197) F.ctr197 = val & 0xff; }
  edge(F, i) { return F.edgeDist ? F.edgeDist(i) : 99; }
}

// Resolve a motion request word (F+0x5c) to a motion of the fighter [V class layout, G movement map]
// Resolve a motion request word (F+0x5c) [V layout, docs/move_input.md]: high byte = class. Classes
// 1 stand/crouch, 2 move (byte2: low 3 bits = direction 0 F 1 DF 2 UF 3 D 4 U 5 B 6 DB 7 UB, 0x08 crouch,
// 0x10 evade, 0x20 dash), 3 jump (low 16 = jump attack id or 0), 4 guard and 0x14 rolls index the
// fighter's basic motion table; classes 0, 5 (throw), 0x0e, 0x12 carry a global motion id.
export function resolveRequest(F, req) {
  const cls = req >>> 24, fl = (req >>> 16) & 0xff, n = req & 0xffff;
  const B = (i) => ({ basic: i });
  if (cls === 0) return n ? { id: n } : null;
  if (cls === 1) return null; // stand / crouch: the engine's own stance handling
  if (cls === 4) return null; // guard: handled from the G button
  if (cls === 2) {
    const d = fl & 7;
    if (fl & 0x20) { if (fl & 8) return B(d === 5 ? 36 : 32); return B({ 0: 22, 3: 23, 4: 24, 5: 25 }[d] ?? 22); }
    if (fl & 0x10) return B(d === 4 ? 27 : 26);
    return null; // walking: the engine walks from the held direction
  }
  if (cls === 3) return n ? { id: n & 0x1fff } : B(fl & 4 ? 40 : 39);
  if (cls === 0x14) return n ? { id: n & 0x1fff } : B(fl & 1 ? 77 : fl & 2 ? 78 : fl & 4 ? 79 : 80);
  if (cls === 5 || cls === 0x0e || cls === 0x12) return { id: n & 0x1fff, throw: cls === 5 };
  return null;
}

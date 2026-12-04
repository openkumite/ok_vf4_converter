// Playable recreation of the Virtua Fighter 4 (PS2) front end, drawn from the game's own data.
//
// Everything runs on a fixed 60 Hz tick like the game (one update per frame), and the rules come from
// the decompiled menu code (docs/menu_mainsel.md, docs/menu_selector.md): node state machines,
// easing factors, colours (PS2 0x80 = 1.0), masks, the rippling wallpaper mesh, the LCD timeline and
// the sound/announcer cues. Boot and title timings were measured on the real game.
//
// Flow: boot logos -> intro movie -> title -> main menu -> character select -> (stage select / VS) ->
// the chosen arena in 3D (handed back to the gallery's arena viewer).
// Keys: arrows / WASD = d-pad, Enter / Z / Space = Cross (confirm), X / Backspace = Triangle (back),
// Escape = Triangle, Enter also acts as Start.

const W = 512, H = 448;
const SCR = 'screens/vf4files/';
const ADX = 'audio/vf4strms/adx/';
const SND = 'sfx/vf4files/sound/';
const IMG = 'images/vf4files/';

// ======================================================================== assets

const imgCache = new Map();
export function loadImg(url) {
  if (!imgCache.has(url)) {
    imgCache.set(url, new Promise((res) => {
      const i = new Image();
      i.onload = () => res(i);
      i.onerror = () => res(null);
      i.src = url;
    }));
  }
  return imgCache.get(url);
}

const canvas2d = (w, h) => { const c = document.createElement('canvas'); c.width = w; c.height = h; return c; };

// Colour-multiplied copy of an image (PS2 vertex colour * texel), cached per 1/128 step.
const tintCache = new Map();
function tinted(img, r, g, b) {
  const q = (v) => Math.max(0, Math.min(255, Math.round(v * 128)));
  const key = img.src + '|' + q(r) + ',' + q(g) + ',' + q(b);
  let c = tintCache.get(key);
  if (c) return c;
  c = canvas2d(img.width, img.height);
  const x = c.getContext('2d');
  x.drawImage(img, 0, 0);
  x.globalCompositeOperation = 'multiply';
  x.fillStyle = `rgb(${Math.min(255, r * 255)},${Math.min(255, g * 255)},${Math.min(255, b * 255)})`;
  x.fillRect(0, 0, c.width, c.height);
  x.globalCompositeOperation = 'destination-in';
  x.drawImage(img, 0, 0);
  tintCache.set(key, c);
  return c;
}

// Mask texture: opaque where alpha >= 128 (or < 128 when inverted), like a GS alpha-bit7 stencil.
const maskCache = new Map();
function maskTex(img, inverted) {
  const key = img.src + (inverted ? '|inv' : '|m');
  let c = maskCache.get(key);
  if (c) return c;
  c = canvas2d(img.width, img.height);
  const x = c.getContext('2d');
  x.drawImage(img, 0, 0);
  const d = x.getImageData(0, 0, c.width, c.height);
  for (let i = 0; i < d.data.length; i += 4) {
    const on = (d.data[i + 3] >= 128) !== !!inverted;
    d.data[i] = d.data[i + 1] = d.data[i + 2] = 0; d.data[i + 3] = on ? 255 : 0;
  }
  x.putImageData(d, 0, 0);
  maskCache.set(key, c);
  return c;
}

// One DSP layout (library of frames). Sprites are drawn like the game's DSP objects: at object
// position (x, y) (default screen centre 256,224) plus dst * scale, rotated about the object origin.
export class Layout {
  constructor(json, texUrl) { this.j = json; this.texUrl = texUrl; this.tex = new Map(); }
  async load() {
    const names = [...new Set(this.j.parts.map((p) => p.tex))];
    await Promise.all(names.map(async (n) => this.tex.set(n, await loadImg(this.texUrl(n)))));
    return this;
  }
  get n() { return this.j.frames.length; }
  sprites(f) { return this.j.frames[f]?.sprites || []; }
  // o: x, y, a (alpha), r, g, b (colour, 1 = unchanged), s / sx / sy (scale), rot, filter, mask ('m' | 'inv')
  draw(ctx, f, o = {}) {
    const sp = this.sprites(f);
    if (!sp.length) return;
    const a = o.a ?? 1;
    if (a <= 0) return;
    const x = o.x ?? 256, y = o.y ?? 224;
    const sx = o.sx ?? o.s ?? 1, sy = o.sy ?? o.s ?? 1, rot = o.rot || 0;
    const plain = sx === 1 && sy === 1 && !rot;
    const tint = (o.r ?? 1) !== 1 || (o.g ?? 1) !== 1 || (o.b ?? 1) !== 1;
    ctx.save();
    ctx.globalAlpha = a;
    ctx.imageSmoothingEnabled = !!o.filter;
    if (!plain) { ctx.translate(x, y); ctx.rotate(rot); ctx.scale(sx, sy); }
    for (const s of sp) {
      const part = this.j.parts[s.part];
      let img = part && this.tex.get(part.tex);
      if (!img) continue;
      if (o.mask) img = maskTex(img, o.mask === 'inv');
      else if (tint) img = tinted(img, o.r ?? 1, o.g ?? 1, o.b ?? 1);
      let [x0, y0, x1, y1] = s.dst;
      const [u0, v0, u1, v1] = s.src;
      if (u1 <= u0 || v1 <= v0) continue;
      const fx = x0 > x1, fy = y0 > y1;
      if (fx) [x0, x1] = [x1, x0];
      if (fy) [y0, y1] = [y1, y0];
      let dx = x0, dy = y0;
      if (plain) { dx = Math.ceil(x + x0 - 0.5); dy = Math.ceil(y + y0 - 0.5); }
      const w = x1 - x0, h = y1 - y0;
      if (fx || fy) {
        ctx.save();
        ctx.translate(dx + (fx ? w : 0), dy + (fy ? h : 0));
        ctx.scale(fx ? -1 : 1, fy ? -1 : 1);
        ctx.drawImage(img, u0, v0, u1 - u0, v1 - v0, 0, 0, w, h);
        ctx.restore();
      } else ctx.drawImage(img, u0, v0, u1 - u0, v1 - v0, dx, dy, w, h);
    }
    ctx.restore();
  }
}

export async function loadDsx(dir) {
  const j = await (await fetch(SCR + dir + '/layout.json')).json();
  const file = (n) => {
    const i = j.images.indexOf(n);
    return `${SCR}${dir}/atlas_${String(i).padStart(2, '0')}_${n.replace(/^_/, '').replace(/\.gs$/, '')}.png`;
  };
  return Promise.all(j.layouts.map((l) => new Layout(l, file).load()));
}

async function loadPortrait(code, side) {
  try {
    const j = await (await fetch(`${SCR}sel/sel_cha_${code}_${side}/layout.json`)).json();
    return await new Layout(j, (n) => `${IMG}sel/${n.replace(/\.gs$/, '')}.png`).load();
  } catch { return null; }
}

// ---------------------------------------------------------------- fonts

// Proportional text from a JIS full-width bitmap font (cells, ink-trimmed advances), white with a
// black outline, as the game's text windows draw it.
class Font {
  constructor(img, meta) {
    this.img = img; this.m = meta; this.glyphs = new Map();
    this.cw = meta.cellWidth; this.ch = meta.cellHeight; this.cols = meta.columns; this.scale = 0.75; this.sy = 1; this.gap = 1.5; this.dy = 0;
  }
  // The GF fonts are 4-bit intensity (exported as white with alpha = level*17). The game's text CLUT
  // turns low levels into a dark outline and high levels into white fill: rebuild that look.
  recolor(t0, k, edge) {
    const c = canvas2d(this.img.width, this.img.height); const x = c.getContext('2d'); x.drawImage(this.img, 0, 0);
    const d = x.getImageData(0, 0, c.width, c.height);
    for (let i = 0; i < d.data.length; i += 4) {
      const v = Math.round(d.data[i + 3] / 17); if (!v) continue;
      const lum = Math.max(0, Math.min(1, (v - t0) / (15 - t0)));
      const col = edge + (255 - edge) * lum;
      d.data[i] = d.data[i + 1] = d.data[i + 2] = col; d.data[i + 3] = Math.min(255, 255 * v / k);
    }
    x.putImageData(d, 0, 0); this.src = c;
  }
  static async load(name) {
    const [img, meta] = await Promise.all([loadImg(`fonts/vf4files/${name}.png`), fetch(`fonts/vf4files/${name}.json`).then((r) => r.json())]);
    const f = new Font(img, meta);
    f.recolor(7, 8, 60); // MEASURED against the real menu: outline grey 60, fill ramps to white from level 7
    return f;
  }
  glyph(c) {
    let g = this.glyphs.get(c);
    if (g) return g;
    const code = c.charCodeAt(0);
    const fw = c === ' ' ? '　' : code > 0x20 && code < 0x7f ? String.fromCharCode(code + 0xfee0) : c;
    const k = this.m.chars.indexOf(fw);
    if (k < 0) { g = { k: -1, l: 0, w: 4 }; this.glyphs.set(c, g); return g; }
    const sx = (k % this.cols) * this.cw, sy = Math.floor(k / this.cols) * this.ch;
    const cv = canvas2d(this.cw, this.ch); const x = cv.getContext('2d'); x.drawImage(this.img, sx, sy, this.cw, this.ch, 0, 0, this.cw, this.ch);
    const d = x.getImageData(0, 0, this.cw, this.ch).data;
    let l = this.cw, r = -1;
    for (let yy = 0; yy < this.ch; yy++) for (let xx = 0; xx < this.cw; xx++) if (d[(yy * this.cw + xx) * 4 + 3] > 40) { l = Math.min(l, xx); r = Math.max(r, xx); }
    g = r < 0 ? { k, sx, sy, l: 0, w: Math.round(this.cw * 0.3) } : { k, sx, sy, l, w: r - l + 1 };
    this.glyphs.set(c, g);
    return g;
  }
  // advance in screen pixels at the drawing scale (the text system draws this font at 0.75, bilinear)
  advance(c) { return (this.glyph(c).w + this.gap) * this.scale; }
  width(s) { let w = 0; for (const c of s) w += this.advance(c); return w; }
  // one glyph with its left ink edge at x, cell top at y (the font art already has its outline)
  drawGlyph(ctx, c, x, y, a = 1) {
    const g = this.glyph(c);
    if (g.k < 0 || a <= 0) return;
    ctx.save(); ctx.globalAlpha = a; ctx.imageSmoothingEnabled = true; ctx.imageSmoothingQuality = 'low';
    const src = tinted(this.src || this.img, 0.7, 0.7, 0.7); // MEASURED: text colour 0.7
    ctx.drawImage(src, g.sx + g.l, g.sy, g.w, this.ch, x, y, g.w * this.scale, this.ch * this.sy);
    ctx.restore();
  }
}

// 16x16 ASCII bitmap font (spr_func/comm_asc2x2, codes 0x20..0x5f) used for PRESS START BUTTON.
class AscFont {
  constructor(img) { this.img = img; this.ink = new Map(); }
  // ink extent [left, right) of a 16x16 cell (proportional spacing for the small text set)
  inkOf(k, oy) {
    const key = k + ':' + oy;
    if (this.ink.has(key)) return this.ink.get(key);
    const c = canvas2d(16, 16), x = c.getContext('2d');
    x.drawImage(this.img, (k % 16) * 16, oy + Math.floor(k / 16) * 16, 16, 16, 0, 0, 16, 16);
    const d = x.getImageData(0, 0, 16, 16).data; let l = 16, r = 0;
    for (let i = 0; i < 256; i++) if (d[i * 4 + 3] > 20) { l = Math.min(l, i % 16); r = Math.max(r, i % 16 + 1); }
    const v = r > l ? [l, r] : [0, 0]; this.ink.set(key, v); return v;
  }
  draw(ctx, s, x, y, o = {}) {
    const cell = 16, sc = o.scale ?? 0.75, img = tinted(this.img, o.r ?? 1, o.g ?? 1, o.b ?? 0), oy = (o.set || 0) * 64;
    ctx.save(); ctx.imageSmoothingEnabled = false; ctx.globalAlpha = o.a ?? 1;
    let cx = x;
    for (const ch of s.toUpperCase()) {
      const k = ch.charCodeAt(0) - 0x20;
      const sy = o.sy ?? sc;
      if (o.prop) {
        if (k <= 0) { cx += o.space; continue; }
        const [l, r] = this.inkOf(k, oy);
        ctx.drawImage(img, (k % 16) * cell + l, oy + Math.floor(k / 16) * cell, r - l, cell, cx, y, (r - l) * sc, cell * sy);
        cx += (r - l) * sc + o.gap;
        continue;
      }
      const adv = o.adv ?? cell * sc;
      if (k > 0 && k < 64) ctx.drawImage(img, (k % 16) * cell, oy + Math.floor(k / 16) * cell, cell, cell, cx, y, cell * sc, cell * sy);
      cx += adv;
    }
    ctx.restore();
  }
}

// ======================================================================== audio

export class Sound {
  constructor() {
    this.ctx = new (window.AudioContext || window.webkitAudioContext)();
    this.buf = new Map();
    this.master = this.ctx.createGain(); this.master.connect(this.ctx.destination);
    this.music = null; this.musicUrl = ''; this.voiceSrc = null;
  }
  get(url) {
    if (!this.buf.has(url)) {
      this.buf.set(url, fetch(url).then((r) => r.ok ? r.arrayBuffer() : Promise.reject(new Error(url)))
        .then((a) => this.ctx.decodeAudioData(a)).catch(() => null));
    }
    return this.buf.get(url);
  }
  async play(url, vol = 1, pan = 0) {
    const b = await this.get(url);
    if (!b) return null;
    const s = this.ctx.createBufferSource(); s.buffer = b;
    const g = this.ctx.createGain(); g.gain.value = vol;
    let node = s.connect(g);
    if (pan && this.ctx.createStereoPanner) { const p = this.ctx.createStereoPanner(); p.pan.value = pan; node = node.connect(p); }
    node.connect(this.master); s.start();
    return s;
  }
  // SE "bank/seq": stereo pairs are two mono samples panned hard left/right
  se(id) {
    const v = SE[id];
    if (!v) return;
    if (Array.isArray(v[0])) for (const [u, vol, pan] of v) this.play(u, vol, pan);
    else this.play(v[0], v[1]);
  }
  async voice(name) {
    this.stopVoice();
    this.voiceSrc = await this.play(ADX + name + '.ogg', 1);
  }
  stopVoice() { if (this.voiceSrc) { try { this.voiceSrc.stop(); } catch {} this.voiceSrc = null; } }
  async bgm(url, loop = true) {
    if (url === this.musicUrl) return;
    this.musicUrl = url;
    this.fadeOut(0.3);
    if (!url) return;
    const b = await this.get(url);
    if (!b || this.musicUrl !== url) return;
    const s = this.ctx.createBufferSource(); s.buffer = b; s.loop = loop;
    const g = this.ctx.createGain(); g.gain.value = 0.8;
    s.connect(g).connect(this.master); s.start();
    this.music = { s, g };
  }
  stopMusic(fade = 0.3) { this.musicUrl = ''; this.fadeOut(fade); }
  fadeOut(fade) {
    if (!this.music) return;
    const { s, g } = this.music; this.music = null;
    const t = this.ctx.currentTime;
    g.gain.cancelScheduledValues(t); g.gain.setValueAtTime(g.gain.value, t); g.gain.linearRampToValueAtTime(0, t + fade);
    setTimeout(() => { try { s.stop(); } catch {} }, fade * 1000 + 50);
  }
  set muted(m) { this.master.gain.value = m ? 0 : 1; }
}

// SE ids (bank << 8 | sequence) -> converted samples. CODE: docs/menu_mainsel.md sec. 7.
const SE = {
  0x800: [SND + 'se_ps2_common/000.ogg', 0.9],
  0x802: [SND + 'se_ps2_common/002.ogg', 95 / 127],
  0x806: [SND + 'se_ps2_common/006.ogg', 1],
  0x903: [[SND + 'se_ps2_unq_selector/000.ogg', 110 / 127, -1], [SND + 'se_ps2_unq_selector/001.ogg', 110 / 127, 1]],
  0x904: [[SND + 'se_ps2_unq_selector/002.ogg', 1, -1], [SND + 'se_ps2_unq_selector/003.ogg', 90 / 127, 1]],
  title: [SND + 'bg_vfx_selector/007.ogg', 1],
};

// ======================================================================== wallpaper (WebGL mesh)

// 67x59 vertex grid at 8 px spacing over the screen; a 2-buffer water simulation stepped every
// second frame offsets the texture coordinates (docs/menu_mainsel.md sec. 2).
class Wallpaper {
  constructor() {
    this.cv = canvas2d(W, H);
    const gl = this.gl = this.cv.getContext('webgl', { premultipliedAlpha: false, antialias: false, preserveDrawingBuffer: true });
    this.NX = 67; this.NY = 59;
    this.h = new Float32Array(this.NX * this.NY); this.hp = new Float32Array(this.NX * this.NY);
    this.tint = [90, 100, 110];
    if (!gl) return;
    const sh = (t, src) => { const s = gl.createShader(t); gl.shaderSource(s, src); gl.compileShader(s); return s; };
    const p = gl.createProgram();
    gl.attachShader(p, sh(gl.VERTEX_SHADER, 'attribute vec2 pos; attribute vec2 uv; varying vec2 v; void main(){ v = uv; gl_Position = vec4(pos.x/256.0-1.0, 1.0-pos.y/224.0, 0.0, 1.0); }'));
    gl.attachShader(p, sh(gl.FRAGMENT_SHADER, 'precision mediump float; varying vec2 v; uniform sampler2D t; uniform vec3 c; void main(){ vec2 uv = vec2(clamp(v.x, 0.0, 1.0), fract(v.y)); vec4 x = texture2D(t, uv); gl_FragColor = vec4(min(x.rgb * c, 1.0), 1.0); }'));
    gl.linkProgram(p); gl.useProgram(p); this.p = p;
    const pos = [], idx = [];
    for (let j = 0; j < this.NY; j++) for (let i = 0; i < this.NX; i++) pos.push(8 * i - 8, 8 * j - 8);
    for (let j = 0; j < this.NY - 1; j++) for (let i = 0; i < this.NX - 1; i++) {
      const a = j * this.NX + i, b = a + 1, c = a + this.NX, d = c + 1;
      idx.push(a, c, b, b, c, d);
    }
    const pb = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, pb); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(pos), gl.STATIC_DRAW);
    const lp = gl.getAttribLocation(p, 'pos'); gl.enableVertexAttribArray(lp); gl.vertexAttribPointer(lp, 2, gl.FLOAT, false, 0, 0);
    this.uvb = gl.createBuffer(); this.uv = new Float32Array(this.NX * this.NY * 2);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.uvb); gl.bufferData(gl.ARRAY_BUFFER, this.uv, gl.DYNAMIC_DRAW);
    const lu = gl.getAttribLocation(p, 'uv'); gl.enableVertexAttribArray(lu); gl.vertexAttribPointer(lu, 2, gl.FLOAT, false, 0, 0);
    const ib = gl.createBuffer(); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ib); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(idx), gl.STATIC_DRAW);
    this.nIdx = idx.length;
    this.tex = gl.createTexture();
    this.cLoc = gl.getUniformLocation(p, 'c');
    gl.viewport(0, 0, W, H);
  }
  setTexture(img) {
    const gl = this.gl; if (!gl || !img) return;
    gl.bindTexture(gl.TEXTURE_2D, this.tex);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT);
  }
  reset() { this.h.fill(0); this.hp.fill(0); }
  impulse(amp, x, y) { this.impulseAt(Math.trunc((x + 8) / 8), Math.trunc((y + 8) / 8), amp); }
  impulseAt(i, j, amp) {
    for (let jj = j; jj <= j + 1; jj++) for (let ii = i; ii <= i + 1; ii++)
      if (ii >= 0 && ii < this.NX && jj >= 0 && jj < this.NY) this.h[jj * this.NX + ii] += amp;
  }
  step() {
    const { NX, NY, h, hp } = this;
    const n = new Float32Array(NX * NY);
    for (let j = 1; j < NY - 1; j++) for (let i = 1; i < NX - 1; i++) {
      const k = j * NX + i;
      n[k] = ((h[k - 1] + h[k + 1] + h[k - NX] + h[k + NX]) * 0.5 - hp[k]) * (11 / 12);
    }
    this.hp = h; this.h = n;
  }
  render() {
    const gl = this.gl; if (!gl) return;
    const { NX, NY, h, uv } = this;
    const H_ = (i, j) => (i < 0 || j < 0 ? 0 : h[j * NX + i]);
    for (let j = 0; j < NY; j++) for (let i = 0; i < NX; i++) {
      const x = 8 * i - 8, y = 8 * j - 8, k = (j * NX + i) * 2;
      uv[k] = (x - 8 + 8 * (H_(i, j) - H_(i - 1, j))) / 512;
      uv[k + 1] = (y + 8 * (H_(i, j) - H_(i, j - 1))) / 512;
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, this.uvb); gl.bufferSubData(gl.ARRAY_BUFFER, 0, uv);
    gl.uniform3f(this.cLoc, this.tint[0] / 128, this.tint[1] / 128, this.tint[2] / 128);
    gl.drawElements(gl.TRIANGLES, this.nIdx, gl.UNSIGNED_SHORT, 0);
  }
}

// ======================================================================== main menu data

// Item records (VA 0x5559a8). plate/art/label = frames of layers 4 / 7+6 / 1+2+3. Offsets in pixels.
const DESC = {
  ARCADE: 'Fight against|CPU-controlled opponents', VS: 'Duel against a human|opponent',
  KUMITE: 'Fight your way through|a continuous series|of opponents', TRAINING: 'Improve your fighting skills|and strategies',
  TR_COMMAND: 'Practice move commands', TR_FREE: 'Set up various situations|and practice',
  TR_TRIAL: 'Practice by working your|way through various objectives', AISYSTEM: 'Coach your A.I. fighter|through sparring|and replays',
  AI_SPARRING: 'Spar with, and train your|A.I. fighter', AI_REPLAY: 'View replays to give advice|to your A.I. fighter',
  DATAFILES: 'Create and edit data files', DF_PLAYER: 'Create a Player File to|record new player data',
  DF_AI: 'Create an A.I. File to|record new A.I. data', DF_EDIT: 'View records and various|file settings',
  REPLAY: 'View match replays', OPTIONS: 'Adjust various settings,|and save your System File',
  OP_SETTINGS: 'Change settings', OP_SET_GAME: 'Change game settings', OP_SET_SOUND: 'Change sound settings',
  OP_SYSTEMFILE: 'Load/save System File', OP_SYS_SAVE: 'Save System File', OP_SYS_LOAD: 'Load System File', OP_RESULTS: 'View records',
};
const TREE = [
  { key: 'ARCADE', plate: 0, art: 0, label: 0, title: [132, -132], voice: '01_arcade', fast: 1, go: 'arcade' },
  { key: 'VS', plate: 1, art: 1, label: 1, title: [208, -132], voice: '03_vs', fast: 1, go: 'vs', needs2p: true },
  { key: 'KUMITE', plate: 2, art: 2, label: 2, title: [140, -132], voice: '02_kumitea', fast: 1, go: 'kumite' },
  { key: 'TRAINING', plate: 3, art: 3, label: 3, title: [128, -132], voice: '04_training', kids: [
    { key: 'TR_COMMAND', plate: 8, art: 8, label: 8, grp: 1, title: [112, -132], voice: '08_commandtraining' },
    { key: 'TR_FREE', plate: 9, art: 9, label: 9, grp: 1, title: [128, -132], voice: '07_freetraining', fast: 1, go: 'free' },
    { key: 'TR_TRIAL', plate: 10, art: 10, label: 10, grp: 1, title: [128, -132], voice: '09_trial' }] },
  { key: 'AISYSTEM', plate: 4, art: 4, label: 4, title: [120, -132], voice: '10_aisystem', kids: [
    { key: 'AI_SPARRING', plate: 9, art: 9, label: 11, grp: 2, title: [120, -132], voice: '13_sparring' },
    { key: 'AI_REPLAY', plate: 10, art: 10, label: 12, grp: 2, title: [120, -132], voice: '14_replay' }] },
  { key: 'DATAFILES', plate: 5, art: 5, label: 5, title: [124, -132], voice: '15_datafiles', kids: [
    { key: 'DF_PLAYER', plate: 9, art: 9, label: 13, grp: 3, title: [124, -132], voice: '16_newplayer' },
    { key: 'DF_AI', plate: 10, art: 10, label: 14, grp: 3, title: [124, -132], voice: '17_newai' },
    { key: 'DF_EDIT', plate: 11, art: 11, label: 15, grp: 3, title: [124, -132], voice: '18_editfile' }] },
  { key: 'REPLAY', plate: 6, art: 6, label: 6, title: [144, -132], voice: '14_replay' },
  { key: 'OPTIONS', plate: 7, art: 7, label: 7, title: [132, -132], voice: '19_options', bottomUp: true, kids: [
    { key: 'OP_SETTINGS', plate: 9, art: 9, label: 16, grp: 4, labelOff: [-20, 48], title: [144, -132], voice: '65_settings', kids: [
      { key: 'OP_SET_GAME', plate: 13, art: 13, label: 20, grp: 4, labelOff: [-18, 48], title: [144, -132], voice: '20_game' },
      { key: 'OP_SET_SOUND', plate: 29, art: 14, label: 22, grp: 4, title: [144, -132], voice: '21_sounds' }] },
    { key: 'OP_SYSTEMFILE', plate: 10, art: 10, label: 17, grp: 4, labelOff: [-18, 48], title: [144, -132], voice: '63_systemfile', kids: [
      { key: 'OP_SYS_SAVE', plate: 13, art: 13, label: 23, grp: 4, title: [144, -132], voice: '25_save' },
      { key: 'OP_SYS_LOAD', plate: 29, art: 14, label: 24, grp: 4, title: [144, -132], voice: '62_load' }] },
    { key: 'OP_RESULTS', plate: 11, art: 11, label: 18, grp: 4, labelOff: [-12, 48], title: [144, -132], voice: '23_results' }] },
];
// Per-art anchor (VA 0x555930): ripple impulse sites and triangle markers.
const ANCHOR = [[224, 56], [200, 104], [176, 152], [152, 200], [136, 248], [120, 296], [104, 344], [88, 392], [272, 224], [256, 272], [240, 320], [224, 368], [384, 248], [368, 296], [352, 344]];
const GROUP_TINT = [[90, 100, 110], [96, 88, 104], [68, 80, 100], [80, 90, 80], [100, 88, 88]];

// Character select order of the highlight / name / profile frames (DSP_SELECTOR_E).
const SEL = ['aki', 'sar', 'lau', 'shu', 'jef', 'pai', 'jac', 'kag', 'lio', 'wol', 'aoi', 'lei', 'van', 'dur'];

// ======================================================================== the demo

export async function mount(root, { fighters = [], arenas = [], startMatch, test = false } = {}) {
  root.replaceChildren();
  const wrap = document.createElement('div');
  wrap.className = 'demo';
  const cv = canvas2d(W, H);
  cv.tabIndex = 0;
  cv.setAttribute('aria-label', 'Virtua Fighter 4 front end');
  const bar = document.createElement('div');
  bar.className = 'demobar';
  bar.innerHTML = '<span class="muted small">Arrows: d-pad | Enter / Z: Cross (Enter is also Start) | X / Esc: Triangle</span>';
  const mute = document.createElement('button'); mute.className = 'btn'; mute.textContent = 'Sound on';
  const restart = document.createElement('button'); restart.className = 'btn'; restart.textContent = 'Restart';
  bar.append(restart, mute);
  wrap.append(cv, bar);
  root.append(wrap);
  const ctx = cv.getContext('2d');
  const layer = canvas2d(W, H), lctx = layer.getContext('2d');

  let alive = true;
  let snd = null;
  const sound = {
    se: (id) => snd && snd.se(id), voice: (n) => snd && snd.voice(n), stopVoice: () => snd && snd.stopVoice(),
    bgm: (u) => snd && snd.bgm(u), stopMusic: (f) => snd && snd.stopMusic(f), play: (u, v, p) => snd && snd.play(u, v, p),
  };

  const status = (msg) => { ctx.fillStyle = '#000'; ctx.fillRect(0, 0, W, H); ctx.fillStyle = '#8a94a6'; ctx.font = '14px system-ui, sans-serif'; ctx.textAlign = 'center'; ctx.fillText(msg, W / 2, H / 2); };
  status('Loading...');

  // ---------------- assets
  const [MM, SE_L, LOGO, font, asc, bak, nowLoading] = await Promise.all([
    loadDsx('dsp_mainsel'), loadDsx('dsp_selector_e'), loadDsx('dsp_logo'), Font.load('am220i22'),
    loadImg(IMG + 'spr_func/comm_asc2x2.png').then((i) => new AscFont(i)), loadImg(IMG + 'kabegami/_mm_wk_bak.png'),
    loadImg(IMG + '_gam_nowloading.png'),
  ]);
  const ascSmall = new AscFont(await loadImg(IMG + '_asc_font.png'));
  if (!alive) return () => {};
  const [L_den, L_na, L_nab, L_ti, L_wk, L_msk, L_pla3, L_pla2] = MM;
  const logo = LOGO[0];
  const wall = new Wallpaper();
  wall.setTexture(bak);
  const portraits = {};
  const portraitsReady = Promise.all(SEL.map(async (c) => { portraits[c] = { '1p': await loadPortrait(c, '1p'), '2p': await loadPortrait(c, '2p') }; }));
  const sky = [];
  const skyReady = Promise.all(Array.from({ length: 60 }, (_, i) => loadImg(`${IMG}sel_sky/${String(i).padStart(3, '0')}.png`).then((im) => { sky[i] = im; })));

  // ---------------- input: two controller ports, like the PS2 (edge = newly pressed, rep = auto-repeat)
  // Port 1: arrows / WASD, Enter (Cross + Start), Z / Space (Cross), C (Circle), X / Esc / Backspace (Triangle), V (Square)
  // Port 2: I J K L (d-pad), U (Cross), Y (Circle), O (Triangle), P (Square), B (Start). Gamepads 1 and 2 map to ports 1 and 2.
  const KEYMAP = {
    ArrowUp: [0, 'up'], KeyW: [0, 'up'], ArrowDown: [0, 'down'], KeyS: [0, 'down'], ArrowLeft: [0, 'left'], KeyA: [0, 'left'],
    ArrowRight: [0, 'right'], KeyD: [0, 'right'], Enter: [0, 'cross', 'start'], NumpadEnter: [0, 'cross', 'start'], KeyZ: [0, 'cross'],
    Space: [0, 'cross'], KeyC: [0, 'circle'], KeyX: [0, 'tri'], Backspace: [0, 'tri'], Escape: [0, 'tri'], KeyV: [0, 'square'],
    KeyI: [1, 'up'], KeyK: [1, 'down'], KeyJ: [1, 'left'], KeyL: [1, 'right'], KeyU: [1, 'cross'], KeyY: [1, 'circle'],
    KeyO: [1, 'tri'], KeyP: [1, 'square'], KeyB: [1, 'start'],
  };
  const ports = [0, 1].map(() => ({ keys: new Set(), tapped: new Set(), prev: new Set(), cur: new Set(), edge: new Set(), repT: {} }));
  const onKey = (e) => {
    const m = KEYMAP[e.code];
    if (!m) return;
    e.preventDefault();
    const P = ports[m[0]], bs = m.slice(1);
    for (const b of bs) {
      if (e.type === 'keydown') { if (!P.keys.has(b)) P.tapped.add(b); P.keys.add(b); } else P.keys.delete(b);
    }
    if (e.type === 'keydown' && !snd) startAudio();
  };
  cv.addEventListener('keydown', onKey); cv.addEventListener('keyup', onKey);
  cv.addEventListener('blur', () => ports.forEach((P) => P.keys.clear()));
  const GP = [[0, 'cross'], [1, 'circle'], [2, 'square'], [3, 'tri'], [9, 'start'], [12, 'up'], [13, 'down'], [14, 'left'], [15, 'right']];
  const pollPad = (i) => {
    const out = new Set();
    const gp = (navigator.getGamepads ? navigator.getGamepads() : [])[i];
    if (!gp) return out;
    for (const [k, b] of GP) if (gp.buttons[k]?.pressed) out.add(b);
    const [ax, ay] = gp.axes;
    if (ax < -0.5) out.add('left'); if (ax > 0.5) out.add('right'); if (ay < -0.5) out.add('up'); if (ay > 0.5) out.add('down');
    return out;
  };
  // called at the start of every 60 Hz tick
  const padBegin = () => {
    ports.forEach((P, i) => {
      const now = new Set([...P.keys, ...pollPad(i)]);
      P.cur = new Set([...now, ...P.tapped]);
      P.edge = new Set([...P.cur].filter((b) => !P.prev.has(b) || P.tapped.has(b)));
      for (const b of P.cur) P.repT[b] = P.edge.has(b) ? 0 : (P.repT[b] || 0) + 1;
      P.prev = now; P.tapped.clear();
    });
  };
  // auto-repeat: first repeat after 20 frames, then every 6 (GUESS: typical libpad repeat)
  const padOf = (P) => ({
    edge: (b) => P.edge.has(b),
    rep: (b) => P.edge.has(b) || (P.cur.has(b) && P.repT[b] >= 20 && (P.repT[b] - 20) % 6 === 0),
    start: () => P.edge.has('start'),
    any: () => P.edge.size > 0,
  });
  const padN = ports.map(padOf);
  // the menus read both ports OR-ed (CODE)
  const pad = {
    edge: (b) => padN.some((q) => q.edge(b)), rep: (b) => padN.some((q) => q.rep(b)),
    start: () => padN.some((q) => q.start()), any: () => padN.some((q) => q.any()),
  };
  cv.addEventListener('click', () => { cv.focus(); if (!snd) startAudio(); });
  mute.onclick = () => { if (!snd) return; snd.muted = mute.classList.toggle('on'); mute.textContent = mute.classList.contains('on') ? 'Sound off' : 'Sound on'; };
  restart.onclick = () => { sound.stopMusic(0.1); sound.stopVoice(); go(boot()); cv.focus(); };

  // ---------------- scene plumbing
  let scene = null, gframe = 0;
  const go = (s) => { scene = s; s.f = 0; s.enter?.(); };
  function startAudio() {
    if (snd) return;
    snd = new Sound(); snd.ctx.resume();
    for (const v of Object.values(SE)) for (const u of (Array.isArray(v[0]) ? v.map((x) => x[0]) : [v[0]])) snd.get(u);
    if (scene?.gate) go(boot());
  }
  const fill = (c, a = 1) => { ctx.save(); ctx.globalAlpha = a; ctx.fillStyle = c; ctx.fillRect(0, 0, W, H); ctx.restore(); };

  // ================================================================ boot + title (MEASURED timings)

  const gate = () => ({
    gate: true,
    update() {},
    draw() {
      fill('#fff');
      ctx.fillStyle = '#9aa2ad'; ctx.font = '13px system-ui, sans-serif'; ctx.textAlign = 'center';
      ctx.fillText('Click or press a key to start (sound on)', W / 2, H / 2);
    },
  });

  // SEGA (DSP_LOGO f0) -> AM2 (f2) -> CRI (f3) -> intro movie. White background; fades in frames.
  const boot = () => ({
    enter() { sound.bgm(''); },
    update() {
      const f = this.f;
      if (f >= 120 && (pad.start() || pad.edge('cross'))) { go(title()); return; }
      if (f >= 745) go(movie());
    },
    draw() {
      const f = this.f;
      fill('#fff');
      const seg = (a, inn, hold, out) => (f < a ? 0 : f < a + inn ? (f - a) / inn : f < a + inn + hold ? 1 : f < a + inn + hold + out ? 1 - (f - a - inn - hold) / out : 0);
      logo.draw(ctx, 0, { a: seg(40, 24, 166, 21) });                  // Presented by SEGA
      const am2 = seg(226, 29, 158, 53), cri = f < 413 ? 0 : f < 466 ? (f - 413) / 53 : f < 624 ? 1 : f < 654 ? 1 - (f - 624) / 30 : 0;
      logo.draw(ctx, 2, { a: am2 });                                    // Created by AM2
      logo.draw(ctx, 3, { a: cri });                                    // CRI middleware logos
      if (f >= 226 && f < 624) pressStart(f - 226, Math.min(am2 + cri, 1));
      if (f >= 624) fill('#000', Math.min(1, (f - 624) / 30));
    },
  });

  const pressStart = (f, a = 1) => { if ((f % 32) < 24) asc.draw(ctx, 'PRESS START BUTTON', 148, 376, { a }); };

  // intro movie (the converted op.mp4) with the game's PRESS START BUTTON overlay
  const video = document.createElement('video');
  video.src = 'video/vf4strms/op.mp4'; video.preload = 'auto'; video.playsInline = true;
  const movie = () => ({
    enter() { video.currentTime = 0; video.muted = !snd; video.play().catch(() => {}); },
    exit() { video.pause(); },
    update() {
      if (pad.start() || pad.edge('cross') || video.ended) { this.exit(); go(title()); }
    },
    draw() {
      fill('#000');
      if (video.readyState >= 2) ctx.drawImage(video, 0, 0, W, H);
      pressStart(this.f);
    },
  });

  // Title: DSP_LOGO f4 (art) + f6 (copyright, colour 0x60) + blinking PRESS START BUTTON.
  const title = () => ({
    enter() { sound.se('title'); },
    update() {
      if (this.leaving != null) { if (++this.leaving >= 30) go(mainMenu({ intro: true })); return; }
      if (pad.start() || pad.edge('cross')) { this.leaving = 0; sound.se(0x806); return; }
      if (this.f >= 600) go(boot());
    },
    draw() {
      logo.draw(ctx, 4);
      logo.draw(ctx, 6, { r: 0.75, g: 0.75, b: 0.75 });
      if (this.leaving == null) pressStart(this.f);
      if (this.leaving != null) fill('rgb(240,240,240)', this.leaving / 30);
    },
  });

  // ================================================================ main menu (docs/menu_mainsel.md)

  const mainMenu = ({ intro = false, restore = null } = {}) => {
    // ---- node tree
    const nodes = [];
    const build = (list, parent, depth, grp) => list.map((it, i) => {
      const n = { ...it, parent, depth, idx: i, grp: it.grp ?? grp, state: 7, next: null, delay: 0, cur: -320, target: -320,
        sel: 0, d: 0, artA: 0, titleA: 0, titleS: 1, glowPulse: 0, glowDir: 1, labelOff: it.labelOff || [0, 0] };
      n.artY = depth === 0 && it.kids ? 1.5 : 1.0;
      nodes.push(n);
      n.kids = it.kids ? build(it.kids, n, depth + 1, n.grp) : null;
      return n;
    });
    const top = build(TREE, null, 0, 0);
    const siblings = (n) => (n.parent ? n.parent.kids : top);
    const topOf = (n) => { while (n.parent) n = n.parent; return n; };
    const ancestors = (n) => { const a = []; for (let p = n.parent; p; p = p.parent) a.push(p); return a; };
    // VS needs both controller ports (CODE); the keyboard provides two, so it is always available here
    const enabled = (n) => true;

    const M = {
      cur: null, menu: 0, counter: 0, lcd: intro ? -1 : 0, lcdShut: 0, lcdStep: 0, lcdF: 0, lcdX: 256, idle: 0,
      voiceT: -1, textId: null, text: '', textN: 0, textWait: 0, previewT: 0, fadeIn: 24, phase: 'mask', maskF: 0,
      intro: intro ? { dialRot: Math.PI / 2, dialS: 0, f16y: -224, f15y: -224, f16ph: 0, f15ph: 0, f15wait: 8, started: false, done: false, f: 0 } : null,
      trails: new Map(),
    };
    const setNext = (n, st, delay) => { n.next = st; n.delay = delay; };
    const showKids = (n) => {
      if (!n.kids) return;
      const order = n.bottomUp ? [...n.kids].reverse() : n.kids;
      order.forEach((k, i) => { if (k.state === 7 || k.next === 7) setNext(k, 8, 1 + 4 * i); });
    };
    const kidsShown = (n) => n.kids && n.kids.some((k) => k.state !== 7 || (k.next != null && k.next !== 7));
    const hideKids = (n) => {
      if (!n.kids) return;
      const list = [];
      const walk = (x) => { if (!x.kids) return; for (const k of x.kids) { walk(k); list.push(k); } };
      walk(n);
      const ord = n.bottomUp ? list : list.reverse();
      ord.forEach((k, i) => { if (k.state !== 7) setNext(k, 7, 1 + 4 * i); });
    };
    const makeCurrent = (n) => {
      M.cur = n; n.sel = 0; M.voiceT = 16; M.previewT = 0;
      if (n.state === 8 || n.state === 9) n.state = 10;
    };

    const enterBuild = () => {
      sound.bgm(ADX + 'sysselect.ogg');
      sound.se(0x904);
      wall.reset(); wall.tint = [...GROUP_TINT[0]];
      if (restore) {
        // RESTORE: top level + the path to the last item, 3-frame stagger, shutter open
        const path = []; for (let p = restore; p; p = p.parent) path.unshift(p);
        let d = 1;
        for (const n of top) { n.cur = -320; setNext(n, 8, d); d += 3; }
        for (const p of path) if (p.kids) for (const k of p.kids) { k.cur = -320; setNext(k, 8, d); d += 3; }
        M.cur = null; M.pendingCur = restore; M.lcd = 1; M.lcdShut = 0;
      } else if (!intro) {
        top.forEach((n, i) => { n.state = 0; setNext(n, 1, 1 + 2 * i); });
        M.lcd = 0;
      } else top.forEach((n) => { n.state = 0; });
    };

    // ---- per-frame node update (FUN_00233df0 / FUN_002340d8 and the state handlers)
    const updateNodes = () => {
      for (const n of nodes) {
        if (n.next != null && --n.delay <= 0) {
          const st = n.next; n.next = null;
          if (!((st === 8 || st === 9) && (n.state === 9 || n.state === 10 || n.state === 11))) {
            n.state = st;
            if (st === 1 || st === 8) n.cur = Math.max(n.cur, -320);
          }
        }
      }
      for (const n of nodes) {
        if ([1, 2, 8, 9, 11].includes(n.state)) n.target = 0;
        else if (n.state === 7) n.target = -320;
        else if (n.state === 10) n.target = 24;
        const A = ANCHOR[n.art] || [0, 0];
        if (n.cur < n.target) {
          if (n.target > 0) n.cur = Math.min(n.target, n.cur + 24);
          else { n.cur += (n.target - n.cur) * 0.28; if (Math.abs(n.target - n.cur) < 0.5) n.cur = n.target; }
        } else if (n.cur > n.target) {
          if (n.state === 11) { n.cur += (n.target - n.cur) * 0.15; if (Math.abs(n.target - n.cur) < 0.5) n.cur = n.target; }
          else n.cur = Math.max(n.target, n.cur - 32);
        }
        switch (n.state) {
          case 1: case 8:
            if (n.cur > -96 && n.cur < 0) wall.impulse(20, A[0] + n.cur + 8, A[1]);
            if (n.cur === 0) {
              n.state = n.state === 1 ? 2 : 9;
              if (n.state === 2 && n === top[top.length - 1]) top.forEach((t, i) => setNext(t, 3, 1 + 2 * i));
              if (n.state === 9 && M.pendingCur === n) { M.pendingCur = null; makeCurrent(n); }
            }
            break;
          case 3:
            n.artA = 1; n.state = 4;
            if (n === top[top.length - 1]) [...top].reverse().forEach((t, i) => setNext(t, 5, 1 + i));
            break;
          case 5:
            n.artA = 1; n.state = 6;
            if (n === top[0]) {
              top.forEach((t) => setNext(t, 8, 1));
              M.pendingCur = top[0];
              sound.se(0x802); M.lcd = 1; M.lcdShut = 0;
            }
            break;
          case 10:
            // jumps to +24 in one frame (trail on), next frame settles into 11 with a splash
            if (n.at10) { n.state = 11; n.at10 = false; n.trail = false; wall.impulse(20, A[0] + 8, A[1]); }
            else { n.at10 = true; n.trail = true; }
            break;
          case 11:
            n.sel = Math.min(127, n.sel + 1);
            if (gframe % 30 === 0) wall.impulse(1, A[0], A[1]);
            break;
        }
        if (M.pendingCur === n && (n.state === 8 || n.state === 9 || n.state === 10)) { M.pendingCur = null; makeCurrent(n); }
      }
      // art strip, labels, glows, dim (FUN_002340d8)
      const cur = M.cur, anc = cur ? ancestors(cur) : [];
      for (const n of nodes) {
        if (n === cur || n.state === 3 || n.state === 5) n.artA = 1;
        else if (anc.includes(n)) n.artA = Math.max(0.3, n.artA - 0.02);
        else n.artA = Math.max(0, Math.min(0.7, n.artA - 0.03));
        const related = cur && (siblings(n) === siblings(cur) || n === cur.parent || (cur.parent && n === cur.parent.parent) || n.parent === cur);
        n.d = related || !cur ? Math.max(0, n.d - 1) : Math.min(64, n.d + 1);
        if (n === cur && n.sel >= 127) {
          n.glowPulse += 0.02 * n.glowDir;
          if (n.glowPulse >= 0.85) { n.glowPulse = 0.85; n.glowDir = -1; }
          if (n.glowPulse <= 0) { n.glowPulse = 0; n.glowDir = 1; }
        } else { n.glowPulse = 0; n.glowDir = 1; }
        // titles: the current node and its top-level ancestor
        const showTitle = cur && (n === cur || n === topOf(cur));
        if (M.menu === 4) { n.titleS += (7 - n.titleS) * 0.1; n.titleA = Math.max(0, n.titleA - 0.04); }
        else if (!showTitle) { n.titleA = 0; n.titleS = 1; }
        else if (M.menu === 0) n.titleA = Math.min(0.8, n.titleA + 0.05);
        else if (M.menu === 1 || M.menu === 2) n.titleA = Math.max(0, n.titleA - 0.05);
      }
      // falling tint (only while the current node is settled)
      if (cur && cur.state === 11) {
        const T = GROUP_TINT[cur.grp] || GROUP_TINT[0], t = Math.min(cur.sel / 60, 1);
        for (let k = 0; k < 3; k++) wall.tint[k] = Math.trunc(wall.tint[k] + (T[k] - wall.tint[k]) * t);
      }
    };

    const nodeVisible = (n) => n.state !== 0 && !(n.state === 7 && n.cur <= -320);

    // label / glow colours for a node (sec. 3c)
    const looks = (n) => {
      const cur = M.cur;
      const o = { label: [0.4, 0.4, 0.4, 1], lglow: [1, 1, 1, 0.7], pglow: [0, 0, 0, 0] };
      if (n === cur) {
        if (!enabled(n)) { o.lglow = [0.85, 0.85, 0.85, 1]; }
        else if (n.sel >= 30) { o.label = [0, 0, 0.8, 1]; o.lglow = [1, 1, 1, 1]; }
        else if (n.sel >= 16) { const t = (n.sel - 15) / 15; o.label = [0.4 - 0.4 * t, 0.4 - 0.4 * t, 0.4 + 0.4 * t, 1]; o.lglow = [1, 1, 1, 0.7 + 0.3 * t]; }
        const s = n.sel;
        const pa = n.state !== 11 ? 0 : s === 0 ? 0 : s <= 2 ? s / 3 : s <= 5 ? 1 : s <= 22 ? (23 - s) / 17 : s < 127 ? 0 : n.glowPulse;
        o.pglow = [1, 1, 1, pa];
      } else {
        const k = (64 - n.d) / 64;
        o.pglow = [0, 0, 0, 0.3 * n.d / 64];
        o.lglow = [1, 1, 1, 0.7 * k];
        o.label = [0.4 * k, 0.4 * k, 0.4 * k, 0.2 + 0.8 * k];
      }
      return o;
    };

    // ---- LCD (sec. 6)
    const lcdArrows = () => {
      const c = M.cur;
      if (!c || M.menu !== 0) return [false, false, false, false];
      const sib = siblings(c), i = sib.indexOf(c);
      return [i > 0, i < sib.length - 1, !!c.parent, !!c.kids]; // up, down, left, right
    };
    const updateLcd = () => {
      if (M.lcd === 1) { if (++M.lcdShut >= 7) { M.lcd = 2; M.lcdStep = 0; M.lcdF = 0; M.lcdX = 256; } return; }
      if (M.lcd === 3) { if (--M.lcdShut <= 0) M.lcd = 0; return; }
      if (M.lcd !== 2) return;
      M.lcdF++;
      if (M.idle >= 3600) return;
      const scrollTo = (target) => { if (M.lcdX > target) M.lcdX--; };
      switch (M.lcdStep) {
        case 0: scrollTo(0); if (M.lcdF >= 256) { M.lcdStep = 2; M.lcdF = 0; M.lcdX = 256; } break;
        case 2: scrollTo(-128); if (M.lcdF >= 384) { M.lcdStep = 4; M.lcdF = 0; } break;
        case 4: if (M.lcdF >= 300) { M.lcdStep = 5; M.lcdF = 0; } break;
        case 5: if (M.lcdF >= 300) { M.lcdStep = 6; M.lcdF = 0; } break;
        case 6: if (M.lcdF >= 180) { M.lcdStep = 2; M.lcdF = 0; M.lcdX = 256; } break;
      }
    };
    const clock = () => {
      // PS2 RTC as the game reads it (no timezone conversion): Japan time
      const d = new Date(Date.now() + 9 * 3600e3);
      return [d.getUTCHours(), d.getUTCMinutes()];
    };

    // ---- description text (sec. 5)
    const updateText = () => {
      const c = M.cur;
      if (c && c.state === 11 && M.textId !== c.key && M.menu === 0) { M.textId = c.key; M.text = ''; M.textN = 0; M.textWait = 4; M.textNode = c; }
      if (M.textWait > 0) { if (--M.textWait === 0) M.text = DESC[M.textId] || ''; return; }
      if (M.text && M.textN < M.text.replace(/\|/g, '').length + 3) M.textN++;
    };
    const drawText = () => {
      if (!M.text || M.menu !== 0) return;
      const lines = M.text.split('|');
      const y0 = (M.textNode && M.textNode.depth > 0 ? 154 : 120) + font.dy;
      let k = 0;
      lines.forEach((ln, li) => {
        let x = 496 - font.width(ln);
        for (const c of ln) {
          const age = M.textN - k;
          if (age > 0) font.drawGlyph(ctx, c, x, y0 - 2 + li * 24, Math.min(1, age * 0.25) * 0.8); // MEASURED: text alpha 0.8
          x += font.advance(c); k++;
        }
      });
    };

    // ---- intro (sec. 1c)
    const updateIntro = () => {
      const I = M.intro; if (!I || I.done) return;
      I.f++;
      if (I.f === 1) I.dialS = 1;
      else if (I.dialRot > 0) { I.dialRot -= 0.2; if (I.dialRot <= 0) { I.dialRot = 0; wall.impulse(20, 52, 65); } }
      if (I.dialRot < 0.3) I.started = true;
      const fall = (key, phKey) => {
        let y = I[key], ph = I[phKey];
        if (ph === 0) { y += 32; if (y >= 224) { y = 224; ph = 1; } }
        else if (ph === 1) { y -= 8; if (y <= 200) { y = 200; ph = 2; } }
        else if (ph === 2) { y += 8; if (y >= 224) { y = 224; ph = 3; } }
        I[key] = y; I[phKey] = ph;
      };
      if (I.started) {
        fall('f16y', 'f16ph');
        if (I.f15wait > 0) I.f15wait--; else fall('f15y', 'f15ph');
        wall.impulse(20, 32, I.f16y + 200);
      }
      if (I.dialRot === 0 && I.f16ph === 3 && I.f15ph === 3) {
        I.done = true; M.lcd = 0;
        const d0 = 4; // MEASURED: first plate starts 4 frames after the frames settle
        top.forEach((n, i) => setNext(n, 1, d0 + 2 * i));
      }
    };

    // ---- motion trail (FUN_00261bf8): 42 ghosts over the last 8 positions, ghost k alpha 1/(k+4)
    const trail = (key, on, st) => {
      let t = M.trails.get(key);
      if (!t) { t = []; M.trails.set(key, t); }
      if (!on) { t.length = 0; return []; }
      t.unshift(st); if (t.length > 8) t.length = 8;
      const g = [];
      for (let seg = 0; seg < t.length - 1; seg++) for (let s = 1; s <= 6; s++) {
        const a = t[seg], b = t[seg + 1], u = s / 6, k = seg * 6 + s;
        const lerp = (p) => a[p] + (b[p] - a[p]) * u;
        g.push({ x: lerp('x'), y: lerp('y'), rot: lerp('rot'), s: lerp('s'), a: 1 / (k + 4) });
      }
      return g;
    };

    const S = {
      update() {
        gframe++;
        // NOW LOADING mask then build (sec. 1a): ~44 frames of loading, then a 24-frame fade in
        if (M.phase === 'mask') { if (++M.maskF >= 43) { M.phase = 'run'; enterBuild(); } return; }
        if (M.fadeIn > 0) M.fadeIn--;
        if (gframe % 2 === 0) wall.step();
        if (pad.any()) M.idle = 0; else M.idle++;
        updateIntro();
        updateNodes();
        updateLcd();
        updateText();
        // announcer 16 frames after a node becomes current
        if (M.voiceT > 0 && --M.voiceT === 0 && M.cur) { sound.voice(M.cur.voice); }
        // auto preview of children after 20 frames on a node
        const c = M.cur;
        if (c && M.menu === 0) {
          M.previewT++;
          if (M.previewT === 20 && c.kids && !kidsShown(c)) showKids(c);
        }
        // menu states (sec. 1b)
        if (M.menu === 3) { M.menu = 4; M.counter = 0; }
        else if (M.menu === 4) {
          M.counter++;
          if (M.counter === 10) wall.impulseAt(23, 20, 20);
          if (M.counter >= (M.cur.fast ? 21 : 101)) this.leaveTo(M.cur);
          return;
        } else if (M.menu === 1) { if (!nodes.some(nodeVisible) || ++M.counter > 40) { M.menu = 2; M.counter = 0; } return; }
        else if (M.menu === 2) { if (++M.counter >= 30) { sound.stopMusic(0.3); go(title()); } return; }
        if (M.menu !== 0 || !c) return;
        // input (sec. 7)
        const sib = siblings(c), i = sib.indexOf(c);
        const up = pad.rep('up'), down = pad.rep('down');
        if ((up || down) && !(up && down)) {
          const j = i + (up ? -1 : 1);
          if (j >= 0 && j < sib.length) {
            c.state = 9; hideKids(c); c.sel = 0;
            M.cur = null; M.pendingCur = sib[j]; setNext(sib[j], 10, 0); // MEASURED: same frame
            sound.se(0x802);
          }
          return;
        }
        const settled = c.state === 11;
        if (settled && !c.kids && (pad.edge('cross') || pad.edge('circle'))) {
          if (!enabled(c)) return;
          M.menu = 3; sound.se(0x903);
          nodes.forEach((n, k) => { if (n.state !== 7) setNext(n, 7, 1); });
          M.lcd = 3; wall.impulseAt(23, 20, 20);
          return;
        }
        if (settled && c.kids && (pad.rep('right') || pad.rep('cross') || pad.rep('circle'))) {
          if (!kidsShown(c)) showKids(c);
          c.state = 9; c.sel = 0;
          M.cur = null; M.pendingCur = c.kids[0];
          sound.se(0x802);
          return;
        }
        if (settled && c.parent && (pad.rep('left') || pad.rep('tri') || pad.rep('square'))) {
          hideKids(c); c.state = 9; c.sel = 0;
          M.cur = null; M.pendingCur = c.parent; setNext(c.parent, 10, 0);
          sound.se(0x802);
          return;
        }
        if (!c.parent && (pad.edge('tri') || pad.edge('square'))) {
          M.menu = 1; M.counter = 0; M.lcd = 3;
          nodes.forEach((n) => { if (n.state !== 7) setNext(n, 7, 1); });
        }
      },
      leaveTo(item) {
        const modes = { arcade: 'Arcade', vs: 'Versus', kumite: 'Kumite', free: 'Free training' };
        if (item.go && modes[item.go]) { const under = () => this.draw(); go(loading({ next: () => go(charSelect({ mode: item.go, returnTo: item })) })); scene.under = under; }
        else go(mainMenu({ restore: item }));
      },
      draw() {
        if (M.phase === 'mask') {
          // fade to (240,240,240) happened on the title; loading screen with the NOW LOADING tiles
          fill('rgb(240,240,240)');
          ctx.save(); ctx.globalAlpha = Math.min(1, M.maskF * 4 / 128); ctx.imageSmoothingEnabled = false; ctx.drawImage(nowLoading, 328, 344, 256, 128); ctx.restore();
          return;
        }
        // bucket 0: wallpaper mesh, white rects, right arc f28 (alpha 0.8), titles
        wall.render();
        ctx.drawImage(wall.cv, 0, 0);
        ctx.fillStyle = 'rgba(255,255,255,' + 30 / 128 + ')';
        ctx.fillRect(0, 0, 512, 144); ctx.fillRect(0, 144, 496, 48); ctx.fillRect(0, 192, 456, 128); ctx.fillRect(0, 320, 376, 128);
        L_wk.draw(ctx, 28, { a: 0.8 });
        for (const n of nodes) {
          if (n.titleA <= 0) continue;
          const tx = 256 + n.title[0], ty = 224 + n.title[1];
          L_ti.draw(ctx, n.label, { x: tx + 12, y: ty + 8, r: 0, g: 0, b: 0, a: n.titleA * 0.125, s: n.titleS, filter: true });
          L_ti.draw(ctx, n.label, { x: tx, y: ty, a: n.titleA, s: n.titleS, filter: true });
        }
        // node sprites by depth with masks (buckets 1..7)
        // MEASURED: overlapping plates show the upper item in front, i.e. nodes are inserted bottom-up
        const drawNodeBucket = (c2, list, part) => {
          for (const n of [...list].reverse()) {
            if (!nodeVisible(n)) continue;
            const ax = 256 + n.cur, ay = 224 + n.artY;
            const lk = looks(n);
            const blink = M.menu === 4 && n === M.cur && (M.counter & 2);
            if (part === 'plate') L_wk.draw(c2, n.plate, { x: ax, y: 224 });
            else if (part === 'art') {
              const dis = !enabled(n) ? 0.6 : 1;
              const tr = trail('art' + n.key, n.trail && n.artA > 0.1, { x: ax, y: ay, rot: 0, s: 1 });
              for (const g of tr) L_pla2.draw(c2, n.art, { x: g.x, y: g.y, a: g.a * n.artA, r: dis, g: dis, b: dis });
              L_pla2.draw(c2, n.art, { x: ax, y: ay, a: blink ? 0 : n.artA, r: dis, g: dis, b: dis });
            } else {
              const [pr, pg, pb, pa] = lk.pglow;
              L_pla3.draw(c2, n.art, { x: ax, y: ay, a: pa, r: pr, g: pg, b: pb });
              const lx = ax + n.labelOff[0], ly = ay + 2 + n.labelOff[1];
              L_nab.draw(c2, n.label, { x: lx, y: ly, a: lk.lglow[3], r: lk.lglow[0], g: lk.lglow[1], b: lk.lglow[2] });
              L_na.draw(c2, n.label, { x: lx, y: ly, a: lk.label[3], r: lk.label[0], g: lk.label[1], b: lk.label[2] });
            }
          }
        };
        const masked = (list, maskFrame) => {
          for (const part of ['plate', 'art', 'glow']) {
            lctx.clearRect(0, 0, W, H);
            drawNodeBucket(lctx, list, part);
            lctx.save(); lctx.globalCompositeOperation = 'destination-out'; L_msk.draw(lctx, maskFrame, { mask: 'm' }); lctx.restore();
            ctx.drawImage(layer, 0, 0);
          }
        };
        masked(nodes.filter((n) => n.depth === 2), 2);
        masked(nodes.filter((n) => n.depth === 1), 0);
        for (const part of ['plate', 'art', 'glow']) drawNodeBucket(ctx, top, part);
        // bucket 8: description text, dial, left frames, LEDs, triangles, shutter
        drawText();
        const I = M.intro;
        const dialSt = { x: 52, y: 65, rot: I ? I.dialRot : 0, s: I ? I.dialS : 1 };
        for (const g of trail('dial', I && !I.done && I.f > 0, dialSt)) L_wk.draw(ctx, 14, { x: g.x, y: g.y, rot: g.rot, s: g.s, a: g.a });
        L_wk.draw(ctx, 14, dialSt);
        const f16y = I && !I.done ? I.f16y : 224, f15y = I && !I.done ? I.f15y : 224;
        for (const g of trail('f16', I && !I.done && I.started, { x: 256, y: f16y, rot: 0, s: 1 })) L_wk.draw(ctx, 16, { x: 256, y: g.y, a: g.a });
        L_wk.draw(ctx, 16, { y: f16y });
        for (const g of trail('f15', I && !I.done && I.started, { x: 256, y: f15y, rot: 0, s: 1 })) L_wk.draw(ctx, 15, { x: 256, y: g.y, a: g.a });
        L_wk.draw(ctx, 15, { y: f15y });
        const arrows = lcdArrows();
        [17, 19, 20, 18].forEach((f, k) => { if (arrows[k]) L_wk.draw(ctx, f); });
        const c = M.cur;
        if (c && c.kids && !kidsShown(c) && c.sel < 30 && (c.sel & 6) === 6) {
          const A = ANCHOR[c.art];
          L_wk.draw(ctx, 30, { x: A[0] + 24, y: A[1] - 10, a: 0.4 });
          L_wk.draw(ctx, 31, { x: A[0] + 24, y: A[1] - 10, a: 0.4, r: 1, g: 1, b: 0 });
        }
        if (M.lcd === 1 || M.lcd === 3) { if (M.lcdShut > 0) L_wk.draw(ctx, 20 + M.lcdShut); }
        else if (M.lcd === 2) L_wk.draw(ctx, 27);
        // bucket 9: LCD glyphs clipped to the window (mask f1 inverted), bucket 10: clock
        if (M.lcd === 2) {
          const ga = M.lcdF & 1 ? 1 : 0.9;
          lctx.clearRect(0, 0, W, H);
          let clockOn = false;
          if (M.idle >= 3600) { const z = Math.floor((M.idle - 3600) / 64) % 4; if (z < 3) L_den.draw(lctx, 10 + z, { a: ga }); }
          else switch (M.lcdStep) {
            case 0: L_den.draw(lctx, 6, { x: M.lcdX, a: ga }); break;
            case 2: L_den.draw(lctx, 7, { x: M.lcdX, a: ga }); break;
            case 4: { const n = M.lcdF; L_den.draw(lctx, n & 64 ? 31 : (n % 256) < 128 ? 0 : 1, { a: ga }); break; }
            case 5: { const a = lcdArrows(); [2, 4, 5, 3].forEach((f, k) => { if (a[k]) L_den.draw(lctx, f, { a: ga }); }); break; }
            case 6: clockOn = true; break;
          }
          lctx.save(); lctx.globalCompositeOperation = 'destination-in';
          L_msk.draw(lctx, 1, { mask: 'inv' });
          lctx.restore();
          ctx.drawImage(layer, 0, 0);
          if (clockOn) {
            const [hh, mm] = clock();
            const d = [Math.floor(hh / 10), hh % 10, Math.floor(mm / 10), mm % 10];
            [16, 32, 53, 69].forEach((x, k) => L_den.draw(ctx, 16 + d[k], { x, y: 54, a: ga }));
            L_den.draw(ctx, 26, { x: 46, y: 54, a: ga });
          }
        }
        if (M.fadeIn > 0) fill('rgb(240,240,240)', M.fadeIn / 24);
        if (M.menu === 2) fill('rgb(240,240,240)', M.counter / 30);
      },
    };
    return S;
  };

  // ================================================================ fades and NOW LOADING (docs/menu_selector.md sec. 7)

  // Grey (240) fade-out, then the NOW LOADING crossword (alpha +4/128 per frame) for `hold` frames.
  const loading = ({ hold = 85, next, fadeOut = 30 }) => ({
    update() { if (this.f >= fadeOut + hold) next(); },
    draw() {
      if (this.f < fadeOut) { this.under?.(); fill('rgb(240,240,240)', this.f / fadeOut); return; }
      fill('rgb(240,240,240)');
      const a = Math.min(1, (this.f - fadeOut) * 4 / 128);
      ctx.save(); ctx.globalAlpha = a; ctx.imageSmoothingEnabled = false; ctx.drawImage(nowLoading, 328, 344, 256, 128); ctx.restore();
    },
  });

  // ================================================================ character select (docs/menu_selector.md)

  // grid (row, col) -> char id (SEL order: AKI SAR LAU SHU JEF PAI JAC KAG LIO WOL AOI LEI VAN DUR)
  const GRID = [[13, 0, 5, 2, 9, 4, 7], [12, 1, 6, 3, 8, 10, 11]];
  const LOCKED = new Set([13]); // Dural: VS only, when unlocked
  // portrait slot offsets (T2,T3) per char for face / body of the _1p art (table 0x4537b0)
  const PT = { dur: [[24, -8], [145, -162]], aki: [[0, 0], [125, -172]], pai: [[12, 0], [144, -180]], lau: [[10, 0], [114, -191]],
    wol: [[28, 0], [141, -190]], jef: [[28, 0], [141, -178]], kag: [[35, 0], [143, -178]], van: [[29, 0], [152, -165]],
    sar: [[40, 0], [128, -196]], jac: [[6, 0], [138, -178]], shu: [[32, 0], [132, -174]], lio: [[34, 0], [142, -169]],
    aoi: [[36, 0], [123, -192]], lei: [[26, 0], [129, -178]] };
  const clamp01 = (v) => Math.max(0, Math.min(1, v));
  const page = canvas2d(512, 320), pctx = page.getContext('2d');
  // one portrait slot (face K=96 frame 0, body K=-70 frame 1) rendered into the 512x320 page,
  // drawn as one quad stretched to 352 rows (the game's 1.1 vertical stretch)
  const drawPortrait = (code, body, x, y, a, sc = 1) => {
    const L = portraits[code]?.['1p'];
    if (!L || a <= 0) return;
    const K = body ? -70 : 96, [T2, T3] = PT[code][body ? 1 : 0];
    pctx.clearRect(0, 0, 512, 320);
    L.draw(pctx, body ? 1 : 0, { x: 256, y: 224 + K });
    const CX = 244 + x + T2, CY = 320 + y + T3;
    ctx.save(); ctx.globalAlpha = a; ctx.imageSmoothingEnabled = true;
    ctx.translate(CX, CY); ctx.scale(sc, sc);
    ctx.drawImage(page, 0, 0, 512, 320, -256, -(224 + K), 512, 352);
    ctx.restore();
  };

  // portrait slot offsets (T2,T3) for the _2p art
  const PT2 = { dur: [[24, -8], [145, -156]], aki: [[16, 0], [124, -176]], pai: [[24, 0], [138, -185]], lau: [[-2, 0], [114, -170]],
    wol: [[8, 0], [135, -192]], jef: [[8, 0], [126, -178]], kag: [[6, 0], [164, -181]], van: [[8, 0], [132, -164]],
    sar: [[12, 0], [141, -169]], jac: [[18, 0], [138, -183]], shu: [[27, 0], [122, -198]], lio: [[24, 0], [114, -180]],
    aoi: [[13, 0], [120, -186]], lei: [[32, 0], [129, -183]] };
  const MUSIC = { WAV: 'new_stage', ARE: 'arena', CAV: 'cave', NYC: 'city', CAS: 'castle', UMI: 'island', NOH: 'shrine', HBR: 'harbor',
    SUI: 'aquarium', YAM: 'temple', DJO: 'gymnasium', ROM: 'colosseum', BAN: 'greatwall', GDN: 'garden' };
  // Stage grid (table 0x317f00): id = label frame (layer 7) and thumbnail id+1 (layer 1; the Palace art is f12)
  const STAGES = [
    ['new', 7, 12, 'WAV'], ['are', 22, 23, 'ARE'], ['cav', 20, 21, 'CAV'], ['nyc', 1, 2, 'NYC'], ['cas', 2, 3, 'CAS'], ['umi', 5, 6, 'UMI'], ['noh', 21, 22, 'NOH'],
    ['hbr', 19, 20, 'HBR'], ['sui', 3, 4, 'SUI'], ['yam', 4, 5, 'YAM'], ['djo', 16, 17, 'DJO'], ['rom', 0, 1, 'ROM'], ['ban', 23, 24, 'BAN'], ['gdn', 17, 18, 'GDN'],
  ].map(([bak, id, thumb, arena]) => ({ bak, id, thumb, arena }));
  const stageAt = (c, r) => STAGES[r * 7 + c];
  const bakImg = {};
  STAGES.forEach((st) => loadImg(`${IMG}sel/_sel_st_bak_${st.bak}.png`).then((im) => { bakImg[st.bak] = im; }));
  let lastStage = [3, 0]; // CODE: initial stage entry = City
  const lastPick = [[0, 1], [6, 1]]; // CODE: initial picks VANESSA (1P), LEI-FEI (2P)

  // one portrait slot rendered to the 512x320 page and drawn as one quad 352*sy tall (CODE FUN_00230eb0)
  const drawPortraitP = (code, side, body, x, y, a, sx, sy, isP2, split) => {
    const L = portraits[code]?.[side];
    if (!L || a <= 0) return;
    const K = body ? -70 : 96, [T2, T3] = (side === '2p' ? PT2 : PT)[code][body ? 1 : 0];
    pctx.clearRect(0, 0, 512, 320);
    L.draw(pctx, body ? 1 : 0, { x: 256, y: 224 + K });
    const CX = 244 + x + T2 * sx + (split ? -180 * sx + (isP2 ? 64 : 0) : 0), CY = 320 + y + T3 * sy;
    ctx.save(); ctx.globalAlpha = a; ctx.imageSmoothingEnabled = true;
    ctx.translate(CX, CY); ctx.scale(sx, sy);
    ctx.drawImage(page, 0, 0, 512, 320, -256, -(224 + K), 512, 352);
    ctx.restore();
  };

  // per-player selector state (docs/menu_selector.md sec. 1b)
  const newPlayer = (p, cell, active) => ({ p, cell: [...cell], t: 0, b: 0, c: 0, pulse: 0.7, pulseDir: -1, dir: 0, decided: !active, active,
    body: { s: 0 }, face: { s: 0 }, given: 0, family: 0, ringA: 0.5, ringB: 0.2, dr: [0.3, 0.3, 0.3], c12: false });
  const charOf = (P) => GRID[P.cell[1]][P.cell[0]];
  const stepPlayer = (P) => {
    const t = P.t;
    if (P.c > 0) P.c--;
    if (P.b > 0) { P.b--; if (!P.c12 && P.decided) { P.c = 12; P.c12 = true; } }
    if (!P.decided && P.c <= 0) {
      P.pulse += 0.012 * P.pulseDir;
      if (P.pulse <= 0.2) { P.pulse = 0.2; P.pulseDir = 1; } else if (P.pulse >= 0.7) { P.pulse = 0.7; P.pulseDir = -1; }
    }
    if (!P.decided) {
      if (t === 4) P.body.s = 112; else if (t > 4) P.body.s = t - 4 < 12 ? P.body.s - Math.trunc(P.body.s / 4) : Math.max(0, P.body.s - 1);
      if (t === 10) P.face.s = -136; else if (t > 10) P.face.s = t - 10 < 16 ? P.face.s - Math.trunc(P.face.s / 4) : Math.min(0, P.face.s + 1);
      if (t === 26) P.given = 48; else if (t > 26) P.given = t - 26 < 8 ? P.given - Math.trunc(P.given / 4) : Math.max(0, P.given - 1);
      if (t === 44) P.family = -34; else if (t > 44) P.family = t - 44 < 10 ? P.family - Math.trunc(P.family / 4) : Math.min(0, P.family + 1);
      const e = t - 14;
      if (e === 0) P.ringA = 0.5; else if (e > 0 && e <= 60) P.ringA = e < 18 ? P.ringA + (2 - P.ringA) / 16 : Math.min(2, P.ringA + 0.01);
      const e2 = t - 4;
      if (e2 === 0) P.ringB = 0.2; else if (e2 > 0 && e2 <= 60) P.ringB = e2 < 18 ? P.ringB + (0.8 - P.ringB) / 20 : Math.min(0.8, P.ringB + 0.01);
    } else {
      [89, 81, 73].forEach((o, i) => {
        const e = o - P.b;
        if (e <= 0) P.dr[i] = 0.3; else if (e <= 40) P.dr[i] = e < 20 ? P.dr[i] + (2 - P.dr[i]) * 0.0625 : Math.min(2, P.dr[i] + 0.01);
      });
    }
  };
  // layout per player: single (384,224) s 1; split (both players) P1 (176,242), P2 (368,242), s 0.75 (CODE)
  const baseOf = (P, split) => (split ? (P.p ? [368, 242, 0.75] : [176, 242, 0.75]) : [384, 224, 1]);
  const colOf = (P) => (P.p ? { r: 0, g: 0, b: 1 } : { r: 1, g: 0, b: 0 });

  // portraits (prio 1)
  const drawPlayerPortrait = (P, split, loaded) => {
    if (!loaded) return;
    const code = SEL[charOf(P)], side = P.p ? '2p' : '1p';
    const [, , s] = baseOf(P, split), mir = P.p && split ? -1 : 1;
    const sx = s * mir, sy = s, t = P.t, b = P.b, k = 90 - b;
    const dp = (body, x, y, a, z = 1) => drawPortraitP(code, side, body, x * mir, y, a, sx * z, sy * z, P.p === 1, split);
    if (!P.decided) {
      if (t < 3) return;
      dp(true, P.body.s, 0, clamp01((t - 4) / 10));
      dp(false, P.face.s, 0, clamp01((t - 10) / 20));
    } else {
      dp(true, 0, 0, b > 0 ? clamp01((b - 45) / 45) : 0);
      const a1 = k < 3 ? 1 - k / 3 : clamp01((k - 3) / 37), g = clamp01((1 - k / 40) * 0.35);
      dp(false, 0, 0, a1);
      if (k <= 40) dp(false, -18 * s * (k / 40), -20 * s * (k / 40), g, 1 + 0.2 * k / 40);
      dp(false, 0, 0, g);
    }
  };
  // red / blue blocks, line, ring, flare, names (prio 5)
  const drawPlayerName = (P, split) => {
    const ch = charOf(P), [Bx, By, s] = baseOf(P, split), t = P.t, b = P.b, k = 90 - b, col = colOf(P);
    const blk = { ...col, a: 0.3 };
    const s1 = P.decided ? 9 : clamp01((t - 10) / 16) * 9, s2 = P.decided ? 7.5 : clamp01((t - 26) / 18) * 7.5;
    if (s1 > 0) SE_L[2].draw(ctx, 29, { ...blk, x: Bx - 48 * s, y: By, s: s1 * s });
    if (s2 > 0) SE_L[2].draw(ctx, 29, { ...blk, x: Bx - 6 * s, y: By + 46 * s, s: s2 * s });
    const ls = P.decided ? 16 : clamp01(t / 44) * 16;
    if (ls > 0) SE_L[2].draw(ctx, 28, { ...blk, x: Bx + 50 * s, y: By + 20 * s, sx: ls * s, sy: 2 * s });
    if (!P.decided && t < 26) SE_L[2].draw(ctx, 30, { x: Bx - 48 * s, y: By, a: 0.3, s: ((1 - clamp01(t / 26)) * 1.5 + 1) * s });
    if (P.decided && b > 50) {
      const e = k < 7 ? k / 7 : k <= 33 ? 1 : (40 - k) / 7;
      ctx.save(); ctx.globalCompositeOperation = 'lighter';
      SE_L[5].draw(ctx, 0, { x: Bx + (-48 + 185.6 * k / 40 - 16) * s, y: By + 35 * s, a: 0.3, s: e * s, filter: true });
      ctx.restore();
    }
    const F = P.decided && b > 50 ? (k < 20 ? 1 - k / 20 : (k - 20) / 20) : 1;
    const gA = (P.decided ? 1 : clamp01((t - 26) / 18)) * F, fA = (P.decided ? 1 : clamp01((t - 44) / 22)) * F;
    const name3 = (f, x, y, A) => {
      if (A <= 0) return;
      y += 1; // MEASURED: names sit 1 px lower than the layout says
      SE_L[2].draw(ctx, f, { x: x + 4 * s, y: y + 4 * s, r: 0.5, g: 0.5, b: 0.5, a: A * 0.3, s, filter: true });
      SE_L[2].draw(ctx, f, { x: x + 2 * s, y: y + 2 * s, a: A, s, filter: true });
      SE_L[2].draw(ctx, f, { x, y, r: 0, g: 0, b: 0, a: A, s, filter: true });
    };
    name3(2 * ch, Bx + (P.given - 80) * s, By - 24 * s, gA);
    name3(2 * ch + 1, Bx + (P.family + 80) * s + 22, By + 32 * s + 4, fA);
  };
  // circles (prio 7)
  const drawPlayerCircles = (P, split) => {
    const cA = split ? (P.p ? [420, 175] : [124, 175]) : [256, 194], cB = split ? (P.p ? [359, 106] : [185, 106]) : [345, 97];
    const t = P.t, b = P.b;
    if (!P.decided) {
      const e = t - 14, e2 = t - 4;
      if (e >= 0 && e <= 60) SE_L[8].draw(ctx, 0, { x: cA[0], y: cA[1], s: P.ringA, a: 1 - e / 60, filter: true });
      if (e2 >= 0 && e2 <= 60) SE_L[8].draw(ctx, 0, { x: cB[0], y: cB[1], s: P.ringB, a: 1 - e2 / 60, filter: true });
    } else {
      [89, 81, 73].forEach((o, i) => {
        const e = o - b;
        if (e < 0 || e > 40) return;
        SE_L[8].draw(ctx, 0, { x: cA[0], y: cA[1], s: P.dr[i], a: e < 20 ? 0.7 : 1 - e / 40, filter: true });
      });
    }
  };
  // cursor ring + tag (prio 11 / 12); shared = both cursors on one cell
  const drawCursorP = (P, shared) => {
    const [c, r] = P.cell;
    const X = 92 + 65 * c, Y = 367.5 + 48 * r;
    const col = colOf(P);
    const ring = (x, y, a, s = 1, rot = 0) => (shared
      ? SE_L[4].draw(ctx, 5, { x: x - 20, y: y - 20, a, s, rot })
      : SE_L[4].draw(ctx, 0, { x: x - 20, y: y - 20, a, s, rot, ...col }));
    const tag = (x, y) => SE_L[4].draw(ctx, P.p ? 2 : 1, { x: x - 20, y: y - 20, a: 1 }); // MEASURED: the tag stays opaque
    const cc = P.c;
    if (cc > 26) {
      const sign = P.dir & 5 ? -1 : 1;
      const ddx = P.dir === 4 ? 65 : P.dir === 8 ? -65 : 0, ddy = P.dir === 1 ? 48 : P.dir === 2 ? -48 : 0;
      for (let i = 0; i < 6; i++) {
        const d = cc - 26 - i;
        if (d < 0) break;
        const px = X + ddx * d / 12, py = Y + ddy * d / 12;
        ring(px, py, 0.5 - 0.05 * i, Math.abs(d - 6) * 0.5 / 6 + 0.5, sign * (d / 12) * Math.PI);
        tag(px, py);
      }
    } else if (cc > 0) {
      ring(X, Y, cc >= 6 ? 0.3 + 0.4 * (26 - cc) / 20 : 0.7);
      ring(X, Y, (1 - Math.abs(13 - cc) / 13) * 0.5, 1 + (26 - cc) * 0.5 / 26);
      tag(X, Y);
    } else {
      ring(X, Y, P.decided ? 0.7 : P.pulse); tag(X, Y);
    }
  };
  const moveCursor = (P, dc, dr, blocked) => {
    let [c, r] = P.cell;
    do { c = (c + dc + 7) % 7; r = (r + dr + 2) % 2; } while (blocked(c, r));
    if (c === P.cell[0] && r === P.cell[1]) return false;
    P.dir = dc < 0 ? 4 : dc > 0 ? 8 : dr < 0 ? 1 : 2;
    P.cell = [c, r]; P.c = 38; P.pulse = 0.7; P.pulseDir = -1; P.t = 0;
    sound.play(SND + 'se_system/000.ogg', 85 / 127); // SE 0x353 -> se_system seq 0
    return true;
  };
  const readMove = (q) => (q.rep('left') ? [-1, 0] : q.rep('right') ? [1, 0] : q.rep('up') ? [0, -1] : q.rep('down') ? [0, 1] : null);
  const drawTimer = (v) => {
    v = Math.max(0, v);
    if (v >= 600) { SE_L[6].draw(ctx, Math.floor(v / 600) % 10, { x: 34, y: 280 }); SE_L[6].draw(ctx, Math.floor(v / 60) % 10, { x: 50, y: 280 }); }
    else SE_L[6].draw(ctx, Math.floor(v / 60) % 10, { x: 44, y: 280 });
  };
  const drawFooter = () => {
    ctx.save();
    ctx.fillStyle = 'rgba(0,0,0,0.5)'; ctx.fillRect(127, 421, 258, 18);
    const gl = ctx.createLinearGradient(127, 0, 95, 0); gl.addColorStop(0, 'rgba(0,0,0,0.5)'); gl.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = gl; ctx.fillRect(95, 421, 32, 18);
    const gr = ctx.createLinearGradient(385, 0, 417, 0); gr.addColorStop(0, 'rgba(0,0,0,0.5)'); gr.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = gr; ctx.fillRect(385, 421, 32, 18);
    ctx.restore();
    // "lc font 1": the small set of _asc_font, proportional (MEASURED: ink + 2 px, space 8, 0.875 high)
    ascSmall.draw(ctx, 'SELECT BUTTON : MENU', 130, 425, { r: 1, g: 1, b: 1, scale: 1, sy: 0.875, set: 1, prop: true, gap: 2, space: 8 });
  };
  const startFight = (opts, codes, arenaCode) => {
    const fi = (c) => fighters[SEL.indexOf(c)];
    const arena = arenas.find((a) => a.code === arenaCode) || arenas[0];
    sound.stopMusic(0.2);
    if (startMatch && fi(codes[0]) && fi(codes[1]) && arena) {
      startMatch({ p1: fi(codes[0]), p2: fi(codes[1]), arena, bgm: ADX + MUSIC[arena.code] + '.ogg', audio: snd, mode: opts.mode,
        onExit: () => { if (alive) go(mainMenu({ restore: opts.returnTo })); } });
    }
    go(mainMenu({ restore: opts.returnTo }));
  };

  // ---------------- character select: 1 player (Arcade etc.) or 2 players (VS, split layout)
  const charSelect = (opts) => {
    const vs = opts.mode === 'vs';
    const players = [newPlayer(0, lastPick[0], true), newPlayer(1, lastPick[1], vs)];
    const split = vs;
    const S = {
      players, timer: 5940, phase: 'select', fade: 24, frameCnt: 0, hold: 0,
      code(i = 0) { return SEL[charOf(players[i])]; },
      enter() { sound.bgm(''); },
      update() {
        this.frameCnt++;
        if (this.fade > 0) this.fade--;
        if (this.frameCnt === 15) sound.bgm(ADX + 'selector1.ogg');
        if (this.phase === 'select') {
          this.timer--;
          players.forEach((P) => {
            if (!P.active || P.decided) return;
            const q = padN[P.p];
            let moved = false;
            const mv = P.c < 32 && readMove(q);
            if (mv) moved = moveCursor(P, mv[0], mv[1], (c, r) => LOCKED.has(GRID[r][c]));
            if (!moved) P.t++;
            if (q.edge('cross') || q.edge('circle') || q.edge('square') || this.timer <= 0) {
              P.decided = true; P.b = 90; sound.play(SND + 'se_system/001.ogg', 1); // SE 0x352 -> se_system seq 1
              lastPick[P.p] = [...P.cell];
            }
          });
          if (players.every((P) => P.decided)) { this.phase = 'decide'; this.hold = 92; } // MEASURED: fade starts 92 f after the confirm
        } else if (this.phase === 'decide') {
          players.forEach((P) => { if (P.active) P.t++; });
          if (--this.hold <= 0) this.leave();
        }
        players.forEach((P) => { if (P.active) stepPlayer(P); });
      },
      leave() {
        const p1 = this.code(0);
        let p2 = this.code(1);
        if (!vs) { const pool = SEL.filter((x) => x !== p1 && x !== 'dur'); p2 = pool[Math.floor(Math.random() * pool.length)]; }
        if (vs) {
          // VS: 30-frame grey fade, then stage select (CODE: VS stage select on)
          const from = this, picks = players.map((P) => ({ ...P, cell: [...P.cell], b: 0 }));
          go({ update() { if (this.f >= 30) go(stageSelect({ ...opts, picks })); }, draw() { from.draw(); fill('rgb(240,240,240)', this.f / 30); } });
          return;
        }
        go(loading({ next: () => startFight(opts, [p1, p2], STAGES[Math.floor(Math.random() * STAGES.length)].arena) }));
        scene.under = () => this.draw();
      },
      draw() {
        fill('#fff');
        if (this.frameCnt >= 14) {
          // MEASURED: starts 14 frames into the fade-in, 30 fps (the 60 stored frames are a 30-frame loop twice)
          const im = sky[Math.floor((this.frameCnt - 14) / 2) % sky.length];
          if (im) {
            ctx.save(); ctx.imageSmoothingEnabled = false; ctx.drawImage(im, 0, 0, 512, 256);
            ctx.globalCompositeOperation = 'lighter'; ctx.globalAlpha = 2 / 128; ctx.drawImage(im, 0, 0, 512, 256); ctx.restore();
          }
        }
        const act = players.filter((P) => P.active);
        // MEASURED: the first portrait file finishes loading 46 frames after the fade-in starts
        const loaded = this.frameCnt >= 46;
        act.forEach((P) => drawPlayerPortrait(P, split, loaded));
        // profile only in the single layout
        const P0 = players[0], ch0 = charOf(P0);
        if (!split && SEL[ch0] !== 'dur' && ch0 < SE_L[3].n) {
          const pa = clamp01((P0.t - 10) / 40);
          SE_L[3].draw(ctx, ch0, { x: 139, y: 19, a: pa }); // MEASURED: white first, black on top
          SE_L[3].draw(ctx, ch0, { x: 138, y: 18, r: 0, g: 0, b: 0, a: pa });
        }
        SE_L[0].draw(ctx, 16, { x: 256 + (split ? -80 : 0), a: 0.5 });
        if (split) SE_L[0].draw(ctx, 15, { x: 254, y: 224 });
        act.forEach((P) => drawPlayerName(P, split));
        ctx.save(); act.forEach((P) => drawPlayerCircles(P, split)); ctx.restore();
        SE_L[0].draw(ctx, 0);
        // highlight faces (blink 4/4 frames during the decide countdown)
        act.forEach((P) => {
          const other = act.find((Q) => Q !== P && Q.cell.join() === P.cell.join());
          const b = other ? (players[0].b || players[1].b) : P.b;
          if (b > 0 && !(this.frameCnt & 4)) return;
          const ch = charOf(P), [c, r] = P.cell;
          SE_L[0].draw(ctx, ch + 1, { x: 41 + 65 * c - (ch === 1 || ch === 9 ? 1 : 0), y: 323 + 47 * r });
        });
        SE_L[0].draw(ctx, 19);
        if (this.phase === 'select') drawTimer(this.timer);
        SE_L[0].draw(ctx, 17);
        const shared = act.length === 2 && act[0].cell.join() === act[1].cell.join();
        act.forEach((P) => drawCursorP(P, shared));
        drawFooter();
        if (this.fade > 0) fill('rgb(240,240,240)', this.fade / 24);
      },
    };
    return S;
  };

  // ---------------- stage select (VS). docs/menu_selector.md sec. 1d and 6
  const stageSelect = (opts) => {
    const picks = opts.picks || [newPlayer(0, lastPick[0], true), newPlayer(1, lastPick[1], true)];
    picks.forEach((P) => { P.decided = true; P.b = 0; });
    const C = newPlayer(0, lastStage, true); // chooser cursor (1P)
    const S = {
      timer: 5940, fade: 24, frameCnt: 0, pcount: 120, old: null, decided: false, k: 0, hold: 0,
      st() { return stageAt(C.cell[0], C.cell[1]); },
      update() {
        this.frameCnt++;
        if (this.fade > 0) this.fade--;
        if (this.pcount < 120) this.pcount++;
        if (!this.decided) {
          this.timer--;
          const prev = this.st(), q = padN[0];
          const mv = C.c < 32 && readMove(q);
          if (mv && moveCursor(C, mv[0], mv[1], () => false)) { this.old = prev; this.pcount = 0; }
          if (q.edge('cross') || q.edge('circle') || q.edge('square') || this.timer <= 0) {
            this.decided = true; this.hold = 90; this.k = 0; C.decided = true; C.b = 90;
            sound.play(SND + 'se_system/001.ogg', 1); lastStage = [...C.cell];
          }
        } else {
          this.k++;
          if (--this.hold <= 0) {
            const codes = picks.map((P) => SEL[charOf(P)]), arena = this.st().arena;
            go(loading({ next: () => startFight(opts, codes, arena) }));
            const from = this; scene.under = () => from.draw();
            return;
          }
        }
        stepPlayer(C);
      },
      draw() {
        fill('#fff');
        // previews (prio 1): cross-fade over 20 frames after a move
        const pv = (st, a) => { const im = st && bakImg[st.bak]; if (im && a > 0) { ctx.save(); ctx.globalAlpha = a; ctx.drawImage(im, 0, 0, 512, 256); ctx.restore(); } };
        const p = this.pcount, cur = this.st();
        if (this.decided) { const k = this.k; pv(cur, k < 10 ? (10 - k) / 10 : clamp01(1 - (90 - k) / 80)); }
        else if (p < 3 && this.old) pv(this.old, 1);
        else if (p < 20 && this.old) { pv(cur, p / 20); pv(this.old, 1 - p / 20); }
        else pv(cur, 1);
        // the chosen fighters stay on screen
        picks.forEach((P) => drawPlayerPortrait(P, true, true));
        SE_L[0].draw(ctx, 16, { x: 176, a: 0.5 });
        SE_L[0].draw(ctx, 15, { x: 254, y: 224 });
        picks.forEach((P) => drawPlayerName(P, true));
        // stage label (prio 6): haze, name in black, frame
        // the haze sprites are glow art on black: additive (DSP blend mode 2)
        ctx.save(); ctx.globalCompositeOperation = 'lighter'; SE_L[7].draw(ctx, 24, { x: 256, y: 256, s: 1.5, filter: true }); ctx.restore();
        SE_L[7].draw(ctx, cur.id, { r: 0, g: 0, b: 0 });
        ctx.save(); ctx.globalCompositeOperation = 'lighter'; SE_L[7].draw(ctx, 25, { x: 256, y: 256, s: 1.5, filter: true }); ctx.restore();
        if (this.decided && this.k < 40) {
          const k = this.k, e = k < 10 ? k / 10 : k < 30 ? 1 : (40 - k) / 10;
          ctx.save(); ctx.globalCompositeOperation = 'lighter';
          SE_L[5].draw(ctx, 0, { x: (236 + 4.9 * k) * 0.8, y: 162, a: 0.3, s: e, filter: true });
          ctx.restore();
        }
        SE_L[1].draw(ctx, 0);
        if (!this.decided || (this.frameCnt & 4)) { const [c, r] = C.cell; SE_L[1].draw(ctx, cur.thumb, { x: 41 + 65 * c, y: 323 + 47 * r }); }
        if (!this.decided) drawTimer(this.timer);
        SE_L[0].draw(ctx, 17);
        drawCursorP(C, false);
        drawFooter();
        if (this.fade > 0) fill('rgb(240,240,240)', this.fade / 24);
      },
    };
    return S;
  };

  // ================================================================ main loop (fixed 60 Hz)
  go(gate());
  let raf = 0, acc = 0, last = performance.now();
  const tick = () => {
    if (!scene) return;
    padBegin();
    scene.update?.();
    scene.f++;
  };
  const render = () => {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'source-over';
    try { scene.draw(); } catch (e) { console.error(e); }
  };
  const frame = (now) => {
    if (!alive) return;
    raf = requestAnimationFrame(frame);
    acc += Math.min(100, now - last); last = now;
    let n = 0;
    while (acc >= 1000 / 60 && n < 4) { tick(); acc -= 1000 / 60; n++; }
    if (n) render();
  };
  if (!test) { raf = requestAnimationFrame(frame); cv.focus(); }

  // test hooks: deterministic stepping for frame-by-frame comparison with the real game
  window.__vf4 = {
    canvas: cv, font,
    info: () => ({ fighters: fighters.map((f) => f && f.name), arenas: arenas.length, startMatch: !!startMatch }),
    ready: Promise.all([portraitsReady, skyReady]),
    scene: (name, opts = {}) => { const m = { boot, title, movie, main: mainMenu, select: charSelect, stage: stageSelect }; go(m[name](opts)); render(); },
    press: (b, port = 0) => { ports[port].tapped.add(b); },
    step: (n = 1) => { for (let i = 0; i < n; i++) tick(); render(); },
    state: () => scene,
  };

  return () => {
    alive = false; cancelAnimationFrame(raf);
    video.pause();
    cv.removeEventListener('keydown', onKey); cv.removeEventListener('keyup', onKey);
    if (snd) { snd.stopMusic(0.1); setTimeout(() => snd.ctx.close(), 300); }
    delete window.__vf4;
  };
}

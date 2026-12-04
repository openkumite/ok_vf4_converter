import * as THREE from 'three';
import { GLTFLoader } from './vendor/GLTFLoader.js';
import { OrbitControls } from './vendor/OrbitControls.js';
import { Reflector } from './vendor/Reflector.js';

const $ = (s) => document.querySelector(s);
const el = (tag, attrs = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === 'class') e.className = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (v !== undefined && v !== null) e.setAttribute(k, v);
  }
  for (const k of kids.flat()) if (k != null) e.append(k.nodeType ? k : document.createTextNode(k));
  return e;
};
const fmtSize = (n) => n > 1048576 ? (n / 1048576).toFixed(1) + ' MB' : n > 1024 ? (n / 1024).toFixed(1) + ' KB' : n + ' B';
const fmtDur = (s) => { s = Math.max(0, s || 0); return Math.floor(s / 60) + ':' + String(Math.floor(s % 60)).padStart(2, '0'); };
const store = { get(k, d) { try { return localStorage.getItem(k) ?? d; } catch { return d; } }, set(k, v) { try { localStorage.setItem(k, v); } catch {} } };

// Game menu screens grouped by the layout file they come from.
const MENU_GROUPS = [
  ['Main menu', /DSP_MAINSEL|DSP_MODETITLE/],
  ['Character select', /DSP_SELECTOR|\/SEL\//],
  ['Title and logos', /DSP_LOGO/],
  ['Ranking and Dan', /DSP_RANK|DSP_DANI/],
  ['Name entry', /DSP_NAMEENTRY/],
  ['In-game HUD', /DSP_INGAME|GAM_CON|DSP_MESSAGE/],
  ['AI and test', /AI_JUDGE|DSP_TEST/],
];
const menuGroup = (it) => (MENU_GROUPS.find(([, re]) => re.test(it.src)) || ['Other'])[0];
const TABS = [
  { id: 'fighters', label: 'Fighters', filter: (i) => i.type === 'fighter' },
  { id: 'arenas', label: 'Arenas', filter: (i) => i.type === 'arena' },
  { id: 'menu', label: 'Game Menu', filter: (i) => i.type === 'image' && i.group === 'menu' },
  { id: 'fight', label: 'Fight', filter: (i) => i.type === 'fighter' },
  // low-level asset views, shown with "All assets"
  { id: 'layouts', adv: true, label: 'UI Layouts', filter: (i) => i.type === 'image' && i.group === 'screens' },
  { id: 'model', adv: true, label: 'Models', filter: (i) => i.type === 'model' },
  { id: 'textures', adv: true, label: 'Textures', filter: (i) => i.type === 'image' && !['images', 'screens', 'menu'].includes(i.group) },
  { id: 'images', adv: true, label: '2D Images', filter: (i) => i.type === 'image' && i.group === 'images' },
  { id: 'music', adv: true, label: 'Music and Voice', filter: (i) => i.type === 'audio' && (i.cat === 'adx' || i.cat === 'sequenced') },
  { id: 'sfx', adv: true, label: 'Sound Effects', filter: (i) => i.type === 'audio' && i.cat !== 'adx' && i.cat !== 'sequenced' },
  { id: 'video', adv: true, label: 'Video', filter: (i) => i.type === 'video' },
  { id: 'font', adv: true, label: 'Fonts', filter: (i) => i.type === 'font' },
  { id: 'motion', adv: true, label: 'Motion', filter: (i) => i.type === 'motion' },
  { id: 'data', adv: true, label: 'Game Data', filter: (i) => i.type === 'data' || i.type === 'text' },
  { id: 'files', adv: true, label: 'Disc Listing', filter: () => false },
];
const PAGE = 240;

let M = null;
let state = { tab: store.get('vf4.tab', 'fighters'), q: '', cat: '', shown: 0, list: [], adv: store.get('vf4.adv', '0') === '1' };

async function init() {
  try {
    M = await (await fetch('manifest.json')).json();
  } catch (e) {
    $('#grid').append(el('p', {}, 'Could not load manifest.json. Serve this folder with "vf4conv serve <dir>".'));
    return;
  }
  const c = M.counts || {};
  $('#meta').textContent = `${M.items.length} assets, ${M.files.length} disc files` + (M.ffmpeg ? '' : ' (no ffmpeg)');
  for (const it of M.items) if (it.type === 'image' && it.group === 'screens') it.cat = menuGroup(it);
  if (!TABS.some((t) => t.id === state.tab) || (!state.adv && TABS.find((t) => t.id === state.tab).adv)) state.tab = 'fighters';
  renderTabs();
  $('#search').addEventListener('input', (e) => { state.q = e.target.value.trim().toLowerCase(); refresh(); });
  $('#cat').addEventListener('change', (e) => { state.cat = e.target.value; refresh(); });
  $('#vclose').addEventListener('click', closeViewer);
  $('#viewer').addEventListener('close', () => { if (!$('#viewer').open) cleanupViewer(); });
  new IntersectionObserver((ents) => { if (ents.some((e) => e.isIntersecting)) renderMore(); }, { rootMargin: '600px' }).observe($('#more'));
  refresh();
}

function renderTabs() {
  const nav = $('#tabs');
  const vis = TABS.filter((t) => state.adv || !t.adv);
  const advBtn = el('button', { class: 'advtoggle', onclick: () => { state.adv = !state.adv; store.set('vf4.adv', state.adv ? '1' : '0'); if (!state.adv && TABS.find((t) => t.id === state.tab).adv) state.tab = 'fighters'; renderTabs(); refresh(); } }, state.adv ? 'Hide asset views' : 'All assets');
  nav.replaceChildren(...vis.map((t) => {
    const n = t.id === 'files' ? M.files.length : M.items.filter(t.filter).length;
    return el('button', { role: 'tab', 'aria-selected': String(t.id === state.tab), onclick: () => { state.tab = t.id; state.cat = ''; store.set('vf4.tab', t.id); renderTabs(); refresh(); } },
      t.label, el('span', { class: 'n' }, String(n)));
  }), advBtn);
}

function refresh() {
  const tab = TABS.find((t) => t.id === state.tab);
  const grid = $('#grid');
  grid.replaceChildren();
  grid.className = 'grid' + (['fighters', 'arenas'].includes(tab.id) ? ' big' : '') + (['music', 'sfx', 'motion', 'data', 'raw', 'files', 'video'].includes(tab.id) ? ' list' : '');
  thumbQueue.length = 0;
  if (demoStop) { demoStop(); demoStop = null; }
  if (tab.id === 'files') { renderFiles(); return; }
  if (tab.id === 'menu') { renderDemo(grid); return; }
  if (tab.id === 'fight') { renderFight(grid); return; }
  let base = M.items.filter(tab.filter);
  const cats = [...new Set(base.map((i) => i.cat))].sort();
  const sel = $('#cat');
  sel.replaceChildren(el('option', { value: '' }, `All categories (${cats.length})`), ...cats.map((c) => el('option', { value: c }, c)));
  sel.value = state.cat;
  if (state.cat) base = base.filter((i) => i.cat === state.cat);
  if (state.q) base = base.filter((i) => `${i.name} ${i.src} ${i.cat} ${i.group || ''}`.toLowerCase().includes(state.q));
  if (tab.id === 'arenas') base = [...base].sort((a, b) => (a.order ?? 99) - (b.order ?? 99));
  if (tab.id === 'menu' || tab.id === 'layouts') {
    const order = MENU_GROUPS.map(([n]) => n);
    base = [...base].sort((a, b) => (order.indexOf(a.cat) - order.indexOf(b.cat)) || a.name.localeCompare(b.name));
  }
  state.list = base;
  state.shown = 0;
  $('#summary').textContent = `${base.length} item${base.length === 1 ? '' : 's'}`;
  renderMore();
}

// Game Menu tab: the playable menu demo (menu_demo.js) plus the static screens below it.
let demoStop = null;
async function renderDemo(grid) {
  grid.className = 'grid demo-host';
  $('#cat').replaceChildren(); $('#more').textContent = '';
  $('#summary').textContent = 'Playable demo of the game menus, drawn live from the game\'s own layouts, with its music, sound effects and announcer.';
  const host = el('div', { class: 'demo-root' });
  grid.append(host);
  const fighters = M.items.filter((x) => x.type === 'fighter');
  const arenas = M.items.filter((x) => x.type === 'arena');
  // demo order of fighters: AKI SAR LAU SHU JEF PAI JAC KAG LIO WOL AOI LEI VAN DUR
  const order = ['Akira', 'Sarah', 'Lau', 'Shun', 'Jeffry', 'Pai', 'Jacky', 'Kage', 'Lion', 'Wolf', 'Aoi', 'Lei', 'Vanessa', 'Dural'];
  const byOrder = order.map((n) => fighters.find((f) => f.name.startsWith(n)));
  const { mount } = await import('./menu_demo.js');
  if (state.tab !== 'menu') return;
  // a match started from the menus is played in the Fight tab: Arcade = you against the game's CPU, VS = two players
  let handed = false;
  const startMatch = (m) => {
    if (handed) return;
    handed = true;
    pendingFight = { p1: m.p1.code, p2: m.p2.code, stage: m.arena.code, p1ctl: 'human', p2ctl: m.mode === 'vs' ? 'human' : 'cpu', autostart: true };
    // leave the menu's frame first, then switch tabs
    setTimeout(() => { state.tab = 'fight'; store.set('vf4.tab', 'fight'); renderTabs(); refresh(); }, 0);
  };
  const stop = await mount(host, { fighters: byOrder, arenas, startMatch });
  if (state.tab !== 'menu' || !host.isConnected) { stop(); return; }
  demoStop = stop;
}

// Fight tab: a real match on the game's data, CPU fighters driven by the game's CPU bytecode.
let pendingFight = null;
async function renderFight(grid) {
  const preset = pendingFight; pendingFight = null;
  grid.className = 'grid demo-host';
  $('#cat').replaceChildren(); $('#more').textContent = '';
  $('#summary').textContent = 'A real match: the game\'s fighters, moves, frame data and stages, with CPU fighters run by the game\'s own CPU program.';
  const host = el('div', { class: 'demo-root' });
  grid.append(host);
  const { mountFight } = await import('./fight.js');
  if (state.tab !== 'fight') return;
  const stop = await mountFight(host, { items: M.items, loader, addMirror, preset });
  if (state.tab !== 'fight' || !host.isConnected) { stop(); return; }
  demoStop = stop;
}

function renderMore() {
  if (!state.list.length || state.shown >= state.list.length) { $('#more').textContent = ''; return; }
  const grid = $('#grid');
  const slice = state.list.slice(state.shown, state.shown + PAGE);
  state.shown += slice.length;
  for (const it of slice) grid.append(card(it));
  $('#more').textContent = state.shown < state.list.length ? `Showing ${state.shown} of ${state.list.length}` : '';
}

function card(it) {
  switch (it.type) {
    case 'fighter': {
      const th = el('div', { class: 'thumb poster fighter' }, el('span', { class: 'ph' }, 'rendering 3D model...'));
      queueThumb(it, th);
      return el('div', { class: 'card', onclick: () => openModel(it, { mode: 'fighter' }) }, th,
        el('div', { class: 'info' }, el('div', { class: 'name' }, it.name),
          el('div', { class: 'sub' }, `${it.costumes.length} costumes | ${it.animations ? it.animations.clips.length + ' moves animated' : 'no animations'}`)));
    }
    case 'arena': {
      const th = el('div', { class: 'thumb poster wide' });
      if (it.preview) th.append(el('img', { src: it.preview, alt: it.name, loading: 'lazy' }));
      else { th.append(el('span', { class: 'ph' }, 'rendering...')); queueThumb(it, th); }
      return el('div', { class: 'card', onclick: () => openModel(it, { mode: 'arena' }) }, th,
        el('div', { class: 'info' }, el('div', { class: 'name' }, it.name), el('div', { class: 'sub' }, `${it.code} | ${it.tris} triangles`)));
    }
    case 'model': {
      const th = el('div', { class: 'thumb' }, el('span', { class: 'ph' }, 'rendering...'));
      if (it.skinned) th.append(el('span', { class: 'badge' }, 'skinned'));
      queueThumb(it, th);
      return el('div', { class: 'card', onclick: () => openModel(it) }, th,
        el('div', { class: 'info' }, el('div', { class: 'name', title: it.name }, it.name),
          el('div', { class: 'sub' }, `${it.cat} | ${it.tris} tris | ${it.objects} obj`)));
    }
    case 'image':
    case 'font': {
      const img = el('img', { loading: 'lazy', src: it.file, alt: it.name });
      const th = el('div', { class: 'thumb checker' }, it.file ? img : el('span', { class: 'ph' }, 'no atlas'));
      if (it.palettes > 1) th.append(el('span', { class: 'badge' }, `${it.palettes} palettes`));
      return el('div', { class: 'card', onclick: () => (it.type === 'font' ? openFont(it) : openImage(it)) }, th,
        el('div', { class: 'info' }, el('div', { class: 'name', title: it.name }, it.name),
          el('div', { class: 'sub' }, it.type === 'font' ? `${it.glyphs} glyphs` : (it.caption ? it.caption + " | " : "") + `${it.w}x${it.h} | ${it.cat}`)));
    }
    case 'audio': return audioRow(it);
    case 'video': {
      const f = it.files.find((x) => x.endsWith('.mp4'));
      return el('div', { class: 'row', style: 'flex-direction:column;align-items:stretch' },
        el('div', { class: 'name' }, it.name),
        f ? el('video', { src: f, controls: '', preload: 'metadata', style: 'max-width:100%;max-height:70vh;background:#000;border-radius:8px' })
          : el('div', { class: 'sub' }, 'Raw streams (install ffmpeg for MP4): ', ...it.files.map((x) => el('a', { href: x, download: '' }, ' ' + x.split('/').pop()))));
    }
    case 'data':
    case 'text':
      return el('div', { class: 'row', onclick: () => openData(it), style: 'cursor:pointer' },
        el('div', { class: 'name' }, it.name), el('div', { class: 'sub' }, `${it.cat} | ${it.desc || ''} | ${it.src}`));
    case 'motion':
      return el('div', { class: 'row', onclick: () => openMotion(it), style: 'cursor:pointer' },
        el('div', { class: 'name' }, it.name), el('div', { class: 'sub' }, `${it.count} motions | ${fmtSize(it.size)} source`));
    default:
      return el('div', { class: 'row' }, el('div', { class: 'name', title: it.src }, it.src),
        el('div', { class: 'sub' }, (it.error ? 'error: ' + it.error + ' | ' : '') + fmtSize(it.size || 0)),
        M.raw ? el('a', { class: 'btn', href: 'raw/' + it.src, download: '' }, 'raw') : null);
  }
}

// ---------------------------------------------------------------- audio
let current = null;
function audioRow(it) {
  const btn = el('button', { class: 'play', 'aria-label': 'Play' }, 'Play');
  const bar = el('i');
  const row = el('div', { class: 'row' }, btn,
    el('div', { class: 'name', title: it.src }, it.name),
    el('div', { class: 'bar' }, bar),
    el('div', { class: 'sub' }, `${fmtDur(it.duration)} | ${it.rate} Hz | ${it.channels === 2 ? 'stereo' : 'mono'}`),
    it.midi ? el('a', { class: 'btn', href: it.midi, download: '' }, 'MIDI') : null,
    el('a', { class: 'btn', href: it.file, download: '' }, 'Save'));
  btn.addEventListener('click', () => toggleAudio(it, row, btn, bar));
  return row;
}
function toggleAudio(it, row, btn, bar) {
  const p = $('#player');
  if (current && current.row === row && !p.paused) { p.pause(); return; }
  if (current) { current.row.classList.remove('playing'); current.btn.textContent = 'Play'; current.bar.style.width = '0'; }
  current = { row, btn, bar };
  if (p.getAttribute('src') !== it.file) p.src = it.file;
  p.play();
  row.classList.add('playing');
  btn.textContent = 'Stop';
}
(function wireAudio() {
  const p = document.getElementById('player');
  p.addEventListener('timeupdate', () => { if (current && p.duration) current.bar.style.width = (100 * p.currentTime / p.duration) + '%'; });
  const stop = () => { if (current) { current.row.classList.remove('playing'); current.btn.textContent = 'Play'; } };
  p.addEventListener('pause', stop);
  p.addEventListener('ended', stop);
})();

// ---------------------------------------------------------------- viewer helpers
let viewerCleanup = [];
function openViewer(title, sub, file) {
  // tear down the previous viewer now: the dialog's close event fires later and would wipe this one
  viewerCleanup.forEach((f) => f()); viewerCleanup = [];
  $('#vtitle').textContent = title;
  $('#vsub').textContent = sub || '';
  const dl = $('#vdl');
  if (file) { dl.href = file; dl.style.display = ''; } else dl.style.display = 'none';
  $('#vbody').replaceChildren();
  $('#viewer').showModal();
  return $('#vbody');
}
function closeViewer() { $('#viewer').close(); }
function cleanupViewer() { viewerCleanup.forEach((f) => f()); viewerCleanup = []; $('#vbody').replaceChildren(); }
const kv = (obj) => el('dl', { class: 'kv' }, ...Object.entries(obj).filter(([, v]) => v !== undefined && v !== '').flatMap(([k, v]) => [el('dt', {}, k), el('dd', {}, String(v))]));

function openImage(it) {
  const body = openViewer(it.name, `${it.w}x${it.h} | ${it.src}`, it.file);
  let zoom = Math.max(1, Math.min(4, Math.floor(512 / Math.max(it.w, it.h)) || 1));
  const img = el('img', { src: it.file });
  const setZ = () => { img.style.width = it.w * zoom + 'px'; img.style.height = it.h * zoom + 'px'; };
  setZ();
  const view = el('div', { class: 'imgview thumb checker', style: 'aspect-ratio:auto' }, img);
  const stage = el('div', { class: 'stage', style: 'display:flex;flex-direction:column' }, view);
  if (it.variants && it.variants.length) {
    const all = [it.file, ...it.variants];
    const strip = el('div', { class: 'variants' }, ...all.map((f, i) => el('img', { src: f, class: i === 0 ? 'sel' : '', title: i === 0 ? 'palette 0' : `palette ${i}`,
      onclick: (e) => { img.src = f; $('#vdl').href = f; strip.querySelectorAll('img').forEach((x) => x.classList.remove('sel')); e.target.classList.add('sel'); } })));
    stage.append(strip);
    let timer = 0, fi = 0;
    const play = el('button', { class: 'btn', onclick: () => {
      if (timer) { clearInterval(timer); timer = 0; play.textContent = 'Play states'; return; }
      play.textContent = 'Stop';
      timer = setInterval(() => { fi = (fi + 1) % all.length; img.src = all[fi]; strip.querySelectorAll('img').forEach((x, k) => x.classList.toggle('sel', k === fi)); }, 700);
    } }, 'Play states');
    viewerCleanup.push(() => clearInterval(timer));
    stage.prepend(el('div', { class: 'tools', style: 'position:static;padding:8px 12px' }, play));
  }
  const tools = el('div', { class: 'tools' },
    el('button', { class: 'btn', onclick: () => { zoom = Math.max(0.25, zoom / 2); setZ(); } }, 'Zoom -'),
    el('button', { class: 'btn', onclick: () => { zoom = Math.min(16, zoom * 2); setZ(); } }, 'Zoom +'),
    el('button', { class: 'btn', onclick: () => { img.style.imageRendering = img.style.imageRendering === 'auto' ? 'pixelated' : 'auto'; } }, 'Smooth'));
  stage.append(tools);
  body.append(stage, el('div', { class: 'side' }, el('h4', {}, 'Info'), kv({ name: it.name, caption: it.caption, size: `${it.w} x ${it.h}`, category: it.cat, group: it.group, palettes: it.palettes, source: it.src })));
}

async function openData(it) {
  const body = openViewer(it.name, `${it.cat} | ${it.src}`, it.file);
  const pre = el('pre', { class: 'datapre' }, 'Loading...');
  body.append(el('div', { class: 'stage', style: 'overflow:auto' }, pre),
    el('div', { class: 'side' }, el('h4', {}, 'Info'), kv({ type: it.type, category: it.cat, description: it.desc, source: it.src, ...(it.meta || {}) })));
  try {
    const txt = await (await fetch(it.file)).text();
    const MAX = 2_000_000;
    let shown = txt;
    if (it.type === 'data') { try { shown = JSON.stringify(JSON.parse(txt), null, 1); } catch {} }
    pre.textContent = shown.length > MAX ? shown.slice(0, MAX) + '\n... (truncated; use Download for the full file)' : shown;
  } catch (e) { pre.textContent = 'Could not load: ' + e; }
}

async function openFont(it) {
  const body = openViewer(it.name, `${it.glyphs} glyphs | ${it.src}`, it.file);
  const stage = el('div', { class: 'stage', style: 'overflow:auto' },
    it.file ? el('div', { class: 'thumb checker', style: 'aspect-ratio:auto;padding:12px' }, el('img', { src: it.file, style: 'max-width:100%' })) : null,
    el('div', { class: 'chars' }, it.chars));
  body.append(stage, el('div', { class: 'side' }, el('h4', {}, 'Info'), kv({ glyphs: it.glyphs, atlas: it.w ? `${it.w} x ${it.h}` : 'none', source: it.src })));
}

// Hermite evaluation matching the game (key times in seconds, tangents per second).
// Keys are [frame, value] | [frame, value, t] | [frame, value, in, out].
function evalKeys(keys, f, fps = 60) {
  const tin = (k) => (k.length > 2 ? k[2] : 0), tout = (k) => (k.length > 3 ? k[3] : k.length > 2 ? k[2] : 0);
  if (f <= keys[0][0]) return keys[0][1];
  for (let i = 1; i < keys.length; i++) {
    const a = keys[i - 1], b = keys[i];
    if (f <= b[0]) {
      const df = Math.max(1, b[0] - a[0]), t = (f - a[0]) / df, dt = df / fps, t2 = t * t, t3 = t2 * t;
      return (2 * t3 - 3 * t2 + 1) * a[1] + (3 * t2 - 2 * t3) * b[1] + dt * ((t3 - 2 * t2 + t) * tout(a) + (t3 - t2) * tin(b));
    }
  }
  return keys[keys.length - 1][1];
}

const CH_COLORS = { rx: '#ff6b6b', ry: '#5ad17a', rz: '#4fa3ff', tx: '#ff6b6b', ty: '#5ad17a', tz: '#4fa3ff', sx: '#ffb547', sy: '#c38cff', sz: '#5ee0e0' };

async function openMotion(it) {
  const body = openViewer(`Motions: ${it.name}`, `${it.count} motions | ${it.src}`, it.file);
  body.append(el('div', { class: 'stage', style: 'display:grid;place-items:center' }, el('p', { class: 'muted' }, 'Loading motion data...')));
  const j = await (await fetch(it.file)).json();
  const nodeName = (n) => (j.nodes && j.nodes[n]) || `node_${String(n).padStart(2, '0')}`;
  let cur = null, nodeSel = null, frame = 0, playing = false, raf = 0, last = 0;

  const search = el('input', { type: 'search', placeholder: 'Filter motions', class: 'mfilter' });
  const list = el('div', { class: 'mlist' });
  const canvas = el('canvas', { class: 'mplot' });
  const nodeBox = el('select', { class: 'mnode' });
  const playBtn = el('button', { class: 'btn' }, 'Play');
  const scrub = el('input', { type: 'range', min: 0, max: 0, value: 0, class: 'mscrub' });
  const label = el('span', { class: 'muted small mframe' });
  const values = el('div', { class: 'mvalues' });
  const info = el('div');

  const fillList = () => {
    const q = search.value.trim().toLowerCase();
    const rows = j.motions.map((m, i) => [m, i]).filter(([m]) => !q || m.name.toLowerCase().includes(q));
    list.replaceChildren(...rows.slice(0, 2000).map(([m, i]) => el('div', { class: 'mrow' + (cur === m ? ' sel' : ''), onclick: () => select(i) },
      el('span', {}, m.name), el('span', { class: 'muted small' }, `${m.frames}f`))));
  };
  const select = (i) => {
    cur = j.motions[i]; frame = 0;
    const nodes = [...new Set(cur.ch.map((c) => c[0]))];
    if (!nodes.includes(nodeSel)) nodeSel = nodes.includes(25) ? 25 : nodes[0];
    nodeBox.replaceChildren(...nodes.map((n) => el('option', { value: n }, `${n}: ${nodeName(n)}`)));
    nodeBox.value = nodeSel;
    scrub.max = Math.max(0, cur.frames - 1);
    info.replaceChildren(kv({ motion: cur.name, frames: cur.frames, duration: (cur.frames / j.fps).toFixed(2) + ' s', channels: cur.ch.length, nodes: nodes.length }));
    fillList(); draw();
  };
  const draw = () => {
    if (!cur) return;
    const dpr = window.devicePixelRatio || 1, W = canvas.clientWidth, H = canvas.clientHeight;
    canvas.width = W * dpr; canvas.height = H * dpr;
    const g = canvas.getContext('2d'); g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, W, H);
    const chans = cur.ch.filter((c) => c[0] === nodeSel);
    const n = Math.max(1, cur.frames - 1), pad = 36;
    const sampled = chans.map((c) => { const pts = []; for (let f = 0; f <= n; f += Math.max(1, n / 600)) pts.push([f, evalKeys(c[2], f)]); pts.push([n, evalKeys(c[2], n)]); return [c, pts]; });
    let lo = Infinity, hi = -Infinity;
    for (const [, pts] of sampled) for (const [, v] of pts) { lo = Math.min(lo, v); hi = Math.max(hi, v); }
    if (!isFinite(lo)) { lo = -1; hi = 1; }
    if (hi - lo < 1e-3) { lo -= 0.5; hi += 0.5; }
    const X = (f) => pad + (f / n) * (W - pad * 2), Y = (v) => H - pad - ((v - lo) / (hi - lo)) * (H - pad * 2);
    g.strokeStyle = '#2a2f3a'; g.lineWidth = 1; g.font = '11px system-ui'; g.fillStyle = '#8b93a5';
    for (let k = 0; k <= 4; k++) { const v = lo + (hi - lo) * k / 4; g.beginPath(); g.moveTo(pad, Y(v)); g.lineTo(W - pad, Y(v)); g.stroke(); g.fillText(v.toFixed(2), 2, Y(v) + 4); }
    for (const [c, pts] of sampled) {
      g.strokeStyle = CH_COLORS[c[1]] || '#ccc'; g.lineWidth = 1.6; g.setLineDash(c[1][0] === 't' ? [6, 4] : []);
      g.beginPath(); pts.forEach(([f, v], k) => (k ? g.lineTo(X(f), Y(v)) : g.moveTo(X(f), Y(v)))); g.stroke();
      g.setLineDash([]); g.fillStyle = g.strokeStyle;
      for (const k of c[2]) { g.beginPath(); g.arc(X(k[0]), Y(evalKeys(c[2], k[0])), 2.5, 0, 7); g.fill(); }
    }
    g.strokeStyle = '#ffb547'; g.beginPath(); g.moveTo(X(frame), pad / 2); g.lineTo(X(frame), H - pad / 2); g.stroke();
    scrub.value = frame; label.textContent = `frame ${Math.round(frame)} / ${n}`;
    values.replaceChildren(...chans.map((c) => el('div', { class: 'mval' }, el('i', { style: `background:${CH_COLORS[c[1]] || '#ccc'}` }), `${c[1]} ${evalKeys(c[2], frame).toFixed(4)}`, el('span', { class: 'muted small' }, ` ${c[2].length} keys`))));
  };
  const tick = (t) => {
    if (!playing || !cur) return;
    if (last) frame = (frame + ((t - last) / 1000) * j.fps) % Math.max(1, cur.frames - 1);
    last = t; draw(); raf = requestAnimationFrame(tick);
  };
  playBtn.onclick = () => { playing = !playing; playBtn.textContent = playing ? 'Pause' : 'Play'; last = 0; if (playing) raf = requestAnimationFrame(tick); };
  scrub.oninput = () => { frame = +scrub.value; draw(); };
  nodeBox.onchange = () => { nodeSel = +nodeBox.value; draw(); };
  search.oninput = fillList;
  const ro = new ResizeObserver(draw); ro.observe(canvas);
  viewerCleanup.push(() => { playing = false; cancelAnimationFrame(raf); ro.disconnect(); });

  body.replaceChildren(
    el('div', { class: 'mside' }, search, list),
    el('div', { class: 'stage mstage' }, el('div', { class: 'mbar' }, nodeBox, playBtn, scrub, label), canvas, values),
    el('div', { class: 'side' }, el('h4', {}, 'Motion'), info, el('h4', {}, 'Set'),
      kv({ set: j.label, motions: j.motions.length, 'shared records': it.shared || 0, fps: j.fps, source: it.src }),
      el('p', { class: 'muted small' }, 'Curves are the decoded keyframes with the game\'s Hermite interpolation. Rotations are radians; dashed lines are translations. Nodes 40-46 are IK targets.')));
  select(0);
}

function renderFiles() {
  let rows = M.files;
  if (state.q) rows = rows.filter(([p]) => p.toLowerCase().includes(state.q));
  $('#cat').replaceChildren(el('option', { value: '' }, 'All'));
  $('#summary').textContent = `${rows.length} files on disc`;
  const tb = el('tbody', {}, ...rows.slice(0, 5000).map(([p, s]) => el('tr', {},
    el('td', {}, M.raw ? el('a', { href: 'raw/' + p, download: '' }, p) : p), el('td', { class: 'r' }, fmtSize(s)))));
  $('#grid').append(el('table', { class: 'files' }, tb));
  $('#more').textContent = rows.length > 5000 ? `First 5000 of ${rows.length} shown; refine the search.` : '';
}

// ---------------------------------------------------------------- 3D
const loader = new GLTFLoader();
// Dural's only texture is a sphere map: the PS2 picks texels by the view-space normal (chrome
// reflection), not by mesh UVs. A matcap material does the same lookup.
const isDural = (url) => /(^|\/)(dur_\d|ps2ch_du)/i.test(url);
function chromeify(root) {
  root.traverse((o) => {
    if (!o.isMesh) return;
    o.material = [o.material].flat().map((m) => {
      const map = m.map;
      if (!map) return m;
      map.colorSpace = THREE.SRGBColorSpace;
      // PS2 texture modulate lifts the pale sphere map, like the bright chrome on the select screen
      const c = new THREE.MeshMatcapMaterial({ matcap: map, color: new THREE.Color(1.45, 1.45, 1.45), name: m.name, side: m.side, transparent: m.transparent, alphaTest: m.alphaTest });
      m.dispose();
      return c;
    });
    if (o.material.length === 1) o.material = o.material[0];
  });
}
const loadAsync0 = loader.loadAsync.bind(loader);
// stage lamp halos and light reflections are additive passes on the PS2 (GS ALPHA 0x48)
function additive(root) {
  root.traverse((o) => {
    if (!o.isMesh) return;
    const ms = [o.material].flat().map((m) => {
      if (!m.name || !m.name.endsWith('_add')) return m;
      // unlit: the vertex colour is the light's final strength
      const b = new THREE.MeshBasicMaterial({ name: m.name, map: m.map, vertexColors: m.vertexColors, side: m.side,
        blending: THREE.AdditiveBlending, depthWrite: false, transparent: true });
      m.dispose();
      return b;
    });
    o.material = ms.length === 1 ? ms[0] : ms;
    // PS2 blends in gamma space; glTF vertex colours are linear, so convert them for additive light
    const c = o.geometry.attributes.color;
    if (ms.some((m) => m.blending === THREE.AdditiveBlending) && c && !o.geometry.userData.linearized) {
      o.geometry.userData.linearized = true;
      for (let i = 0; i < c.count; i++) for (let k = 0; k < 3; k++) c.setComponent(i, k, Math.pow(c.getComponent(i, k), 2.2));
      c.needsUpdate = true;
    }
  });
}
loader.loadAsync = async (url, ...rest) => {
  const g = await loadAsync0(url, ...rest);
  if (g.scene) { if (isDural(url)) chromeify(g.scene); additive(g.scene); }
  return g;
};

function fitCamera(camera, controls, obj) {
  const box = new THREE.Box3().setFromObject(obj);
  if (box.isEmpty()) return;
  const size = box.getSize(new THREE.Vector3()).length() || 1;
  const center = box.getCenter(new THREE.Vector3());
  camera.near = size / 200; camera.far = size * 50; camera.updateProjectionMatrix();
  // characters face -Z; back off far enough for the bounding sphere to fit the vertical field of view
  const dist = (size / 2) / Math.tan(THREE.MathUtils.degToRad(camera.fov / 2)) * 0.85;
  camera.position.copy(center).add(new THREE.Vector3(0.35, 0.25, -1).normalize().multiplyScalar(dist));
  if (controls) { controls.target.copy(center); controls.update(); } else camera.lookAt(center);
}
function addLights(scene) {
  scene.add(new THREE.HemisphereLight(0xffffff, 0x404050, 1.6));
  const d = new THREE.DirectionalLight(0xffffff, 1.4); d.position.set(2, 4, 3); scene.add(d);
}

// Offscreen thumbnail renderer, one model at a time.
const thumbQueue = [];
const thumbCache = new Map();
let thumbBusy = false, thumbR = null;
function queueThumb(it, th) {
  if (thumbCache.has(it.file)) { setThumb(th, thumbCache.get(it.file)); return; }
  thumbQueue.push({ it, th });
  // cards are attached to the page after this call returns, so start on the next task
  setTimeout(pumpThumbs, 0);
}
function setThumb(th, url) { th.querySelector('.ph')?.remove(); th.prepend(el('img', { src: url, alt: '' })); }
async function pumpThumbs() {
  if (thumbBusy) return;
  thumbBusy = true;
  while (thumbQueue.length) {
    const { it, th } = thumbQueue.shift();
    if (!th.isConnected) continue;
    try {
      const tall = it.type === 'fighter';
      if (!thumbR) { thumbR = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true, alpha: true }); thumbR.outputColorSpace = THREE.SRGBColorSpace; }
      thumbR.setSize(tall ? 300 : 256, tall ? 400 : 256);
      const g = await loader.loadAsync(it.file);
      const scene = new THREE.Scene(); addLights(scene); scene.add(g.scene);
      if (tall && it.animations && it.animations.idle) {
        const ag = await loader.loadAsync(it.animations.idle);
        if (ag.animations[0]) {
          const mx = new THREE.AnimationMixer(g.scene);
          mx.clipAction(ag.animations[0]).play();
          mx.update(ag.animations[0].duration * 0.25);
        }
      }
      g.scene.updateMatrixWorld(true);
      const cam = new THREE.PerspectiveCamera(tall ? 30 : 35, tall ? 0.75 : 1, 0.01, 1000);
      if (tall) {
        // full body from the front, slightly to the side like a select screen
        const box = new THREE.Box3();
        g.scene.traverse((o) => { if (o.isSkinnedMesh) { o.computeBoundingBox(); const b = o.boundingBox.clone(); b.applyMatrix4(o.matrixWorld); box.union(b); } });
        const c = box.isEmpty() ? new THREE.Vector3(0, 0.9, 0) : box.getCenter(new THREE.Vector3());
        cam.position.set(c.x + 1.1, 1.15, c.z - 4.6); cam.lookAt(c.x, 0.92, c.z);
      } else fitCamera(cam, null, g.scene);
      thumbR.render(scene, cam);
      const url = thumbR.domElement.toDataURL('image/png');
      thumbCache.set(it.file, url);
      setThumb(th, url);
      disposeTree(g.scene);
    } catch (e) {
      th.querySelector('.ph') && (th.querySelector('.ph').textContent = 'preview failed');
    }
    await new Promise((r) => setTimeout(r, 0));
  }
  thumbBusy = false;
}
function disposeTree(root) {
  root.traverse((o) => {
    o.geometry?.dispose();
    const ms = Array.isArray(o.material) ? o.material : o.material ? [o.material] : [];
    for (const m of ms) { for (const k in m) if (m[k]?.isTexture) m[k].dispose(); m.dispose(); }
  });
}

// Run-time mirror surfaces: the game renders the Library floor, the Island sea and the Aquarium glass
// as planar reflections of the scene. The converter rebuilds those surfaces from the ring collision
// ("ring_surface"); here a Reflector draws the mirrored scene (fighters included) on the same shape.
const MIRROR = { 'reflective floor': [0x9aa0b4, 0.6], 'water surface': [0x9fc6cc, 0.42], 'glass floor': [0xc8dde6, 0.3] };
function addMirror(root, it, floorY, cleanup) {
  const cfg = MIRROR[it.reconstructed];
  const surf = cfg && root.getObjectByProperty('isMesh', true) && (() => { let m = null; root.traverse((o) => { if (!m && o.isMesh && /^ring_surface/.test(o.name)) m = o; }); return m; })();
  if (!surf) return;
  const geo = surf.geometry.clone();
  geo.translate(0, -floorY, 0);
  geo.rotateX(Math.PI / 2); // Reflector expects a plane facing +Z
  const mirror = new Reflector(geo, { color: cfg[0], textureWidth: 1024, textureHeight: 1024, clipBias: 0.003 });
  mirror.rotation.x = -Math.PI / 2;
  mirror.position.y = floorY + 0.004;
  mirror.name = 'mirror';
  const mat = mirror.material;
  mat.transparent = true; mat.depthWrite = false;
  mat.uniforms.opacity = { value: cfg[1] };
  mat.fragmentShader = mat.fragmentShader.replace('uniform vec3 color;', 'uniform vec3 color;\nuniform float opacity;')
    .replace('vec4( blendOverlay( base.rgb, color ), 1.0 )', 'vec4( blendOverlay( base.rgb, color ), opacity )');
  root.add(mirror);
  cleanup.push(() => { mirror.getRenderTarget().dispose(); mat.dispose(); geo.dispose(); });
}

async function openModel(it, opts = {}) {
  const mode = opts.mode || 'model';
  const file = opts.file || it.file;
  const sub = mode === 'fighter' ? `${opts.costume || 'Costume 1'} | ${it.tris} triangles | ${it.joints} joints`
    : mode === 'arena' ? `Stage ${it.code} | ${it.tris} triangles | ${it.objects} objects`
    : `${it.cat} | ${it.verts} verts | ${it.tris} tris | ${it.joints} joints | ${it.src}`;
  const body = openViewer(it.name, sub, file);
  const stage = el('div', { class: 'stage' });
  const side = el('div', { class: 'side' });
  body.append(stage, side);
  const renderer = new THREE.WebGLRenderer({ antialias: true });
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.setPixelRatio(Math.min(2, devicePixelRatio));
  stage.append(renderer.domElement);
  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x14171d);
  addLights(scene);
  const grid = new THREE.GridHelper(10, 20, 0x334055, 0x222833);
  scene.add(grid);
  const camera = new THREE.PerspectiveCamera(40, 1, 0.01, mode === 'arena' ? 5000 : 1000);
  const controls = new OrbitControls(camera, renderer.domElement);
  if (mode === 'arena') grid.visible = false;
  controls.enableDamping = true;
  let alive = true, raf = 0;
  const resize = () => { const r = stage.getBoundingClientRect(); renderer.setSize(r.width, r.height, false); camera.aspect = r.width / Math.max(1, r.height); camera.updateProjectionMatrix(); };
  const ro = new ResizeObserver(resize); ro.observe(stage); resize();
  let mixer = null;
  const clock = new THREE.Clock();
  // follow the pelvis so moves that travel (dashes, throws) stay in frame
  let follow = null; const lastHip = new THREE.Vector3(); const hipNow = new THREE.Vector3();
  const loop = () => {
    if (!alive) return;
    const dt = clock.getDelta();
    if (mixer) mixer.update(dt);
    if (follow) {
      follow.getWorldPosition(hipNow); hipNow.y = 0;
      const d = hipNow.clone().sub(lastHip); lastHip.copy(hipNow);
      controls.target.add(d); camera.position.add(d);
    }
    controls.update(); renderer.render(scene, camera); raf = requestAnimationFrame(loop);
  };
  viewerCleanup.push(() => { alive = false; cancelAnimationFrame(raf); ro.disconnect(); controls.dispose(); disposeTree(scene); renderer.dispose(); });
  loop();

  let g;
  try { g = await loader.loadAsync(file); } catch (e) { stage.append(el('p', { style: 'padding:16px' }, 'Failed to load: ' + e.message)); return; }
  if (!alive) return;
  scene.add(g.scene);
  fitCamera(camera, controls, g.scene);
  const box = new THREE.Box3().setFromObject(g.scene);
  grid.position.y = box.min.y;
  grid.scale.setScalar(Math.max(0.2, box.getSize(new THREE.Vector3()).length() / 5));
  let floorY = 0;
  if (mode === 'arena') {
    // find the ring floor under the stage origin and place the camera like the in-game view
    g.scene.updateMatrixWorld(true);
    const rc = new THREE.Raycaster(new THREE.Vector3(0, 60, 0), new THREE.Vector3(0, -1, 0));
    const hit = rc.intersectObject(g.scene, true).find((h) => h.face && h.face.normal.y > 0.5 && h.point.y < 40);
    floorY = typeof it.floor_y === 'number' ? it.floor_y : (hit ? hit.point.y : 0);
    controls.target.set(0, floorY + 1, 0);
    camera.position.set(5, floorY + 3, -9);
    camera.near = 0.05; camera.far = 5000; camera.updateProjectionMatrix();
    controls.update();
    addMirror(g.scene, it, floorY, viewerCleanup);
  }

  const meshes = [];
  g.scene.traverse((o) => { if (o.isMesh) meshes.push(o); });
  // full-body framing from the front-left, like the select screen
  const frameFighter = () => {
    const hip = g.scene.getObjectByName('k_kosi');
    const p = new THREE.Vector3(); if (hip) { hip.getWorldPosition(p); p.y = 0; }
    controls.target.set(p.x, 0.9, p.z); camera.position.set(p.x + 1.4, 1.35, p.z - 3.6);
    camera.near = 0.02; camera.far = 200; camera.updateProjectionMatrix(); controls.update();
    lastHip.copy(p);
  };
  if (mode === 'fighter') { follow = g.scene.getObjectByName('k_kosi'); frameFighter(); }
  let skel = null;
  const skinned = meshes.find((m) => m.isSkinnedMesh);
  const tools = el('div', { class: 'tools' },
    el('button', { class: 'btn', onclick: (e) => { const on = e.target.classList.toggle('on'); meshes.forEach((m) => [m.material].flat().forEach((x) => { x.wireframe = on; })); } }, 'Wireframe'),
    el('button', { class: 'btn', onclick: (e) => { const on = e.target.classList.toggle('on'); meshes.forEach((m) => [m.material].flat().forEach((x) => { if (!x._orig) x._orig = x.map; x.map = on ? null : x._orig; x.needsUpdate = true; })); } }, 'No textures'),
    skinned ? el('button', { class: 'btn', onclick: (e) => { const on = e.target.classList.toggle('on'); if (on) { skel = new THREE.SkeletonHelper(skinned.skeleton.bones[0].parent || skinned); skel.material.depthTest = false; scene.add(skel); } else if (skel) { scene.remove(skel); skel.dispose(); skel = null; } } }, 'Skeleton') : null,
    el('button', { class: 'btn', onclick: () => fitCamera(camera, controls, g.scene) }, 'Reset view'),
    el('button', { class: 'btn', onclick: (e) => { const on = e.target.classList.toggle('on'); scene.background = new THREE.Color(on ? 0xb8c0cc : 0x14171d); } }, 'Light bg'));
  stage.append(tools);

  if (mode === 'fighter') {
    side.append(el('h4', {}, 'Costume'), el('div', { class: 'btnrow' }, ...it.costumes.map((c) =>
      el('button', { class: 'btn' + (c.file === file ? ' on' : ''), onclick: () => { closeViewer(); openModel(it, { mode, file: c.file, costume: c.label }); } }, c.label))));
  } else if (mode === 'arena') {
    const fsel = el('select', { class: 'mnode', style: 'width:100%' }, el('option', { value: '' }, '(no fighter)'),
      ...M.items.filter((x) => x.type === 'fighter').map((f) => el('option', { value: f.file }, f.name)));
    let fighter = null;
    fsel.onchange = async () => {
      if (fighter) { if (mixer) { mixer.stopAllAction(); mixer = null; } scene.remove(fighter); disposeTree(fighter); fighter = null; }
      if (!fsel.value) return;
      const fi = M.items.find((x) => x.type === 'fighter' && x.file === fsel.value);
      const fg = await loader.loadAsync(fsel.value);
      if (!alive) return;
      fighter = fg.scene; fighter.position.set(0, floorY, 0); scene.add(fighter);
      // stand in the fighting stance, looping
      if (fi && fi.animations && fi.animations.idle) {
        const ag = await loader.loadAsync(fi.animations.idle);
        if (!alive || !ag.animations[0]) return;
        mixer = new THREE.AnimationMixer(fighter);
        mixer.clipAction(ag.animations[0]).play();
      }
    };
    // demo hand-off: both picked fighters in their stance, stage music and the round call
    const startMatch = async (m) => {
      const au = m.audio;
      if (au) {
        au.bgm(m.bgm);
        setTimeout(() => alive && au.play('sfx/vf4files/sound/se_system/016.ogg'), 1200);
        setTimeout(() => alive && au.play('sfx/vf4files/sound/se_system/006.ogg'), 2600);
        viewerCleanup.push(() => { au.stopMusic(0.3); m.onExit && m.onExit(); });
      }
      const mixers = [];
      const place = async (fi, z, rot) => {
        const fg = await loader.loadAsync(fi.file);
        if (!alive) return;
        fg.scene.position.set(0, floorY, z); fg.scene.rotation.y = rot; scene.add(fg.scene);
        if (fi.animations && fi.animations.idle) {
          const ag = await loader.loadAsync(fi.animations.idle);
          if (!alive || !ag.animations[0]) return;
          const mx = new THREE.AnimationMixer(fg.scene); mx.clipAction(ag.animations[0]).play(); mixers.push(mx);
        }
      };
      // fighters face -Z in the glTF; 1P stands on +Z looking at 2P
      await Promise.all([place(m.p1, 1.3, 0), place(m.p2, -1.3, Math.PI)]);
      mixer = { update: (dt) => mixers.forEach((x) => x.update(dt)), stopAllAction: () => mixers.forEach((x) => x.stopAllAction()) };
      controls.target.set(0, floorY + 1, 0); camera.position.set(3.3, floorY + 1.5, 0.3); controls.update();
      fsel.disabled = true;
      $('#vtitle').textContent = `${m.p1.name} vs ${m.p2.name} | ${it.name}`;
    };
    let col = null;
    const colBtn = it.collision ? el('button', { class: 'btn', onclick: async (e) => {
      const on = e.target.classList.toggle('on');
      if (on && !col) { col = (await loader.loadAsync(it.collision)).scene; scene.add(col); }
      if (col) col.visible = on;
    } }, 'Collision') : null;
    side.append(el('h4', {}, 'Stage'), kv({ name: it.name, code: it.code, triangles: it.tris, 'ring height': it.floor_y, source: it.src,
      'added surface': it.reconstructed ? `${it.reconstructed} (drawn by the game at run time; rebuilt from the ring collision)` : undefined }),
      el('h4', {}, 'Place a fighter'), fsel, el('h4', {}, 'Overlays'), el('div', { class: 'btnrow' }, colBtn));
    if (it.preview) side.append(el('h4', {}, 'Select screen'), el('img', { src: it.preview, style: 'width:100%;border-radius:6px' }));
    if (opts.match) await startMatch(opts.match);
  } else {
    side.append(el('h4', {}, 'Info'), kv({ objects: it.objects, vertices: it.verts, triangles: it.tris, joints: it.joints, textures: it.textures, 'missing tex': (it.missing_textures || []).join(', '), source: it.src }));
  }
  if (it.animations && skinned) {
    const a = it.animations;
    // only this fighter's own moves: drop face-only, dummy, test and mirrored helper motions
    const own = (c) => !/KAO|DMY|TEST|^NULL|_MIR|SAMPLE/.test(c);
    const list = a.clips.map((c, i) => [c, i]).filter(([c]) => mode !== 'fighter' || own(c));
    const sel = el('select', { class: 'mnode', style: 'width:100%' },
      mode === 'fighter' ? null : el('option', { value: '' }, `(bind pose) - ${a.clips.length} motions`),
      ...list.map(([c, i]) => el('option', { value: i }, c)));
    if (mode === 'fighter') {
      // group by what the game's move data says each motion is
      fetch(`gameplay/moves_${a.set.toLowerCase()}.json`).then((r) => r.json()).then((mj) => {
        const fd = new Map(mj.mothead.motions.map((m) => [m.name, m.frame_data || {}]));
        const groups = [['Stance', []], ['Attacks', []], ['Throws', []], ['Movement', []], ['Intros and wins', []], ['Reactions', []], ['Other', []]];
        const put = (g, opt) => groups.find((x) => x[0] === g)[1].push(opt);
        for (const [c, i] of list) {
          const f = fd.get(c) || {};
          let g = 'Other', label = c;
          if (/KAMAE/.test(c)) g = 'Stance';
          else if (/VFX_OPEN|TOJYO|WIN|SYORI|_LOSE|AISATU/.test(c)) g = 'Intros and wins';
          else if (f.throw_damage != null && !/_YA(_|$)/.test(c)) { g = 'Throws'; label = `${c} | ${f.throw_damage} dmg`; }
          else if (/_YA(_|$)|YARARE|DOWN|GUARD|DAMAGE|_HIT|OKI|UKEMI|FUKKI/.test(c)) g = 'Reactions';
          else if (f.damage != null) { g = 'Attacks'; label = `${c} | ${f.damage} dmg${f.hit_level && f.hit_level !== 'other' ? ' ' + f.hit_level : ''} | ${f.hit_start}f`; }
          else if (/WALK|DASH|STEP|IDOU|JUMP|ROLL|SIDE|TURN|BACK|ZENTEN|KOUTEN/.test(c)) g = 'Movement';
          put(g, el('option', { value: i }, label));
        }
        const cur = sel.value;
        sel.replaceChildren(...groups.filter((x) => x[1].length).map(([n, opts]) => el('optgroup', { label: `${n} (${opts.length})` }, ...opts)));
        sel.value = cur;
      }).catch(() => {});
    }
    const filt = el('input', { type: 'search', placeholder: 'Filter motions', class: 'mfilter', style: 'margin:4px 0;width:100%' });
    const status = el('div', { class: 'muted small' }, `Set ${a.set}, ${a.fps} fps, rig from ${a.rig_model.split('/').pop()}`);
    const speed = el('input', { type: 'range', min: 0.1, max: 2, step: 0.1, value: 1, style: 'width:100%' });
    let clips = null, action = null;
    filt.oninput = () => { const q = filt.value.toLowerCase(); [...sel.options].forEach((o) => { o.hidden = o.value !== '' && !o.textContent.toLowerCase().includes(q); }); };
    speed.oninput = () => { if (mixer) mixer.timeScale = +speed.value; };
    sel.onchange = async () => {
      if (!clips) {
        status.textContent = 'Loading animations...';
        try { clips = (await loader.loadAsync(a.file)).animations; } catch (e) { status.textContent = 'Failed: ' + e.message; return; }
        if (!alive) return;
        mixer = new THREE.AnimationMixer(g.scene); mixer.timeScale = +speed.value;
      }
      if (action) { action.stop(); action = null; }
      if (sel.value === '') { skinned.skeleton.pose(); status.textContent = 'Bind pose'; return; }
      const clip = clips.find((c) => c.name === a.clips[+sel.value]);
      if (!clip) { status.textContent = 'Clip not found'; return; }
      action = mixer.clipAction(clip); action.reset().play();
      if (mode === 'fighter') frameFighter();
      status.textContent = `${clip.name}: ${clip.duration.toFixed(2)} s, ${clip.tracks.length} tracks`;
    };
    side.append(el('h4', {}, 'Animation'), filt, sel, el('div', { class: 'small muted', style: 'margin-top:6px' }, 'Speed'), speed, status);
    // fighters start in their fighting stance
    if (mode === 'fighter' && a.idle_clip) {
      const i = a.clips.indexOf(a.idle_clip);
      if (i >= 0) { sel.value = String(i); sel.dispatchEvent(new Event('change')); }
    }
  }
  if (mode === 'fighter') {
    side.append(el('h4', {}, 'Info'), kv({ triangles: it.tris, joints: it.joints, parts: (it.costumes.find((c) => c.file === file) || it.costumes[0]).parts.map((p) => p.split('/').pop()).join(', ') }));
    if (it.portrait) side.append(el('img', { src: it.portrait, style: 'width:100%;border-radius:6px;margin-top:8px' }));
    const moves = el('div', { class: 'moves muted small' }, 'Loading command list...');
    side.append(el('h4', {}, 'Command list'), moves);
    fetch('gameplay/command_lists.json').then((r) => r.json()).then((cl) => {
      const ch = cl.characters.find((c) => c.char_id === it.char_id);
      const list = ch ? ch.moves : [];
      moves.replaceChildren(...(list.length ? list : [{ name: 'No command list in the game data' }]).map((m) =>
        el('div', { class: 'move' }, el('span', {}, m.name || ''), el('span', { class: 'cmd' }, m.plain || m.command_plain || ''))));
    }).catch(() => { moves.textContent = 'Command list not available'; });
    return;
  }
  if (mode === 'arena') return;
  side.append(el('h4', {}, `Objects (${meshes.length})`),
    el('div', {}, el('button', { class: 'btn', style: 'margin:4px 0', onclick: () => side.querySelectorAll('input[type=checkbox]').forEach((c) => { c.checked = !c.checked; c.dispatchEvent(new Event('change')); }) }, 'Invert')),
    ...meshes.map((m) => {
      const cb = el('input', { type: 'checkbox', checked: '' });
      cb.addEventListener('change', () => { m.visible = cb.checked; });
      return el('label', {}, cb, m.name || '(mesh)');
    }));
}

init();

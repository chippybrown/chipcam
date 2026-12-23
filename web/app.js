// ChipCAM web UI: sheet layout, Fusion-style colour-coded toolpaths and a live
// material-removal simulation, over the local JSON API (chipcam serves both).

import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { StockSim, ToolModel, toolColor } from './sim.js';
import { iconSvg, paintIcons } from './icons.js';

const $ = (s) => document.querySelector(s);
const $$ = (s) => [...document.querySelectorAll(s)];
paintIcons();
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

const K = { RAPID: 0, CUT: 1, RAMP: 2, PLUNGE: 3, RETRACT: 4 };
const KIND_LAYER = ['rapid', 'cut', 'ramp', 'plunge', 'plunge'];
const KIND_NAME = ['rapid', 'cut', 'ramp', 'plunge', 'retract'];
const KIND_COLOR = [0xfacc15, 0x22c55e, 0xfb923c, 0xef4444, 0xf87171];
const STRIDE = 12;
const SHEET_GAP = 250;
const PART_COLORS = [0x5b8def, 0x4fb3a9, 0xc678dd, 0xe0a458, 0x7fb069, 0xd96c75, 0x56b6c2, 0xb4a7d6];

let S = null;
let activeSheet = 0;
let selected = null;
let units = localStorage.getItem('cam-units') || 'in';
const layers = { cut: true, ramp: true, plunge: true, rapid: true, tabs: true, parts: true, stock: localStorage.getItem('cam-stock') === 'on', trail: false, labels: localStorage.getItem('cam-labels') !== 'off' };
const opVisible = {};

// ------------------------------------------------------------------ scene ----
const view = $('#viewport');
const renderer = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
view.prepend(renderer.domElement);
renderer.domElement.tabIndex = 0;
const scene = new THREE.Scene();
const THEME_KEY = 'chipcam.theme';
const THEME_CHOICES = ['light', 'dark', 'slate-blue', 'system'];
const THEME_VIEW = {
  light: { bg: 0xe8eef5, hemiSky: 0xffffff, hemiGnd: 0xc5d0dc, bed: 0xc5cbb8, label: '#0f172a', labelBg: 'rgba(255,255,255,0.86)', sheet: '#334155', sheetOn: '#1d4ed8' },
  dark: { bg: 0x1c2028, hemiSky: 0xffffff, hemiGnd: 0x2d3440, bed: 0x3a3f36, label: '#e6e9ef', labelBg: 'rgba(24,26,31,0.78)', sheet: '#cbd5e1', sheetOn: '#93c5fd' },
  'slate-blue': { bg: 0x182438, hemiSky: 0xffffff, hemiGnd: 0x31435f, bed: 0x2a3b32, label: '#e5eefb', labelBg: 'rgba(22,32,50,0.8)', sheet: '#cfe3ff', sheetOn: '#93c5fd' },
};
const themeMedia = window.matchMedia ? window.matchMedia('(prefers-color-scheme: dark)') : null;
function getThemePref() {
  try { const p = localStorage.getItem(THEME_KEY) || 'light'; return THEME_CHOICES.includes(p) ? p : 'light'; } catch { return 'light'; }
}
function resolveTheme(pref) {
  if (pref === 'system') return (themeMedia && themeMedia.matches) ? 'dark' : 'light';
  return pref;
}
function themeView() { return THEME_VIEW[resolveTheme(getThemePref())] || THEME_VIEW.light; }
scene.background = new THREE.Color(themeView().bg);
const camera = new THREE.PerspectiveCamera(40, 1, 2, 60000);
camera.up.set(0, 0, 1);
camera.position.set(-1500, -2500, 2500);
const controls = new OrbitControls(camera, renderer.domElement);
controls.enableDamping = true;
controls.dampingFactor = 0.12;
controls.screenSpacePanning = true;
// Scroll zooms toward whatever is under the mouse (the bit, a part, a corner of the sheet), like SolidCraft.
controls.zoomToCursor = true;
// Navigation like SolidCraft's Blender preset (Chip's setting): middle-drag orbits, Shift+middle-drag pans,
// scroll zooms. Left button is left free for selecting and dragging parts; right-drag pans too.
controls.mouseButtons = { LEFT: null, MIDDLE: THREE.MOUSE.ROTATE, RIGHT: THREE.MOUSE.PAN };
// No browser auto-scroll ("scroll anchor") on middle-click.
renderer.domElement.addEventListener('mousedown', (ev) => { if (ev.button === 1) ev.preventDefault(); });
renderer.domElement.addEventListener('auxclick', (ev) => { if (ev.button === 1) ev.preventDefault(); });
controls.target.set(600, 1200, 0);
const hemi = new THREE.HemisphereLight(themeView().hemiSky, themeView().hemiGnd, 1.25);
scene.add(hemi);
const sun = new THREE.DirectionalLight(0xffffff, 1.5);
sun.position.set(-1200, -1800, 3000);
scene.add(sun);
const sheetsG = new THREE.Group(), partsG = new THREE.Group(), pathsG = new THREE.Group(), simG = new THREE.Group();
scene.add(sheetsG, partsG, pathsG, simG);
const tool = new ToolModel();
tool.group.visible = false;
scene.add(tool.group);

function resize() {
  const r = view.getBoundingClientRect();
  if (r.width < 2 || r.height < 2) return;
  renderer.setSize(r.width, r.height, false);
  camera.aspect = r.width / r.height;
  camera.updateProjectionMatrix();
}
new ResizeObserver(resize).observe(view);
resize();

// ----------------------------------------------------------------- helpers ----
async function api(path, body) {
  const r = await fetch(path, body === undefined ? {} : { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
  const ct = r.headers.get('content-type') || '';
  const data = ct.includes('json') ? await r.json() : await r.text();
  if (!r.ok) throw new Error((data && data.error) || r.statusText);
  return data;
}
function toast(msg, err = false, ms = 4500) {
  const d = document.createElement('div');
  d.className = err ? 'err' : '';
  d.innerHTML = msg;
  $('#toast').appendChild(d);
  setTimeout(() => d.remove(), ms);
}
const len = (mm, digits) => units === 'in' ? (mm / 25.4).toFixed(digits ?? 3) + '"' : mm.toFixed(digits ?? 1) + ' mm';
const both = (mm) => units === 'in' ? `${(mm / 25.4).toFixed(3)}" (${mm.toFixed(1)} mm)` : `${mm.toFixed(1)} mm (${(mm / 25.4).toFixed(3)}")`;
function fmtTime(s) {
  s = Math.max(0, Math.round(s));
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), x = s % 60;
  return h ? `${h}:${String(m).padStart(2, '0')}:${String(x).padStart(2, '0')}` : `${m}:${String(x).padStart(2, '0')}`;
}
const sheetOffset = (i) => i * ((S?.sheet?.width ?? 1219.2) + SHEET_GAP);
const sheetResult = (i) => S?.solve?.sheets?.find((s) => s.index === i);
const toolInfo = (n) => S?.solve?.tools?.find((t) => t.number === n) || reliefTool(n);
let reliefMode = false;
function reliefTool(n) {
  const ops = S?.relief?.result?.ops || [];
  const o = ops.find((x) => x.tool === n);
  return o ? { number: n, name: o.tool_name, diameter: o.diameter, kind: o.kind === 'finish' ? 'BallNose' : 'EndMill' } : null;
}
function applyReliefView(st) {
  if (!reliefMode || !st?.relief?.result) return st;
  const r = st.relief.result;
  const tools = (r.ops || []).map((o) => ({ number: o.tool, name: o.tool_name, kind: o.kind === 'finish' ? 'BallNose' : 'EndMill', diameter: o.diameter, rpm: 18000, feed: 2000, plunge: 700, pocket_step: 2, profile_step: 3, from_library: false }));
  return {
    ...st,
    design: st.design || 'relief',
    design_name: st.relief.name || 'relief',
    sheet: { ...(st.sheet || {}), width: r.width, length: r.length },
    sheet_defs: [{ thickness: r.thickness }],
    parts: [],
    solve: { sheets: [r], tools, warnings: st.relief.warnings || [] },
  };
}
const partByName = (n) => S?.parts?.find((p) => p.name === n);

/** Same rule as project::place_xy on the server. */
function placeXY(g, pl, x, y) {
  if (pl.flip) x = g.w - x;
  let u, v;
  switch (pl.rot % 4) {
    case 1: u = g.h - y; v = x; break;
    case 2: u = g.w - x; v = g.h - y; break;
    case 3: u = y; v = g.w - x; break;
    default: u = x; v = y;
  }
  return [u + pl.x, v + pl.y];
}
const placedSize = (g, pl) => (pl.rot % 2 ? [g.h, g.w] : [g.w, g.h]);

function disposeGroup(g) {
  for (const o of [...g.children]) {
    o.traverse((c) => {
      if (c.geometry) c.geometry.dispose();
      if (c.material) (Array.isArray(c.material) ? c.material : [c.material]).forEach((m) => { if (m.map) m.map.dispose(); m.dispose(); });
    });
    g.remove(o);
  }
}

function label(text, size = 60, color) {
  const tv = themeView();
  const c = document.createElement('canvas');
  const ctx = c.getContext('2d');
  ctx.font = '600 48px Segoe UI, sans-serif';
  const w = Math.ceil(ctx.measureText(text).width) + 24;
  c.width = w; c.height = 64;
  ctx.font = '600 48px Segoe UI, sans-serif';
  ctx.fillStyle = tv.labelBg;
  ctx.fillRect(0, 0, w, 64);
  ctx.fillStyle = color || tv.label;
  ctx.textBaseline = 'middle';
  ctx.fillText(text, 12, 34);
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  const s = new THREE.Sprite(new THREE.SpriteMaterial({ map: tex, depthTest: false, transparent: true }));
  let sw = size * w / 64, sh = size;
  const maxW = S?.sheet ? Math.max(S.sheet.width, S.sheet.length) * 0.42 : sw;
  if (sw > maxW) { const k = maxW / sw; sw *= k; sh *= k; }
  s.scale.set(sw, sh, 1);
  s.renderOrder = 10;
  return s;
}

// ------------------------------------------------------------------ sheets ----
function buildSheets() {
  disposeGroup(sheetsG);
  const { width, length } = S.sheet;
  S.sheet_defs.forEach((d, i) => {
    const off = sheetOffset(i);
    const g = new THREE.Group();
    g.position.x = off;
    const bed = new THREE.Mesh(new THREE.PlaneGeometry(width + 60, length + 60), new THREE.MeshLambertMaterial({ color: themeView().bed }));
    bed.position.set(width / 2, length / 2, -0.6);
    g.add(bed);
    const slab = new THREE.Mesh(new THREE.BoxGeometry(width, length, d.thickness), new THREE.MeshLambertMaterial({ color: 0xd9b77d, transparent: true, opacity: 0.16, depthWrite: false }));
    slab.position.set(width / 2, length / 2, d.thickness / 2);
    slab.userData.slab = i;
    g.add(slab);
    const edge = new THREE.LineSegments(new THREE.EdgesGeometry(new THREE.BoxGeometry(width, length, d.thickness)), new THREE.LineBasicMaterial({ color: i === activeSheet ? 0x2563eb : 0x64748b }));
    edge.position.copy(slab.position);
    g.add(edge);
    const labSize = reliefMode ? Math.max(6, Math.min(16, Math.min(width, length) * 0.07)) : Math.max(12, Math.min(70, Math.max(width, length) * 0.08));
    const lab = label(reliefMode ? `${S.design_name || 'Relief'} · ${len(d.thickness, units === 'in' ? 3 : 0)}` : `${'Sheet ' + (i + 1)} · ${len(d.thickness, units === 'in' ? 3 : 0)}`, labSize, i === activeSheet ? themeView().sheetOn : themeView().sheet);
    lab.position.set(width / 2, length + Math.max(lab.scale.y, labSize) * 1.6, 0);
    g.add(lab);
    // X0 Y0: the router's origin at the sheet's bottom-left.
    const axLen = Math.max(18, Math.min(150, Math.min(width, length) * 0.18));
    const ax = (dir, col) => g.add(new THREE.ArrowHelper(dir, new THREE.Vector3(0, 0, d.thickness + 0.5), axLen, col, axLen * 0.2, axLen * 0.12));
    ax(new THREE.Vector3(1, 0, 0), 0xef4444);
    ax(new THREE.Vector3(0, 1, 0), 0x22c55e);
    sheetsG.add(g);
  });
}

// ------------------------------------------------------------------- parts ----
function partPositions(p) {
  const pl = p.placement, src = p.mesh.positions, idx = p.mesh.indices, off = sheetOffset(pl.sheet);
  const out = new Float32Array(idx.length * 3);
  for (let k = 0; k < idx.length; k++) {
    const i = idx[k] * 3;
    const [x, y] = placeXY(p, pl, src[i], src[i + 1]);
    out[k * 3] = x + off;
    out[k * 3 + 1] = y;
    out[k * 3 + 2] = pl.flip ? p.thickness - src[i + 2] : src[i + 2];
  }
  return out;
}

function buildParts() {
  disposeGroup(partsG);
  S.parts.forEach((p, i) => {
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.BufferAttribute(partPositions(p), 3));
    geo.computeVertexNormals();
    const color = PART_COLORS[i % PART_COLORS.length];
    const mat = new THREE.MeshStandardMaterial({ color, roughness: 0.65, metalness: 0.05, transparent: p.placement.excluded, opacity: p.placement.excluded ? 0.25 : 1, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
    const mesh = new THREE.Mesh(geo, mat);
    mesh.userData = { name: p.name, color };
    const lab = label(p.name, 23);
    lab.material.opacity = 0.72;
    lab.userData.partLabel = true;
    lab.visible = layers.labels;
    mesh.add(lab);
    partsG.add(mesh);
    placeLabel(mesh, p);
  });
  highlight();
}

function placeLabel(mesh, p) {
  const [w, h] = placedSize(p, p.placement);
  mesh.children[0].position.set(sheetOffset(p.placement.sheet) + p.placement.x + w / 2, p.placement.y + h / 2, p.thickness + 25);
}

function updatePartMesh(name) {
  const mesh = partsG.children.find((m) => m.userData.name === name);
  const p = partByName(name);
  if (!mesh || !p) return;
  mesh.geometry.setAttribute('position', new THREE.BufferAttribute(partPositions(p), 3));
  mesh.geometry.computeVertexNormals();
  mesh.geometry.computeBoundingSphere();
  placeLabel(mesh, p);
}

let selBox = null;
function highlight() {
  for (const m of partsG.children) {
    const on = m.userData.name === selected;
    m.material.emissive.setHex(on ? 0x1d4ed8 : 0x000000);
    m.material.emissiveIntensity = on ? 0.55 : 0;
  }
  if (selBox) { scene.remove(selBox); selBox.geometry.dispose(); selBox = null; }
  const p = selected && partByName(selected);
  if (p) {
    const [w, h] = placedSize(p, p.placement);
    const g = new THREE.EdgesGeometry(new THREE.BoxGeometry(w + 4, h + 4, p.thickness + 4));
    selBox = new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color: 0x60a5fa }));
    selBox.position.set(sheetOffset(p.placement.sheet) + p.placement.x + w / 2, p.placement.y + h / 2, p.thickness / 2);
    scene.add(selBox);
  }
  const bar = $('#selbar');
  bar.classList.toggle('hidden', !p);
  if (p) {
    $('#sel-name').textContent = p.name;
    $('#sel-excl').textContent = p.placement.excluded ? 'Include' : 'Exclude';
    const same = S.sheet_defs.map((d, i) => [d, i]).filter(([d]) => Math.abs(d.thickness - p.thickness) < 0.1);
    $('#sel-sheet').innerHTML = same.map(([d, i]) => `${'<option value="' + i + '"' + (i === p.placement.sheet ? ' selected' : '') + '>Sheet ' + (i + 1)}</option>`).join('');
    $('#sel-sheet').classList.toggle('hidden', same.length < 2);
  }
  $$('.part-row').forEach((r) => r.classList.toggle('sel', r.dataset.name === selected));
}

// --------------------------------------------------------------- toolpaths ----
const pathObjs = [];
function buildPaths() {
  disposeGroup(pathsG);
  pathObjs.length = 0;
  for (const s of S.solve.sheets) {
    const off = sheetOffset(s.index), t = s.thickness, m = s.moves, n = m.length / STRIDE;
    const buckets = new Map();
    for (let k = 0; k < n; k++) {
      const o = k * STRIDE, kind = m[o], op = m[o + 9];
      const key = op + '|' + kind;
      if (!buckets.has(key)) buckets.set(key, { op, kind, pos: [], idx: [] });
      const b = buckets.get(key);
      b.pos.push(m[o + 1] + off, m[o + 2], t + m[o + 3] + 0.05, m[o + 4] + off, m[o + 5], t + m[o + 6] + 0.05);
      b.idx.push(k);
    }
    for (const b of buckets.values()) {
      const geo = new THREE.BufferGeometry();
      geo.setAttribute('position', new THREE.Float32BufferAttribute(b.pos, 3));
      const mat = b.kind === K.RAPID
        ? new THREE.LineDashedMaterial({ color: KIND_COLOR[b.kind], dashSize: 10, gapSize: 7, transparent: true, opacity: 0.85 })
        : new THREE.LineBasicMaterial({ color: KIND_COLOR[b.kind] });
      const line = new THREE.LineSegments(geo, mat);
      if (b.kind === K.RAPID) line.computeLineDistances();
      line.userData = { sheet: s.index, op: s.move_ops[b.op] ?? 'setup', kind: b.kind, idx: Int32Array.from(b.idx) };
      pathsG.add(line);
      pathObjs.push(line);
    }
    // Tabs: the material left on each cut-out, drawn as dark blocks.
    if (s.tabs.length) {
      const tg = new THREE.Group();
      tg.userData = { tabs: true };
      const mat = new THREE.MeshStandardMaterial({ color: 0x111111, roughness: 0.9 });
      const tool = toolInfo(S.rules.profile_tool);
      const wdt = tool ? tool.diameter : 6.35;
      for (const [x0, y0, x1, y1, zt, zb] of s.tabs) {
        const L = Math.hypot(x1 - x0, y1 - y0);
        if (L < 0.01) continue;
        const h = Math.max(0.5, zt - Math.max(zb, -t));
        const box = new THREE.Mesh(new THREE.BoxGeometry(L, wdt, h), mat);
        box.position.set((x0 + x1) / 2 + off, (y0 + y1) / 2, t + (zt + Math.max(zb, -t)) / 2);
        box.rotation.z = Math.atan2(y1 - y0, x1 - x0);
        const e = new THREE.LineSegments(new THREE.EdgesGeometry(box.geometry), new THREE.LineBasicMaterial({ color: 0xffffff }));
        box.add(e);
        tg.add(box);
      }
      pathsG.add(tg);
    }
  }
  applyVisibility();
}

function applyVisibility() {
  for (const o of pathsG.children) {
    if (o.userData.tabs) { o.visible = layers.tabs; continue; }
    const key = o.userData.sheet + '|' + o.userData.op;
    o.visible = layers[KIND_LAYER[o.userData.kind]] && opVisible[key] !== false;
  }
  partsG.visible = layers.parts;
  for (const m of partsG.children) for (const c of m.children) if (c.userData.partLabel) c.visible = layers.labels;
  simG.visible = layers.stock;
  for (const g of sheetsG.children) for (const c of g.children) if (c.userData.slab !== undefined) c.visible = layers.stock && !(sim.stock && c.userData.slab === sim.sheet);
  applyTrail();
}

// Trail: a bright ribbon from the start of the simulation up to the bit tip, drawn over the
// stock (no depth test) so it reads clearly; the sheet's own path lines show only what is done.
const trail = (() => {
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(3 * 6 * 4096), 3).setUsage(THREE.DynamicDrawUsage));
  const under = new THREE.Mesh(geo, new THREE.MeshBasicMaterial({ color: 0x0b1220, side: THREE.DoubleSide, depthTest: false, depthWrite: false }));
  const top = new THREE.Mesh(geo, new THREE.MeshBasicMaterial({ color: 0x22d3ee, side: THREE.DoubleSide, depthTest: false, depthWrite: false }));
  under.renderOrder = 998; top.renderOrder = 999;
  under.frustumCulled = top.frustumCulled = false;
  under.visible = top.visible = false;
  scene.add(under, top);
  return { geo, under, top, segments: 0 };
})();
function updateTrailRibbon() {
  const on = layers.trail && sim.n > 0 && !!S;
  trail.under.visible = trail.top.visible = on;
  if (!on) { trail.segments = 0; return; }
  const m = sim.m, off = sheetOffset(sim.sheet), d = S.sheet_defs[sim.sheet], th = d ? d.thickness : 0;
  const k = moveAt(sim.t), o0 = k * STRIDE;
  const start = k ? sim.cum[k - 1] : 0, end = sim.cum[k];
  const f = end > start ? Math.min(1, Math.max(0, (sim.t - start) / (end - start))) : 1;
  const tip = [0, 1, 2].map((i) => m[o0 + 1 + i] + (m[o0 + 4 + i] - m[o0 + 1 + i]) * f);
  const need = (k + 1) * 18;
  let attr = trail.geo.getAttribute('position');
  if (attr.array.length < need) {
    trail.geo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(need * 2), 3).setUsage(THREE.DynamicDrawUsage));
    attr = trail.geo.getAttribute('position');
  }
  const a = attr.array;
  const camRight = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 0);
  const px = 2 * Math.tan(camera.fov * Math.PI / 360) / Math.max(1, renderer.domElement.clientHeight); // world units per pixel at unit distance
  let n = 0;
  const put = (ax, ay, az, bx, by, bz) => {
    const A = new THREE.Vector3(ax + off, ay, th + az + 0.15), B = new THREE.Vector3(bx + off, by, th + bz + 0.15);
    const dir = B.clone().sub(A);
    if (dir.lengthSq() < 1e-10) return;
    dir.normalize();
    const view = camera.position.clone().sub(A.clone().add(B).multiplyScalar(0.5));
    const dist = view.length();
    let side = dir.clone().cross(view.normalize());
    if (side.lengthSq() < 1e-8) side = camRight.clone();
    side.normalize().multiplyScalar(Math.max(0.05, dist * px * 2.2)); // ~3 px wide
    const w = side;
    const p = [A.clone().sub(w), A.clone().add(w), B.clone().sub(w), B.clone().add(w)];
    for (const v of [p[0], p[1], p[2], p[1], p[3], p[2]]) { a[n++] = v.x; a[n++] = v.y; a[n++] = v.z; }
  };
  for (let j = 0; j < k; j++) { const o = j * STRIDE; put(m[o + 1], m[o + 2], m[o + 3], m[o + 4], m[o + 5], m[o + 6]); }
  put(m[o0 + 1], m[o0 + 2], m[o0 + 3], tip[0], tip[1], tip[2]);
  trail.segments = n / 18;
  attr.needsUpdate = true;
  trail.geo.setDrawRange(0, n / 3);
  trail.geo.computeBoundingSphere();
}
function applyTrail() {
  updateTrailRibbon();
  for (const o of pathObjs) {
    const count = o.userData.idx.length;
    if (!layers.trail || o.userData.sheet !== sim.sheet) { o.geometry.setDrawRange(0, count * 2); continue; }
    const idx = o.userData.idx;
    let lo = 0, hi = idx.length;
    while (lo < hi) { const mid = (lo + hi) >> 1; if (idx[mid] <= sim.k) lo = mid + 1; else hi = mid; }
    o.geometry.setDrawRange(0, lo * 2);
  }
}

// -------------------------------------------------------------- simulation ----
const sim = { sheet: -1, m: null, n: 0, cum: null, total: 0, t: 0, k: 0, playing: false, speed: 10, stock: null, ci: 0, cf: 0, ct: 0, line: 0 };

function toolRadius(n) { const t = toolInfo(n); return t ? t.diameter / 2 : 3.175; }

function setupSim(i, keepTime = false) {
  const prevT = sim.sheet === i && keepTime ? sim.t : 0;
  if (sim.stock) { simG.remove(sim.stock.group); sim.stock.dispose(); sim.stock = null; }
  const s = sheetResult(i);
  sim.sheet = i;
  sim.m = s ? s.moves : [];
  sim.n = sim.m.length / STRIDE;
  sim.cum = new Float64Array(sim.n);
  let acc = 0;
  for (let k = 0; k < sim.n; k++) { acc += sim.m[k * STRIDE + 11]; sim.cum[k] = acc; }
  sim.total = acc;
  sim.ci = 0; sim.cf = 0; sim.ct = 0; sim.k = 0;
  const d = S.sheet_defs[i];
  if (s && d) {
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (let k = 0; k < sim.n; k++) {
      const o = k * STRIDE;
      if (sim.m[o] === K.RAPID) continue;
      x0 = Math.min(x0, sim.m[o + 1], sim.m[o + 4]); x1 = Math.max(x1, sim.m[o + 1], sim.m[o + 4]);
      y0 = Math.min(y0, sim.m[o + 2], sim.m[o + 5]); y1 = Math.max(y1, sim.m[o + 2], sim.m[o + 5]);
    }
    if (!isFinite(x0)) { x0 = 0; y0 = 0; x1 = S.sheet.width; y1 = S.sheet.length; }
    const pad = 15;
    const reg = [Math.max(0, x0 - pad), Math.max(0, y0 - pad), Math.min(S.sheet.width, x1 + pad), Math.min(S.sheet.length, y1 + pad)];
    const area = (reg[2] - reg[0]) * (reg[3] - reg[1]);
    const cell = Math.min(3, Math.max(0.6, Math.sqrt(area / 900000)));
    sim.stock = new StockSim({ width: S.sheet.width, length: S.sheet.length, thickness: d.thickness, region: reg, cell, offsetX: sheetOffset(i) });
    simG.add(sim.stock.group);
  }
  sim.t = Math.min(prevT, sim.total);
  tool.group.visible = sim.n > 0;
  $('#sim-sheet').value = String(i);
  loadGcode(i);
  applyVisibility();
  carveTo(sim.t);
  updateTool();
}

function sweepMove(k, f0, f1) {
  const o = k * STRIDE, m = sim.m;
  if (f1 <= f0) return;
  const kind = m[o];
  if ((kind === K.RAPID || kind === K.RETRACT) && m[o + 6] >= m[o + 3]) return;
  const opName = (sheetResult(sim.sheet)?.move_ops || [])[m[o + 9]] || '';
  const ball = /finish|ball/i.test(opName) || (toolInfo(m[o + 7])?.kind === 'BallNose');
  sim.stock.sweep([m[o + 1], m[o + 2], m[o + 3]], [m[o + 4], m[o + 5], m[o + 6]], toolRadius(m[o + 7]), f0, f1, ball);
}

function carveTo(t) {
  if (!sim.stock) return;
  if (t < sim.ct - 1e-9) { sim.stock.reset(); sim.ci = 0; sim.cf = 0; sim.ct = 0; }
  while (sim.ci < sim.n) {
    const k = sim.ci, start = k ? sim.cum[k - 1] : 0, end = sim.cum[k];
    if (t >= end) { sweepMove(k, sim.cf, 1); sim.ci++; sim.cf = 0; }
    else { const f = end > start ? (t - start) / (end - start) : 1; if (f > sim.cf) { sweepMove(k, sim.cf, f); sim.cf = f; } break; }
  }
  sim.ct = t;
}

function moveAt(t) {
  let lo = 0, hi = sim.n - 1;
  while (lo < hi) { const mid = (lo + hi) >> 1; if (sim.cum[mid] < t) lo = mid + 1; else hi = mid; }
  return lo;
}

function updateTool() {
  if (!sim.n) {
    $('#ro-tool').textContent = 'T–'; $('#ro-xyz').textContent = 'X – Y – Z –'; $('#ro-feed').textContent = 'F –';
    $('#ro-op').textContent = '–'; $('#ro-depth').textContent = '–'; $('#ro-time').textContent = '0:00 / 0:00';
    return;
  }
  const k = moveAt(sim.t), o = k * STRIDE, m = sim.m;
  const start = k ? sim.cum[k - 1] : 0, end = sim.cum[k];
  const f = end > start ? Math.min(1, Math.max(0, (sim.t - start) / (end - start))) : 1;
  const p = [0, 1, 2].map((i) => m[o + 1 + i] + (m[o + 4 + i] - m[o + 1 + i]) * f);
  const d = S.sheet_defs[sim.sheet], th = d ? d.thickness : 0;
  const tn = m[o + 7], ti = toolInfo(tn);
  tool.set(tn, ti ? ti.diameter : 6.35);
  const span = Math.min(S.sheet.width, S.sheet.length);
  tool.group.scale.setScalar(span < 400 ? Math.max(0.12, span / 900) : 1);
  tool.place(p[0] + sheetOffset(sim.sheet), p[1], th + p[2]);
  followBit(tool.group.position);
  sim.k = k;
  sim.moving = m[o] !== K.RAPID;
  const fmt = (v) => units === 'in' ? (v / 25.4).toFixed(4) : v.toFixed(3);
  $('#ro-tool').textContent = `${'T' + tn} ${ti ? ti.name : ''}`;
  $('#ro-tool').style.borderColor = '#' + toolColor(tn).toString(16).padStart(6, '0');
  $('#ro-xyz').textContent = `${'X ' + fmt(p[0])}  Y ${fmt(p[1])}  Z ${fmt(p[2])}`;
  $('#ro-feed').textContent = m[o] === K.RAPID ? 'G0 rapid' : `${'F ' + Math.round(m[o + 8])} mm/min`;
  const s = sheetResult(sim.sheet);
  $('#ro-op').textContent = (s && s.move_ops[m[o + 9]]) || '';
  const dep = $('#ro-depth');
  const bedDepth = -(th + p[2]);
  if (bedDepth > 1e-4) { dep.className = 'depth bed'; dep.textContent = `${'▼ ' + len(bedDepth, units === 'in' ? 3 : 2)} into spoilboard`; }
  else if (p[2] < 0) { dep.className = 'depth ok'; dep.textContent = `${'depth ' + len(-p[2], units === 'in' ? 3 : 2)} · ${len(th + p[2], units === 'in' ? 3 : 2)} above bed`; }
  else { dep.className = 'depth'; dep.textContent = 'above stock'; }
  $('#ro-time').textContent = `${fmtTime(sim.t)} / ${fmtTime(sim.total)}`;
  const line = m[o + 10];
  if (line !== sim.line) { sim.line = line; highlightLine(line); }
  if (layers.trail) applyTrail();
}

// ------------------------------------------------------------------ G-code ----
let gcodeLines = [];
async function loadGcode(i) {
  try {
    if (!reliefMode && !sheetResult(i)) { $('#gcode').textContent = ''; return; }
    const txt = await api(reliefMode ? '/api/relief/gcode' : '/api/gcode?sheet=' + i);
    gcodeLines = String(txt).split('\n');
    const html = gcodeLines.slice(0, 30000).map((l, k) => {
      const c = l.trim().startsWith('(') ? ' c' : '';
      return '<span class="ln' + c + '" id="gl' + (k + 1) + '">' + String(k + 1).padStart(4, ' ') + '  ' + esc(l) + '</span>';
    }).join('');
    $('#gcode').innerHTML = html;
  } catch (e) { $('#gcode').textContent = String(e.message || e); }
}
function highlightLine(n) {
  const prev = $('#gcode .ln.cur');
  if (prev) prev.classList.remove('cur');
  const el = document.getElementById('gl' + n);
  if (el) { el.classList.add('cur'); if ($('#tab-gcode').classList.contains('active')) el.scrollIntoView({ block: 'center' }); }
}

// --------------------------------------------------------------------- UI ----
function renderAll() {
  $('#design-name').textContent = S.design_name ? '— ' + S.design_name : '';
  if (S.app) { $('#app-version').textContent = 'v' + S.app.version; document.title = (S.design_name ? S.design_name + ' — ' : '') + 'ChipCAM ' + S.app.version; }
  $('#empty').classList.toggle('hidden', !!S.design || !!(S.relief && S.relief.result));
  renderRelief();
  renderSheets(); renderParts(); renderOps(); renderTools(); renderLog(); renderWarnings();
  $('#sim-sheet').innerHTML = S.sheet_defs.map((d, i) => '<option value="' + i + '">Sheet ' + (i + 1) + ' · ' + len(d.thickness, units === 'in' ? 3 : 0) + '</option>').join('');
  $('#sim-sheet').value = String(activeSheet);
}

function renderSheets() {
  const info = '<div class="card"><h4>Design</h4>' +
    '<div class="row"><span>File</span><span title="' + esc(S.design) + '">' + esc((S.design || '–').split(/[\\/]/).pop()) + '</span></div>' +
    '<div class="row"><span>CAM file</span><span title="' + esc(S.cam_file) + '">' + esc((S.cam_file || '–').split(/[\\/]/).pop()) + '</span></div>' +
    '<div class="row"><span>Tool library</span><span title="' + esc(S.tools_file) + '">' + esc((S.tools_file || 'built-in').split(/[\\/]/).pop()) + '</span></div>' +
    '<div class="row"><span>Sheet</span><span>' + len(S.sheet.width, 1) + ' × ' + len(S.sheet.length, 1) + '</span></div>' +
    '</div>';
  const cards = S.sheet_defs.map((d, i) => {
    const s = sheetResult(i);
    const tools = s ? s.tool_order.map((n) => 'T' + n).join(' → ') : '–';
    const warn = s && s.warnings.length ? '<div class="warn">⚠ ' + s.warnings.map(esc).join('<br>⚠ ') + '</div>' : '';
    return '<div class="card' + (i === activeSheet ? ' active' : '') + '" data-sheet="' + i + '">' +
      '<h4><span>Sheet ' + (i + 1) + ' · ' + both(d.thickness) + '</span><span><button data-act="sim" data-sheet="' + i + '">Simulate</button> ' +
      (s && s.gcode_lines ? '<a href="/api/gcode?sheet=' + i + '&download=1"><button>.nc</button></a>' : '') + '</span></h4>' +
      '<div class="row"><span>Parts</span><span>' + (s ? s.parts.length : 0) + '</span></div>' +
      '<div class="row"><span>Operations</span><span>' + (s ? s.ops.length : 0) + '</span></div>' +
      '<div class="row"><span>Tools</span><span>' + tools + '</span></div>' +
      '<div class="row"><span>Cut time (est.)</span><span>' + (s ? s.estimate : '–') + '</span></div>' +
      '<div class="row"><span>Program</span><span>' + (s ? s.gcode_lines + ' lines' : '–') + '</span></div>' +
      '<div class="row"><span>File</span><span class="muted" title="' + esc(s ? s.file_name : '') + '">' + esc(s ? s.file_name.replace(/^.* Sheet/, 'Sheet') : '') + '</span></div>' + warn + '</div>';
  }).join('');
  $('#tab-sheets').innerHTML = info + cards;
}

function renderParts() {
  const rows = S.parts.map((p, i) => {
    const pl = p.placement;
    const c = '#' + PART_COLORS[i % PART_COLORS.length].toString(16).padStart(6, '0');
    const [w, h] = placedSize(p, pl);
    return '<div class="part-row' + (pl.excluded ? ' excl' : '') + '" data-name="' + esc(p.name) + '">' +
      '<input type="checkbox" data-act="incl" ' + (pl.excluded ? '' : 'checked') + ' title="Include in the cut">' +
      '<div><div class="pname"><span class="swatch" style="display:inline-block;vertical-align:-2px;background:' + c + '"></span> ' + esc(p.name) + '</div>' +
      '<div class="muted">' + len(w, 2) + ' × ' + len(h, 2) + ' × ' + len(p.thickness, 3) + ' · Sheet ' + (pl.sheet + 1) + (pl.rot ? ' · ' + pl.rot * 90 + '°' : '') + (pl.flip ? ' · flipped' : '') + ' · ' + p.floors.length + ' floor' + (p.floors.length === 1 ? '' : 's') + '</div></div>' +
      '<div class="pbtns"><button data-act="lock" class="plock' + (partLocked(p.name) ? ' locked' : '') + '" title="' + (partLocked(p.name) ? 'Locked: stays put even when Arrange is unlocked. Click to unlock.' : 'Unlocked: can be dragged when Arrange is unlocked. Click to lock it in place.') + '">' + (partLocked(p.name) ? '🔒' : '🔓') + '</button><button data-act="rot" title="Rotate 90°">⟲</button><button data-act="flip" title="Flip">⇋</button></div></div>';
  }).join('');
  const skipped = S.skipped.length ? '<div class="card"><h4>Left out</h4>' + S.skipped.map(([n, w]) => '<div class="row"><span>' + esc(n) + '</span><span>' + esc(w) + '</span></div>').join('') + '</div>' : '';
  $('#tab-parts').innerHTML = rows + skipped;
  highlight();
}

function renderOps() {
  const s = sheetResult(activeSheet);
  if (!s) { $('#tab-ops').innerHTML = '<p class="muted">No toolpaths.</p>'; return; }
  $('#tab-ops').innerHTML = '<p class="muted">Sheet ' + (activeSheet + 1) + ' · in cutting order · untick to hide</p>' + s.ops.map((o) => {
    const key = activeSheet + '|' + o.name;
    const narrow = o.name.includes('Narrow');
    return '<div class="card op ' + o.kind + (narrow ? ' narrow' : '') + '"><h4><label><input type="checkbox" data-op="' + esc(key) + '" ' + (opVisible[key] === false ? '' : 'checked') + '> ' + esc(o.name) + '</label></h4>' +
      '<div class="row"><span>Tool</span><span>T' + o.tool + ' ' + esc(o.tool_name) + ' (' + len(o.diameter, 3) + ')</span></div>' +
      '<div class="row"><span>Depth</span><span>' + both(o.depth) + '</span></div>' +
      '<div class="row"><span>Passes · cut length</span><span>' + o.passes + ' · ' + (o.cut_length / 1000).toFixed(2) + ' m</span></div>' +
      '<div class="tags">' + o.parts.map((n) => '<span class="tag">' + esc(n) + '</span>').join('') + o.warnings.map((w) => '<span class="tag">' + esc(w) + '</span>').join('') + '</div></div>';
  }).join('');
}

function num(id, val, step = 0.1) { return '<input type="number" step="' + step + '" data-set="' + id + '" value="' + val + '">'; }
function renderTools() {
  const fl = (v) => units === 'in' ? (v / 25.4).toFixed(1) : Math.round(v);
  const rows = S.solve.tools.map((t) =>
    '<tr data-toolmgr="' + t.number + '" title="Open in the Tool Library manager"><td><b>T' + t.number + '</b></td><td>' + esc(t.name) + '</td><td>' + len(t.diameter, units === 'in' ? 3 : 2) + '</td>' +
    '<td>' + Math.round(t.rpm) + '</td><td>' + fl(t.feed) + '</td><td>' + fl(t.plunge) + '</td><td>' + len(t.pocket_step, 3) + '</td><td>' + len(t.profile_step, 3) + '</td></tr>').join('');
  const r = S.rules, mc = S.machine;
  const pocketBoxes = S.solve.tools.filter((t) => t.kind === 'EndMill').map((t) => '<label><input type="checkbox" data-pocket="' + t.number + '" ' + (r.pocket_tools.includes(t.number) ? 'checked' : '') + '> T' + t.number + '</label>').join(' ');
  $('#tab-tools').innerHTML =
    '<button class="primary toolmgr-btn" data-toolmgr="">⤢ Pop out · Tool Library (Tools and Rules)</button>' +
    '<div class="card tools-card"><h4 data-toolmgr="" class="clickable" title="Open the Tool Library manager">Tools · ' + esc(S.library ? S.library.material : '') + ' <span class="muted small">' + (units === 'in' ? 'in · in/min' : 'mm · mm/min') + ' ⤢</span></h4><div style="overflow:auto"><table class="clickrows"><tr><th>#</th><th>Tool</th><th>Ø</th><th>RPM</th><th>Feed</th><th>Plunge</th><th>Pocket ↓</th><th>Cut-out ↓</th></tr>' + rows + '</table></div>' +
    '<p class="muted">Library: ' + esc(S.tools_file || 'built-in T1–T3') + '. Click a tool or the title to edit the whole rack.</p></div>' +
    '<p class="muted small">Cut-out and pocket tool rules are on the <b>Rules</b> tab of the Tool Library pop-out.</p>' +
    '<div class="card"><h4>Machine · ' + esc(mc.name) + (S.post && S.post.atc ? ' ATC' : '') + '</h4><div class="kv">' +
    '<label>Safe Z (mm)</label>' + num('machine.safe_z', mc.safe_z, 0.5) +
    '<label>Plunge gap (mm)</label>' + num('machine.plunge_gap', mc.plunge_gap, 0.5) +
    '<label>Spindle wait (s)</label>' + num('machine.spindle_delay_s', mc.spindle_delay_s, 0.5) +
    '</div></div>';
}

function renderLog() {
  $('#tab-log').innerHTML = [...S.log].reverse().map((l) => '<div class="log-line">' + esc(l) + '</div>').join('');
}

function renderWarnings() {
  const w = [...S.solve.warnings];
  for (const s of S.solve.sheets) for (const x of s.warnings) w.push('Sheet ' + (s.index + 1) + ': ' + x);
  const box = $('#warnbox');
  box.classList.toggle('hidden', !w.length);
  box.innerHTML = w.map((x) => '<div>⚠ ' + esc(x) + '</div>').join('');
}

// ---------------------------------------------------------------- state ----
function setState(st, { refit = false } = {}) {
  S = applyReliefView(st);
  if (S.design !== lockDesign) { lockDesign = S.design; loadPartLocks(); }
  if (activeSheet >= S.sheet_defs.length) activeSheet = 0;
  if (selected && !partByName(selected)) selected = null;
  buildSheets(); buildParts(); buildPaths(); renderAll();
  refreshRulesTab();
  renderPost();
  setupSim(activeSheet, true);
  if (refit) setView('iso');
}

async function commit(changes) {
  try {
    const parts = {};
    for (const p of S.parts) parts[p.name] = p.placement;
    Object.assign(parts, changes || {});
    setState(await api('/api/layout', { parts }));
  } catch (e) {
    toast('Layout: ' + esc(e.message), true);
    try { setState(await api('/api/state')); } catch (e2) { /* ignore */ }
  }
}

function setActive(i) {
  activeSheet = i;
  buildSheets(); renderAll(); setupSim(i);
}

// ----------------------------------------------------------------- views ----
function setView(kind) {
  if (!S) return;
  const w = S.sheet.width, l = S.sheet.length, off = sheetOffset(activeSheet);
  const c = new THREE.Vector3(off + w / 2, l / 2, 0);
  const fov = camera.fov * Math.PI / 180;
  const fit = Math.max(l, w / camera.aspect) / (2 * Math.tan(fov / 2)) * 1.08;
  const dirs = { top: [0, -0.0001, 1], iso: [-0.55, -0.85, 0.75], front: [0, -1, 0.32], fit: null };
  let d = dirs[kind];
  if (!d) d = camera.position.clone().sub(controls.target).normalize().toArray();
  const v = new THREE.Vector3(...d).normalize();
  const small = Math.max(w, l) < 400;
  const pad = kind === 'top' ? (small ? 1.18 : 1) : (small ? 1.45 : 1.05);
  camera.position.copy(c).addScaledVector(v, fit * pad);
  controls.target.copy(c);
  controls.update();
}

// ---------------------------------------------------------- arrange rules ----
// Arrange is locked by default: clicking a part only selects it. Unlocking the toolbar
// "Arrange" button lets unlocked parts be dragged, always keeping the sheet edge margin and
// the part-to-part spacing (same rules as the server's /api/layout check).
let arrangeUnlocked = false;
const partLocks = new Set();
let lockDesign = undefined;
const lockKey = () => 'chipcam.partLocks:' + (S?.design || '');
function loadPartLocks() {
  partLocks.clear();
  try { for (const n of JSON.parse(localStorage.getItem(lockKey()) || localStorage.getItem(lockKey().replace('chipcam.', 'camstudio.')) || '[]')) partLocks.add(n); } catch (e) { /* ignore */ }
}
function savePartLocks() { try { localStorage.setItem(lockKey(), JSON.stringify([...partLocks])); } catch (e) { /* ignore */ } }
const partLocked = (name) => partLocks.has(name);
function canDrag(name) { return arrangeUnlocked && !sim.playing && !partLocked(name); }

function syncArrangeBtn() {
  const b = $('#btn-arrange');
  if (!b) return;
  b.innerHTML = '<span class="tb-ico">' + iconSvg(arrangeUnlocked ? 'unlock' : 'lock', 15) + '</span><span>Arrange</span>';
  b.classList.toggle('on', arrangeUnlocked);
  b.setAttribute('aria-pressed', String(arrangeUnlocked));
  b.title = arrangeUnlocked
    ? 'Arrange is unlocked: drag unlocked parts to move them (keeps edge margin and part spacing). Click to lock.'
    : 'Arrange is locked: clicking parts only selects them. Click to unlock and move parts.';
  document.body.classList.toggle('arrange-unlocked', arrangeUnlocked);
}
$('#btn-arrange').onclick = () => {
  arrangeUnlocked = !arrangeUnlocked;
  syncArrangeBtn();
  toast(arrangeUnlocked ? 'Arrange unlocked: drag parts to move them' : 'Arrange locked: parts stay put');
  renderParts();
};
syncArrangeBtn();

const EPS = 1e-6;
function placedLoops(p, pl) {
  const loops = (p.outline && p.outline.length) ? p.outline : [[[0, 0], [p.w, 0], [p.w, p.h], [0, p.h]]];
  return loops.map((l) => l.map(([x, y]) => placeXY(p, pl, x, y)));
}
function loopsBBox(ls) {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const l of ls) for (const [x, y] of l) { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y); }
  return [x0, y0, x1, y1];
}
function pointIn(px, py, poly) {
  let inside = false;
  for (let i = 0, n = poly.length; i < n; i++) {
    const [ax, ay] = poly[i], [bx, by] = poly[(i + 1) % n];
    if ((ay > py) !== (by > py) && px < ax + (py - ay) / (by - ay) * (bx - ax)) inside = !inside;
  }
  return inside;
}
function ptSeg(px, py, a, b) {
  const dx = b[0] - a[0], dy = b[1] - a[1], l2 = dx * dx + dy * dy;
  const t = l2 > 0 ? Math.max(0, Math.min(1, ((px - a[0]) * dx + (py - a[1]) * dy) / l2)) : 0;
  return Math.hypot(px - a[0] - t * dx, py - a[1] - t * dy);
}
const orient = (a, b, c) => (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
function segDist(a, b, c, d) {
  const o1 = orient(a, b, c), o2 = orient(a, b, d), o3 = orient(c, d, a), o4 = orient(c, d, b);
  if ((o1 > 0) !== (o2 > 0) && (o3 > 0) !== (o4 > 0) && o1 && o2 && o3 && o4) return 0;
  return Math.min(ptSeg(a[0], a[1], c, d), ptSeg(b[0], b[1], c, d), ptSeg(c[0], c[1], a, b), ptSeg(d[0], d[1], a, b));
}
function loopsCloserThan(a, b, gap) {
  const A = loopsBBox(a), B = loopsBBox(b);
  if (A[0] >= B[2] + gap || B[0] >= A[2] + gap || A[1] >= B[3] + gap || B[1] >= A[3] + gap) return false;
  for (const la of a) for (const lb of b) {
    if (!la.length || !lb.length) continue;
    if (pointIn(la[0][0], la[0][1], lb) || pointIn(lb[0][0], lb[0][1], la)) return true;
    for (let i = 0; i < la.length; i++) for (let j = 0; j < lb.length; j++)
      if (segDist(la[i], la[(i + 1) % la.length], lb[j], lb[(j + 1) % lb.length]) < gap) return true;
  }
  return false;
}
/** null if p placed as pl obeys the margin and spacing, else 'margin' | 'spacing'. */
function placementProblem(p, pl) {
  if (pl.excluded) return null;
  const me = placedLoops(p, pl);
  const [x0, y0, x1, y1] = loopsBBox(me);
  const m = S.sheet.margin, gap = S.sheet.spacing;
  if (x0 < m - EPS || y0 < m - EPS || x1 > S.sheet.width - m + EPS || y1 > S.sheet.length - m + EPS) return 'margin';
  for (const o of S.parts) {
    if (o === p || o.name === p.name || o.placement.excluded || o.placement.sheet !== pl.sheet) continue;
    if (loopsCloserThan(me, placedLoops(o, o.placement), gap - EPS)) return 'spacing';
  }
  return null;
}
/** Clamp x so the part's placed outline stays inside the edge margins. */
function clampToMargin(p, pl, x, y) {
  const [x0, y0, x1, y1] = loopsBBox(placedLoops(p, { ...pl, x: 0, y: 0 }));
  const m = S.sheet.margin;
  const cx = Math.min(Math.max(x, m - x0), S.sheet.width - m - x1);
  const cy = Math.min(Math.max(y, m - y0), S.sheet.length - m - y1);
  return [Math.max(cx, m - x0), Math.max(cy, m - y0)];
}
/**
 * Resolve a drag from the last valid (lx, ly) toward the wanted (wx, wy): go straight there if
 * allowed, otherwise slide along one axis, otherwise stop. Returns [x, y, blocked].
 */
function resolveDrag(p, lx, ly, wx, wy) {
  [wx, wy] = clampToMargin(p, p.placement, wx, wy);
  const ok = (x, y) => placementProblem(p, { ...p.placement, x, y }) === null;
  if (ok(wx, wy)) return [wx, wy, false];
  // Furthest legal point from (ax, ay) toward (bx, by) along a straight line.
  const furthest = (ax, ay, bx, by) => {
    if (ok(bx, by)) return [bx, by];
    if (!ok(ax, ay)) return [ax, ay];
    let lo = 0, hi = 1;
    for (let i = 0; i < 24; i++) {
      const m = (lo + hi) / 2;
      if (ok(ax + (bx - ax) * m, ay + (by - ay) * m)) lo = m; else hi = m;
    }
    return [ax + (bx - ax) * lo, ay + (by - ay) * lo];
  };
  // Slide: go as far as possible along X, then along Y (and the other order); keep the result nearest the pointer.
  const path = (first) => {
    let [x, y] = [lx, ly];
    for (const axis of first) {
      if (axis === 'x') [x] = [furthest(x, y, wx, y)[0]];
      else [, y] = furthest(x, y, x, wy);
    }
    return [x, y];
  };
  const opts = [furthest(lx, ly, wx, wy), path(['x', 'y']), path(['y', 'x'])];
  opts.sort((a, b) => Math.hypot(a[0] - wx, a[1] - wy) - Math.hypot(b[0] - wx, b[1] - wy));
  return [opts[0][0], opts[0][1], true];
}
function setBlockedCue(on) {
  if (selBox) selBox.material.color.setHex(on ? 0xf59e0b : 0x60a5fa);
}

// --------------------------------------------------------- interaction ----
const ray = new THREE.Raycaster();
const ndc = new THREE.Vector2();
let drag = null, downAt = null;
function pick(ev) {
  const r = renderer.domElement.getBoundingClientRect();
  ndc.set(((ev.clientX - r.left) / r.width) * 2 - 1, -((ev.clientY - r.top) / r.height) * 2 + 1);
  ray.setFromCamera(ndc, camera);
}
renderer.domElement.addEventListener('pointerdown', (ev) => {
  if (!S || ev.button !== 0) return;
  downAt = [ev.clientX, ev.clientY];
  if (!layers.parts) return;
  pick(ev);
  const hit = ray.intersectObjects(partsG.children, false)[0];
  if (!hit) return;
  const name = hit.object.userData.name, p = partByName(name);
  selected = name; highlight();
  if (p.placement.sheet !== activeSheet && !canDrag(name)) { /* selecting only */ }
  if (!canDrag(name)) {
    if (arrangeUnlocked && partLocked(name)) toast('🔒 ' + esc(name) + ' is locked (unlock it in the Parts list)', false, 2500);
    return;
  }
  const plane = new THREE.Plane(new THREE.Vector3(0, 0, 1), -p.thickness);
  const at = new THREE.Vector3();
  if (!ray.ray.intersectPlane(plane, at)) return;
  // If the part already breaks the rules (e.g. an old layout), let it move freely until it is legal again.
  const legal = placementProblem(p, p.placement) === null;
  drag = { name, plane, start: at.clone(), x: p.placement.x, y: p.placement.y, lx: p.placement.x, ly: p.placement.y, legal, moved: false };
  controls.enabled = false;
  renderer.domElement.style.cursor = 'grabbing';
  renderer.domElement.setPointerCapture(ev.pointerId);
});
renderer.domElement.addEventListener('pointermove', (ev) => {
  if (!drag) {
    if (S && ev.buttons === 0) updateHoverCursor(ev);
    return;
  }
  if (!canDrag(drag.name)) { finishDrag(ev, true); return; }
  pick(ev);
  const at = new THREE.Vector3();
  if (!ray.ray.intersectPlane(drag.plane, at)) return;
  const p = partByName(drag.name);
  const wx = drag.x + at.x - drag.start.x, wy = drag.y + at.y - drag.start.y;
  let nx, ny, blocked = false;
  if (drag.legal) {
    [nx, ny, blocked] = resolveDrag(p, drag.lx, drag.ly, wx, wy);
  } else {
    nx = wx; ny = wy;
    if (placementProblem(p, { ...p.placement, x: nx, y: ny }) === null) drag.legal = true;
  }
  // Snap to whole millimetres only when that keeps the spot legal.
  const rx = Math.round(nx), ry = Math.round(ny);
  if (drag.legal && placementProblem(p, { ...p.placement, x: rx, y: ry }) === null) { nx = rx; ny = ry; }
  nx = Math.round(nx * 1000) / 1000; ny = Math.round(ny * 1000) / 1000;
  drag.lx = nx; drag.ly = ny;
  setBlockedCue(blocked);
  if (nx !== p.placement.x || ny !== p.placement.y) {
    p.placement.x = nx; p.placement.y = ny; drag.moved = true;
    updatePartMesh(drag.name); highlight(); setBlockedCue(blocked);
    for (const o of pathObjs) if (o.userData.sheet === p.placement.sheet) o.material.opacity = 0.25, o.material.transparent = true;
  }
});
function updateHoverCursor(ev) {
  let cur = '';
  if (layers.parts && arrangeUnlocked && !sim.playing) {
    pick(ev);
    const hit = ray.intersectObjects(partsG.children, false)[0];
    if (hit) cur = partLocked(hit.object.userData.name) ? 'not-allowed' : 'grab';
  }
  if (renderer.domElement.style.cursor !== cur) renderer.domElement.style.cursor = cur;
}
function finishDrag(ev, cancel = false) {
  const wasDrag = drag;
  drag = null;
  controls.enabled = true;
  renderer.domElement.style.cursor = '';
  setBlockedCue(false);
  const click = !cancel && downAt && ev && Math.hypot(ev.clientX - downAt[0], ev.clientY - downAt[1]) < 4;
  if (wasDrag && wasDrag.moved) commit();
  else if (!wasDrag && click) { selected = null; highlight(); }
}
renderer.domElement.addEventListener('pointerup', (ev) => { if (ev.button === 0 || drag) finishDrag(ev); });
renderer.domElement.addEventListener('pointercancel', (ev) => { if (drag) finishDrag(ev, true); });

function act(name, what) {
  const p = partByName(name);
  if (!p) return;
  const pl = { ...p.placement };
  if (what === 'rot') {
    const [w0, h0] = placedSize(p, pl);
    pl.rot = (pl.rot + 1) % 4;
    const [w1, h1] = placedSize(p, pl);
    pl.x = Math.round(pl.x + (w0 - w1) / 2); pl.y = Math.round(pl.y + (h0 - h1) / 2);
  } else if (what === 'flip') pl.flip = !pl.flip;
  else if (what === 'excl') pl.excluded = !pl.excluded;
  const why = placementProblem(p, pl);
  if (why) { toast(esc(name) + (why === 'margin' ? ' would go inside the edge margin' : ' would be too close to another part'), true, 3000); return; }
  commit({ [name]: pl });
}

$('#sel-rot').onclick = () => selected && act(selected, 'rot');
$('#sel-flip').onclick = () => selected && act(selected, 'flip');
$('#sel-excl').onclick = () => selected && act(selected, 'excl');
$('#sel-sheet').onchange = (e) => { const p = partByName(selected); if (p) { const pl = { ...p.placement, sheet: Number(e.target.value) }; const why = placementProblem(p, pl); if (why) { toast(esc(selected) + ' would not fit there with the edge margin and part spacing', true, 3000); highlight(); return; } commit({ [selected]: pl }); } };

$('#tab-parts').addEventListener('click', (e) => {
  const row = e.target.closest('.part-row');
  if (!row) return;
  const name = row.dataset.name, a = e.target.dataset.act;
  if (a === 'rot' || a === 'flip') { act(name, a); return; }
  if (a === 'lock') { if (partLocks.has(name)) partLocks.delete(name); else partLocks.add(name); savePartLocks(); renderParts(); return; }
  if (a === 'incl') { act(name, 'excl'); return; }
  selected = name; highlight();
  const p = partByName(name);
  if (p && p.placement.sheet !== activeSheet) setActive(p.placement.sheet);
});
$('#tab-sheets').addEventListener('click', (e) => {
  const b = e.target.closest('[data-act="sim"]');
  const card = e.target.closest('.card[data-sheet]');
  if (b) { setActive(Number(b.dataset.sheet)); setView('iso'); sim.t = 0; carveTo(0); sim.playing = true; syncPlay(); return; }
  if (card && !e.target.closest('a')) setActive(Number(card.dataset.sheet));
});
$('#tab-ops').addEventListener('change', (e) => { const k = e.target.dataset.op; if (k) { opVisible[k] = e.target.checked; applyVisibility(); } });
$('#tab-tools').addEventListener('change', async (e) => {
  const el = e.target;
  const body = {};
  if (el.dataset.pocket) {
    const list = $$('[data-pocket]').filter((x) => x.checked).map((x) => Number(x.dataset.pocket));
    body.rules = { pocket_tools: list };
  } else if (el.dataset.set) {
    const path = el.dataset.set.split('.');
    let o = body;
    for (let i = 0; i < path.length - 1; i++) o = o[path[i]] = o[path[i]] || {};
    o[path[path.length - 1]] = Number(el.value);
  } else return;
  try { setState(await api('/api/settings', body)); toast('Recalculated'); } catch (err) { toast(esc(err.message), true); }
});
const TAB_TITLE = { sheets: 'Sheets', parts: 'Parts', ops: 'Operations', relief: 'Relief', tools: 'Tool Library', gcode: 'G-code', log: 'Log' };
$$('.tabs button').forEach((b) => b.onclick = () => {
  // Clicking the Tool Library tab's title again (or double-clicking it) pops out the manager.
  if (b.dataset.tab === 'tools' && b.classList.contains('active')) { openToolMgr(); return; }
  $$('.tabs button').forEach((x) => x.classList.toggle('active', x === b));
  $$('.tab').forEach((t) => t.classList.toggle('active', t.id === 'tab-' + b.dataset.tab));
  const title = $('#panel-title'); if (title) title.textContent = TAB_TITLE[b.dataset.tab] || b.dataset.tab;
  $('#btn-relief')?.classList.toggle('active', b.dataset.tab === 'relief');
  if (b.dataset.tab === 'gcode') highlightLine(sim.line);
});
$$('[data-layer]').forEach((c) => { if (c.dataset.layer === 'labels') c.checked = layers.labels; if (c.dataset.layer === 'stock') c.checked = layers.stock; c.onchange = () => { layers[c.dataset.layer] = c.checked; if (c.dataset.layer === 'labels') localStorage.setItem('cam-labels', c.checked ? 'on' : 'off'); if (c.dataset.layer === 'stock') localStorage.setItem('cam-stock', c.checked ? 'on' : 'off'); applyVisibility(); }; });
$$('[data-view]').forEach((b) => b.onclick = () => setView(b.dataset.view));
function syncUnits() {
  $$('[data-unit]').forEach((b) => b.classList.toggle('active', b.dataset.unit === units));
}
function setUnits(next) {
  units = next === 'mm' ? 'mm' : 'in';
  localStorage.setItem('cam-units', units);
  syncUnits();
  if (S) { buildSheets(); renderAll(); updateTool(); }
  if ($('#dlg-tools').open && !localStorage.getItem('cam-tm-units')) { tm.units = units; tmRender(); }
}
syncUnits();
$$('[data-unit]').forEach((b) => b.onclick = () => setUnits(b.dataset.unit));

$('#btn-import').onclick = () => { $('#import-path').value = (S && S.design) || localStorage.getItem('cam-last') || ''; $('#dlg-import').showModal(); };
$('#dlg-import').addEventListener('close', async () => {
  if ($('#dlg-import').returnValue !== 'ok') return;
  const path = $('#import-path').value.trim().replace(/^"|"$/g, '');
  if (!path) return;
  localStorage.setItem('cam-last', path);
  toast('Importing ' + esc(path) + ' …');
  try { activeSheet = 0; setState(await api('/api/import', { path }), { refit: true }); toast('Imported ' + S.parts.length + ' parts'); } catch (e) { toast('Import failed: ' + esc(e.message), true, 9000); }
});
$('#btn-reimport').onclick = async () => {
  if (!S || !S.design) return toast('Import a design first', true);
  toast('Re-reading the design …');
  try { setState(await api('/api/import', {})); toast('Re-imported; layout and rules kept'); } catch (e) { toast('Re-import failed: ' + esc(e.message), true, 9000); }
};
$('#btn-autonest').onclick = async () => { try { setState(await api('/api/autonest', {})); toast('Auto-nested'); } catch (e) { toast(esc(e.message), true); } };
$('#btn-export').onclick = async () => {
  try {
    if (reliefMode && S?.relief?.result) {
      const a = document.createElement('a');
      a.href = '/api/relief/gcode?download=1';
      a.download = S.relief.result.file_name || 'relief.nc';
      a.click();
      toast('Downloaded ' + esc(a.download));
      return;
    }
    const r = await api('/api/export', {});
    toast('<b>Wrote</b><br>' + r.files.map(esc).join('<br>'), false, 9000);
  } catch (e) { toast('Export failed: ' + esc(e.message), true); }
};

// Simulation controls.
function syncPlay() { $('#sim-play').innerHTML = '<span class="tb-ico">' + iconSvg(sim.playing ? 'pause' : 'play', 16).replace(/stroke="[^"]+"/g, 'stroke="#fff"') + '</span>'; }
$('#sim-play').onclick = () => { if (sim.t >= sim.total) sim.t = 0; sim.playing = !sim.playing; syncPlay(); };
$('#sim-restart').onclick = () => { sim.t = 0; carveTo(0); updateTool(); };
$('#sim-scrub').oninput = (e) => { sim.t = (Number(e.target.value) / 10000) * sim.total; carveTo(sim.t); updateTool(); };
$('#sim-speed').onchange = (e) => { sim.speed = Number(e.target.value); };
$('#sim-sheet').onchange = (e) => setActive(Number(e.target.value));
sim.speed = Number($('#sim-speed').value);

window.addEventListener('keydown', (e) => {
  if (e.target.closest('input, select, textarea, dialog')) return;
  const k = e.key.toLowerCase();
  if (k === ' ') { e.preventDefault(); $('#sim-play').click(); }
  else if (k === 'home') $('#sim-restart').click();
  else if (k === 'escape') { selected = null; highlight(); }
  else if (selected && k === 'r') act(selected, 'rot');
  else if (selected && k === 'f') act(selected, 'flip');
  else if (selected && (k === 'x' || k === 'delete')) act(selected, 'excl');
});

// ------------------------------------------------- orbit around the clicked point ----
// Middle-drag (no Shift) orbits around the 3D point under the cursor when the button went down,
// like Fusion / SolidCraft: both the camera and the orbit target turn around that pivot, so the
// view never jumps and the clicked point stays put under the cursor. Shift+middle still pans.
const orbitPivot = { active: false, p: null, x: 0, y: 0, id: -1 };
const pivotMark = (() => {
  const g = new THREE.Group();
  const mat = new THREE.MeshBasicMaterial({ color: 0xf8fafc, depthTest: false, depthWrite: false, transparent: true, opacity: 0.85 });
  const ring = new THREE.Mesh(new THREE.RingGeometry(0.62, 0.8, 32), mat);
  const dot = new THREE.Mesh(new THREE.CircleGeometry(0.16, 16), mat);
  g.add(ring, dot);
  g.renderOrder = 1000;
  g.visible = false;
  scene.add(g);
  return g;
})();
function pivotPoint(ev) {
  pick(ev);
  const objs = [];
  if (tool.group.visible) objs.push(tool.group);
  if (simG.visible && sim.stock) objs.push(sim.stock.group);
  if (partsG.visible) objs.push(partsG);
  objs.push(sheetsG);
  const hits = ray.intersectObjects(objs, true).filter((h) => {
    let o = h.object;
    while (o) { if (!o.visible) return false; o = o.parent; }
    return h.object.isMesh && (!h.object.material || h.object.material.visible !== false);
  });
  if (hits.length) return hits[0].point.clone();
  const at = new THREE.Vector3();
  if (ray.ray.intersectPlane(new THREE.Plane(new THREE.Vector3(0, 0, 1), 0), at) && at.distanceTo(camera.position) < camera.far) return at;
  return controls.target.clone(); // sky: keep the current orbit centre
}
renderer.domElement.addEventListener('pointerdown', (ev) => {
  if (ev.button !== 1 || ev.shiftKey || ev.ctrlKey || !S) return;
  const p = pivotPoint(ev);
  if (!p) return;
  ev.stopImmediatePropagation(); // keep OrbitControls from starting its own target-centred orbit
  ev.preventDefault();
  orbitPivot.active = true; orbitPivot.p = p; orbitPivot.x = ev.clientX; orbitPivot.y = ev.clientY; orbitPivot.id = ev.pointerId;
  controls.enabled = false;
  try { renderer.domElement.setPointerCapture(ev.pointerId); } catch (e) { /* ignore */ }
  pivotMark.position.copy(p);
  pivotMark.quaternion.copy(camera.quaternion);
  pivotMark.visible = true;
}, true);
function orbitAroundPivot(dx, dy) {
  const el = renderer.domElement, h = Math.max(1, el.clientHeight);
  const p = orbitPivot.p;
  const rot = (2 * Math.PI * controls.rotateSpeed) / h;
  const qYaw = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 0, 1), -dx * rot);
  const offset = camera.position.clone().sub(controls.target).applyQuaternion(qYaw);
  // Polar angle of the camera above the target; keep it just off the poles so the view never flips.
  const sph = new THREE.Spherical().setFromVector3(new THREE.Vector3(offset.x, offset.z, -offset.y)); // z-up -> y-up
  let dPitch = -dy * rot;
  const eps = 0.02;
  const newPhi = Math.min(Math.PI - eps, Math.max(eps, sph.phi + dPitch));
  dPitch = newPhi - sph.phi;
  camera.updateMatrixWorld();
  const right = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 0).normalize();
  const q = new THREE.Quaternion().setFromAxisAngle(right, dPitch).multiply(qYaw);
  camera.position.sub(p).applyQuaternion(q).add(p);
  controls.target.sub(p).applyQuaternion(q).add(p);
  camera.lookAt(controls.target);
  pivotMark.quaternion.copy(camera.quaternion);
}
renderer.domElement.addEventListener('pointermove', (ev) => {
  if (!orbitPivot.active) return;
  const dx = ev.clientX - orbitPivot.x, dy = ev.clientY - orbitPivot.y;
  orbitPivot.x = ev.clientX; orbitPivot.y = ev.clientY;
  if (dx || dy) orbitAroundPivot(dx, dy);
});
function endPivotOrbit(ev) {
  if (!orbitPivot.active) return;
  orbitPivot.active = false;
  controls.enabled = true;
  controls.update();
  pivotMark.visible = false;
  try { renderer.domElement.releasePointerCapture(orbitPivot.id); } catch (e) { /* ignore */ }
}
renderer.domElement.addEventListener('pointerup', endPivotOrbit);
renderer.domElement.addEventListener('pointercancel', endPivotOrbit);
function updatePivotMark() {
  if (!pivotMark.visible) return;
  const dist = camera.position.distanceTo(pivotMark.position);
  const px = 2 * Math.tan(camera.fov * Math.PI / 360) * dist / Math.max(1, renderer.domElement.clientHeight);
  pivotMark.scale.setScalar(Math.max(1e-3, px * 11)); // ~22 px across
}

// Follow Bit: keep the bit tip at the orbit centre while the simulation runs. Camera and target
// move together by the bit's motion, so zoom and viewing angle stay as the user set them.
const follow = { on: localStorage.getItem('cam-follow') === 'on', last: null };
function followSync() {
  const b = $('#sim-follow');
  b.classList.toggle('active', follow.on);
  b.setAttribute('aria-pressed', String(follow.on));
}
function followBit(tip) {
  if (!follow.on) { follow.last = tip.clone(); return; }
  if (!follow.last) {
    const d = tip.clone().sub(controls.target);
    controls.target.add(d); camera.position.add(d);
  } else {
    const d = tip.clone().sub(follow.last);
    if (d.lengthSq() > 0) { controls.target.add(d); camera.position.add(d); }
  }
  follow.last = tip.clone();
}
function setFollow(on) {
  follow.on = on;
  localStorage.setItem('cam-follow', on ? 'on' : 'off');
  follow.last = null; // re-centre on the bit when switched on
  followSync();
  if (on) updateTool();
}
$('#sim-follow').onclick = () => setFollow(!follow.on);
followSync();
// Panning moves the view away from the bit on purpose: stop following.
renderer.domElement.addEventListener('pointerdown', (ev) => {
  if (follow.on && (ev.button === 2 || (ev.button === 1 && ev.shiftKey))) setFollow(false);
}, true);

// ------------------------------------------------------------------ loop ----
const clock = new THREE.Clock();
function frame() {
  requestAnimationFrame(frame);
  const dt = Math.min(clock.getDelta(), 0.1);
  if (sim.playing && sim.n) {
    sim.t = Math.min(sim.total, sim.t + dt * sim.speed);
    if (sim.t >= sim.total) { sim.playing = false; syncPlay(); }
    carveTo(sim.t);
    updateTool();
    $('#sim-scrub').value = String(Math.round((sim.t / (sim.total || 1)) * 10000));
  }
  tool.spin(dt, sim.n > 0);
  if (sim.stock) sim.stock.sync();
  controls.update();
  if (layers.trail) updateTrailRibbon(); // keep the ribbon ~3 px wide while zooming/orbiting
  updatePivotMark();
  renderer.render(scene, camera);
}

// ------------------------------------------------------------- tool library manager ----
// A pop-out editor for the whole rack (T1-T16, T111 and any other numbers in the library). It
// edits chipcam-tools.json through /api/tools: geometry, and the feeds and speeds of the job
// material's preset. The file keeps mm. Each draft keeps the canonical mm values (raw); the
// manager's own mm / in toggle only changes how they are shown, so toggling never drifts.
const TM_FIELDS = [
  { k: 'name', label: 'Name', short: 'Name', text: true, w: 112 },
  { k: 'kind', label: 'Type', short: 'Type', kind: true, w: 88 },
  { k: 'diameter', label: 'Diameter', short: 'Ø', len: true, need: true, w: 54 },
  { k: 'flutes', label: 'Number of flutes', short: 'Fl', int: true, notFor: ['laser'], w: 26 },
  { k: 'flute_length', label: 'Cut length (flute length)', short: 'FL', len: true, notFor: ['laser'], w: 52 },
  { k: 'angle_deg', label: 'Included V angle, degrees', short: 'V°', only: ['v_bit', 'tapered_ball_nose'], w: 38 },
  { k: 'tip_diameter', label: 'Tip diameter (flat at the point)', short: 'Tip Ø', len: true, only: ['v_bit'], w: 46 },
  { k: 'tip_radius', label: 'Tip radius', short: 'Tip r', len: true, only: ['tapered_ball_nose'], w: 46 },
  { k: 'corner_radius', label: 'Corner radius', short: 'Crn r', len: true, only: ['bull_nose'], w: 46 },
  { k: 'rpm', label: 'Spindle speed', short: 'RPM', notFor: ['laser'], w: 50 },
  { k: 'feed', label: 'Cutting feed rate', short: 'Feed', feed: true, w: 52 },
  { k: 'plunge_feed', label: 'Plunge feed rate', short: 'Plunge', feed: true, notFor: ['laser'], w: 50 },
  { k: 'pass_depth', label: 'Pass depth (pocket step-down)', short: 'Step↓', len: true, notFor: ['laser'], w: 52 },
  { k: 'stepover', label: 'Stepover, % of diameter', short: 'Step↔', pct: true, notFor: ['laser'], w: 42 },
  { k: 'profile_step', label: "Cut-out pass depth (this job's profile step)", short: 'Cut-out', len: true, notFor: ['laser'], w: 52 },
  { k: 'power_pct', label: 'Laser power, %', short: 'Pwr', pct100: true, only: ['laser'], w: 40 },
  { k: 'passes', label: 'Laser passes', short: 'Pass', int: true, only: ['laser'], w: 36 },
  { k: 'notes', label: 'Notes', short: 'Notes', text: true, w: 0 },
];
// Short names in the Type dropdown (the full name is its tooltip); keeps the column narrow.
const TM_KIND_SHORT = { end_mill: 'Flat', ball_nose: 'Ball', bull_nose: 'Bull', v_bit: 'V-bit', tapered_ball_nose: 'Tap. ball', drill: 'Drill', thread_mill: 'Thread', laser: 'Laser' };
const tm = { drafts: new Map(), order: [], lib: null, units: localStorage.getItem('cam-tm-units') || units };
const tmApplies = (f, kind) => (!f.only || f.only.includes(kind)) && (!f.notFor || !f.notFor.includes(kind));
const tmScaled = (f) => f.len || f.feed;
function tmUnitLabel(f) {
  if (f.len) return tm.units;
  if (f.feed) return tm.units === 'in' ? 'ipm' : 'mm/m';
  if (f.pct || f.pct100) return '%';
  return '';
}
// Canonical (mm, fraction for stepover) -> text in the manager's units.
function tmShow(f, v) {
  if (v === null || v === undefined || v === '') return '';
  if (f.text || f.kind) return String(v);
  let x = Number(v);
  if (!Number.isFinite(x)) return '';
  if (tmScaled(f) && tm.units === 'in') x = x / 25.4;
  if (f.pct) x = x * 100;
  const d = f.int ? 0 : f.len ? (tm.units === 'in' ? 4 : 3) : f.feed ? (tm.units === 'in' ? 1 : 0) : f.pct ? 1 : 2;
  return String(Number(x.toFixed(d)));
}
// Typed text in the manager's units -> canonical mm.
function tmParse(f, s) {
  let x = Number(String(s).trim());
  if (!Number.isFinite(x)) return NaN;
  if (tmScaled(f) && tm.units === 'in') x = x * 25.4;
  if (f.pct) x = x / 100;
  return x;
}
const tmCanon = (v) => (v === null || v === undefined ? '' : v);

// Small side-view silhouettes so each bit can be recognised without reading its type.
function tmIcon(kind, empty, title) {
  const body = '#b9c3d1', edge = '#7f8b9c', flute = '#5b6675';
  let g;
  if (empty) g = '<path d="M6.5 2.5h7v20h-7z" fill="none" stroke="#5b6675" stroke-width="1" stroke-dasharray="2 2"/>';
  else if (kind === 'ball_nose') g = '<path d="M6 2h8v16a4 4 0 0 1-8 0z" fill="' + body + '" stroke="' + edge + '"/>' +
    '<path d="M8.4 8c0 5 .4 9 1.2 12.6M11.6 8c0 5-.4 9-1.2 12.6" fill="none" stroke="' + flute + '" stroke-width=".8"/>';
  else if (kind === 'bull_nose') g = '<path d="M6 2h8v17.5a2.5 2.5 0 0 1-2.5 2.5h-3a2.5 2.5 0 0 1-2.5-2.5z" fill="' + body + '" stroke="' + edge + '"/>' +
    '<path d="M8.3 8c0 5 .5 9 .8 13M11.7 8c0 5-.5 9-.8 13" fill="none" stroke="' + flute + '" stroke-width=".8"/>' +
    '<path d="M6 19.5a2.5 2.5 0 0 0 2.5 2.5M14 19.5a2.5 2.5 0 0 1-2.5 2.5" fill="none" stroke="#fbbf24" stroke-width="1.2"/>';
  else if (kind === 'v_bit') g = '<path d="M6 2h8v12l-4 8.5-4-8.5z" fill="' + body + '" stroke="' + edge + '"/>' +
    '<path d="M10 9v13" stroke="' + flute + '" stroke-width=".8"/>';
  else if (kind === 'tapered_ball_nose') g = '<path d="M5 2h10v8l-3.6 9.2a2 2 0 0 1-2.8 0L5 10z" fill="' + body + '" stroke="' + edge + '"/>' +
    '<path d="M8.6 9l.8 11M11.4 9l-.8 11" fill="none" stroke="' + flute + '" stroke-width=".8"/>';
  else if (kind === 'drill') g = '<path d="M6.5 2h7v15.5l-3.5 5.5-3.5-5.5z" fill="' + body + '" stroke="' + edge + '"/>' +
    '<path d="M6.5 6.5c2.5 1.6 4.5 1.6 7 0M6.5 10.5c2.5 1.6 4.5 1.6 7 0M6.5 14.5c2.5 1.6 4.5 1.6 7 0M8 19.5l2 3" fill="none" stroke="' + flute + '" stroke-width=".9"/>';
  else if (kind === 'thread_mill') g = '<path d="M7 2h6v4h-1.5v1.5l1.5 1-1.5 1 1.5 1-1.5 1 1.5 1-1.5 1 1.5 1-1.5 1 1.5 1-1.5 1 1.5 1-1.5 1 1.5 1H7z" fill="' + body + '" stroke="' + edge + '" stroke-linejoin="round"/>';
  else if (kind === 'laser') g = '<path d="M6 2h8v7l-2.2 4h-3.6L6 9z" fill="#6b7686" stroke="#9aa6b6"/>' +
    '<path d="M8.4 13.5h3.2L14 24H6z" fill="#fb923c" opacity=".85"/><path d="M10 13.5v10.5" stroke="#ef4444" stroke-width="1.2"/>';
  else if (kind === 'surfacing') g = '<path d="M8 2h4v7H8z" fill="' + body + '"/><path d="M1.5 9h17v6h-17z" fill="' + body + '" stroke="' + edge + '"/>' +
    '<path d="M4 15v3h3v-3M13 15v3h3v-3" fill="#e5e7eb" stroke="' + edge + '"/>';
  else g = '<path d="M6 2h8v20H6z" fill="' + body + '" stroke="' + edge + '"/>' + // flat end mill
    '<path d="M8.3 8c0 5 .5 9 .8 13.5M11.7 8c0 5-.5 9-.8 13.5" fill="none" stroke="' + flute + '" stroke-width=".8"/><path d="M6 21.6h8" stroke="#e5e7eb" stroke-width="1"/>';
  return '<svg class="cutter k-' + (empty ? 'empty' : kind) + '" viewBox="0 0 20 26" width="20" height="26" role="img" aria-label="' + esc(title || '') + '"><title>' + esc(title || '') + '</title>' + g + '</svg>';
}
function tmKindLabel(kind) {
  const x = (tm.lib && tm.lib.kinds || []).find((k) => k.kind === kind);
  return x ? x.label : kind;
}
function tmLoad() {
  tm.lib = S.library;
  tm.drafts.clear();
  tm.order = [];
  for (const s of tm.lib.slots) {
    const raw = {};
    for (const f of TM_FIELDS) raw[f.k] = s.empty ? '' : tmCanon(s[f.k]);
    if (s.empty) raw.kind = 'end_mill';
    tm.drafts.set(s.number, { slot: s, raw, orig: { ...raw }, txt: {}, empty: !!s.empty, filled: false, remove: false });
    tm.order.push(s.number);
  }
}
// Text shown in a field: what was typed (if it still matches the canonical value), else formatted.
function tmText(d, f) {
  const t = d.txt[f.k];
  if (t !== undefined) {
    if (f.text) { if (t === d.raw[f.k]) return t; }
    else {
      const p = t.trim() === '' ? '' : tmParse(f, t);
      if (p === '' ? d.raw[f.k] === '' : (Number.isFinite(p) && d.raw[f.k] !== '' && Math.abs(p - Number(d.raw[f.k])) < 1e-9) || (!Number.isFinite(p) && t !== '')) return t;
    }
  }
  return tmShow(f, d.raw[f.k]);
}
function tmSame(a, b) {
  if (a === '' || b === '' || typeof a === 'string' || typeof b === 'string') return String(a) === String(b);
  return Math.abs(a - b) < 1e-9;
}
function tmDirty(d) {
  if (d.remove) return true;
  if (d.empty) return d.filled && TM_FIELDS.some((f) => !f.kind && d.raw[f.k] !== '');
  return TM_FIELDS.some((f) => !tmSame(d.raw[f.k], d.orig[f.k]));
}
function tmRow(n) {
  const d = tm.drafts.get(n);
  const kind = d.raw.kind || 'end_mill';
  const s = d.slot;
  const span = TM_FIELDS.length; // icon + fields, not T# and actions
  const head = '<td class="tnum" title="' + esc((s.group ? s.group + ' · ' : '') + (s.source || 'empty slot')) + '"><b>T' + n + '</b></td>';
  if (d.remove) {
    return '<tr data-tn="' + n + '" class="removed">' + head + '<td class="ico">' + tmIcon(kind, false, tmKindLabel(kind)) + '</td><td colspan="' + (span - 1) + '" class="muted">' + esc(s.name || '') + ' will be removed from the library when you save. <button data-tm="undo">Undo</button></td><td></td></tr>';
  }
  if (d.empty && !d.filled) {
    const hint = s.builtin ? 'Empty in your library (cuts with the built-in ' + esc(s.name) + ')' : 'Empty slot';
    return '<tr data-tn="' + n + '" class="emptyslot">' + head + '<td class="ico">' + tmIcon('', true, 'Empty slot') + '</td><td colspan="' + (span - 1) + '"><span class="muted">' + hint + '</span> <button data-tm="fill">+ Fill slot</button></td><td></td></tr>';
  }
  const cells = TM_FIELDS.map((f) => {
    if (!tmApplies(f, kind)) return '<td class="na">–</td>';
    const v = tmText(d, f);
    const changed = !d.empty && !tmSame(d.raw[f.k], d.orig[f.k]) ? ' changed' : '';
    if (f.kind) {
      return '<td><select data-k="kind" class="' + changed.trim() + '" title="' + esc(tmKindLabel(kind)) + '">' + tm.lib.kinds.map((x) => '<option value="' + x.kind + '"' + (x.kind === kind ? ' selected' : '') + ' title="' + esc(x.label) + '">' + esc(TM_KIND_SHORT[x.kind] || x.label) + '</option>').join('') + '</select></td>';
    }
    const ph = d.empty && s.builtin ? tmShow(f, s[f.k]) : '';
    const tip = f.text && v ? ' title="' + esc(v) + '"' : '';
    return '<td><input data-k="' + f.k + '" class="' + ((f.text ? 'txt ' : 'num ') + changed).trim() + '" type="text"' + (f.text ? '' : ' inputmode="decimal"') + ' value="' + esc(v) + '" placeholder="' + esc(ph) + '"' + tip + '></td>';
  }).join('');
  const act = d.empty ? '<button data-tm="unfill" title="Leave this slot empty">✕</button>' : '<button data-tm="remove" title="Remove this tool from the library">✕</button>';
  return '<tr data-tn="' + n + '" class="' + (tmDirty(d) ? 'dirty' : '') + '">' + head + '<td class="ico">' + tmIcon(kind, false, tmKindLabel(kind)) + '</td>' + cells + '<td class="act">' + act + '</td></tr>';
}
function tmRender() {
  const lib = tm.lib;
  const u = tm.units === 'in' ? 'inches · in/min' : 'mm · mm/min';
  $('#tm-sub').innerHTML = 'Feeds &amp; speeds for <b>' + esc(lib.material) + '</b> on <b>' + esc(lib.machine) + '</b> (this job’s material). Other material presets in the file are kept. Units: <b>' + u + '</b>. File: <code>' + esc(lib.file || '–') + '</code>';
  if (lib.source === 'starter') $('#tm-sub').innerHTML += '<br><b>Starter library</b> (generic bits, no tool library of your own yet). <a href="#" id="tm-import-link">Import tool library</a> to use yours; saving a change keeps the starter as your chipcam-tools.json.';
  $$('#tm-units button').forEach((b) => { b.classList.toggle('on', b.dataset.tmu === tm.units); b.classList.toggle('active', b.dataset.tmu === tm.units); });
  const cols = '<colgroup><col style="width:34px"><col style="width:26px">' + TM_FIELDS.map((f) => '<col' + (f.w ? ' style="width:' + f.w + 'px"' : '') + '>').join('') + '<col style="width:28px"></colgroup>';
  $('#tm-table').querySelector('colgroup')?.remove();
  $('#tm-table').insertAdjacentHTML('afterbegin', cols);
  $('#tm-head').innerHTML = '<tr><th title="Tool number (hover a number to see where its feeds come from)">T#</th><th class="ico" title="Cutter shape"></th>' + TM_FIELDS.map((f) => {
    const ul = tmUnitLabel(f);
    return '<th class="' + (f.text || f.kind ? 'l' : 'r') + '" title="' + esc(f.label + (ul ? ' (' + (f.feed ? (tm.units === 'in' ? 'in/min' : 'mm/min') : ul) + ')' : '')) + '">' + esc(f.short) + (ul ? '<span class="u">(' + ul + ')</span>' : '') + '</th>';
  }).join('') + '<th></th></tr>';
  $('#tm-body').innerHTML = tm.order.map(tmRow).join('');
  tmSync();
}
function tmSync() {
  const n = [...tm.drafts.values()].filter(tmDirty).length;
  $('#tm-save').disabled = !n;
  $('#tm-save').textContent = n ? 'Save Tool Library (' + n + ')' : 'Save Tool Library';
}
function openToolMgr(focus) {
  if (!S || !S.library) return;
  if (!$('#dlg-tools').open) { tm.units = localStorage.getItem('cam-tm-units') || units; tmLoad(); }
  else if (![...tm.drafts.values()].some(tmDirty)) tmLoad();
  tmRender();
  $('#tm-err').textContent = '';
  const dlg = $('#dlg-tools');
  if (!dlg.open) dlg.showModal();
  if (focus !== undefined && focus !== null) {
    const tr = $('#tm-body tr[data-tn="' + focus + '"]');
    if (tr) { tr.scrollIntoView({ block: 'center' }); tr.classList.add('focus'); setTimeout(() => tr.classList.remove('focus'), 1600); const inp = tr.querySelector('input'); if (inp) inp.focus(); }
  }
}
function tmReplaceRow(n) {
  const tr = $('#tm-body tr[data-tn="' + n + '"]');
  if (tr) tr.outerHTML = tmRow(n);
  tmSync();
}
$('#tm-body').addEventListener('input', (e) => {
  const tr = e.target.closest('tr[data-tn]'); const k = e.target.dataset.k;
  if (!tr || !k) return;
  const n = Number(tr.dataset.tn), d = tm.drafts.get(n);
  const f = TM_FIELDS.find((x) => x.k === k);
  const t = e.target.value;
  d.txt[k] = t;
  if (f.kind || f.text) d.raw[k] = t;
  else if (t.trim() === '') d.raw[k] = '';
  else { const p = tmParse(f, t); if (Number.isFinite(p)) d.raw[k] = p; else return; } // half-typed ("-", ".") keeps the last good value
  if (k === 'kind') { tmReplaceRow(n); const sel = $('#tm-body tr[data-tn="' + n + '"] select'); if (sel) sel.focus(); return; }
  e.target.classList.toggle('changed', !d.empty && !tmSame(d.raw[k], d.orig[k]));
  tr.classList.toggle('dirty', tmDirty(d));
  tmSync();
});
$('#tm-body').addEventListener('change', (e) => { if (e.target.dataset.k === 'kind') e.target.dispatchEvent(new Event('input', { bubbles: true })); });
$('#tm-units').addEventListener('click', (e) => {
  const b = e.target.closest('button[data-tmu]'); if (!b || b.dataset.tmu === tm.units) return;
  tm.units = b.dataset.tmu;
  localStorage.setItem('cam-tm-units', tm.units);
  tmRender(); // canonical mm values are untouched, so toggling back and forth never drifts
});
$('#tm-body').addEventListener('click', (e) => {
  const b = e.target.closest('button[data-tm]'); if (!b) return;
  const n = Number(b.closest('tr').dataset.tn), d = tm.drafts.get(n), a = b.dataset.tm;
  if (a === 'fill') {
    d.filled = true;
    d.txt = {};
    if (d.slot.builtin) for (const f of TM_FIELDS) if (!f.kind && d.slot[f.k] !== undefined && d.slot[f.k] !== null) d.raw[f.k] = d.slot[f.k];
  } else if (a === 'unfill') { d.filled = false; d.txt = {}; for (const f of TM_FIELDS) d.raw[f.k] = ''; d.raw.kind = 'end_mill'; }
  else if (a === 'remove') d.remove = true;
  else if (a === 'undo') d.remove = false;
  tmReplaceRow(n);
  if (a === 'fill') { const inp = $('#tm-body tr[data-tn="' + n + '"] input[data-k="name"]'); if (inp) inp.focus(); }
});
$('#tm-add').onclick = () => {
  const v = prompt('Tool number to add (for example 17, or 112 for another laser):');
  if (v === null) return;
  const n = Number(String(v).trim().replace(/^t/i, ''));
  if (!Number.isInteger(n) || n < 1 || n > 9999) { toast('A tool number is a whole number from 1 up', true); return; }
  if (!tm.drafts.has(n)) {
    const raw = {}; for (const f of TM_FIELDS) raw[f.k] = ''; raw.kind = 'end_mill';
    tm.drafts.set(n, { slot: { number: n, empty: true }, raw, orig: { ...raw }, txt: {}, empty: true, filled: true, remove: false });
    tm.order.push(n); tm.order.sort((a, b) => a - b);
    tmRender();
  }
  openToolMgr(n);
};
function tmEdits() {
  const out = [];
  for (const n of tm.order) {
    const d = tm.drafts.get(n);
    if (!tmDirty(d)) continue;
    if (d.remove) { out.push({ number: n, id: d.slot.id, remove: true }); continue; }
    const kind = d.raw.kind || 'end_mill';
    const e = { number: n };
    if (d.slot.id) e.id = d.slot.id;
    if (d.empty) { e.kind = kind; e.units = tm.units; }
    for (const f of TM_FIELDS) {
      if (f.kind) { if (!d.empty && d.raw.kind !== d.orig.kind) e.kind = kind; continue; }
      if (!tmApplies(f, kind)) continue;
      const v = d.raw[f.k];
      if (!d.empty && tmSame(v, d.orig[f.k])) continue;
      if (v === '') {
        if (f.need && d.empty) throw new Error('T' + n + ': ' + f.label + ' is needed');
        if (d.txt[f.k] !== undefined && d.txt[f.k].trim() !== '' && !f.text) throw new Error('T' + n + ': ' + f.label + ' “' + d.txt[f.k] + '” isn’t a number');
        continue;
      }
      if (!f.text && d.txt[f.k] !== undefined && d.txt[f.k].trim() !== '' && !Number.isFinite(tmParse(f, d.txt[f.k]))) throw new Error('T' + n + ': ' + f.label + ' “' + d.txt[f.k] + '” isn’t a number');
      e[f.k] = f.text ? v : Number(v);
    }
    if (d.empty && !String(d.raw.name || '').trim()) throw new Error('T' + n + ': give the new tool a name');
    out.push(e);
  }
  return out;
}
$('#tm-save').onclick = async () => {
  $('#tm-err').textContent = '';
  let edits;
  try { edits = tmEdits(); } catch (err) { $('#tm-err').textContent = err.message; return; }
  if (!edits.length) return;
  $('#tm-save').disabled = true; $('#tm-save').textContent = 'Saving…';
  try {
    const st = await api('/api/tools', { tools: edits });
    setState(st);
    tmLoad();
    tmRender();
    toast('Saved ' + edits.length + ' tool' + (edits.length > 1 ? 's' : '') + ' to the library · toolpaths recalculated');
  } catch (err) { $('#tm-err').textContent = err.message; tmSync(); }
};
function tmClose() {
  const dirty = [...tm.drafts.values()].some(tmDirty);
  if (dirty && !confirm('Close without saving your tool changes?')) return false;
  $('#dlg-tools').close();
  return true;
}
$('#tm-close').onclick = tmClose;
$('#tm-cancel').onclick = tmClose;
$('#dlg-tools').addEventListener('cancel', (e) => { e.preventDefault(); tmClose(); });
$('[data-tab="tools"]').addEventListener('dblclick', () => openToolMgr());
$('#tab-tools').addEventListener('click', (e) => {
  const open = e.target.closest('[data-toolmgr]');
  if (open) { openToolMgr(open.dataset.toolmgr === '' ? undefined : Number(open.dataset.toolmgr)); }
});

// Test and automation hooks (used by the headless smoke test).
window.chipcam = {
  state: () => S, sim, setView, setActive,
  camera, controls, openToolMgr, trail, orbitPivot, follow,
  arrange: () => ({ unlocked: arrangeUnlocked, locks: [...partLocks], dragging: !!drag }),
  placementProblem: (name, pl) => placementProblem(partByName(name), { ...partByName(name).placement, ...(pl || {}) }),
  seek(fraction) { sim.t = fraction * sim.total; carveTo(sim.t); updateTool(); $('#sim-scrub').value = String(Math.round(fraction * 10000)); },
  reliefMode: () => reliefMode,
  ready: false,
};

function reliefJobFromForm() {
  const j = JSON.parse(JSON.stringify(S?.relief?.job || {}));
  const n = (id, d) => { const el = document.getElementById(id); return el ? Number(el.value) : d; };
  const s = (id, d) => { const el = document.getElementById(id); return el ? el.value : d; };
  const c = (id, d) => { const el = document.getElementById(id); return el ? el.checked : d; };
  j.stock_x = n('rf-sx', j.stock_x); j.stock_y = n('rf-sy', j.stock_y); j.stock_z = n('rf-sz', j.stock_z);
  j.size_x = n('rf-x', j.size_x); j.size_y = n('rf-y', j.size_y); j.depth = n('rf-z', j.depth);
  j.origin_x = n('rf-ox', j.origin_x); j.origin_y = n('rf-oy', j.origin_y);
  j.rough = j.rough || {};
  j.rough.enabled = c('rf-rough', true);
  j.rough.strategy = s('rf-rstrat', 'zlevel');
  j.rough.tool = s('rf-rtool', 'endmill');
  j.rough.diameter = n('rf-rd', 6.35);
  j.rough.stepdown = n('rf-rstep', 2);
  j.rough.stepover = n('rf-rso', 0.4);
  j.rough.allowance = n('rf-allow', 0.4);
  j.finish = j.finish || {};
  j.finish.enabled = c('rf-fin', true);
  j.finish.tool = s('rf-ftool', 'ballnose');
  j.finish.diameter = n('rf-fd', 3.175);
  j.finish.tip_radius = n('rf-tip', 0.5);
  j.finish.angle_deg = n('rf-tang', 6.2);
  j.finish.raster_deg = n('rf-ang', 0);
  j.finish.cross = c('rf-cross', true);
  j.finish.stepover = n('rf-fso', 0.1);
  j.boundary = j.boundary || {};
  j.boundary.kind = s('rf-bound', 'rect');
  j.boundary.cutout = c('rf-cut', false);
  return j;
}
function renderRelief() {
  const tab = $('#tab-relief');
  if (!tab) return;
  const j = S?.relief?.job || {};
  const r = j.rough || {}, f = j.finish || {}, b = j.boundary || {};
  const res = S?.relief?.result;
  tab.innerHTML =
    '<div class="card"><h4>3D relief</h4>' +
    '<p class="muted small">STL, 3MF or a grayscale heightmap (white high). Placed on the stock with X/Y size and Z depth. Z0 is the stock top.</p>' +
    '<div class="kv">' +
    '<label>Stock X / Y / Z (mm)</label><span><input id="rf-sx" class="dim-input" type="number" value="' + (j.stock_x ?? 160) + '"> <input id="rf-sy" class="dim-input" type="number" value="' + (j.stock_y ?? 120) + '"> <input id="rf-sz" class="dim-input" type="number" value="' + (j.stock_z ?? 18) + '"></span>' +
    '<label>Relief X / Y / depth (mm)</label><span><input id="rf-x" class="dim-input" type="number" value="' + (j.size_x ?? 140) + '"> <input id="rf-y" class="dim-input" type="number" value="' + (j.size_y ?? 100) + '"> <input id="rf-z" class="dim-input" type="number" value="' + (j.depth ?? 8) + '"></span>' +
    '<label>Origin X / Y (mm)</label><span><input id="rf-ox" class="dim-input" type="number" value="' + (j.origin_x ?? 10) + '"> <input id="rf-oy" class="dim-input" type="number" value="' + (j.origin_y ?? 10) + '"></span>' +
    '</div>' +
    '<div class="row" style="margin-top:8px;gap:6px;display:flex;flex-wrap:wrap">' +
    '<button id="rf-sample" class="tb-btn primary">Sample panel</button>' +
    '<button type="button" id="rf-load" class="tb-btn">Load file</button>' +
    '<input id="rf-file" type="file" accept=".stl,.3mf,.png,.jpg,.jpeg" hidden>' +
    '<button id="rf-solve" class="tb-btn">Recalculate</button></div>' +
    '<p class="muted small" id="rf-name">' + esc(S?.relief?.name || 'No relief loaded') + '</p></div>' +
    '<div class="card"><h4>Roughing</h4><div class="kv">' +
    '<label><input id="rf-rough" type="checkbox" ' + (r.enabled !== false ? 'checked' : '') + '> Enable</label><span></span>' +
    '<label>Strategy</label><select id="rf-rstrat"><option value="zlevel"' + (r.strategy !== 'raster' ? ' selected' : '') + '>Z-level (waterline)</option><option value="raster"' + (r.strategy === 'raster' ? ' selected' : '') + '>Raster</option></select>' +
    '<label>Tool</label><select id="rf-rtool"><option value="endmill"' + (r.tool !== 'ballnose' ? ' selected' : '') + '>Flat end mill</option><option value="ballnose"' + (r.tool === 'ballnose' ? ' selected' : '') + '>Ball nose</option></select>' +
    '<label>Diameter (mm)</label><input id="rf-rd" class="dim-input" type="number" step="0.1" value="' + (r.diameter ?? 6.35) + '">' +
    '<label>Stepdown (mm)</label><input id="rf-rstep" class="dim-input" type="number" step="0.1" value="' + (r.stepdown ?? 2) + '">' +
    '<label>Stepover (× Ø)</label><input id="rf-rso" class="dim-input" type="number" step="0.05" value="' + (r.stepover ?? 0.4) + '">' +
    '<label>Leave stock (mm)</label><input id="rf-allow" class="dim-input" type="number" step="0.05" value="' + (r.allowance ?? 0.4) + '">' +
    '</div></div>' +
    '<div class="card"><h4>Finishing</h4><div class="kv">' +
    '<label><input id="rf-fin" type="checkbox" ' + (f.enabled !== false ? 'checked' : '') + '> Enable</label><span></span>' +
    '<label>Tool</label><select id="rf-ftool"><option value="ballnose"' + (f.tool !== 'tapered' ? ' selected' : '') + '>Ball nose</option><option value="tapered"' + (f.tool === 'tapered' ? ' selected' : '') + '>Tapered ball nose</option></select>' +
    '<label>Diameter (mm)</label><input id="rf-fd" class="dim-input" type="number" step="0.1" value="' + (f.diameter ?? 3.175) + '">' +
    '<label>Tip radius / taper °</label><span><input id="rf-tip" class="dim-input" type="number" step="0.1" value="' + (f.tip_radius ?? 0.5) + '"> <input id="rf-tang" class="dim-input" type="number" step="0.1" value="' + (f.angle_deg ?? 6.2) + '"></span>' +
    '<label>Raster angle</label><select id="rf-ang"><option value="0"' + (Number(f.raster_deg) === 0 ? ' selected' : '') + '>0°</option><option value="45"' + (Number(f.raster_deg) === 45 ? ' selected' : '') + '>45°</option><option value="90"' + (Number(f.raster_deg) === 90 ? ' selected' : '') + '>90°</option></select>' +
    '<label><input id="rf-cross" type="checkbox" ' + (f.cross !== false ? 'checked' : '') + '> Cross pass</label><span></span>' +
    '<label>Stepover (× Ø)</label><input id="rf-fso" class="dim-input" type="number" step="0.01" value="' + (f.stepover ?? 0.1) + '">' +
    '</div></div>' +
    '<div class="card"><h4>Boundary</h4><div class="kv">' +
    '<label>Clip to</label><select id="rf-bound"><option value="rect"' + (b.kind !== 'outline' ? ' selected' : '') + '>Rectangle</option><option value="outline"' + (b.kind === 'outline' ? ' selected' : '') + '>Relief outline</option></select>' +
    '<label><input id="rf-cut" type="checkbox" ' + (b.cutout ? 'checked' : '') + '> Outer profile cut-out</label><span></span>' +
    '</div></div>' +
    (res ? '<div class="card"><h4>Result</h4><div class="row"><span>Cut time (est.)</span><span>' + esc(res.estimate) + '</span></div><div class="row"><span>Operations</span><span>' + res.ops.length + '</span></div><div class="row"><span>G-code lines</span><span>' + res.gcode_lines + '</span></div></div>' : '');
  $('#rf-sample').onclick = async () => {
    reliefMode = true;
    toast('Building sample relief …');
    try { setState(await api('/api/relief/sample', { job: reliefJobFromForm() }), { refit: true }); toast('Sample relief · ' + (S.relief.result?.estimate || '')); } catch (e) { toast(esc(e.message), true, 9000); }
  };
  $('#rf-solve').onclick = async () => {
    if (!S?.relief?.loaded) return toast('Load a relief first', true);
    reliefMode = true;
    toast('Calculating relief toolpaths …');
    try { setState(await api('/api/relief/solve', { job: reliefJobFromForm() }), { refit: true }); toast('Relief · ' + (S.relief.result?.estimate || '')); } catch (e) { toast(esc(e.message), true, 9000); }
  };
  const file = $('#rf-file');
  $('#rf-load').onclick = () => file.click();
  file.onchange = async () => {
    const f = file.files[0];
    if (!f) return;
    reliefMode = true;
    toast('Loading ' + esc(f.name) + ' …');
    try {
      await api('/api/relief/solve', { job: reliefJobFromForm() }).catch(() => {});
      const buf = await f.arrayBuffer();
      const resp = await fetch('/api/relief/file?name=' + encodeURIComponent(f.name), { method: 'POST', body: buf });
      const data = await resp.json();
      if (!resp.ok) throw new Error(data.error || resp.statusText);
      setState(data, { refit: true });
      toast('Loaded ' + esc(f.name) + ' · ' + (S.relief.result?.estimate || ''));
    } catch (e) { toast(esc(e.message), true, 9000); }
  };
}
$('#btn-relief').onclick = async () => {
  reliefMode = true;
  $$('.tabs button').forEach((x) => x.classList.toggle('active', x.dataset.tab === 'relief'));
  $$('.tab').forEach((t) => t.classList.toggle('active', t.id === 'tab-relief'));
  const title = $('#panel-title'); if (title) title.textContent = TAB_TITLE.relief;
  $('#btn-relief')?.classList.add('active');
  if (!S?.relief?.result) {
    toast('Building sample relief …');
    try { setState(await api('/api/relief/sample', { job: S?.relief?.job || {} }), { refit: true }); toast('Sample relief · ' + (S.relief.result?.estimate || '')); } catch (e) { toast(esc(e.message), true, 9000); }
  } else {
    setState(S, { refit: true });
  }
};

(async () => {
  try {
    const st = await api('/api/state');
    setState(st, { refit: true });
  } catch (e) { toast('Could not reach ChipCAM: ' + esc(e.message), true, 10000); }
  window.chipcam.ready = true;
  frame();
  // A design sent from SolidCraft (ChipCAM) or loaded another way bumps the revision: pick it up.
  setInterval(async () => {
    try {
      const { rev } = await api('/api/rev');
      if (S && rev !== S.rev && !drag) {
        activeSheet = 0;
        setState(await api('/api/state'), { refit: true });
        if (S.notice) toast(esc(S.notice), /couldn|wasn't/.test(S.notice), 7000);
      }
    } catch (e) { /* server restarting: try again next tick */ }
  }, 1500);
})();


// ------------------------------------------------------- tool library import / export ----
$('#tm-export').onclick = () => {
  const a = document.createElement('a');
  a.href = '/api/tools/export';
  a.download = 'chipcam-tools.json';
  document.body.appendChild(a); a.click(); a.remove();
  toast('Tool library downloaded as chipcam-tools.json');
};
const tli = { text: null };
function tliReset() {
  tli.text = null;
  $('#tli-info').innerHTML = '';
  $('#tli-err').textContent = '';
  $('#tli-merge').disabled = true;
  $('#tli-replace').disabled = true;
}
$('#tm-import').onclick = () => {
  const dirty = [...tm.drafts.values()].some(tmDirty);
  if (dirty && !confirm('You have unsaved tool changes. Import anyway and lose them?')) return;
  tliReset();
  $('#tli-file').value = '';
  $('#dlg-tlib-import').showModal();
};
$('#tli-cancel').onclick = () => $('#dlg-tlib-import').close();
$('#tli-file').onchange = async () => {
  tliReset();
  const f = $('#tli-file').files[0];
  if (!f) return;
  try {
    const text = await f.text();
    const pv = await api('/api/tools/import/preview', { text });
    tli.text = text;
    const rows = pv.tools.slice(0, 40).map(t => '<tr><td>' + (t.number ? 'T' + t.number : '—') + '</td><td>' + esc(t.name || '') + '</td><td>' + (t.diameter != null ? len(t.diameter, 3) : '') + '</td></tr>').join('');
    $('#tli-info').innerHTML = '<p><b>' + esc(f.name) + '</b>: ' + esc(pv.format) + ', <b>' + pv.count + ' tool' + (pv.count === 1 ? '' : 's') + '</b>.'
      + (pv.same_numbers ? ' ' + pv.same_numbers + ' have the same number as a tool in your library (' + pv.current_count + ' tools now).' : '') + '</p>'
      + (pv.warnings && pv.warnings.length ? '<p class="muted small">' + pv.warnings.map(esc).join('<br>') + '</p>' : '')
      + '<div style="max-height:240px;overflow:auto"><table class="tm-table"><tbody>' + rows + '</tbody></table>' + (pv.tools.length > 40 ? '<div class="muted small">… and ' + (pv.tools.length - 40) + ' more</div>' : '') + '</div>'
      + '<p class="muted small">Merge: tools with the same number are replaced, others added. Replace: the whole library becomes this file (the old one is backed up).</p>';
    $('#tli-merge').disabled = false;
    $('#tli-replace').disabled = false;
  } catch (err) { $('#tli-err').textContent = err.message; }
};
async function tliImport(mode) {
  if (!tli.text) return;
  if (mode === 'replace' && !confirm('Replace your whole tool library with this file? The current library is backed up first.')) return;
  $('#tli-merge').disabled = true; $('#tli-replace').disabled = true;
  try {
    const st = await api('/api/tools/import', { text: tli.text, mode });
    setState(st);
    $('#dlg-tlib-import').close();
    tm.drafts.clear();
    tmLoad();
    tmRender();
    toast((st.import_message || 'Tool library imported') + ' · toolpaths recalculated');
  } catch (err) { $('#tli-err').textContent = err.message; $('#tli-merge').disabled = false; $('#tli-replace').disabled = false; }
}
$('#tli-merge').onclick = () => tliImport('merge');
$('#tli-replace').onclick = () => tliImport('replace');
document.addEventListener('click', (e) => { if (e.target && e.target.id === 'tm-import-link') { e.preventDefault(); $('#tm-import').click(); } });

// ------------------------------------------------------------ tool library tabs ----
const tmTab = { cur: 'tools' };
function renderRulesTab() {
  if (!S || !S.rules) return;
  const r = S.rules;
  const ends = S.solve.tools.filter((t) => t.kind === 'EndMill');
  const pocketBoxes = ends.map((t) => '<label><input type="checkbox" data-pocket="' + t.number + '" ' + (r.pocket_tools.includes(t.number) ? 'checked' : '') + '> T' + t.number + ' ' + esc(t.name) + '</label>').join('');
  $('#tm-rules').innerHTML =
    '<p class="tm-help">ChipCAM picks the best tool for each cut automatically (for pockets, dados and rabbets, the biggest pocket tool that fits), which saves CAM setup time. You can override its choice here for each type of cut.</p>' +
    '<div class="card"><h4>Rules · this job</h4><div class="kv">' +
    '<label>Cut-out (profile) tool</label><select data-set="rules.profile_tool">' + ends.map((t) => '<option value="' + t.number + '"' + (t.number === r.profile_tool ? ' selected' : '') + '>T' + t.number + ' ' + esc(t.name) + '</option>').join('') + '</select>' +
    '<label>Pocket, dado and rabbet tools (biggest that fits wins)</label><span class="tm-pockets">' + pocketBoxes + '</span>' +
    '<label>Into spoilboard (mm)</label>' + num('rules.cut_through', r.cut_through, 0.05) +
    '<label>Tabs per part</label>' + num('rules.tabs', r.tabs, 1) +
    '<label>Tab length (mm)</label>' + num('rules.tab_length', r.tab_length, 0.5) +
    '<label>Tab thickness (mm)</label>' + num('rules.tab_thickness', r.tab_thickness, 0.1) +
    '<label>Ramp angle (°)</label>' + num('rules.ramp_angle', r.ramp_angle, 0.5) +
    '<label>Finish pass, wide pockets (mm)</label>' + num('rules.finish_pass', r.finish_pass, 0.05) +
    '</div><p class="muted small">Rules are saved with this job\'s .cam.json, next to the design, as before. Holes: ChipCAM has no drilling operations yet.</p></div>';
}
function refreshRulesTab() { if (tmTab.cur === 'rules' && $('#dlg-tools').open) renderRulesTab(); }
function setTmTab(t) {
  tmTab.cur = t;
  $$('[data-tmtab]').forEach((b) => b.classList.toggle('active', b.dataset.tmtab === t));
  $('#tm-rules').hidden = t !== 'rules';
  $('#dlg-tools .tm-scroll').hidden = t !== 'tools';
  $('#dlg-tools .tm-foot').hidden = t !== 'tools';
  if (t === 'rules') renderRulesTab();
}
$$('[data-tmtab]').forEach((b) => b.onclick = () => setTmTab(b.dataset.tmtab));
async function rulesChange(e) {
  const el = e.target;
  const body = {};
  if (el.dataset.pocket) {
    const list = $$('#tm-rules [data-pocket]').filter((x) => x.checked).map((x) => Number(x.dataset.pocket));
    if (!list.length) { toast('Keep at least one pocket tool', true); renderRulesTab(); return; }
    body.rules = { pocket_tools: list };
  } else if (el.dataset.set) {
    const path = el.dataset.set.split('.');
    let o = body;
    for (let i = 0; i < path.length - 1; i++) o = o[path[i]] = o[path[i]] || {};
    o[path[path.length - 1]] = Number(el.value);
  } else return;
  try { setState(await api('/api/settings', body)); renderRulesTab(); renderTools(); toast('Rules saved · recalculated'); } catch (err) { toast(esc(err.message), true); }
}
$('#tm-rules').addEventListener('change', rulesChange);

// ------------------------------------------------------- post processor ----
// The post picker next to Export and a short list of plain-English options. Each is saved in the
// job's .cam.json (machine.*); a post skips or comments out what its controller can't do.
let lastWarmup = 4.5;
function postOptionsHtml() {
  const m = S.machine, p = S.post || {};
  const chk = (key, label, on, extra = '', title = '') => '<label class="opt" title="' + esc(title) + '"><input type="checkbox" data-opt="' + key + '"' + (on ? ' checked' : '') + '> <span>' + label + '</span></label>' + extra;
  const numIn = (key, v, step = 0.5) => '<input type="number" step="' + step + '" data-optnum="' + key + '" value="' + v + '">';
  const lineNos = m.line_numbers == null ? !!p.line_numbers : m.line_numbers;
  const warm = m.spindle_delay_s > 0;
  if (warm) lastWarmup = m.spindle_delay_s;
  return '<h4>Post: ' + esc(p.name || '') + (p.tested ? '' : ' <span class="badge warn" title="Only Masso has been run on a real machine">untested</span>') + '</h4>' +
    '<p class="muted small">' + esc(p.note || '') + (p.tested ? '' : ' Check the G-code in a simulator or with an air cut before cutting.') + '</p>' +
    chk('park', 'Park the tool when done', m.park, '<div class="sub' + (m.park ? '' : ' off') + '">X ' + numIn('park_x', m.park_x, 10) + ' Y ' + numIn('park_y', m.park_y, 10) + ' mm, at safe Z</div>', 'Go to this spot at the end of the program') +
    chk('return_home', 'Return to home (machine zero) at the end', m.return_home, '', 'Masso: G28 homing. Others: back to X0 Y0') +
    chk('warmup', 'Spindle warm-up at the start', warm, '<div class="sub' + (warm ? '' : ' off') + '">wait ' + numIn('spindle_delay_s', warm ? m.spindle_delay_s : lastWarmup, 0.5) + ' s after the spindle starts</div>', 'A pause (G4) so the spindle reaches speed before cutting') +
    chk('pause_after_tool_change', 'Pause after each tool change', m.pause_after_tool_change, '', 'Stop so you can check the new tool, then resume. A hand-change post (GRBL) already stops.') +
    chk('dust', 'Dust collector / vacuum on and off', m.dust, '<div class="sub' + (m.dust ? '' : ' off') + '">on <input type="text" data-optstr="dust_on" value="' + esc(m.dust_on) + '" placeholder="M64 P1" size="9"> off <input type="text" data-optstr="dust_off" value="' + esc(m.dust_off) + '" placeholder="M65 P1" size="9">' + (p.dust === false ? '<br><span class="muted">this post has no dust code: written as a comment only</span>' : '') + '</div>', 'On before the first cut, off after the spindle stops. Use the M-code or output your machine wires it to.') +
    '<label class="opt">Coolant / mist <select data-optsel="coolant"><option value="off"' + (m.coolant === 'off' ? ' selected' : '') + '>off</option><option value="mist"' + (m.coolant === 'mist' ? ' selected' : '') + '>mist (M7)</option><option value="flood"' + (m.coolant === 'flood' ? ' selected' : '') + '>coolant (M8)</option></select></label>' +
    '<label class="opt">Safe Z height ' + numIn('safe_z', m.safe_z, 0.5) + ' mm</label>' +
    chk('line_numbers', 'Add line numbers', lineNos, '', 'N10, N20 ...') +
    chk('comments', 'Include comments', m.comments, '', 'Off: the G-code is code only') +
    chk('compact', 'Compact output (smaller files)', m.compact, '', 'Off: a header with the tool list, and a comment for each tool change, part and operation. Use compact for very big files.') +
    '<p class="muted small">Custom posts: put a <code>name.post.json</code> in <code>' + esc(S.posts_dir || '') + '</code> or beside the design.</p>';
}

function renderPost() {
  if (!S || !S.posts) return;
  const sel = $('#post-select');
  sel.innerHTML = S.posts.map((p) => '<option value="' + esc(p.id) + '"' + (p.id === S.post.id ? ' selected' : '') + '>' + esc(p.name) + (p.tested ? '' : ' (untested)') + '</option>').join('') +
    (S.posts.some((p) => p.id === S.post.id) ? '' : '<option value="' + esc(S.post.id) + '" selected>' + esc(S.post.name) + '</option>');
  const exportLbl = $('#export-label'); if (exportLbl) exportLbl.textContent = 'Export .' + S.post.extension;
  $('#btn-export').title = 'Write ' + S.post.name + ' .' + S.post.extension + ' files beside the .sc file';
  const panel = $('#post-panel');
  if (!panel.classList.contains('hidden') && !panel.contains(document.activeElement)) panel.innerHTML = postOptionsHtml();
}

async function savePost(machine, msg) {
  try { setState(await api('/api/settings', { machine })); toast(msg || 'Recalculated'); } catch (e) { toast(esc(e.message), true); }
}
$('#post-select').onchange = (e) => savePost({ post: e.target.value }, 'Post: ' + e.target.selectedOptions[0].textContent);
$('#btn-post-opts').onclick = (e) => {
  e.stopPropagation();
  const panel = $('#post-panel');
  const open = panel.classList.contains('hidden');
  panel.classList.toggle('hidden', !open);
  $('#btn-post-opts').setAttribute('aria-expanded', open);
  if (open) panel.innerHTML = postOptionsHtml();
};
document.addEventListener('click', (e) => {
  const panel = $('#post-panel');
  if (!panel.classList.contains('hidden') && !panel.contains(e.target) && !$('#btn-post-opts').contains(e.target)) { panel.classList.add('hidden'); $('#btn-post-opts').setAttribute('aria-expanded', 'false'); }
});
$('#post-panel').addEventListener('change', (e) => {
  const t = e.target;
  if (t.dataset.opt) {
    const k = t.dataset.opt, on = t.checked;
    if (k === 'warmup') return savePost({ spindle_delay_s: on ? lastWarmup : 0 });
    return savePost({ [k]: on });
  }
  if (t.dataset.optnum) {
    const v = Number(t.value);
    if (!Number.isFinite(v)) return;
    if (t.dataset.optnum === 'spindle_delay_s') lastWarmup = v;
    return savePost({ [t.dataset.optnum]: v });
  }
  if (t.dataset.optstr) return savePost({ [t.dataset.optstr]: t.value.trim() });
  if (t.dataset.optsel) return savePost({ [t.dataset.optsel]: t.value });
});

// ---- Theme (same Light / Dark / Slate Blue / System choices as ChipCAD) ----
function syncThemeButtons() {
  const pref = getThemePref();
  document.querySelectorAll('#theme-picker .sp-theme-btn').forEach((b) => {
    const on = b.dataset.themeChoice === pref;
    b.classList.toggle('active', on);
    b.setAttribute('aria-checked', on ? 'true' : 'false');
  });
}
function applyViewportTheme() {
  const tv = themeView();
  scene.background = new THREE.Color(tv.bg);
  hemi.color.setHex(tv.hemiSky);
  hemi.groundColor.setHex(tv.hemiGnd);
  if (S) { buildSheets(); buildParts(); }
}
function applyTheme(pref, persist) {
  if (!THEME_CHOICES.includes(pref)) pref = 'light';
  if (persist) { try { localStorage.setItem(THEME_KEY, pref); } catch (_) {} }
  const eff = resolveTheme(pref);
  document.documentElement.setAttribute('data-theme', eff);
  document.documentElement.setAttribute('data-theme-pref', pref);
  syncThemeButtons();
  applyViewportTheme();
}
applyTheme(getThemePref(), false);
document.querySelectorAll('#theme-picker .sp-theme-btn').forEach((b) => {
  b.addEventListener('click', (e) => { e.stopPropagation(); applyTheme(b.dataset.themeChoice, true); });
});
if (themeMedia) themeMedia.addEventListener('change', () => { if (getThemePref() === 'system') applyTheme('system', false); });
$('#btn-settings').onclick = (e) => {
  e.stopPropagation();
  const pop = $('#settings-popover');
  const open = pop.classList.contains('hidden');
  pop.classList.toggle('hidden', !open);
  $('#btn-settings').setAttribute('aria-expanded', String(open));
};
document.addEventListener('click', (e) => {
  const pop = $('#settings-popover');
  if (!pop || pop.classList.contains('hidden')) return;
  if (!pop.contains(e.target) && e.target.id !== 'btn-settings' && !$('#btn-settings').contains(e.target)) {
    pop.classList.add('hidden');
    $('#btn-settings').setAttribute('aria-expanded', 'false');
  }
});
window.chipcamTheme = { get: getThemePref, set: (p) => applyTheme(p, true), resolved: () => resolveTheme(getThemePref()) };

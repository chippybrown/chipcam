// ChipCAM icon set, drawn in the same 24×24 language as ChipCAD:
// stroke 1.8, round caps/joins, soft fill-opacity, semantic colour categories.
// Shared actions reuse ChipCAD glyphs (import, export, settings, rotate, drawings).

export const ICONS = {
  import: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v12"/><path d="M8 11l4 4 4-4"/><path d="M4 19h16"/></svg>',
  reimport: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M20 12a8 8 0 1 1-2.3-5.6"/><path d="M20 4v5h-5"/></svg>',
  nest: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="1.5" fill="currentColor" fill-opacity="0.12"/><rect x="5.5" y="6.5" width="6" height="5" rx="0.8" fill="currentColor" fill-opacity="0.22"/><rect x="13" y="6.5" width="5.5" height="8" rx="0.8"/><rect x="5.5" y="13" width="6" height="4.5" rx="0.8"/></svg>',
  arrange: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v18M3 12h18"/><path d="M9 6l3-3 3 3M9 18l3 3 3-3M6 9l-3 3 3 3M18 9l3 3-3 3"/></svg>',
  lock: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><rect x="5" y="11" width="14" height="10" rx="2" fill="currentColor" fill-opacity="0.14"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/></svg>',
  unlock: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><rect x="5" y="11" width="14" height="10" rx="2" fill="currentColor" fill-opacity="0.14"/><path d="M8 11V8a4 4 0 0 1 7.5-1.8"/></svg>',
  post: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><rect x="4" y="3" width="16" height="18" rx="1.5" fill="currentColor" fill-opacity="0.12"/><path d="M8 8h8M8 12h8M8 16h5"/></svg>',
  export: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 21V9"/><path d="M8 13l4-4 4 4"/><path d="M4 5h16"/></svg>',
  top: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><rect x="4" y="4" width="16" height="16" rx="1.5" fill="currentColor" fill-opacity="0.12"/><path d="M4 12h16M12 4v16" opacity="0.45"/></svg>',
  iso: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3z" fill="currentColor" fill-opacity="0.12"/><path d="M12 12l8-4.5M12 12v9M12 12L4 7.5"/></svg>',
  front: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><rect x="5" y="6" width="14" height="12" rx="1.2" fill="currentColor" fill-opacity="0.12"/><path d="M5 10h14"/></svg>',
  fit: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/></svg>',
  sheets: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="1.5" fill="currentColor" fill-opacity="0.08"/><rect x="6" y="7" width="6" height="5"/><rect x="14" y="7" width="4" height="5"/><rect x="6" y="14" width="12" height="3" fill="currentColor" fill-opacity="0.16"/></svg>',
  parts: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><rect x="3" y="5" width="8" height="14" rx="1.2" fill="currentColor" fill-opacity="0.16"/><rect x="13" y="5" width="8" height="6" rx="1.2"/><rect x="13" y="13" width="8" height="6" rx="1.2" fill="currentColor" fill-opacity="0.12"/></svg>',
  ops: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M4 17L14 7l3 3-10 10H4v-3z" fill="currentColor" fill-opacity="0.14"/><path d="M13 8l3 3"/><circle cx="18.5" cy="5.5" r="1.6" fill="currentColor"/></svg>',
  relief: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><path d="M4 18c2.2-5.4 4.2-8.2 6.2-8.2 1.6 0 2.2 2.4 3.6 2.4 1.6 0 2.6-3.4 6.2-6.2" fill="currentColor" fill-opacity="0.14"/><path d="M4 18h16"/><path d="M7.2 14.2c1.1-1.8 2-2.8 3-2.8.8 0 1.2 1.3 2 1.3.9 0 1.6-1.8 3.4-3.4" opacity="0.7"/></svg>',
  tools: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M14.5 4.5l5 5-2 2-5-5z" fill="currentColor" fill-opacity="0.16"/><path d="M12.5 8.5L5 16v3h3l7.5-7.5"/><path d="M4 20h7"/></svg>',
  gcode: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M8 7L4 12l4 5"/><path d="M16 7l4 5-4 5"/><path d="M13 5l-2 14"/></svg>',
  log: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M5 6h14M5 12h14M5 18h9"/></svg>',
  settings: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l-.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.6a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>',
  rotate: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M20 12a8 8 0 1 1-2.3-5.6"/><path d="M20 4v5h-5"/></svg>',
  flip: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><path d="M3 8l6-2v12l-6-2V8z" fill="currentColor" fill-opacity="0.18"/><path d="M21 8l-6-2v12l6-2V8z"/><line x1="12" y1="3" x2="12" y2="21" stroke-dasharray="2.5 2"/></svg>',
  play: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><path d="M8 5.5v13l11-6.5-11-6.5z" fill="currentColor" fill-opacity="0.2"/></svg>',
  pause: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><rect x="6" y="5" width="4" height="14" rx="1" fill="currentColor" fill-opacity="0.2"/><rect x="14" y="5" width="4" height="14" rx="1" fill="currentColor" fill-opacity="0.2"/></svg>',
  restart: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M5 6v12"/><path d="M19 6l-9 6 9 6V6z" fill="currentColor" fill-opacity="0.16"/></svg>',
  follow: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="12" r="3" fill="currentColor" fill-opacity="0.2"/><circle cx="12" cy="12" r="8"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3"/></svg>',
  exclude: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="12" cy="12" r="8"/><path d="M8 8l8 8"/></svg>',
};

export const ICON_PALETTE = {
  draw:      { main: '#059669', accent: '#10b981' },
  create:    { main: '#d97706', accent: '#f59e0b' },
  measure:   { main: '#0891b2', accent: '#06b6d4' },
  cut:       { main: '#e11d48', accent: '#fb7185' },
  transform: { main: '#7c3aed', accent: '#a78bfa' },
  select:    { main: '#4338ca', accent: '#6366f1' },
  util:      { main: '#475569', accent: '#94a3b8' },
};

export const ICON_CATEGORY = {
  import: 'util', reimport: 'util', export: 'util', post: 'util', settings: 'util',
  gcode: 'util', log: 'util', sheets: 'util',
  nest: 'create', tools: 'create', play: 'create', pause: 'create', restart: 'create',
  arrange: 'transform', rotate: 'transform', flip: 'transform', lock: 'transform', unlock: 'transform',
  top: 'measure', iso: 'measure', front: 'measure', fit: 'measure', follow: 'measure',
  ops: 'cut', exclude: 'cut', relief: 'cut',
  parts: 'select',
};

export function iconCategory(name) {
  return ICON_CATEGORY[name] || 'util';
}

export function colorizeIcon(name, svg) {
  const cat = iconCategory(name);
  const pal = ICON_PALETTE[cat];
  const dot = (cat === 'transform' || cat === 'select') ? '#f59e0b' : (cat === 'cut' ? '#881337' : '#1e293b');
  let out = svg.replace('<svg ', '<svg data-cat="' + cat + '" ');
  out = out.replace(/fill="currentColor" fill-opacity="([0-9.]+)"/g, (m, op) => 'fill="' + pal.accent + '" fill-opacity="' + Math.min(0.42, parseFloat(op) * 1.9).toFixed(2) + '"');
  out = out.replace(/stroke="currentColor"/g, 'stroke="' + pal.main + '"');
  out = out.replace(/<circle([^>]*?)fill="currentColor"/g, (m, a) => '<circle' + a + 'fill="' + dot + '"');
  out = out.replace(/fill="currentColor"/g, 'fill="' + pal.main + '"');
  return out;
}

export function iconSvg(name, size = 16) {
  const raw = ICONS[name] || ICONS.parts;
  return colorizeIcon(name, raw).replace('<svg ', `<svg width="${size}" height="${size}" `);
}

export function iconSvgMono(name, size = 16) {
  const raw = ICONS[name] || ICONS.parts;
  return raw.replace('<svg ', `<svg width="${size}" height="${size}" `);
}

export function paintIcons(root = document) {
  root.querySelectorAll('[data-icon]').forEach((el) => {
    const name = el.getAttribute('data-icon');
    const size = Number(el.getAttribute('data-icon-size') || 16);
    const mono = el.hasAttribute('data-icon-mono');
    el.innerHTML = mono ? iconSvgMono(name, size) : iconSvg(name, size);
  });
}

(() => {
'use strict';

const post = (msg) => {
  try { window.webkit.messageHandlers.icharust.postMessage(JSON.stringify(msg)); } catch (_) {}
};
window.addEventListener('error', (e) => {
  post({ type: 'log', level: 'error', msg: String(e.message) + ' @' + (e.filename || '') + ':' + e.lineno + ':' + e.colno });
});
window.addEventListener('unhandledrejection', (e) => {
  post({ type: 'log', level: 'error', msg: 'unhandledrejection: ' + String(e.reason) });
});

const $ = (sel, root) => (root || document).querySelector(sel);
const $$ = (sel, root) => Array.from((root || document).querySelectorAll(sel));
const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const fmtNum = (n) => String(Math.round(Number(n) || 0)).replace(/\B(?=(\d{3})+(?!\d))/g, '.');
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));

const CHROME_HEIGHT = 104;

/* --------------------------------------------------------------------------
   Icons
   -------------------------------------------------------------------------- */
const svg = (body, opts) => {
  const o = opts || {};
  return `<svg viewBox="0 0 24 24" fill="${o.fill || 'none'}" stroke="currentColor" stroke-width="${o.w || 1.9}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
};
const I = {
  plus: svg('<path d="M12 5v14M5 12h14"/>', { w: 2 }),
  minus: svg('<path d="M5 12h14"/>', { w: 2.2 }),
  x: svg('<path d="M6 6l12 12M18 6L6 18"/>', { w: 2 }),
  xThick: svg('<path d="M6 6l12 12M18 6L6 18"/>', { w: 2.3 }),
  xSmall: svg('<path d="M7 7l10 10M17 7 7 17"/>', { w: 2.6 }),
  check: svg('<path d="m5 12.5 4.5 4.5L19 7.5"/>', { w: 2.8 }),
  search: svg('<circle cx="11" cy="11" r="7"/><path d="m20 20-3.6-3.6"/>', { w: 2 }),
  shield: svg('<path d="M12 3.2 4.6 6v5.7c0 4.5 3.1 7.7 7.4 9.1 4.3-1.4 7.4-4.6 7.4-9.1V6L12 3.2Z"/><path d="m8.7 12.1 2.2 2.2 4.4-4.5"/>', { w: 2 }),
  shieldSolid: svg('<path d="M12 3.2 4.6 6v5.7c0 4.5 3.1 7.7 7.4 9.1 4.3-1.4 7.4-4.6 7.4-9.1V6L12 3.2Z" fill="currentColor" stroke="none"/><path d="m8.4 12 2.5 2.5 4.8-4.9" stroke="#1f0d05" stroke-width="2.2"/>', { w: 0 }),
  shieldOff: svg('<path d="M12 3.2 4.6 6v5.7c0 4.5 3.1 7.7 7.4 9.1 4.3-1.4 7.4-4.6 7.4-9.1V6L12 3.2Z"/><path d="m9 9 6 6M15 9l-6 6"/>', { w: 2 }),
  lock: svg('<rect x="5" y="10.8" width="14" height="9.4" rx="2.2"/><path d="M8 10.8V7.8a4 4 0 0 1 8 0v3"/>', { w: 2 }),
  info: svg('<circle cx="12" cy="12" r="9"/><path d="M12 11v5.5"/><circle cx="12" cy="7.8" r="1" fill="currentColor" stroke="none"/>', { w: 2 }),
  globe: svg('<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c2.6 2.6 3.9 5.6 3.9 9s-1.3 6.4-3.9 9c-2.6-2.6-3.9-5.6-3.9-9S9.4 5.6 12 3Z"/>', { w: 1.9 }),
  spark: svg('<path d="M12 3.5 13.9 9l5.6 1.9-5.6 1.9L12 18.4l-1.9-5.6L4.5 10.9 10.1 9 12 3.5Z" fill="currentColor" stroke="none"/>', { w: 0 }),
  moon: svg('<path d="M20.2 14.6A8.5 8.5 0 0 1 9.4 3.8a8.6 8.6 0 1 0 10.8 10.8Z"/>', { w: 1.9 }),
  newtabTab: svg('<path d="M12 4.5v9"/><circle cx="12" cy="18.2" r="1.3" fill="currentColor" stroke="none"/>', { w: 2.3 }),
  reload: svg('<path d="M20 11a8 8 0 1 0-2.3 6.3"/><path d="M20 4.5V11h-6.5"/>', { w: 2 }),
  clock: svg('<circle cx="12" cy="12" r="8.6"/><path d="M12 7.4V12l3.1 1.9"/>', { w: 1.9 }),
  bookmark: svg('<path d="M6.5 4.2h11a1 1 0 0 1 1 1v15l-6.5-3.8-6.5 3.8v-15a1 1 0 0 1 1-1Z"/>', { w: 1.9 }),
  download: svg('<path d="M12 4v11"/><path d="m7.5 11 4.5 4.5 4.5-4.5"/><path d="M5 19.5h14"/>', { w: 2 }),
  settings: svg('<circle cx="12" cy="12" r="3.1"/><path d="M19.2 12a7.2 7.2 0 0 0-.1-1.2l2-1.5-1.9-3.3-2.3.9a7.3 7.3 0 0 0-2.1-1.2L14.4 3h-3.8l-.4 2.7a7.3 7.3 0 0 0-2.1 1.2l-2.3-.9-1.9 3.3 2 1.5a7.2 7.2 0 0 0 0 2.4l-2 1.5 1.9 3.3 2.3-.9a7.3 7.3 0 0 0 2.1 1.2l.4 2.7h3.8l.4-2.7a7.3 7.3 0 0 0 2.1-1.2l2.3.9 1.9-3.3-2-1.5c.1-.4.1-.8.1-1.2Z"/>', { w: 1.7 }),
  sliders: svg('<path d="M4 7h9M17 7h3M4 12h3M11 12h9M4 17h11M19 17h1"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="17" cy="17" r="2"/>', { w: 1.9 }),
  palette: svg('<path d="M12 3.2a8.8 8.8 0 1 0 0 17.6c1.5 0 2.2-1 2.2-2 0-1.4-1-1.7-1-2.9 0-1 .8-1.9 2.2-1.9h1.5c2 0 3.9-1.6 3.9-4.3 0-3.7-3.9-6.5-8.8-6.5Z"/><circle cx="7.6" cy="11.4" r="1.1" fill="currentColor" stroke="none"/><circle cx="10" cy="7.2" r="1.1" fill="currentColor" stroke="none"/><circle cx="14.6" cy="7.2" r="1.1" fill="currentColor" stroke="none"/>', { w: 1.9 }),
  database: svg('<ellipse cx="12" cy="6" rx="7.2" ry="2.8"/><path d="M4.8 6v6c0 1.5 3.2 2.8 7.2 2.8s7.2-1.3 7.2-2.8V6"/><path d="M4.8 12v6c0 1.5 3.2 2.8 7.2 2.8s7.2-1.3 7.2-2.8v-6"/>', { w: 1.8 }),
  keyboard: svg('<rect x="2.8" y="6" width="18.4" height="12" rx="2.6"/><path d="M6.6 9.6h.01M10.2 9.6h.01M13.8 9.6h.01M17.4 9.6h.01M6.6 12.6h.01M17.4 12.6h.01M9 15.4h6"/>', { w: 2 }),
  trash: svg('<path d="M4.5 7h15M9.5 7V4.8h5V7M6.5 7l.8 12.2h9.4L17.5 7M10 10.6v5.4M14 10.6v5.4"/>', { w: 1.9 }),
  folder: svg('<path d="M3.5 6.5a1.5 1.5 0 0 1 1.5-1.5h4l2 2.2h7.5a1.5 1.5 0 0 1 1.5 1.5v8.8a1.5 1.5 0 0 1-1.5 1.5H5a1.5 1.5 0 0 1-1.5-1.5V6.5Z"/>', { w: 1.8 }),
  refresh: svg('<path d="M20 11a8 8 0 1 0-2.3 6.3"/><path d="M20 4.5V11h-6.5"/>', { w: 2 }),
  eyeOff: svg('<path d="M3 3l18 18M10.6 6.3c.5-.1 1-.1 1.4-.1 6.5 0 10 5.8 10 5.8a17 17 0 0 1-3 3.7M6.2 7.9A16.5 16.5 0 0 0 2 12s3.5 5.8 10 5.8c1.5 0 2.9-.3 4.1-.8"/><path d="M9.9 9.9a3 3 0 0 0 4.2 4.2"/>', { w: 1.9 }),
  expand: svg('<path d="M8.5 3.5h-5v5M15.5 3.5h5v5M8.5 20.5h-5v-5M15.5 20.5h5v-5"/>', { w: 2 }),
  zoom: svg('<circle cx="11" cy="11" r="7"/><path d="m20 20-3.6-3.6M8.2 11h5.6M11 8.2v5.6"/>', { w: 2 }),
  globeSmall: svg('<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c2.6 2.6 3.9 5.6 3.9 9s-1.3 6.4-3.9 9c-2.6-2.6-3.9-5.6-3.9-9S9.4 5.6 12 3Z"/>', { w: 1.9 }),
  alert: svg('<path d="M12 3.8 2.9 19.6h18.2L12 3.8Z"/><path d="M12 9.6v4.6"/><circle cx="12" cy="16.8" r="1" fill="currentColor" stroke="none"/>', { w: 1.9 }),
  home: svg('<path d="M3.5 10.8 12 3.8l8.5 7"/><path d="M5.5 9.6V20h13V9.6"/><path d="M9.8 20v-5.6h4.4V20"/>', { w: 1.9 }),
  reset: svg('<path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3"/><path d="M4.5 4.5v4.2h4.2"/>', { w: 2 }),
  file: svg('<path d="M7 3.5h6.5l4 4V20a.8.8 0 0 1-.8.8H7a.8.8 0 0 1-.8-.8V4.3a.8.8 0 0 1 .8-.8Z"/><path d="M13.5 3.5v4.2h4"/><path d="M12 10.5v5.5M9.6 13.6 12 16l2.4-2.4"/>', { w: 1.7 }),
  arrowUpRight: svg('<path d="M7 17 17 7M8.5 7H17v8.5"/>', { w: 2 }),
  external: svg('<path d="M13.5 4.5H19.5V10.5M19.5 4.5 11 13M9 6H5.8A1.8 1.8 0 0 0 4 7.8v10.4A1.8 1.8 0 0 0 5.8 20h10.4a1.8 1.8 0 0 0 1.8-1.8V15"/>', { w: 1.9 }),
};

const brandSvg = (id) => `<svg viewBox="0 0 512 512" fill="none" aria-hidden="true"><defs><radialGradient id="b${id}Bg" cx="50%" cy="46%" r="68%"><stop offset="0" stop-color="#291a17"/><stop offset=".52" stop-color="#161821"/><stop offset="1" stop-color="#0d0f15"/></radialGradient><radialGradient id="b${id}Glow" cx="50%" cy="50%" r="50%"><stop offset="0" stop-color="#FF7A45" stop-opacity=".44"/><stop offset=".45" stop-color="#FF7A45" stop-opacity=".16"/><stop offset="1" stop-color="#FF7A45" stop-opacity="0"/></radialGradient><linearGradient id="b${id}Ink" x1="186" y1="195" x2="326" y2="318" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#FFF8F0"/><stop offset="1" stop-color="#FFD2AC"/></linearGradient><linearGradient id="b${id}OrO" x1="60" y1="120" x2="450" y2="400" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#FFBC7A" stop-opacity=".3"/><stop offset=".5" stop-color="#FF7A45" stop-opacity=".82"/><stop offset="1" stop-color="#E8461F" stop-opacity=".32"/></linearGradient><linearGradient id="b${id}OrL" x1="80" y1="380" x2="430" y2="120" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#FFF6EC" stop-opacity=".22"/><stop offset=".5" stop-color="#FFF6EC" stop-opacity=".5"/><stop offset="1" stop-color="#FFBC7A" stop-opacity=".22"/></linearGradient><radialGradient id="b${id}PW" cx="35%" cy="30%" r="70%"><stop offset="0" stop-color="#FFF3E2"/><stop offset=".55" stop-color="#FFAB63"/><stop offset="1" stop-color="#E8461F"/></radialGradient><radialGradient id="b${id}PG" cx="35%" cy="30%" r="70%"><stop offset="0" stop-color="#FFF7E8"/><stop offset="1" stop-color="#FFC45C"/></radialGradient><radialGradient id="b${id}PB" cx="35%" cy="30%" r="70%"><stop offset="0" stop-color="#CFE1FF"/><stop offset="1" stop-color="#74A7FF"/></radialGradient><clipPath id="b${id}Clip"><rect width="512" height="512" rx="112"/></clipPath></defs><g clip-path="url(#b${id}Clip)"><rect width="512" height="512" fill="url(#b${id}Bg)"/><circle cx="256" cy="256" r="168" fill="url(#b${id}Glow)"/><circle cx="256" cy="256" r="226" stroke="#FF7A45" stroke-opacity=".16" stroke-width="1.5" stroke-dasharray="2 9"/><ellipse cx="256" cy="256" rx="215" ry="105" transform="rotate(-24 256 256)" stroke="url(#b${id}OrO)" stroke-width="2.6"/><ellipse cx="256" cy="256" rx="210" ry="120" transform="rotate(28 256 256)" stroke="url(#b${id}OrL)" stroke-width="2.2"/><circle cx="256" cy="256" r="106" stroke="#FF9E5E" stroke-opacity=".42" stroke-width="1.8"/><path d="M 256 150 A 106 106 0 0 1 350 208" stroke="#FFD2AC" stroke-opacity=".7" stroke-width="2" stroke-linecap="round"/><circle cx="426" cy="141" r="13" fill="#FF7A45" fill-opacity=".18"/><circle cx="426" cy="141" r="8.5" fill="url(#b${id}PW)"/><ellipse cx="426" cy="141" rx="16" ry="5" transform="rotate(-24 426 141)" stroke="#FFD2AC" stroke-opacity=".45" stroke-width="1.2"/><circle cx="136.4" cy="114.5" r="6.5" fill="url(#b${id}PG)"/><circle cx="194.8" cy="382.8" r="5" fill="url(#b${id}PB)"/><circle cx="375.6" cy="397.5" r="4" fill="#FFF6EC" fill-opacity=".75"/><circle cx="335.7" cy="189.1" r="4.5" fill="url(#b${id}PG)"/><circle cx="159.6" cy="370.9" r="3.2" fill="#FFBC7A" fill-opacity=".75"/><rect x="189" y="195" width="18" height="122" rx="9" fill="url(#b${id}Ink)"/><path d="M 314 221 A 52 52 0 1 0 314 291" stroke="url(#b${id}Ink)" stroke-width="19" stroke-linecap="round"/><rect x=".75" y=".75" width="510.5" height="510.5" rx="111.25" stroke="#FFF6EC" stroke-opacity=".1" stroke-width="1.5"/></g></svg>`;

/* --------------------------------------------------------------------------
   State + tiny utilities
   -------------------------------------------------------------------------- */
const S = {
  ready: false,
  tabs: [], activeId: 0,
  settings: null, theme: 'dark', version: '', engines: [],
  viewport: { w: window.innerWidth, h: window.innerHeight },
  window: { maximized: false, fullscreen: false },
  filter: null,
  filterUpdate: { running: false, ok: null, message: '' },
  downloads: [], bookmarks: [], historyTop: [], history: null, historyLoaded: false,
  modal: null, modalSection: 'general', modalQuery: '',
  suggest: { open: false, items: [], selected: -1 },
  find: { open: false, count: 0, current: 0 },
  omniFocused: false, omniDirty: false,
  lastSentHeight: CHROME_HEIGHT,
  draggingTabs: false, suppressUntil: 0,
  shieldOpen: false,
  homeDraft: null,
};

const isNewtab = (url) => {
  if (!url) return true;
  const u = String(url).trim();
  return u === 'icharust://newtab' || u === 'icharust://newtab/' || u === 'about:newtab' || u.startsWith('icharust://newtab?') || u.startsWith('icharust://newtab/');
};
const activeTab = () => S.tabs.find((t) => t.id === S.activeId) || null;
const isBookmarked = (url) => !!url && S.bookmarks.some((b) => b.url === url);
const hostOf = (url) => {
  try {
    const h = new URL(url).hostname.replace(/^www\./, '');
    return h || '';
  } catch (_) { return ''; }
};
const engineById = (id) => (S.engines || []).find((e) => e.id === id) || (S.engines || [])[0] || { id: 'google', name: 'Google', template: 'https://www.google.com/search?q=' };
const engineName = () => engineById(S.settings && S.settings.search_engine).name;

const displayUrl = (tab) => {
  if (!tab || isNewtab(tab.url)) return '';
  let u = String(tab.url || '');
  if (u.startsWith('https://')) {
    u = u.slice(8);
    if (u.startsWith('www.')) u = u.slice(4);
  } else if (u.startsWith('http://')) {
    u = u.slice(7);
    if (u.startsWith('www.')) u = u.slice(4);
  }
  const slash = u.indexOf('/');
  if (slash === -1) {
    if (u.endsWith('/')) u = u.slice(0, -1);
  } else if (slash === u.length - 1) {
    u = u.slice(0, -1);
  }
  return u;
};

const colorClass = (url) => {
  let h = 0;
  const s = String(url || '');
  for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) >>> 0;
  return 'c' + ((h % 5) + 1);
};
const monogram = (title, url) => {
  const src = String(title || '').trim() || hostOf(url) || String(url || '');
  const m = src.match(/[A-Za-z0-9\u00C0-\u024F]/);
  return m ? m[0].toUpperCase() : '•';
};

const tabTitle = (tab) => {
  if (isNewtab(tab.url)) return tab.private ? 'Tab privat' : 'Tab baru';
  if (tab.title) return tab.title;
  if (tab.loading) return 'Memuat…';
  return hostOf(tab.url) || tab.url || 'Tanpa judul';
};

const faviconInfo = (tab) => {
  if (tab.loading) return { cls: '', html: '<span class="tab-spinner"></span>' };
  if (isNewtab(tab.url)) return { cls: 'newtab', html: I.newtabTab };
  if (tab.favicon) return { cls: '', html: `<img src="${esc(tab.favicon)}" alt="">` };
  if (tab.private) return { cls: 'private', html: I.lock };
  return { cls: 'fallback ' + colorClass(tab.url), html: esc(monogram(tab.title, tab.url)) };
};

const siteIconInfo = (tab) => {
  if (!tab || isNewtab(tab.url)) return { cls: 'brand', html: I.shieldSolid, title: 'ICharust' };
  const u = String(tab.url || '');
  if (u.startsWith('https://')) return { cls: 'secure', html: I.lock, title: 'Koneksi aman (HTTPS)' };
  if (u.startsWith('http://')) return { cls: 'insecure', html: I.info, title: 'Tidak aman (HTTP)' };
  return { cls: '', html: I.globe, title: u.split(':')[0] };
};

/* --------------------------------------------------------------------------
   Toast
   -------------------------------------------------------------------------- */
function toast(kind, text) {
  const host = $('#toasts');
  if (!host) return;
  while (host.children.length >= 3) host.firstChild.remove();
  const el = document.createElement('div');
  el.className = 'toast ' + (kind || 'info');
  let icon = I.info;
  if (kind === 'success') icon = I.check;
  else if (kind === 'error') icon = I.alert;
  else if (kind === 'shield') icon = I.shield;
  el.innerHTML = icon + '<span>' + esc(text) + '</span>';
  host.appendChild(el);
  syncOverlayHeight();
  setTimeout(() => {
    el.classList.add('out');
    setTimeout(() => { el.remove(); syncOverlayHeight(); }, 220);
  }, 2900);
}

/* --------------------------------------------------------------------------
   Overlay sizing (chrome WebView di-overlay di atas halaman)
   -------------------------------------------------------------------------- */
let overlayRaf = 0;
function desiredHeight() {
  if (S.modal) return Math.max(CHROME_HEIGHT, S.viewport.h);
  let bottom = CHROME_HEIGHT;
  for (const sel of ['#suggestPanel', '#popoverShield', '#popoverMenu', '#findBar']) {
    const el = $(sel);
    if (el && !el.hidden) {
      const r = el.getBoundingClientRect();
      if (r.height > 0) bottom = Math.max(bottom, r.bottom + 34);
    }
  }
  const toasts = $('#toasts');
  if (toasts && toasts.children.length) {
    const r = toasts.getBoundingClientRect();
    if (r.height > 0) bottom = Math.max(bottom, r.bottom + 18);
  }
  return clamp(Math.ceil(bottom), CHROME_HEIGHT, Math.max(CHROME_HEIGHT, S.viewport.h));
}
function syncOverlayHeight() {
  if (overlayRaf) return;
  overlayRaf = requestAnimationFrame(() => {
    overlayRaf = 0;
    const h = desiredHeight();
    if (h !== S.lastSentHeight) {
      S.lastSentHeight = h;
      post({ type: 'setOverlayHeight', height: h });
    }
  });
}
function fitPopover(el) {
  if (!el) return;
  const max = Math.max(150, S.viewport.h - 98 - 16);
  el.style.maxHeight = max + 'px';
  el.style.overflowY = 'auto';
}

/* --------------------------------------------------------------------------
   Window chrome rendering
   -------------------------------------------------------------------------- */
function applyTheme() {
  const app = $('#app');
  if (app) app.dataset.theme = S.theme === 'light' ? 'light' : 'dark';
}

function renderWindowControls() {
  const icon = $('#winMaxIcon');
  if (icon) {
    icon.innerHTML = S.window.maximized
      ? '<rect x="7.5" y="4.5" width="11" height="11" rx="2"/><path d="M5.5 8v7.5A2.5 2.5 0 0 0 8 18h7.5"/>'
      : '<rect x="5.5" y="5.5" width="13" height="13" rx="2"/>';
  }
  const btn = $('#winMax');
  if (btn) btn.title = S.window.maximized ? 'Pulihkan' : 'Perbesar';
  const app = $('#app');
  if (app) app.dataset.fullscreen = S.window.fullscreen ? 'true' : 'false';
}

function renderTabs() {
  if (S.draggingTabs) return;
  const host = $('#tabs');
  const ids = new Set(S.tabs.map((t) => String(t.id)));
  for (const el of Array.from(host.children)) {
    if (!ids.has(el.dataset.id)) el.remove();
  }
  let prev = null;
  for (const tab of S.tabs) {
    let el = host.querySelector('.tab[data-id="' + tab.id + '"]');
    if (!el) {
      el = document.createElement('div');
      el.className = 'tab';
      el.dataset.id = String(tab.id);
      el.innerHTML = '<span class="tab-favicon"></span><span class="tab-title"></span><button class="tab-close" title="Tutup tab (Ctrl+W)" aria-label="Tutup tab"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg></button>';
    }
    el.classList.toggle('active', tab.id === S.activeId);
    el.classList.toggle('private', !!tab.private);
    const title = tabTitle(tab);
    const titleEl = el.querySelector('.tab-title');
    if (titleEl.textContent !== title) titleEl.textContent = title;
    const fav = faviconInfo(tab);
    const favKey = fav.cls + '|' + fav.html;
    const favEl = el.querySelector('.tab-favicon');
    if (favEl.dataset.key !== favKey) {
      favEl.dataset.key = favKey;
      favEl.className = 'tab-favicon' + (fav.cls ? ' ' + fav.cls : '');
      favEl.innerHTML = fav.html;
    }
    el.title = title + (tab.url && !isNewtab(tab.url) ? '\n' + displayUrl(tab) : '');
    const wantNext = prev ? prev.nextSibling : host.firstChild;
    if (el !== wantNext) host.insertBefore(el, wantNext);
    prev = el;
  }
  const activeEl = host.querySelector('.tab.active');
  if (activeEl && activeEl.scrollIntoView) {
    try { activeEl.scrollIntoView({ block: 'nearest', inline: 'nearest' }); } catch (_) {}
  }
}

function renderShieldButton() {
  const btn = $('#shieldBtn');
  if (!btn) return;
  const f = S.filter || { enabled: false, updating: false, totalRules: 0 };
  const active = !!f.enabled && f.totalRules > 0;
  btn.classList.toggle('off', !f.enabled);
  btn.classList.toggle('updating', !!f.updating);
  const label = btn.querySelector('.shield-label');
  if (label) label.textContent = f.enabled ? 'Adblock' : 'Adblock mati';
  btn.title = f.enabled
    ? 'ICharust Shield — ' + fmtNum(f.totalRules) + ' aturan aktif'
    : 'ICharust Shield nonaktif';
  const shieldSvg = btn.querySelector('svg');
  if (shieldSvg) shieldSvg.innerHTML = f.enabled
    ? '<path d="M12 3.2 4.6 6v5.7c0 4.5 3.1 7.7 7.4 9.1 4.3-1.4 7.4-4.6 7.4-9.1V6L12 3.2Z"/><path d="m8.7 12.1 2.2 2.2 4.4-4.5"/>'
    : '<path d="M12 3.2 4.6 6v5.7c0 4.5 3.1 7.7 7.4 9.1 4.3-1.4 7.4-4.6 7.4-9.1V6L12 3.2Z"/><path d="m9 9 6 6M15 9l-6 6"/>';
}

function renderActive() {
  const tab = activeTab();
  const omni = $('#omnibox');
  const wrap = $('#omniboxWrap');
  if (!omni || !wrap) return;
  if (!S.omniFocused) {
    const v = displayUrl(tab);
    if (omni.value !== v) omni.value = v;
  }
  wrap.classList.toggle('focus', S.omniFocused);
  const back = $('#backBtn');
  const fwd = $('#forwardBtn');
  if (back) back.classList.toggle('disabled', !(tab && tab.canBack));
  if (fwd) fwd.classList.toggle('disabled', !(tab && tab.canForward));
  const loading = !!(tab && tab.loading);
  const reloadIcon = $('#reloadIcon');
  const reloadBtn = $('#reloadBtn');
  if (reloadIcon) reloadIcon.innerHTML = loading ? I.xThick : I.reload;
  if (reloadBtn) reloadBtn.title = loading ? 'Hentikan pemuatan' : 'Muat ulang (Ctrl+R)';
  const line = $('#progressLine');
  const fill = $('#progressFill');
  if (line && fill) {
    if (loading) {
      line.classList.add('active');
      fill.style.width = Math.max(7, Math.round(clamp(Number(tab.progress) || 0, 0, 1) * 100)) + '%';
    } else {
      line.classList.remove('active');
      fill.style.width = '100%';
    }
  }
  const si = siteIconInfo(tab);
  const siteIcon = $('#siteIcon');
  if (siteIcon) {
    siteIcon.className = 'site-icon ' + si.cls;
    siteIcon.innerHTML = si.html;
    siteIcon.title = si.title || '';
  }
  const badge = $('#privateBadge');
  if (badge) badge.hidden = !(tab && tab.private);
  const app = $('#app');
  if (app) app.dataset.private = tab && tab.private ? 'true' : 'false';
  const star = $('#bookmarkBtn');
  if (star) {
    const marked = !!(tab && isBookmarked(tab.url));
    star.classList.toggle('on', marked);
    star.classList.toggle('disabled', !tab || isNewtab(tab.url));
    star.title = marked ? 'Hapus bookmark (Ctrl+D)' : 'Bookmark (Ctrl+D)';
  }
  const zoom = tab ? (Number(tab.zoom) || 1) : 1;
  const chip = $('#zoomChip');
  if (chip) {
    chip.hidden = Math.abs(zoom - 1) < 0.001;
    chip.textContent = Math.round(zoom * 100) + '%';
  }
  const zoomValue = $('#menuZoomValue');
  if (zoomValue) zoomValue.textContent = Math.round(zoom * 100) + '%';
  renderShieldButton();
  document.title = (tab ? tabTitle(tab) + ' — ' : '') + 'ICharust';
}

function applySync(m) {
  const prevActive = S.activeId;
  S.tabs = m.tabs || [];
  S.activeId = m.activeId || (S.tabs[0] ? S.tabs[0].id : 0);
  if (m.window) S.window = m.window;
  if (m.viewport) S.viewport = m.viewport;
  if (prevActive !== S.activeId) {
    S.omniFocused = false;
    S.omniDirty = false;
    const omni = $('#omnibox');
    if (document.activeElement === omni) omni.blur();
    closeSuggestions();
    hidePopovers();
    if (S.find.open) closeFind(false);
  }
  renderTabs();
  renderActive();
  renderWindowControls();
}

/* --------------------------------------------------------------------------
   Omnibox + suggestions
   -------------------------------------------------------------------------- */
let suggestRaf = 0;
const looksLikeUrl = (raw) => {
  const s = raw.trim();
  if (!s || /\s/.test(s)) return false;
  if (/^(https?|file|about|view-source|data|icharust):/i.test(s)) return true;
  if (/^(localhost|127\.0\.0\.1|\[::1\])(:\d+)?(\/|$)/i.test(s)) return true;
  const first = s.split('/')[0];
  if (!first || first.startsWith('.') || first.endsWith('.')) return false;
  const host = first.split(':')[0];
  if (/^\d{1,3}(\.\d{1,3}){3}$/.test(host)) return true;
  const parts = host.split('.');
  if (parts.length < 2) return false;
  const tld = parts[parts.length - 1];
  return tld.length >= 2 && /^[a-z\u00C0-\u024F]{2,}$/i.test(tld);
};

function buildSuggestions(raw) {
  const q = raw.trim().toLowerCase();
  const items = [];
  const seen = new Set();
  const add = (it) => {
    if (it.url) {
      if (seen.has(it.url)) return;
      seen.add(it.url);
    }
    items.push(it);
  };
  const cur = activeTab();
  if (!q) {
    for (const b of S.bookmarks.slice(0, 3)) {
      add({ kind: 'bookmark', title: b.title || b.url, sub: displayUrl({ url: b.url }), url: b.url });
    }
    for (const h of S.historyTop) {
      if (items.length >= 7) break;
      add({ kind: 'history', title: h.title || h.url, sub: displayUrl({ url: h.url }), url: h.url });
    }
    return items;
  }
  const searchItem = { kind: 'search', query: raw.trim(), title: raw.trim(), sub: 'Telusuri dengan ' + engineName(), fill: raw.trim() };
  const urlLike = looksLikeUrl(raw);
  const openItem = { kind: 'open', title: raw.trim(), sub: 'Buka alamat web', fill: raw.trim(), input: raw.trim() };
  if (urlLike) { items.push(openItem); items.push(searchItem); }
  else { items.push(searchItem); }
  for (const t of S.tabs) {
    if (isNewtab(t.url)) continue;
    if (cur && t.url === cur.url) continue;
    if ((t.title || '').toLowerCase().includes(q) || (t.url || '').toLowerCase().includes(q)) {
      add({ kind: 'tab', title: t.title || displayUrl(t), sub: 'Tab terbuka · ' + displayUrl(t), url: t.url });
      if (items.length >= 5) break;
    }
  }
  for (const b of S.bookmarks) {
    if (items.length >= 9) break;
    if ((b.title || '').toLowerCase().includes(q) || (b.url || '').toLowerCase().includes(q)) {
      add({ kind: 'bookmark', title: b.title || b.url, sub: displayUrl({ url: b.url }), url: b.url });
    }
  }
  for (const h of S.historyTop) {
    if (items.length >= 10) break;
    if ((h.title || '').toLowerCase().includes(q) || (h.url || '').toLowerCase().includes(q)) {
      add({ kind: 'history', title: h.title || h.url, sub: displayUrl({ url: h.url }), url: h.url });
    }
  }
  return items;
}

function highlight(text, q) {
  text = String(text == null ? '' : text);
  const needle = String(q || '').trim();
  if (!needle) return esc(text);
  const lower = text.toLowerCase();
  const nl = needle.toLowerCase();
  let out = '';
  let i = 0;
  let guard = 0;
  while (guard < 40) {
    const idx = lower.indexOf(nl, i);
    if (idx === -1) break;
    out += esc(text.slice(i, idx)) + '<mark>' + esc(text.slice(idx, idx + nl.length)) + '</mark>';
    i = idx + nl.length;
    guard++;
  }
  out += esc(text.slice(i));
  return out;
}

function suggestItemHtml(it, idx) {
  const selected = idx === S.suggest.selected ? ' selected' : '';
  const q = ($('#omnibox').value || '').trim();
  let icon = '';
  let title = '';
  let sub = '';
  let hint = '';
  if (it.kind === 'search') {
    icon = `<span class="suggest-icon accent">${I.search}</span>`;
    title = esc(it.title);
    sub = esc('Telusuri dengan ' + engineName());
    hint = '<span class="suggest-hint">Telusuri</span>';
  } else if (it.kind === 'open') {
    icon = `<span class="suggest-icon accent">${I.arrowUpRight}</span>`;
    title = esc(it.title);
    sub = esc('Buka alamat web');
    hint = '<span class="suggest-hint">Buka</span>';
  } else if (it.kind === 'tab') {
    icon = `<span class="suggest-icon">${I.external}</span>`;
    title = '<span>' + highlight(it.title, q) + '</span>';
    sub = '<span>' + highlight(it.sub, q) + '</span>';
  } else if (it.kind === 'bookmark') {
    icon = `<span class="suggest-icon accent">${I.bookmark}</span>`;
    title = highlight(it.title, q);
    sub = highlight(it.sub, q);
  } else {
    icon = `<span class="suggest-icon">${I.clock}</span>`;
    title = highlight(it.title, q);
    sub = highlight(it.sub, q);
  }
  return `<div class="suggest-item${selected}" data-idx="${idx}">${icon}<div class="suggest-body"><div class="suggest-title">${title}</div><div class="suggest-sub">${sub}</div></div>${hint}</div>`;
}

function renderSuggestions() {
  const raw = ($('#omnibox').value || '').trim();
  const items = buildSuggestions(raw);
  const prevLen = S.suggest.items.length;
  S.suggest.items = items;
  if (S.suggest.selected >= items.length) S.suggest.selected = items.length ? 0 : -1;
  if (!S.omniFocused || (!raw && !items.length)) {
    closeSuggestions();
    return;
  }
  const panel = $('#suggestPanel');
  const groupOf = (it) => (it.kind === 'bookmark' ? 'Bookmark' : it.kind === 'history' ? 'Riwayat' : it.kind === 'tab' ? 'Tab terbuka' : '');
  let html = '';
  let lastGroup = '';
  items.forEach((it, idx) => {
    const g = groupOf(it);
    if (g && g !== lastGroup) { html += `<div class="suggest-section">${g}</div>`; lastGroup = g; }
    else if (!g) lastGroup = '';
    html += suggestItemHtml(it, idx);
  });
  if (!html) html = '<div class="suggest-empty">Tidak ada saran. Tekan Enter untuk mencari.</div>';
  panel.innerHTML = html;
  panel.hidden = false;
  const r = $('#omniboxWrap').getBoundingClientRect();
  panel.style.left = Math.max(12, Math.round(r.left)) + 'px';
  panel.style.width = Math.round(r.width) + 'px';
  panel.style.maxHeight = Math.max(140, Math.min(460, S.viewport.h - 116)) + 'px';
  panel.style.overflowY = 'auto';
  S.suggest.open = true;
  if (S.suggest.selected >= 0 && !items[Math.min(S.suggest.selected, items.length - 1)]) S.suggest.selected = -1;
  if (prevLen === 0) syncOverlayHeight(); else syncOverlayHeight();
}

function closeSuggestions() {
  const panel = $('#suggestPanel');
  if (!panel || panel.hidden) { S.suggest.open = false; S.suggest.selected = -1; return; }
  panel.hidden = true;
  S.suggest.open = false;
  S.suggest.selected = -1;
  syncOverlayHeight();
}

function moveSuggestion(delta) {
  const n = S.suggest.items.length;
  if (!n) return;
  S.suggest.selected = ((S.suggest.selected + delta) % n + n) % n;
  const panel = $('#suggestPanel');
  $$('.suggest-item', panel).forEach((el) => {
    const sel = Number(el.dataset.idx) === S.suggest.selected;
    el.classList.toggle('selected', sel);
    if (sel && el.scrollIntoView) { try { el.scrollIntoView({ block: 'nearest' }); } catch (_) {} }
  });
}

function finishOmnibox() {
  S.omniFocused = false;
  S.omniDirty = false;
  closeSuggestions();
  const omni = $('#omnibox');
  if (omni) omni.blur();
  post({ type: 'inputFocus', focused: false });
  post({ type: 'focusContent' });
}

function chooseSuggestion(item, newTab) {
  if (!item) return;
  if (item.kind === 'search') post({ type: 'navigate', input: item.query, newTab: !!newTab });
  else if (item.kind === 'open') post({ type: 'navigate', input: item.input, newTab: !!newTab });
  else post({ type: 'navigate', url: item.url, newTab: !!newTab });
  finishOmnibox();
}

function submitOmnibox(newTab) {
  const raw = ($('#omnibox').value || '').trim();
  if (!raw) {
    const tab = activeTab();
    finishOmnibox();
    if (tab && isNewtab(tab.url)) return;
    return;
  }
  post({ type: 'navigate', input: raw, newTab: !!newTab });
  finishOmnibox();
}

function cancelOmnibox() {
  S.omniDirty = false;
  S.omniFocused = false;
  closeSuggestions();
  const omni = $('#omnibox');
  if (omni) omni.blur();
  post({ type: 'inputFocus', focused: false });
  post({ type: 'focusContent' });
}

/* --------------------------------------------------------------------------
   Popovers: Shield + Menu
   -------------------------------------------------------------------------- */
function renderShieldPopover() {
  const el = $('#popoverShield');
  if (!el) return;
  const f = S.filter || { enabled: false, lists: [], totalRules: 0, updating: false, lastError: null };
  const enabled = !!f.enabled;
  const activeLists = (f.lists || []).filter((l) => l.active).length;
  let title = 'Perlindungan aktif';
  let sub = 'Iklan, popup, dan pelacak diblokir sebelum halaman dimuat di situs mana pun.';
  if (!enabled) { title = 'Perlindungan nonaktif'; sub = 'Iklan dan pelacak akan dimuat seperti biasa di semua situs.'; }
  else if (!f.totalRules) { title = 'Menyiapkan filter…'; sub = 'Daftar filter sedang dimuat dan dikompilasi oleh WebKit.'; }
  const rows = (f.lists || []).map((l) => {
    const canToggle = l.id !== 'builtin';
    let rules = 'Bawaan';
    if (l.id !== 'builtin') rules = l.rules ? fmtNum(l.rules) + ' aturan' : 'Belum terpasang';
    const check = l.active
      ? `<span class="list-check">${I.check}</span>`
      : `<span class="list-check off">${I.xSmall}</span>`;
    const sw = canToggle
      ? `<button class="switch small ${l.enabled ? 'on' : ''}" data-list-toggle="${esc(l.id)}" role="switch" aria-checked="${!!l.enabled}" title="${l.enabled ? 'Nonaktifkan daftar' : 'Aktifkan daftar'}"></button>`
      : '';
    return `<div class="list-row">${check}<span class="list-name">${esc(l.name)}</span><span class="list-rules">${rules}</span>${sw}</div>`;
  }).join('');
  const note = f.lastError
    ? `<div class="shield-note error">${I.alert}<span>${esc(f.lastError)}</span></div>`
    : `<div class="shield-note">${I.info}<span>Filter konten native WebKit — tanpa ekstensi, tanpa skrip tambahan.</span></div>`;
  const updateBtn = f.updating
    ? `<button class="btn grow" disabled><span class="mini-spinner"></span>Memperbarui…</button>`
    : `<button class="btn grow" data-action="update-filters">${I.refresh}Perbarui</button>`;
  el.innerHTML = `
    <div class="shield-head">
      <div class="shield-emblem ${enabled ? '' : 'off'}">${enabled ? I.shieldSolid : I.shieldOff}</div>
      <div>
        <div class="shield-title">${title}</div>
        <div class="shield-sub">${sub}</div>
      </div>
    </div>
    <div class="shield-body">
      <div class="stat-grid">
        <div class="stat-card"><div class="stat-value accent">${fmtNum(f.totalRules)}</div><div class="stat-label">Aturan aktif</div></div>
        <div class="stat-card"><div class="stat-value">${activeLists}</div><div class="stat-label">Daftar aktif</div></div>
      </div>
      <div class="shield-list">${rows}</div>
      ${note}
    </div>
    <div class="shield-foot">
      <button class="btn primary grow" data-action="open-settings-adblock">${I.sliders}Kelola filter</button>
      ${updateBtn}
    </div>`;
}

function showShield() {
  closeSuggestions();
  const menu = $('#popoverMenu');
  if (menu) menu.hidden = true;
  renderShieldPopover();
  const el = $('#popoverShield');
  el.hidden = false;
  fitPopover(el);
  S.shieldOpen = true;
  syncOverlayHeight();
}
function hideShield() {
  const el = $('#popoverShield');
  if (el && !el.hidden) { el.hidden = true; S.shieldOpen = false; syncOverlayHeight(); }
}

function renderMenu() {
  const el = $('#popoverMenu');
  if (!el) return;
  const tab = activeTab();
  const zoom = tab ? Math.round((Number(tab.zoom) || 1) * 100) : 100;
  const rules = S.filter && S.filter.totalRules ? fmtNum(S.filter.totalRules) + ' aturan' : '';
  el.innerHTML = `
    <div class="menu-head">
      <div class="menu-logo">${brandSvg('menu')}</div>
      <div><div class="menu-title">ICharust Browser</div><div class="menu-sub">Versi ${esc(S.version || '0.1.0')} · Rust + WebKitGTK</div></div>
    </div>
    <div class="menu-sep"></div>
    <button class="menu-item" data-action="new-tab">${I.plus}<span>Tab baru</span><span class="menu-shortcut">Ctrl T</span></button>
    <button class="menu-item" data-action="new-private-tab">${I.eyeOff}<span>Tab privat baru</span><span class="menu-shortcut">Ctrl ⇧ N</span></button>
    <div class="menu-sep"></div>
    <button class="menu-item" data-action="open-history">${I.clock}<span>Riwayat</span><span class="menu-shortcut">Ctrl H</span></button>
    <button class="menu-item" data-action="open-bookmarks">${I.bookmark}<span>Bookmark</span><span class="menu-shortcut">Ctrl ⇧ O</span></button>
    <button class="menu-item" data-action="open-downloads">${I.download}<span>Unduhan</span><span class="menu-shortcut">Ctrl J</span></button>
    <div class="menu-sep"></div>
    <button class="menu-item" data-action="open-find">${I.search}<span>Cari di halaman</span><span class="menu-shortcut">Ctrl F</span></button>
    <div class="menu-zoom">${I.zoom}<span>Zoom</span>
      <div class="zoom-controls">
        <button class="zoom-btn" data-action="zoom-out" title="Perkecil">${I.minus}</button>
        <span class="zoom-value" id="menuZoomValue" data-action="zoom-reset" title="Reset zoom">${zoom}%</span>
        <button class="zoom-btn" data-action="zoom-in" title="Perbesar">${I.plus}</button>
      </div>
    </div>
    <div class="menu-sep"></div>
    <button class="menu-item accent" data-action="open-shield">${I.shield}<span>ICharust Shield</span><span class="menu-shortcut">${rules}</span></button>
    <button class="menu-item" data-action="open-settings">${I.settings}<span>Pengaturan</span><span class="menu-shortcut">Ctrl ,</span></button>
    <button class="menu-item" data-action="toggle-fullscreen">${I.expand}<span>Layar penuh</span><span class="menu-shortcut">F11</span></button>`;
}

function showMenu() {
  closeSuggestions();
  const shield = $('#popoverShield');
  if (shield) { shield.hidden = true; S.shieldOpen = false; }
  renderMenu();
  const el = $('#popoverMenu');
  el.hidden = false;
  fitPopover(el);
  syncOverlayHeight();
}
function hideMenu() {
  const el = $('#popoverMenu');
  if (el && !el.hidden) { el.hidden = true; syncOverlayHeight(); }
}
function hidePopovers() { hideShield(); hideMenu(); }

/* --------------------------------------------------------------------------
   Find bar
   -------------------------------------------------------------------------- */
function openFind() {
  hidePopovers();
  closeSuggestions();
  S.find.open = true;
  const bar = $('#findBar');
  bar.hidden = false;
  const inp = $('#findInput');
  inp.focus();
  inp.select();
  if (inp.value) post({ type: 'find', text: inp.value });
  syncOverlayHeight();
}
function closeFind(focusContent) {
  if (!S.find.open) {
    const bar = $('#findBar');
    if (bar) bar.hidden = true;
    return;
  }
  S.find.open = false;
  S.find.count = 0;
  S.find.current = 0;
  const bar = $('#findBar');
  if (bar) bar.hidden = true;
  const inp = $('#findInput');
  if (inp) inp.value = '';
  const cnt = $('#findCount');
  if (cnt) cnt.textContent = '0/0';
  post({ type: 'findClose' });
  syncOverlayHeight();
  if (focusContent) post({ type: 'focusContent' });
}
function onFindResult(m) {
  S.find.count = Number(m.count) || 0;
  S.find.current = Number(m.current) || 0;
  const cnt = $('#findCount');
  if (!cnt) return;
  if (S.find.count > 0) cnt.textContent = Math.max(1, S.find.current) + '/' + S.find.count;
  else cnt.textContent = '0/0';
}
function findNext(forward) {
  const inp = $('#findInput');
  const text = inp ? inp.value : '';
  if (!text) return;
  post({ type: 'findNext', forward: !!forward });
}

/* --------------------------------------------------------------------------
   Modals
   -------------------------------------------------------------------------- */
const MONTHS = ['Januari', 'Februari', 'Maret', 'April', 'Mei', 'Juni', 'Juli', 'Agustus', 'September', 'Oktober', 'November', 'Desember'];
const MONTHS_SHORT = ['Jan', 'Feb', 'Mar', 'Apr', 'Mei', 'Jun', 'Jul', 'Agu', 'Sep', 'Okt', 'Nov', 'Des'];
const fmtDate = (ts) => {
  if (!ts) return 'Belum pernah';
  const d = new Date(Number(ts) * 1000);
  return d.getDate() + ' ' + MONTHS_SHORT[d.getMonth()] + ' ' + d.getFullYear();
};
const fmtDateTime = (ts) => {
  if (!ts) return '';
  const d = new Date(Number(ts) * 1000);
  return d.getDate() + ' ' + MONTHS_SHORT[d.getMonth()] + ' ' + d.getFullYear() + ', ' + String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0');
};
const fmtBytes = (n) => {
  n = Number(n) || 0;
  if (n < 1024) return Math.round(n) + ' B';
  const units = ['KB', 'MB', 'GB', 'TB'];
  let i = -1;
  do { n /= 1024; i++; } while (n >= 1024 && i < units.length - 1);
  return (n >= 100 ? Math.round(n) : n.toFixed(n >= 10 ? 1 : 2)) + ' ' + units[i];
};
const emptyState = (icon, title, sub) => `<div class="empty-state"><div class="empty-icon">${icon}</div><div class="empty-title">${esc(title)}</div><div class="empty-sub">${esc(sub)}</div></div>`;

function openModal(kind, section) {
  hidePopovers();
  closeSuggestions();
  if (S.find.open) closeFind(false);
  S.modal = kind;
  S.modalSection = section || 'general';
  S.modalQuery = '';
  S.historyLoaded = false;
  const layer = $('#modalLayer');
  layer.hidden = false;
  renderModal();
  post({ type: 'setModal', open: true });
  if (kind === 'history') post({ type: 'getHistory' });
  if (kind === 'downloads') post({ type: 'getDownloads' });
  syncOverlayHeight();
  if (kind !== 'settings') {
    setTimeout(() => { const inp = $('#listSearch'); if (inp) inp.focus(); }, 40);
  }
}

function closeModal() {
  if (!S.modal) return;
  S.modal = null;
  $('#modalLayer').hidden = true;
  const card = $('#modalCard');
  card.innerHTML = '';
  card.className = 'modal-card';
  post({ type: 'setModal', open: false });
  syncOverlayHeight();
  post({ type: 'focusContent' });
}

function modalCardHeight(want) {
  return Math.max(320, Math.min(want, S.viewport.h - 56)) + 'px';
}

function renderModal() {
  const card = $('#modalCard');
  if (!card || !S.modal) return;
  if (S.modal === 'settings') {
    card.className = 'modal-card';
    card.style.height = modalCardHeight(720);
    card.innerHTML = `<div class="modal-side" id="modalSide">${modalSideHtml()}</div>
      <div class="modal-main">
        <div class="modal-head" id="modalHead">${settingsHeadHtml()}</div>
        <div class="modal-body" id="modalBody">${settingsBodyHtml()}</div>
      </div>`;
  } else {
    card.className = 'modal-card list-modal';
    card.style.height = modalCardHeight(S.modal === 'bookmarks' ? 650 : 690);
    const meta = listModalMeta();
    card.innerHTML = `<div class="list-top">
        <div class="list-top-text"><div class="list-title">${esc(meta.title)}</div><div class="list-sub" id="listSub">${esc(meta.sub)}</div></div>
        ${meta.search ? `<label class="list-search">${I.search}<input id="listSearch" type="text" placeholder="${esc(meta.search)}" autocomplete="off" spellcheck="false" value="${esc(S.modalQuery)}"></label>` : ''}
        ${meta.action ? `<button class="btn ${meta.actionClass || ''}" data-action="${meta.action}">${meta.actionIcon || ''}${esc(meta.actionLabel)}</button>` : ''}
        <button class="modal-close" data-close-modal title="Tutup (Esc)" aria-label="Tutup">${I.x}</button>
      </div>
      <div class="list-body" id="listBody">${listBodyHtml()}</div>`;
  }
}

function refreshSettingsModalBody() {
  const body = $('#modalBody');
  if (body) body.innerHTML = settingsBodyHtml();
  const head = $('#modalHead');
  if (head) head.innerHTML = settingsHeadHtml();
  const side = $('#modalSide');
  if (side) side.innerHTML = modalSideHtml();
}
function refreshListBody() {
  const body = $('#listBody');
  if (body) body.innerHTML = listBodyHtml();
  const sub = $('#listSub');
  if (sub) sub.textContent = listModalMeta().sub;
}

function listModalMeta() {
  if (S.modal === 'history') {
    const n = S.history ? S.history.length : 0;
    return {
      title: 'Riwayat',
      sub: S.historyLoaded ? (n ? fmtNum(n) + ' halaman tercatat di perangkat ini' : 'Belum ada riwayat penjelajahan') : 'Memuat riwayat…',
      search: 'Cari di riwayat…',
      action: n ? 'clear-history' : null, actionLabel: 'Hapus semua', actionIcon: I.trash, actionClass: 'danger small',
    };
  }
  if (S.modal === 'bookmarks') {
    const n = S.bookmarks.length;
    return {
      title: 'Bookmark',
      sub: n ? fmtNum(n) + ' halaman tersimpan' : 'Simpan halaman favorit untuk dibuka kapan saja',
      search: 'Cari bookmark…',
      action: n ? 'clear-bookmarks' : null, actionLabel: 'Hapus semua', actionIcon: I.trash, actionClass: 'danger small',
    };
  }
  const active = S.downloads.filter((d) => d.status === 'active').length;
  return {
    title: 'Unduhan',
    sub: S.downloads.length ? fmtNum(S.downloads.length) + ' berkas' + (active ? ' · ' + active + ' sedang berjalan' : '') : 'Berkas yang Anda unduh akan muncul di sini',
    search: null,
    action: S.downloads.length ? 'clear-downloads' : null, actionLabel: 'Bersihkan', actionIcon: I.trash, actionClass: 'small',
    extra: true,
  };
}

function historyBodyHtml() {
  if (!S.historyLoaded || S.history === null) {
    return emptyState(I.clock, 'Memuat riwayat…', 'Mengambil data penjelajahan dari perangkat ini.');
  }
  const q = S.modalQuery.trim().toLowerCase();
  let items = S.history || [];
  if (q) items = items.filter((h) => (h.title || '').toLowerCase().includes(q) || (h.url || '').toLowerCase().includes(q));
  if (!items.length) {
    return q
      ? emptyState(I.search, 'Tidak ada hasil', 'Tidak ditemukan riwayat yang cocok dengan "' + S.modalQuery.trim() + '".')
      : emptyState(I.clock, 'Belum ada riwayat', 'Halaman yang Anda kunjungi akan tercatat di sini. Riwayat tidak disimpan untuk tab privat.');
  }
  const today = new Date();
  const startToday = Math.floor(new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime() / 1000);
  let html = '';
  let lastGroup = '';
  for (const h of items) {
    const d = new Date(Number(h.visitedAt) * 1000);
    const dayTs = Math.floor(new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime() / 1000);
    let group = 'Hari ini';
    if (dayTs === startToday - 86400) group = 'Kemarin';
    else if (dayTs !== startToday) group = d.getDate() + ' ' + MONTHS[d.getMonth()] + ' ' + d.getFullYear();
    if (group !== lastGroup) { html += `<div class="history-date">${esc(group)}</div>`; lastGroup = group; }
    const url = h.url || '';
    const title = h.title || displayUrl({ url }) || url;
    html += `<div class="history-item">
      <span class="h-fav">${esc(monogram(title, url))}</span>
      <div class="h-body" data-open-url="${esc(url)}" role="button" tabindex="0">
        <div class="h-title">${esc(title)}</div>
        <div class="h-url">${esc(displayUrl({ url }))}</div>
      </div>
      <span class="h-time">${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}</span>
      <button class="h-del" data-history-delete="${esc(url)}" title="Hapus dari riwayat" aria-label="Hapus dari riwayat">${I.trash}</button>
    </div>`;
  }
  return html;
}

function bookmarksBodyHtml() {
  const q = S.modalQuery.trim().toLowerCase();
  let items = S.bookmarks || [];
  if (q) items = items.filter((b) => (b.title || '').toLowerCase().includes(q) || (b.url || '').toLowerCase().includes(q));
  if (!items.length) {
    return q
      ? emptyState(I.search, 'Tidak ada hasil', 'Tidak ditemukan bookmark yang cocok dengan "' + S.modalQuery.trim() + '".')
      : emptyState(I.bookmark, 'Belum ada bookmark', 'Tekan Ctrl+D atau klik ikon bintang di omnibox untuk menyimpan halaman favorit Anda.');
  }
  return '<div class="bookmark-grid">' + items.map((b) => {
    const url = b.url || '';
    const title = b.title || displayUrl({ url }) || url;
    return `<div class="bookmark-card">
      <span class="b-fav">${esc(monogram(title, url))}</span>
      <div class="b-body" data-open-url="${esc(url)}" role="button" tabindex="0">
        <div class="b-title">${esc(title)}</div>
        <div class="b-url">${esc(displayUrl({ url }))}</div>
      </div>
      <button class="h-del" data-bookmark-delete="${Number(b.id)}" title="Hapus bookmark" aria-label="Hapus bookmark">${I.trash}</button>
    </div>`;
  }).join('') + '</div>';
}

function downloadsBodyHtml() {
  const items = S.downloads || [];
  if (!items.length) {
    return emptyState(I.download, 'Belum ada unduhan', 'Berkas yang Anda unduh dari web akan tampil di sini beserta progresnya.');
  }
  return items.map((d) => {
    const active = d.status === 'active';
    const done = d.status === 'done';
    const failed = d.status === 'failed';
    const total = Number(d.total) || 0;
    const received = Number(d.received) || 0;
    const pct = active ? Math.round(clamp(Number(d.progress) || 0, 0, 1) * 100) : (done ? 100 : 0);
    let meta = '';
    if (active) meta = pct + '%' + (total ? ' · ' + fmtBytes(received) + ' dari ' + fmtBytes(total) : (received ? ' · ' + fmtBytes(received) : ''));
    else if (done) meta = 'Selesai' + (total ? ' · ' + fmtBytes(total) : (received ? ' · ' + fmtBytes(received) : ''));
    else if (failed) meta = 'Gagal diunduh';
    else meta = 'Dibatalkan';
    return `<div class="download-item">
      <span class="d-icon">${I.file}</span>
      <div class="d-body">
        <div class="d-name">${esc(d.filename || 'unduhan')}</div>
        <div class="d-meta ${done ? 'd-done' : ''}">${esc(meta)}</div>
        ${active ? `<div class="d-bar"><i style="width:${pct}%"></i></div>` : ''}
      </div>
    </div>`;
  }).join('');
}

function listBodyHtml() {
  if (S.modal === 'history') return historyBodyHtml();
  if (S.modal === 'bookmarks') return bookmarksBodyHtml();
  if (S.modal === 'downloads') return downloadsBodyHtml();
  return '';
}

/* ---------- Settings modal content ---------- */
function modalSideHtml() {
  const items = [
    ['general', I.palette, 'Umum'],
    ['adblock', I.shield, 'ICharust Shield'],
    ['data', I.database, 'Data & privasi'],
    ['shortcuts', I.keyboard, 'Pintasan'],
    ['about', I.spark, 'Tentang'],
  ];
  return `<div class="modal-side-brand">${brandSvg('side')}<span>ICharust</span></div>` +
    items.map(([id, icon, label]) => `<button class="side-item ${S.modalSection === id ? 'active' : ''}" data-section="${id}">${icon}<span>${label}</span></button>`).join('') +
    `<div class="side-foot">ICharust Browser v${esc(S.version || '0.1.0')}<br>Native Rust · WebKitGTK · GTK3</div>`;
}

const SETTINGS_SECTIONS = {
  general: {
    eyebrow: 'Pengaturan',
    title: 'Tampilan & pencarian',
    sub: 'Sesuaikan suasana ICharust dan cara Anda menemukan halaman di web.',
  },
  adblock: {
    eyebrow: 'ICharust Shield',
    title: 'Adblock bawaan browser',
    sub: 'Aturan filter dieksekusi langsung oleh mesin WebKit sebelum request jaringan terjadi — iklan tidak pernah sempat dimuat.',
  },
  data: {
    eyebrow: 'Privasi',
    title: 'Data & penyimpanan',
    sub: 'Semua riwayat, bookmark, dan pengaturan disimpan lokal di perangkat Anda.',
  },
  shortcuts: {
    eyebrow: 'Produktivitas',
    title: 'Pintasan keyboard',
    sub: 'Kuasai ICharust tanpa melepas tangan dari keyboard.',
  },
  about: {
    eyebrow: 'Tentang',
    title: 'Dibangun dengan Rust.',
    sub: 'Browser native yang ringan, cepat, dan serius soal privasi.',
  },
};
function settingsHeadHtml() {
  const meta = SETTINGS_SECTIONS[S.modalSection] || SETTINGS_SECTIONS.general;
  return `<div>
      <div class="modal-eyebrow">${esc(meta.eyebrow)}</div>
      <div class="modal-title">${esc(meta.title)}</div>
      <div class="modal-sub">${esc(meta.sub)}</div>
    </div>
    <button class="modal-close" data-close-modal title="Tutup (Esc)" aria-label="Tutup">${I.x}</button>`;
}

const ENGINES_DEFAULT = [
  { id: 'google', name: 'Google', host: 'google.com', letter: 'G' },
  { id: 'duckduckgo', name: 'DuckDuckGo', host: 'duckduckgo.com', letter: 'D' },
  { id: 'brave', name: 'Brave Search', host: 'search.brave.com', letter: 'Br' },
  { id: 'bing', name: 'Bing', host: 'bing.com', letter: 'Bi' },
  { id: 'startpage', name: 'Startpage', host: 'startpage.com', letter: 'S' },
  { id: 'ecosia', name: 'Ecosia', host: 'ecosia.org', letter: 'E' },
];
function engineLetter(id, name) {
  return ({ google: 'G', duckduckgo: 'D', brave: 'Br', bing: 'Bi', startpage: 'S', ecosia: 'E' }[id]) || (name || '?').slice(0, 1).toUpperCase();
}

function generalSectionHtml() {
  const st = S.settings || {};
  const themes = [
    ['dark', 'Gelap'],
    ['light', 'Terang'],
    ['system', 'Sistem'],
  ];
  const themeCards = themes.map(([id, name]) => `
    <button class="theme-card ${st.theme === id ? 'on' : ''}" data-theme-option="${id}" data-theme-card="${id}">
      <div class="theme-preview">
        <div class="tp-top"><span class="tp-dot"></span><span class="tp-dot"></span><span class="tp-dot"></span><span class="tp-pill"></span><span class="tp-pill accent"></span></div>
        <div class="tp-body"><div class="tp-line hero"></div><div class="tp-line w85"></div><div class="tp-line w70"></div><div class="tp-line w45"></div></div>
      </div>
      <div class="theme-name">${name}<span class="theme-check">${I.check}</span></div>
    </button>`).join('');
  const engines = (S.engines && S.engines.length ? S.engines : ENGINES_DEFAULT).map((e) => `
    <button class="engine-card ${st.search_engine === e.id ? 'on' : ''}" data-engine="${esc(e.id)}">
      <span class="engine-dot ${esc(e.id)}">${esc(engineLetter(e.id, e.name))}</span>
      <span class="engine-name">${esc(e.name)}</span>
    </button>`).join('');
  const home = st.homepage || 'icharust://newtab';
  return `
    <div class="set-section">
      <div class="set-label">Tema antarmuka</div>
      <div class="theme-grid">${themeCards}</div>
      <div class="set-card" style="margin-top:10px">
        <div class="setting-row">
          <span class="setting-icon">${I.moon}</span>
          <div class="setting-text">
            <div class="setting-title">Mode gelap untuk situs</div>
            <div class="setting-desc">Paksa tampilan gelap pada situs yang belum mendukung tema gelap. Situs yang sudah gelap tidak diubah.</div>
          </div>
          <button class="switch ${st.force_dark_web ? 'on' : ''}" data-toggle="force_dark_web" role="switch" aria-checked="${!!st.force_dark_web}" aria-label="Mode gelap untuk situs"></button>
        </div>
      </div>
    </div>
    <div class="set-section">
      <div class="set-label">Mesin pencari default</div>
      <div class="engine-grid">${engines}</div>
    </div>
    <div class="set-section">
      <div class="set-label">Startup & beranda</div>
      <div class="set-card">
        <div class="setting-row">
          <span class="setting-icon">${I.home}</span>
          <div class="setting-text">
            <div class="setting-title">Halaman beranda</div>
            <div class="setting-desc">Dibuka saat menekan tombol Beranda. Gunakan <b>icharust://newtab</b> untuk halaman tab baru.</div>
          </div>
          <input class="setting-inline-input" id="homeInput" type="text" spellcheck="false" value="${esc(home)}" placeholder="icharust://newtab" />
        </div>
        <div class="setting-row">
          <span class="setting-icon">${I.reset}</span>
          <div class="setting-text">
            <div class="setting-title">Pulihkan sesi terakhir</div>
            <div class="setting-desc">Buka kembali tab yang belum ditutup saat ICharust dijalankan lagi. Tab privat tidak pernah disimpan.</div>
          </div>
          <button class="switch ${st.restore_session ? 'on' : ''}" data-toggle="restore_session" role="switch" aria-checked="${!!st.restore_session}" aria-label="Pulihkan sesi terakhir"></button>
        </div>
      </div>
    </div>`;
}

function adblockSectionHtml() {
  const f = S.filter || { enabled: false, lists: [], totalRules: 0, updating: false, lastError: null, lastUpdated: 0 };
  const enabled = !!f.enabled;
  const activeLists = (f.lists || []).filter((l) => l.active).length;
  const cards = (f.lists || []).map((l) => {
    const logoClass = l.id === 'easyprivacy' ? 'filter-logo ep' : 'filter-logo';
    const logo = l.id === 'easylist' ? 'EL' : l.id === 'easyprivacy' ? 'EP' : 'IC';
    const canToggle = l.id !== 'builtin';
    let meta = '';
    if (l.id === 'builtin') meta = fmtNum(l.rules) + ' aturan · selalu aktif';
    else if (l.rules) meta = fmtNum(l.rules) + ' aturan · diperbarui ' + fmtDate(l.updatedAt);
    else meta = 'Belum terpasang · aktifkan untuk mengunduh';
    if (l.fetching) meta += ' · mengunduh…';
    const sw = canToggle
      ? `<button class="switch ${l.enabled ? 'on' : ''}" data-list-toggle="${esc(l.id)}" role="switch" aria-checked="${!!l.enabled}" aria-label="${l.enabled ? 'Nonaktifkan' : 'Aktifkan'} ${esc(l.name)}"></button>`
      : `<span class="list-check">${I.check}</span>`;
    return `<div class="filter-card">
      <span class="${logoClass}">${logo}</span>
      <div class="filter-info">
        <div class="filter-title">${esc(l.name)}</div>
        <div class="filter-desc">${esc(l.description)}</div>
        <div class="filter-meta">${esc(meta)}</div>
      </div>
      ${sw}
    </div>`;
  }).join('');
  let statusText = 'Semua daftar aktif sudah terpasang. Perbarui untuk mendapatkan aturan terbaru dari EasyList.';
  let statusClass = '';
  if (f.updating) { statusText = 'Mengunduh dan mengompilasi daftar filter…'; }
  else if (f.lastError) { statusText = f.lastError; statusClass = 'error'; }
  else if (f.lastUpdated) { statusText = 'Terakhir diperbarui ' + fmtDateTime(f.lastUpdated) + '.'; statusClass = 'ok'; }
  const updateBtn = f.updating
    ? `<button class="btn primary" disabled><span class="mini-spinner"></span>Memperbarui…</button>`
    : `<button class="btn primary" data-action="update-filters">${I.refresh}Perbarui daftar</button>`;
  return `
    <div class="adblock-hero ${enabled ? '' : 'off'}">
      <span class="ad-emblem">${enabled ? I.shieldSolid : I.shieldOff}</span>
      <div class="ad-hero-text">
        <div class="ad-hero-title">${enabled ? 'ICharust Shield aktif' : 'ICharust Shield nonaktif'}</div>
        <div class="ad-hero-desc">${enabled ? 'Iklan, popup, skrip pelacak, dan elemen sponsor diblokir di semua tab — termasuk tab privat.' : 'Aktifkan kembali untuk memblokir iklan dan pelacak di semua situs.'}</div>
      </div>
      <button class="switch ${enabled ? 'on' : ''}" data-toggle="adblock_enabled" role="switch" aria-checked="${enabled}" aria-label="Aktifkan ICharust Shield"></button>
    </div>
    <div class="ad-stats">
      <div class="ad-stat"><div class="ad-stat-value accent">${fmtNum(f.totalRules)}</div><div class="ad-stat-label">Aturan aktif</div></div>
      <div class="ad-stat"><div class="ad-stat-value">${activeLists} / ${(f.lists || []).length}</div><div class="ad-stat-label">Daftar aktif</div></div>
      <div class="ad-stat"><div class="ad-stat-value">Native</div><div class="ad-stat-label">WebKit Content Blocker</div></div>
    </div>
    ${cards}
    <div class="update-bar">
      <div class="update-status ${statusClass}">${esc(statusText)}</div>
      ${updateBtn}
    </div>`;
}

function dataSectionHtml() {
  const f = S.filter || { lists: [] };
  const hCount = S.historyTop ? S.historyTop.length : 0;
  return `
    <div class="data-stats">
      <div class="ad-stat"><div class="ad-stat-value">${fmtNum(hCount >= 300 ? '300+' : hCount)}</div><div class="ad-stat-label">Riwayat terbaru</div></div>
      <div class="ad-stat"><div class="ad-stat-value">${fmtNum(S.bookmarks.length)}</div><div class="ad-stat-label">Bookmark</div></div>
      <div class="ad-stat"><div class="ad-stat-value">${fmtNum(S.downloads.length)}</div><div class="ad-stat-label">Unduhan</div></div>
    </div>
    <div class="set-section">
      <div class="set-label">Tindakan</div>
      <div class="action-grid">
        <button class="action-card danger" data-action="clear-history">
          <span class="action-icon">${I.trash}</span>
          <div><div class="action-title">Hapus riwayat</div><div class="action-desc">Bersihkan seluruh riwayat penjelajahan</div></div>
        </button>
        <button class="action-card danger" data-action="clear-bookmarks">
          <span class="action-icon">${I.trash}</span>
          <div><div class="action-title">Hapus bookmark</div><div class="action-desc">Hapus semua halaman yang disimpan</div></div>
        </button>
        <button class="action-card" data-action="clear-cache">
          <span class="action-icon">${I.refresh}</span>
          <div><div class="action-title">Bersihkan cache</div><div class="action-desc">Kosongkan cache halaman & gambar</div></div>
        </button>
        <button class="action-card" data-action="clear-downloads">
          <span class="action-icon">${I.download}</span>
          <div><div class="action-title">Bersihkan daftar unduhan</div><div class="action-desc">Berkas di folder Unduhan tidak dihapus</div></div>
        </button>
        <button class="action-card danger" data-action="reset-settings">
          <span class="action-icon">${I.reset}</span>
          <div><div class="action-title">Reset pengaturan</div><div class="action-desc">Kembalikan tema, pencarian & adblock ke bawaan</div></div>
        </button>
      </div>
    </div>
    <div class="notice">${I.info}<span>Tab privat tidak menulis riwayat, cookie, maupun cache ke disk. ICharust tidak mengirim data penjelajahan ke server mana pun.</span></div>`;
}

function shortcutsSectionHtml() {
  const rows = [
    ['Tab baru', ['Ctrl', 'T']],
    ['Tab privat baru', ['Ctrl', '⇧', 'N']],
    ['Tutup tab', ['Ctrl', 'W']],
    ['Buka tab yang ditutup', ['Ctrl', '⇧', 'T']],
    ['Pindah tab', ['Ctrl', 'Tab']],
    ['Fokus ke omnibox', ['Ctrl', 'L']],
    ['Muat ulang / hentikan', ['Ctrl', 'R']],
    ['Kembali / maju', ['Alt', '←']],
    ['Cari di halaman', ['Ctrl', 'F']],
    ['Bookmark halaman', ['Ctrl', 'D']],
    ['Riwayat', ['Ctrl', 'H']],
    ['Unduhan', ['Ctrl', 'J']],
    ['Kelola bookmark', ['Ctrl', '⇧', 'O']],
    ['Pengaturan', ['Ctrl', ',']],
    ['Zoom in / out / reset', ['Ctrl', '+', '−', '0']],
    ['Layar penuh', ['F11']],
    ['ICharust Shield', ['Alt', 'S']],
    ['Keluar', ['Ctrl', 'Q']],
  ];
  return '<div class="set-section"><div class="set-label">Navigasi & antarmuka</div><div class="set-card"><div class="shortcut-grid" style="padding: 6px 16px;">' +
    rows.map(([label, keys]) => `<div class="shortcut-row"><span>${esc(label)}</span><span class="kbd">${keys.map((k) => `<kbd>${esc(k)}</kbd>`).join('')}</span></div>`).join('') +
    '</div></div></div>' +
    `<div class="notice">${I.info}<span>Tab baru membuka halaman awal ICharust. Tekan <b>/</b> di halaman tab baru untuk langsung mengetik pencarian.</span></div>`;
}

function aboutSectionHtml() {
  return `
    <div class="about-hero">
      <div class="about-logo">${brandSvg('about')}</div>
      <div class="about-name">ICharust <em>Browser</em></div>
      <div class="about-version">Versi ${esc(S.version || '0.1.0')} · Native Rust + WebKitGTK</div>
      <div class="about-text">Browser native yang dibangun sepenuhnya dengan Rust dan mesin WebKitGTK. ICharust Shield memblokir iklan serta pelacak secara native sebelum halaman dimuat — tanpa ekstensi, tanpa Electron, tanpa kompromi.</div>
      <div class="tech-chips">
        <span class="tech-chip">Rust</span>
        <span class="tech-chip">GTK3</span>
        <span class="tech-chip">WebKitGTK 4.1</span>
        <span class="tech-chip">Content Blocker API</span>
        <span class="tech-chip">EasyList + EasyPrivacy</span>
      </div>
    </div>
    <div class="set-section">
      <div class="set-label">Cara kerja ICharust Shield</div>
      <div class="set-card">
        <div class="setting-row">
          <span class="setting-icon accent">${I.shield}</span>
          <div class="setting-text"><div class="setting-title">Native WebKit UserContentFilter</div><div class="setting-desc">Aturan EasyList & EasyPrivacy dikonversi dari format ABP menjadi WebKit Content Blocker di dalam Rust, lalu dikompilasi WebKit dan diterapkan ke setiap tab.</div></div>
        </div>
        <div class="setting-row">
          <span class="setting-icon accent">${I.database}</span>
          <div class="setting-text"><div class="setting-title">Lokal & offline-ready</div><div class="setting-desc">Daftar bawaan selalu aktif tanpa internet. Daftar lengkap disimpan di folder data lokal Anda dan diperbarui di latar belakang.</div></div>
        </div>
        <div class="setting-row">
          <span class="setting-icon accent">${I.eyeOff}</span>
          <div class="setting-text"><div class="setting-title">Privasi sejak awal</div><div class="setting-desc">Tab privat menggunakan proses & penyimpanan terpisah yang bersifat sementara. Permintaan lokasi, kamera, mikrofon, dan notifikasi ditolak otomatis.</div></div>
        </div>
      </div>
    </div>`;
}

function settingsBodyHtml() {
  switch (S.modalSection) {
    case 'adblock': return adblockSectionHtml();
    case 'data': return dataSectionHtml();
    case 'shortcuts': return shortcutsSectionHtml();
    case 'about': return aboutSectionHtml();
    default: return generalSectionHtml();
  }
}

/* --------------------------------------------------------------------------
   Actions
   -------------------------------------------------------------------------- */
function handleAction(name) {
  switch (name) {
    case 'new-tab': post({ type: 'newTab', private: false }); break;
    case 'new-private-tab': post({ type: 'newTab', private: true }); break;
    case 'open-history': openModal('history'); break;
    case 'open-bookmarks': openModal('bookmarks'); break;
    case 'open-downloads': openModal('downloads'); break;
    case 'open-settings': openModal('settings', 'general'); break;
    case 'open-settings-adblock': openModal('settings', 'adblock'); break;
    case 'open-shield': showShield(); break;
    case 'open-find': openFind(); break;
    case 'toggle-fullscreen': post({ type: 'toggleFullscreen' }); break;
    case 'zoom-in': post({ type: 'zoom', dir: 'in' }); break;
    case 'zoom-out': post({ type: 'zoom', dir: 'out' }); break;
    case 'zoom-reset': post({ type: 'zoom', dir: 'reset' }); break;
    case 'update-filters': post({ type: 'updateFilters' }); break;
    case 'clear-history': post({ type: 'clearHistory' }); break;
    case 'clear-bookmarks': post({ type: 'clearBookmarks' }); break;
    case 'clear-cache': post({ type: 'clearCache' }); break;
    case 'clear-downloads': post({ type: 'clearDownloads' }); break;
    case 'reset-settings': post({ type: 'resetSettings' }); break;
    case 'open-downloads-folder': post({ type: 'openDownloadFolder' }); break;
    default: break;
  }
}

function handleCommand(name, msg) {
  switch (name) {
    case 'focusOmnibox': {
      hidePopovers();
      closeSuggestions();
      if (S.modal) closeModal();
      const omni = $('#omnibox');
      omni.focus();
      omni.select();
      break;
    }
    case 'openFind': openFind(); break;
    case 'openHistory': openModal('history'); break;
    case 'openBookmarks': openModal('bookmarks'); break;
    case 'openDownloads': openModal('downloads'); break;
    case 'openSettings': openModal('settings', (msg && msg.section) || 'general'); break;
    case 'openMenu': showMenu(); break;
    case 'openShield': showShield(); break;
    case 'closeOverlays': {
      if (S.modal) closeModal();
      else {
        closeSuggestions(); hidePopovers();
        if (S.find.open) closeFind(true);
      }
      break;
    }
    case 'escape': {
      if (S.modal) { closeModal(); break; }
      if (S.suggest.open) { cancelOmnibox(); break; }
      if (!$('#popoverShield').hidden || !$('#popoverMenu').hidden) { hidePopovers(); break; }
      if (S.find.open) { closeFind(true); break; }
      break;
    }
    case 'focusContent': post({ type: 'focusContent' }); break;
    case 'closeModal': if (S.modal) closeModal(); break;
    default: break;
  }
}

/* --------------------------------------------------------------------------
   Event wiring
   -------------------------------------------------------------------------- */
function wireWindowControls() {
  $('#winMin').addEventListener('click', () => post({ type: 'window', action: 'minimize' }));
  $('#winMax').addEventListener('click', () => post({ type: 'window', action: 'toggleMaximize' }));
  $('#winClose').addEventListener('click', () => post({ type: 'window', action: 'close' }));
  $('#newTabBtn').addEventListener('click', () => post({ type: 'newTab', private: false }));

  const chromeEl = $('#chrome');
  let dragTimer = null;
  chromeEl.addEventListener('mousedown', (e) => {
    if (e.button !== 0) return;
    if (e.target.closest('button, input, .tab, .menu-item')) return;
    const region = e.target.closest('.drag-region');
    if (!region) return;
    if (e.detail >= 2) {
      if (dragTimer) { clearTimeout(dragTimer); dragTimer = null; }
      post({ type: 'window', action: 'toggleMaximize' });
      return;
    }
    if (dragTimer) clearTimeout(dragTimer);
    dragTimer = setTimeout(() => { dragTimer = null; post({ type: 'beginMoveDrag' }); }, 130);
  });
  window.addEventListener('mouseup', () => { if (dragTimer) { clearTimeout(dragTimer); dragTimer = null; } });
  window.addEventListener('blur', () => { if (dragTimer) { clearTimeout(dragTimer); dragTimer = null; } });
}

function wireTabs() {
  const host = $('#tabs');
  host.addEventListener('click', (e) => {
    if (Date.now() < S.suppressUntil) return;
    const closeBtn = e.target.closest('.tab-close');
    const tabEl = e.target.closest('.tab');
    if (!tabEl) return;
    const id = Number(tabEl.dataset.id);
    if (closeBtn) { e.stopPropagation(); post({ type: 'closeTab', id }); return; }
    if (id !== S.activeId) post({ type: 'activateTab', id });
  });
  host.addEventListener('auxclick', (e) => {
    const tabEl = e.target.closest('.tab');
    if (tabEl && e.button === 1) post({ type: 'closeTab', id: Number(tabEl.dataset.id) });
  });
  host.addEventListener('mousedown', (e) => {
    const tabEl = e.target.closest('.tab');
    if (!tabEl) return;
    const id = Number(tabEl.dataset.id);
    if (e.button === 1) { e.preventDefault(); post({ type: 'closeTab', id }); return; }
    if (e.button !== 0 || e.target.closest('.tab-close')) return;
    const drag = { id, el: tabEl, startX: e.clientX, startY: e.clientY, active: false };
    const onMove = (ev) => {
      if (!drag.active) {
        if (Math.abs(ev.clientX - drag.startX) < 5 && Math.abs(ev.clientY - drag.startY) < 5) return;
        drag.active = true;
        S.draggingTabs = true;
        drag.el.classList.add('dragging');
        document.body.classList.add('dragging-tab');
      }
      const under = document.elementFromPoint(ev.clientX, ev.clientY);
      const target = under && under.closest ? under.closest('#tabs .tab') : null;
      if (target && target !== drag.el) {
        const r = target.getBoundingClientRect();
        const before = ev.clientX < r.left + r.width / 2;
        host.insertBefore(drag.el, before ? target : target.nextSibling);
      }
    };
    const onUp = () => {
      window.removeEventListener('mousemove', onMove, true);
      window.removeEventListener('mouseup', onUp, true);
      if (drag.active) {
        S.suppressUntil = Date.now() + 160;
        drag.el.classList.remove('dragging');
        document.body.classList.remove('dragging-tab');
        const order = $$('#tabs .tab').map((el) => Number(el.dataset.id));
        S.draggingTabs = false;
        post({ type: 'reorderTabs', ids: order });
      }
    };
    window.addEventListener('mousemove', onMove, true);
    window.addEventListener('mouseup', onUp, true);
  });
}

function wireOmnibox() {
  const omni = $('#omnibox');
  omni.addEventListener('focus', () => {
    if (S.omniFocused) return;
    S.omniFocused = true;
    S.omniDirty = false;
    const tab = activeTab();
    omni.value = tab && !isNewtab(tab.url) ? tab.url : '';
    $('#omniboxWrap').classList.add('focus');
    hidePopovers();
    post({ type: 'inputFocus', focused: true });
    setTimeout(() => { try { omni.select(); } catch (_) {} }, 0);
    renderSuggestions();
  });
  omni.addEventListener('input', () => {
    S.omniDirty = true;
    S.suggest.selected = -1;
    renderSuggestions();
  });
  omni.addEventListener('blur', () => {
    if (!S.omniFocused) return;
    S.omniFocused = false;
    S.omniDirty = false;
    $('#omniboxWrap').classList.remove('focus');
    closeSuggestions();
    omni.value = displayUrl(activeTab());
    post({ type: 'inputFocus', focused: false });
  });
  omni.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (!S.suggest.open) { S.suggest.selected = -1; renderSuggestions(); }
      moveSuggestion(1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (S.suggest.open) moveSuggestion(-1);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const item = S.suggest.open && S.suggest.selected >= 0 ? S.suggest.items[S.suggest.selected] : null;
      if (item) chooseSuggestion(item, e.altKey);
      else submitOmnibox(e.altKey);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      cancelOmnibox();
    } else if (e.key === 'Tab') {
      const item = S.suggest.open && S.suggest.selected >= 0 ? S.suggest.items[S.suggest.selected] : null;
      if (item) {
        e.preventDefault();
        omni.value = item.fill || item.url || item.query || '';
        S.omniDirty = true;
        renderSuggestions();
      }
    }
  });

  $('#suggestPanel').addEventListener('mousedown', (e) => {
    const el = e.target.closest('.suggest-item');
    if (!el) return;
    e.preventDefault();
    const item = S.suggest.items[Number(el.dataset.idx)];
    if (item) chooseSuggestion(item, e.altKey);
  });

  $('#backBtn').addEventListener('click', () => post({ type: 'back' }));
  $('#forwardBtn').addEventListener('click', () => post({ type: 'forward' }));
  $('#reloadBtn').addEventListener('click', (e) => {
    const tab = activeTab();
    if (tab && tab.loading) post({ type: 'stop' });
    else post({ type: 'reload', hard: e.shiftKey });
  });
  $('#homeBtn').addEventListener('click', () => post({ type: 'home' }));
  $('#bookmarkBtn').addEventListener('click', () => post({ type: 'toggleBookmark' }));
  $('#zoomChip').addEventListener('click', () => post({ type: 'zoom', dir: 'reset' }));
  $('#shieldBtn').addEventListener('click', () => {
    const open = $('#popoverShield').hidden;
    closeSuggestions();
    if (open) showShield(); else hideShield();
  });
  $('#menuBtn').addEventListener('click', () => {
    const open = $('#popoverMenu').hidden;
    closeSuggestions();
    if (open) showMenu(); else hideMenu();
  });
}

function wireFind() {
  const inp = $('#findInput');
  inp.addEventListener('input', () => {
    const text = inp.value;
    if (!text) {
      post({ type: 'find', text: '' });
      const cnt = $('#findCount');
      if (cnt) cnt.textContent = '0/0';
    } else {
      post({ type: 'find', text });
    }
  });
  inp.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') { e.preventDefault(); findNext(!e.shiftKey); }
    else if (e.key === 'Escape') { e.preventDefault(); closeFind(true); }
  });
  $('#findPrev').addEventListener('click', () => findNext(false));
  $('#findNext').addEventListener('click', () => findNext(true));
  $('#findClose').addEventListener('click', () => closeFind(true));
}

function wireGlobalEvents() {
  document.addEventListener('mousedown', (e) => {
    const t = e.target;
    if (S.suggest.open && !t.closest('#suggestPanel') && !t.closest('#omniboxWrap')) closeSuggestions();
    if (S.shieldOpen && !t.closest('#popoverShield') && !t.closest('#shieldBtn')) hideShield();
    if (!$('#popoverMenu').hidden && !t.closest('#popoverMenu') && !t.closest('#menuBtn')) hideMenu();
    if (S.find.open && !t.closest('#findBar')) closeFind(true);
  }, true);

  document.addEventListener('click', (e) => {
    const t = e.target;
    if (t.closest('#modalBackdrop')) { closeModal(); return; }
    const closeEl = t.closest('[data-close-modal]');
    if (closeEl) { closeModal(); return; }
    const delHist = t.closest('[data-history-delete]');
    if (delHist) { post({ type: 'deleteHistory', url: delHist.dataset.historyDelete }); return; }
    const delBm = t.closest('[data-bookmark-delete]');
    if (delBm) { post({ type: 'deleteBookmark', id: Number(delBm.dataset.bookmarkDelete) }); return; }
    const sec = t.closest('[data-section]');
    if (sec && sec.closest('#modalCard')) { S.modalSection = sec.dataset.section; renderModal(); return; }
    const eng = t.closest('[data-engine]');
    if (eng) { post({ type: 'updateSettings', patch: { search_engine: eng.dataset.engine } }); return; }
    const themeOpt = t.closest('[data-theme-option]');
    if (themeOpt) { post({ type: 'updateSettings', patch: { theme: themeOpt.dataset.themeOption } }); return; }
    const listToggle = t.closest('[data-list-toggle]');
    if (listToggle) { post({ type: 'toggleList', list: listToggle.dataset.listToggle, enabled: !listToggle.classList.contains('on') }); return; }
    const toggle = t.closest('[data-toggle]');
    if (toggle) {
      const key = toggle.dataset.toggle;
      const cur = !!(S.settings && S.settings[key]);
      post({ type: 'updateSettings', patch: { [key]: !cur } });
      return;
    }
    const openUrl = t.closest('[data-open-url]');
    if (openUrl) { post({ type: 'navigate', url: openUrl.dataset.openUrl }); if (S.modal) closeModal(); return; }
    const action = t.closest('[data-action]');
    if (action) { handleAction(action.dataset.action); return; }
  });

  document.addEventListener('input', (e) => {
    const t = e.target;
    if (t.id === 'listSearch') {
      S.modalQuery = t.value;
      refreshListBody();
    }
  });
  document.addEventListener('change', (e) => {
    const t = e.target;
    if (t.id === 'homeInput') {
      post({ type: 'updateSettings', patch: { homepage: t.value.trim() } });
    }
  });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.target && e.target.dataset && e.target.dataset.openUrl) {
      e.preventDefault();
      post({ type: 'navigate', url: e.target.dataset.openUrl });
      if (S.modal) closeModal();
    }
    if (e.key === 'Escape' && S.modal) {
      e.preventDefault();
      closeModal();
    }
    if (e.key === 'Escape' && S.find.open && e.target && e.target.id === 'findInput') {
      e.preventDefault();
      closeFind(true);
    }
    if (e.key === '/' && !e.target.closest('input, textarea, [contenteditable]') && S.modal) {
      // biarkan pencarian modal menangani ketikan biasa
    }
  });

  window.addEventListener('blur', () => {
    if (S.omniFocused) {
      S.omniFocused = false;
      S.omniDirty = false;
      $('#omniboxWrap').classList.remove('focus');
      closeSuggestions();
      post({ type: 'inputFocus', focused: false });
      const omni = $('#omnibox');
      if (omni) omni.value = displayUrl(activeTab());
    }
  });
}

/* --------------------------------------------------------------------------
   Event loop
   -------------------------------------------------------------------------- */
function onInit(m) {
  S.tabs = m.tabs || [];
  S.activeId = m.activeId || (S.tabs[0] ? S.tabs[0].id : 0);
  S.settings = m.settings || S.settings || {};
  S.theme = m.theme || 'dark';
  S.version = m.version || '0.1.0';
  S.engines = m.engines || [];
  S.filter = m.filter || S.filter;
  S.downloads = m.downloads || [];
  S.bookmarks = m.bookmarks || [];
  S.historyTop = m.historyTop || [];
  S.window = m.window || S.window;
  if (m.viewport) S.viewport = m.viewport;
  S.ready = true;
  applyTheme();
  renderTabs();
  renderActive();
  renderWindowControls();
  if (S.modal === 'settings') refreshSettingsModalBody();
  if (S.modal && S.modal !== 'settings') refreshListBody();
  syncOverlayHeight();
}

function onFiltersChanged() {
  renderShieldButton();
  if (S.shieldOpen) renderShieldPopover();
  if (S.modal === 'settings' && S.modalSection === 'adblock') refreshSettingsModalBody();
  if (S.modal === 'settings' && S.modalSection === 'data') refreshSettingsModalBody();
}

function dispatch(m) {
  if (!m || !m.type) return;
  switch (m.type) {
    case 'init':
      onInit(m);
      break;
    case 'sync':
      applySync(m);
      break;
    case 'settings': {
      S.settings = m.settings || S.settings;
      S.theme = m.theme || S.theme;
      applyTheme();
      renderActive();
      if (S.modal === 'settings') refreshSettingsModalBody();
      break;
    }
    case 'filters':
      S.filter = m.filter;
      onFiltersChanged();
      break;
    case 'filterUpdate':
      S.filterUpdate = { running: !!m.running, ok: m.ok, message: m.message || '' };
      if (!m.running && m.ok === true && m.message) toast('success', m.message);
      if (!m.running && m.ok === false && m.message) toast('error', m.message);
      break;
    case 'library':
      S.bookmarks = m.bookmarks || [];
      S.historyTop = m.historyTop || [];
      renderActive();
      if (S.modal === 'bookmarks' || S.modal === 'history') refreshListBody();
      if (S.modal === 'settings' && S.modalSection === 'data') refreshSettingsModalBody();
      break;
    case 'history':
      S.history = m.items || [];
      S.historyLoaded = true;
      if (S.modal === 'history') refreshListBody();
      break;
    case 'downloads':
      S.downloads = m.items || [];
      if (S.modal === 'downloads') refreshListBody();
      if (S.modal === 'settings' && S.modalSection === 'data') refreshSettingsModalBody();
      break;
    case 'command':
      handleCommand(m.name, m);
      break;
    case 'toast':
      toast(m.kind || 'info', m.text || '');
      break;
    case 'findResult':
      onFindResult(m);
      break;
    case 'windowState':
      S.window = { maximized: !!m.maximized, fullscreen: !!m.fullscreen };
      renderWindowControls();
      break;
    case 'windowResize':
      S.viewport = { w: m.w, h: m.h };
      if (S.modal) renderModal();
      else {
        if (S.suggest.open) renderSuggestions();
        fitPopover($('#popoverShield'));
        fitPopover($('#popoverMenu'));
      }
      syncOverlayHeight();
      break;
    default:
      break;
  }
}

window.ICHarust = { dispatch };

/* --------------------------------------------------------------------------
   Boot
   -------------------------------------------------------------------------- */
applyTheme();
wireWindowControls();
wireTabs();
wireOmnibox();
wireFind();
wireGlobalEvents();
syncOverlayHeight();
})();

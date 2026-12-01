import './styles.css';
import { call, on, native } from './lib/api.js';
import { store, pushSnapshot } from './lib/store.js';
import { $, toast } from './lib/ui.js';
import { pct, bytes } from './lib/fmt.js';

import dashboard from './views/dashboard.js';
import cpu from './views/cpu.js';
import memory from './views/memory.js';
import storage from './views/storage.js';
import network from './views/network.js';
import gpu from './views/gpu.js';
import ai from './views/ai.js';
import processes from './views/processes.js';
import allocation from './views/allocation.js';
import power from './views/power.js';
import automation from './views/automation.js';
import diagnostics from './views/diagnostics.js';
import integrity from './views/integrity.js';
import events from './views/events.js';
import settings from './views/settings.js';

const I = (d) => `<svg viewBox="0 0 24 24">${d}</svg>`;
const ICONS = {
  dashboard: I('<rect x="3" y="3" width="7" height="9" rx="1.5"/><rect x="14" y="3" width="7" height="5" rx="1.5"/><rect x="14" y="12" width="7" height="9" rx="1.5"/><rect x="3" y="16" width="7" height="5" rx="1.5"/>'),
  cpu: I('<rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/>'),
  memory: I('<rect x="2" y="7" width="20" height="10" rx="2"/><path d="M6 11v2M10 11v2M14 11v2M18 11v2M6 17v3M18 17v3"/>'),
  storage: I('<ellipse cx="12" cy="6" rx="8" ry="3"/><path d="M4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"/>'),
  network: I('<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/>'),
  gpu: I('<rect x="2" y="6" width="20" height="12" rx="2"/><circle cx="9" cy="12" r="3"/><path d="M15 10h4M15 14h4"/>'),
  ai: I('<path d="M12 3l1.8 4.6L18 9.5l-4.2 1.9L12 16l-1.8-4.6L6 9.5l4.2-1.9z"/><path d="M19 15l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z"/>'),
  processes: I('<circle cx="6" cy="5" r="2"/><circle cx="6" cy="19" r="2"/><circle cx="18" cy="12" r="2"/><path d="M6 7v10M6 12h10"/>'),
  allocation: I('<path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/>'),
  power: I('<path d="M13 2L4 14h7l-1 8 9-12h-7z"/>'),
  automation: I('<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.6 1.6 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.6 1.6 0 0 0-2.7 1.1V21a2 2 0 1 1-4 0v-.1a1.6 1.6 0 0 0-2.7-1.1l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1A1.6 1.6 0 0 0 3.6 15H3a2 2 0 1 1 0-4h.1a1.6 1.6 0 0 0 1.1-2.7l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1A1.6 1.6 0 0 0 9.7 4V3a2 2 0 1 1 4 0v.1a1.6 1.6 0 0 0 2.7 1.1l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1A1.6 1.6 0 0 0 20.4 9H21a2 2 0 1 1 0 4h-.1a1.6 1.6 0 0 0-1.5 2z"/>'),
  diagnostics: I('<path d="M3 12h4l3-8 4 16 3-8h4"/>'),
  integrity: I('<path d="M12 2l8 4v6c0 5-3.5 8.5-8 10-4.5-1.5-8-5-8-10V6z"/><path d="M8.5 12l2.5 2.5 4.5-5"/>'),
  events: I('<path d="M4 6h16M4 12h16M4 18h10"/>'),
  settings: I('<path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6"/>'),
};

const VIEWS = [
  ['MONITOR', [dashboard, cpu, memory, storage, network, gpu]],
  ['AI INFRASTRUCTURE', [ai]],
  ['CONTROL', [processes, allocation, power, automation]],
  ['INSIGHT', [diagnostics, integrity, events]],
  ['SYSTEM', [settings]],
];
const byId = Object.fromEntries(VIEWS.flatMap(([g, vs]) => vs.map((v) => [v.id, { ...v, group: g }])));
let current = null;

function buildNav() {
  $('#nav').innerHTML = VIEWS.map(([g, vs]) => `<div class="nav-label">${g}</div>` +
    vs.map((v) => `<button class="nav" data-view="${v.id}">${ICONS[v.id] || ''}<span>${v.title}</span>${v.id === 'ai' ? '<span class="badge ai" id="aiBadge">—</span>' : ''}${v.id === 'diagnostics' ? '<span class="badge" id="diagBadge" style="display:none"></span>' : ''}</button>`).join('')).join('');
  $('#nav').onclick = (e) => { const b = e.target.closest('[data-view]'); if (b) go(b.dataset.view); };
}

export function go(id) {
  const v = byId[id] || byId.dashboard;
  if (current?.unmount) current.unmount();
  current = v;
  document.querySelectorAll('.nav').forEach((n) => n.classList.toggle('active', n.dataset.view === v.id));
  $('#viewTitle').textContent = v.title;
  $('#viewGroup').textContent = v.group;
  const el = $('#view');
  el.innerHTML = '';
  v.mount(el, { go });
  if (store.snap) safeUpdate();
  location.hash = v.id;
  $('#viewWrap').scrollTop = 0;
}
window.binnacleGo = go;

function safeUpdate() {
  try { current?.update?.(); } catch (e) { console.error(`[${current?.id}]`, e); }
}

function topbar() {
  const s = store.snap;
  if (!s) return;
  const mem = s.memory.total ? (s.memory.used / s.memory.total) * 100 : null;
  const g = s.gpus?.[0];
  $('#topMetrics').innerHTML = `<span>CPU <b class="num">${pct(s.cpu.total, 0)}</b></span><span>RAM <b class="num">${pct(mem, 0)}</b></span>` +
    (g ? `<span>GPU <b class="num">${pct(g.util, 0)}</b></span>` : '') + `<span>Health <b class="num">${s.health}</b></span>`;
}

function applyTheme(t) {
  document.documentElement.dataset.theme = t;
  $('#themeBtn').textContent = t === 'dark' ? '☀ Light' : '☾ Dark';
  try { localStorage.setItem('binnacle.theme', t); } catch { /* storage unavailable */ }
}

async function boot() {
  buildNav();
  let theme = 'dark';
  try { theme = localStorage.getItem('binnacle.theme') || (matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark'); } catch { /* ignore */ }
  applyTheme(theme);
  $('#themeBtn').onclick = () => { applyTheme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark'); safeUpdate(); };
  $('#previewBanner').style.display = native ? 'none' : 'block';
  store.native = native;

  try {
    store.host = await call('get_host');
    const h = store.host;
    $('#hostLine').textContent = `${h.hostname || 'host'} · ${h.platform} · v${h.app_version}`;
    $('#privState').innerHTML = h.elevated ? '<span class="badge warn">ADMINISTRATOR</span>' : '<span class="badge">STANDARD USER</span>';
    $('#elevateBtn').style.display = !h.elevated && h.platform === 'windows' ? '' : 'none';
    $('#elevateBtn').onclick = async () => { try { await call('relaunch_elevated'); } catch (e) { toast(String(e), 'err'); } };
    const hist = await call('get_history', { seconds: 3600 });
    if (Array.isArray(hist)) store.hist = hist;
    const snap = await call('get_snapshot');
    if (snap) { store.snap = snap; store.cores = [snap.cpu.per_core]; }
    store.ai = (await call('ai_status')) || [];
  } catch (e) {
    toast(`Backend error: ${e}`, 'err');
  }

  await on('telemetry', (s) => {
    pushSnapshot(s);
    $('#connDot').className = 'dot ok';
    $('#connState').textContent = native ? 'Live telemetry' : 'Preview (simulated)';
    topbar();
    safeUpdate();
  });
  await on('ai-status', (list) => {
    store.ai = list;
    const online = list.filter((x) => x.online).length;
    const b = $('#aiBadge');
    if (b) b.textContent = `${online}/${list.length}`;
    if (current?.id === 'ai' || current?.id === 'dashboard') safeUpdate();
  });
  await on('automation', (ev) => {
    toast(`${ev.dry_run ? '[dry-run] ' : ''}${ev.rule}: ${ev.message}`, ev.dry_run ? '' : 'warn');
    try { if ('Notification' in window && Notification.permission === 'granted') new Notification('Binnacle automation', { body: ev.message }); } catch { /* ignore */ }
  });
  go((location.hash || '#dashboard').slice(1));
  window.addEventListener('resize', () => safeUpdate());
  console.info(`Binnacle UI ready (${native ? 'native' : 'preview'}) · ${bytes(store.host?.total_memory)} RAM`);
}

boot();

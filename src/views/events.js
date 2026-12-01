import { call } from '../lib/api.js';
import { store } from '../lib/store.js';
import { $, toast } from '../lib/ui.js';
import { lineChart } from '../lib/charts.js';
import { esc, dateTime, sevBadge, rate } from '../lib/fmt.js';

let el, timer, range = 900, metric = 'util', evFilter = '';
async function loadEvents() {
  try {
    const ev = await call('get_events', { limit: 1000 });
    const q = evFilter.toLowerCase();
    $('#evBody', el).innerHTML = ev.filter((e) => !q || `${e.level} ${e.source} ${e.message}`.toLowerCase().includes(q)).map((e) => `<tr><td>${dateTime(e.ts)}</td><td>${sevBadge(e.level)}</td><td>${esc(e.source)}</td><td style="white-space:normal">${esc(e.message)}</td></tr>`).join('') || '<tr><td colspan="4" class="empty">No events</td></tr>';
  } catch (e) { toast(String(e), 'err'); }
}

function drawTimeline() {
  const h = store.hist.slice(-range);
  const t = h.map((p) => p.ts);
  const cfgs = {
    util: { max: 100, fmt: (x) => `${x.toFixed(0)}%`, series: [{ name: 'CPU', color: '--s1', data: h.map((p) => p.cpu) }, { name: 'Memory', color: '--s2', data: h.map((p) => p.mem) }, { name: 'GPU', color: '--s3', data: h.map((p) => p.gpu) }, { name: 'Swap', color: '--s4', data: h.map((p) => p.swap) }] },
    disk: { fmt: rate, series: [{ name: 'Read', color: '--s1', data: h.map((p) => p.disk_r) }, { name: 'Write', color: '--s3', data: h.map((p) => p.disk_w) }] },
    net: { fmt: rate, series: [{ name: 'Download', color: '--s1', data: h.map((p) => p.net_rx) }, { name: 'Upload', color: '--s2', data: h.map((p) => p.net_tx) }] },
    thermal: { fmt: (x) => `${x.toFixed(0)}°`, series: [{ name: 'Hottest sensor', color: '--s4', data: h.map((p) => p.temp) }] },
  };
  const c = cfgs[metric];
  $('#evLegend', el).innerHTML = c.series.length > 1 ? c.series.map((s) => `<span><i style="background:var(${s.color})"></i>${s.name}</span>`).join('') : '';
  lineChart($('#evLine', el), { ...c, times: t });
}

export default {
  id: 'events',
  title: 'Events & Telemetry',
  mount(root) {
    el = root;
    root.innerHTML = `
    <div class="intro"><div><h2>Events &amp; Telemetry</h2><p>Resource Timeline (up to 1 hour in memory at 1 s resolution) and the audit log of every action, rule firing and state change.</p></div>
      <div class="toolbar" style="margin:0"><button class="btn" id="evCsv">Export CSV</button><button class="btn" id="evJson">Export JSON report</button></div></div>
    <article class="panel"><div class="panel-head"><div><b>Resource Timeline</b><small>Hover for exact values</small></div>
      <div class="toolbar" style="margin:0"><div class="seg" id="evMetric"><button data-m="util" class="on">Utilisation</button><button data-m="disk">Disk</button><button data-m="net">Network</button><button data-m="thermal">Thermal</button></div>
      <div class="seg" id="evRange"><button data-r="300">5 min</button><button data-r="900" class="on">15 min</button><button data-r="1800">30 min</button><button data-r="3600">1 h</button></div></div></div>
      <div class="legend" id="evLegend" style="margin-bottom:6px"></div><div class="chart-box tall"><canvas id="evLine"></canvas></div></article>
    <article class="panel mt"><div class="panel-head"><div><b>Event log</b><small>Newest first</small></div><div class="toolbar" style="margin:0"><input id="evQ" class="search" placeholder="Filter events…"><button class="btn small" id="evRef">Refresh</button></div></div>
      <div class="table-wrap"><table><thead><tr><th>TIME</th><th>LEVEL</th><th>SOURCE</th><th>MESSAGE</th></tr></thead><tbody id="evBody"></tbody></table></div></article>`;
    const seg = (id, attr, fn) => ($(`#${id}`, root).onclick = (e) => { const b = e.target.closest(`[data-${attr}]`); if (!b) return; root.querySelectorAll(`#${id} button`).forEach((x) => x.classList.toggle('on', x === b)); fn(b.dataset[attr]); drawTimeline(); });
    seg('evMetric', 'm', (v) => (metric = v));
    seg('evRange', 'r', (v) => (range = +v));
    $('#evQ', root).oninput = (e) => { evFilter = e.target.value; loadEvents(); };
    $('#evRef', root).onclick = loadEvents;
    const exp = (format) => async () => { try { toast(`Saved: ${await call('export_telemetry', { format })}`); } catch (e) { toast(String(e), 'err'); } };
    $('#evCsv', root).onclick = exp('csv');
    $('#evJson', root).onclick = exp('json');
    loadEvents();
    timer = setInterval(loadEvents, 10000);
  },
  unmount() { clearInterval(timer); },
  update: drawTimeline,
};

import { store, lastN } from '../lib/store.js';
import { call } from '../lib/api.js';
import { $, toast, privileged } from '../lib/ui.js';
import { lineChart } from '../lib/charts.js';
import { temp, watt, esc, v, dur, pct, barHTML } from '../lib/fmt.js';

let el;
async function loadPower() {
  try {
    const p = await call('get_power');
    $('#pwPlans', el).innerHTML = `<p style="color:var(--muted);margin:0 0 10px">Backend: <b>${esc(p.backend)}</b>${p.note ? ` · ${esc(p.note)}` : ''}</p>` +
      (p.plans.length ? p.plans.map((pl) => `<div class="finding" style="grid-template-columns:auto 1fr auto"><span class="dot ${pl.active ? 'ok' : ''}"></span><div><b>${esc(pl.name)}</b><p class="mono">${esc(pl.id)}</p></div>
        ${pl.active ? '<span class="badge good">ACTIVE</span>' : `<button class="btn small" data-plan="${esc(pl.id)}" ${p.supported ? '' : 'disabled'}>Activate</button>`}</div>`).join('') : '<div class="empty">No power profiles available.</div>');
  } catch (e) { $('#pwPlans', el).innerHTML = `<div class="empty">${esc(String(e))}</div>`; }
}

export default {
  id: 'power',
  title: 'Power & Thermal',
  mount(root) {
    el = root;
    root.innerHTML = `
    <div class="intro"><div><h2>Power &amp; Thermal</h2><p>Temperatures, GPU power draw, battery health and OS power profiles (powercfg · power-profiles-daemon · pmset).</p></div></div>
    <div class="grid g4" id="pwKpi"></div>
    <div class="grid g2 mt">
      <article class="panel"><div class="panel-head"><div><b>Thermal history</b><small>Hottest sensor (CPU / GPU / NVMe) · last 10 min</small></div></div><div class="chart-box"><canvas id="pwLine"></canvas></div></article>
      <article class="panel"><div class="panel-head"><div><b>Power profiles</b></div><button class="btn small" id="pwReload">Reload</button></div><div id="pwPlans">Loading…</div></article>
    </div>
    <div class="grid g2 mt">
      <article class="panel"><div class="panel-head"><div><b>Sensors</b><small>From the OS hardware-monitoring interface</small></div></div>
        <div class="table-wrap" style="max-height:340px"><table><thead><tr><th>SENSOR</th><th>NOW</th><th>MAX</th><th>CRITICAL</th><th style="width:150px"></th></tr></thead><tbody id="pwSensors"></tbody></table></div>
        <div class="hint">Windows exposes CPU temperatures to user-mode only through vendor/WMI drivers — when absent they show as unavailable rather than estimated.</div></article>
      <article class="panel"><div class="panel-head"><div><b>Battery</b></div></div><div id="pwBat"></div></article>
    </div>`;
    $('#pwReload', root).onclick = loadPower;
    root.addEventListener('click', (e) => {
      const b = e.target.closest('[data-plan]');
      if (b) privileged('power profile', (elev) => call('set_power_plan', { id: b.dataset.plan, elevated: elev }).then(() => 'Power profile activated')).then(loadPower);
    });
    loadPower();
  },
  update() {
    const s = store.snap;
    if (!s || !el) return;
    const temps = s.sensors.filter((x) => x.temp != null && x.temp > 0);
    const hot = temps.reduce((m, x) => (x.temp > (m?.temp ?? -1) ? x : m), null);
    const gp = s.gpus.reduce((a, g) => a + (g.power_w || 0), 0);
    const b = s.battery;
    $('#pwKpi', el).innerHTML = `
      <article class="panel kpi"><div class="label">HOTTEST SENSOR</div><strong>${temp(hot?.temp)}</strong><small>${esc(hot?.label || 'no sensors exposed')}</small></article>
      <article class="panel kpi"><div class="label">GPU POWER</div><strong>${s.gpus.length ? watt(gp) : 'N/A'}</strong><small>${s.gpus.map((g) => `${esc(g.name)} ${temp(g.temp)}`).join(' · ') || 'no GPU telemetry'}</small></article>
      <article class="panel kpi"><div class="label">BATTERY</div><strong>${b ? pct(b.percent, 0) : 'N/A'}</strong><small>${b ? esc(b.state) : 'desktop / no battery'}</small></article>
      <article class="panel kpi"><div class="label">SENSORS</div><strong>${temps.length}</strong><small>reporting a temperature</small></article>`;
    const h = lastN(600);
    lineChart($('#pwLine', el), { fmt: (x) => `${x.toFixed(0)}°`, times: h.map((p) => p.ts), series: [{ name: 'Hottest', color: '--s4', data: h.map((p) => p.temp) }] });
    $('#pwSensors', el).innerHTML = s.sensors.map((x) => {
      const ref = x.critical || x.max || 100;
      return `<tr><td class="name">${esc(x.label)}</td><td>${temp(x.temp)}</td><td>${temp(x.max)}</td><td>${temp(x.critical)}</td><td>${barHTML(x.temp != null ? (x.temp / ref) * 100 : null, 80, 92)}</td></tr>`;
    }).join('') || '<tr><td colspan="5" class="empty">No temperature sensors exposed to user mode</td></tr>';
    $('#pwBat', el).innerHTML = b ? `<div class="kv"><span>Charge</span><b>${pct(b.percent)}</b><span>State</span><b>${esc(b.state)}</b><span>Power</span><b>${watt(b.power_w)}</b>
      <span>Health</span><b>${pct(b.health_pct)}</b><span>Cycles</span><b>${v(b.cycle_count)}</b><span>Time to empty</span><b>${v(b.time_to_empty_s, dur)}</b><span>Time to full</span><b>${v(b.time_to_full_s, dur)}</b>
      <span>Technology</span><b>${esc(b.technology)}</b><span>Model</span><b>${esc([b.vendor, b.model].filter(Boolean).join(' ') || '—')}</b><span>Temperature</span><b>${temp(b.temp_c)}</b></div>${barHTML(b.percent)}`
      : '<div class="empty">No battery detected.</div>';
  },
};

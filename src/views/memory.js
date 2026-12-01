import { store, lastN } from '../lib/store.js';
import { lineChart } from '../lib/charts.js';
import { $, toast } from '../lib/ui.js';
import { call } from '../lib/api.js';
import { pct, bytes, esc, v, ratio, barHTML, mins, sevBadge, num } from '../lib/fmt.js';

let el, leakTimer;
async function loadLeaks() {
  try {
    const ins = await call('get_insights');
    const t = $('#mLeaks', el);
    if (!t) return;
    t.innerHTML = ins.leaks.length
      ? ins.leaks.map((l) => `<tr><td class="name">${esc(l.name)}</td><td>${l.pid}</td><td>+${l.slope_mb_min.toFixed(1)} MB/min</td><td>${l.r2.toFixed(2)}</td><td>${l.monotonic_pct.toFixed(0)}%</td><td>${num(l.current_mb)} MB</td><td>${mins(l.eta_exhaust_min)}</td><td>${sevBadge(l.severity)}</td></tr>`).join('')
      : '<tr><td colspan="8" class="empty">No leak pattern detected. Analysis needs ≥ 2 minutes of samples per process (sampled every 5 s).</td></tr>';
  } catch (e) { toast(String(e), 'err'); }
}

export default {
  id: 'memory',
  title: 'Memory Intelligence',
  mount(root) {
    el = root;
    root.innerHTML = `
    <div class="intro"><div><h2>Memory Intelligence</h2><p>Physical and virtual memory, cache, commit, swap — plus the Memory Leak Hunter.</p></div></div>
    <div class="grid g4" id="mKpi"></div>
    <div class="grid mt" style="grid-template-columns:1.2fr 1fr">
      <article class="panel"><div class="panel-head"><div><b>Memory map</b><small>Composition of physical RAM</small></div></div><div id="mMap"></div><div class="kv mt" id="mExtras"></div></article>
      <article class="panel"><div class="panel-head"><div><b>Usage history</b><small>Last 10 minutes · %</small></div><div class="legend"><span><i style="background:var(--s2)"></i>RAM</span><span><i style="background:var(--s4)"></i>Swap</span></div></div><div class="chart-box tall"><canvas id="mLine"></canvas></div></article>
    </div>
    <article class="panel mt"><div class="panel-head"><div><b>Memory Leak Hunter</b><small>Linear regression over each process's resident memory (≥ 2 min, R² ≥ threshold, mostly monotonic growth)</small></div><button class="btn small" id="mLeakBtn">Re-analyse</button></div>
      <div class="table-wrap"><table><thead><tr><th>PROCESS</th><th>PID</th><th>GROWTH</th><th>R²</th><th>MONOTONIC</th><th>RESIDENT</th><th>RAM EXHAUSTED IN</th><th>SEVERITY</th></tr></thead><tbody id="mLeaks"><tr><td colspan="8" class="empty">Analysing…</td></tr></tbody></table></div></article>
    <article class="panel mt"><div class="panel-head"><div><b>Largest allocations</b><small>Resident set per process</small></div></div>
      <div class="table-wrap" style="max-height:300px"><table><thead><tr><th>PROCESS</th><th>PID</th><th>RESIDENT</th><th>VIRTUAL</th><th>SHARE OF RAM</th></tr></thead><tbody id="mTop"></tbody></table></div></article>`;
    $('#mLeakBtn', root).onclick = loadLeaks;
    loadLeaks();
    leakTimer = setInterval(loadLeaks, 15000);
  },
  unmount() { clearInterval(leakTimer); },
  update() {
    const s = store.snap;
    if (!s || !el) return;
    const m = s.memory, x = m.extras || {};
    const used = ratio(m.used, m.total), sw = ratio(m.swap_used, m.swap_total);
    $('#mKpi', el).innerHTML = `
      <article class="panel kpi"><div class="label">IN USE</div><strong>${bytes(m.used)}</strong><small>${pct(used)} of ${bytes(m.total)}</small>${barHTML(used, 80, 92)}</article>
      <article class="panel kpi"><div class="label">AVAILABLE</div><strong>${bytes(m.available)}</strong><small>free ${bytes(m.free)}</small></article>
      <article class="panel kpi"><div class="label">SWAP / PAGE FILE</div><strong>${bytes(m.swap_used)}</strong><small>${pct(sw)} of ${bytes(m.swap_total)}</small>${barHTML(sw, 50, 80)}</article>
      <article class="panel kpi"><div class="label">COMMIT / PRESSURE</div><strong>${x.commit_total != null ? bytes(x.commit_total) : x.pressure_level != null ? x.pressure_level + '% free' : s.pressure?.mem_some != null ? 'PSI ' + s.pressure.mem_some.toFixed(1) + '%' : 'N/A'}</strong><small>${x.commit_limit != null ? 'limit ' + bytes(x.commit_limit) : x.pressure_level != null ? 'macOS memory status level' : s.pressure ? 'Linux pressure stall (avg10)' : '—'}</small></article>`;
    const parts = [
      ['In use', m.used, '--s2'],
      ['Cache', x.cached, '--s1'],
      ['Free', m.free, '--line2'],
    ].filter((p) => p[1] != null && p[1] > 0);
    const tot = parts.reduce((a, p) => a + p[1], 0) || 1;
    $('#mMap', el).innerHTML = `<div class="vram-map" style="height:30px">${parts.map((p) => `<div style="width:${(p[1] / tot) * 100}%;background:var(${p[2]})" title="${p[0]}: ${bytes(p[1])}"></div>`).join('')}</div>
      <div class="legend mt">${parts.map((p) => `<span><i style="background:var(${p[2]})"></i>${p[0]} ${bytes(p[1])}</span>`).join('')}</div>`;
    const row = (k, val) => `<span>${k}</span><b>${val == null ? '<i class="na">N/A</i>' : bytes(val)}</b>`;
    $('#mExtras', el).innerHTML = [
      row('Cached', x.cached), row('Buffers', x.buffers), row('Dirty', x.dirty), row('Shared', x.shared), row('Slab', x.slab), row('Page tables', x.page_tables),
      row('Kernel paged', x.kernel_paged), row('Kernel non-paged', x.kernel_nonpaged), row('Wired', x.wired), row('Compressed', x.compressed),
      row('Active', x.active), row('Inactive', x.inactive), row('Huge pages', x.huge_pages_total),
      `<span>Handles</span><b>${v(x.handle_count, (n) => n.toLocaleString())}</b>`,
    ].join('');
    const h = lastN(600);
    lineChart($('#mLine', el), { max: 100, fmt: (q) => `${q.toFixed(0)}%`, times: h.map((p) => p.ts), series: [{ name: 'RAM', color: '--s2', data: h.map((p) => p.mem) }, { name: 'Swap', color: '--s4', data: h.map((p) => p.swap) }] });
    const top = [...s.processes].sort((a, b) => b.mem - a.mem).slice(0, 15);
    $('#mTop', el).innerHTML = top.map((p) => `<tr><td class="name">${esc(p.name)}</td><td>${p.pid}</td><td>${bytes(p.mem)}</td><td>${bytes(p.virt)}</td><td style="width:220px">${barHTML(ratio(p.mem, m.total))}</td></tr>`).join('');
  },
};

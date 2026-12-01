import { store, lastN } from '../lib/store.js';
import { lineChart, heat } from '../lib/charts.js';
import { $ } from '../lib/ui.js';
import { pct, mhz, esc, v, num } from '../lib/fmt.js';

let el;
export default {
  id: 'cpu',
  title: 'CPU Intelligence',
  mount(root) {
    el = root;
    root.innerHTML = `
    <div class="intro"><div><h2>CPU Intelligence</h2><p>Real-time core map, frequency, scheduler load and the processes driving it.</p></div></div>
    <div class="grid g4" id="cKpi"></div>
    <div class="grid mt" style="grid-template-columns:1.25fr 1fr">
      <article class="panel"><div class="panel-head"><div><b>Core map</b><small>Live utilisation and clock per logical processor</small></div><div class="legend"><span>0%</span><span style="width:90px;height:8px;border-radius:4px;background:linear-gradient(90deg,var(--panel2),var(--s1))"></span><span>100%</span></div></div><div class="heat" id="cMap"></div></article>
      <article class="panel"><div class="panel-head"><div><b>Core heat history</b><small>Last 2 minutes · each row is one core</small></div></div><canvas id="cHeat" style="width:100%;height:260px;display:block"></canvas></article>
    </div>
    <div class="grid g2 mt">
      <article class="panel"><div class="panel-head"><div><b>Total CPU</b><small>Last 10 minutes</small></div></div><div class="chart-box"><canvas id="cLine"></canvas></div></article>
      <article class="panel"><div class="panel-head"><div><b>Top CPU consumers</b><small>Normalised to total machine capacity</small></div></div>
        <div class="table-wrap" style="max-height:230px"><table><thead><tr><th>PROCESS</th><th>PID</th><th>CPU</th><th>THREADS</th><th>CORES≈</th></tr></thead><tbody id="cTop"></tbody></table></div></article>
    </div>`;
  },
  update() {
    const s = store.snap;
    if (!s || !el) return;
    const h = store.host || {};
    const n = s.cpu.per_core.length;
    const freqs = s.cpu.freq_mhz.filter((f) => f > 0);
    const avgF = freqs.length ? freqs.reduce((a, b) => a + b, 0) / freqs.length : null;
    const hot = Math.max(...s.cpu.per_core);
    $('#cKpi', el).innerHTML = `
      <article class="panel kpi"><div class="label">UTILISATION</div><strong>${pct(s.cpu.total)}</strong><small>${esc(h.cpu_brand || '')}</small></article>
      <article class="panel kpi"><div class="label">TOPOLOGY</div><strong>${v(h.physical_cores)} / ${n}</strong><small>physical cores / logical processors · ${esc(h.arch || '')}</small></article>
      <article class="panel kpi"><div class="label">AVG CLOCK</div><strong>${mhz(avgF && Math.round(avgF))}</strong><small>hottest core at ${pct(hot, 0)}</small></article>
      <article class="panel kpi"><div class="label">LOAD AVERAGE</div><strong>${s.cpu.load_avg ? s.cpu.load_avg.map((x) => x.toFixed(2)).join(' · ') : 'N/A'}</strong><small>${s.cpu.load_avg ? '1 · 5 · 15 min' : 'not provided by Windows'}${s.pressure?.cpu_some != null ? ` · PSI ${s.pressure.cpu_some.toFixed(1)}%` : ''}</small></article>`;
    const cols = n > 32 ? 16 : n > 16 ? 8 : Math.min(8, n);
    const map = $('#cMap', el);
    map.style.gridTemplateColumns = `repeat(${cols}, minmax(0,1fr))`;
    map.innerHTML = s.cpu.per_core.map((u, i) => `<div class="cell" style="background:${heat(u)}" title="Core ${i}: ${u.toFixed(1)}% · ${mhz(s.cpu.freq_mhz[i])}"><small>C${i}</small><b>${u.toFixed(0)}%</b><small>${mhz(s.cpu.freq_mhz[i])}</small></div>`).join('');

    // heat history canvas
    const c = $('#cHeat', el);
    const r = c.getBoundingClientRect(), dpr = devicePixelRatio || 1;
    c.width = r.width * dpr; c.height = r.height * dpr;
    const ctx = c.getContext('2d'); ctx.scale(dpr, dpr);
    const hist = store.cores, cw = r.width / 120, rh = r.height / n;
    const s1 = getComputedStyle(document.documentElement).getPropertyValue('--s1').trim();
    hist.forEach((row, x) => row.forEach((u, y) => {
      ctx.fillStyle = s1; ctx.globalAlpha = 0.06 + Math.min(1, u / 100) * 0.94;
      ctx.fillRect((120 - hist.length + x) * cw, y * rh, Math.ceil(cw), Math.max(1, rh - 1));
    }));
    ctx.globalAlpha = 1;

    const hh = lastN(600);
    lineChart($('#cLine', el), { max: 100, area: true, fmt: (x) => `${x.toFixed(0)}%`, times: hh.map((p) => p.ts), series: [{ name: 'CPU', color: '--s1', data: hh.map((p) => p.cpu) }] });
    const top = [...s.processes].sort((a, b) => b.cpu - a.cpu).slice(0, 12);
    $('#cTop', el).innerHTML = top.map((p) => `<tr><td class="name">${esc(p.name)}</td><td>${p.pid}</td><td>${pct(p.cpu)}</td><td>${v(p.threads)}</td><td>${num((p.cpu / 100) * n, 2)}</td></tr>`).join('');
  },
};

import { store, lastN } from '../lib/store.js';
import { lineChart, spark, ring } from '../lib/charts.js';
import { $ } from '../lib/ui.js';
import { pct, bytes, rate, temp, dur, esc, ratio, barHTML, v, isNum } from '../lib/fmt.js';

let el;
export default {
  id: 'dashboard',
  title: 'Dashboard',
  mount(root, { go }) {
    el = root;
    root.innerHTML = `
    <div class="intro"><div><h2>System overview</h2><p>Live state of compute, memory, storage, network, accelerators and local AI runtimes.</p></div><span class="badge good"><span class="dot ok"></span>LIVE</span></div>
    <div class="grid g5" id="kpis"></div>
    <div class="grid mt" style="grid-template-columns:2fr 1fr">
      <article class="panel"><div class="panel-head"><div><b>Performance timeline</b><small>Last 5 minutes · % of capacity</small></div>
        <div class="legend"><span><i style="background:var(--s1)"></i>CPU</span><span><i style="background:var(--s2)"></i>Memory</span><span id="dGpuLeg"><i style="background:var(--s3)"></i>GPU</span></div></div>
        <div class="chart-box tall"><canvas id="dTimeline"></canvas></div></article>
      <article class="panel"><div class="panel-head"><div><b>System health</b><small>Composite of pressure signals</small></div></div>
        <div class="score"><div id="dRing"></div><div class="kv" id="dHost" style="flex:1"></div></div>
        <div class="hint" id="dHealthNote"></div></article>
    </div>
    <div class="grid g3 mt">
      <article class="panel"><div class="panel-head"><div><b>Top processes</b><small>By CPU</small></div><button class="btn small" data-go="processes">Explorer →</button></div>
        <div class="table-wrap"><table><thead><tr><th>PROCESS</th><th>CPU</th><th>MEMORY</th></tr></thead><tbody id="dTop"></tbody></table></div></article>
      <article class="panel"><div class="panel-head"><div><b>AI runtimes</b><small>Local inference services</small></div><button class="btn small" data-go="ai">Observatory →</button></div><div id="dAi"></div></article>
      <article class="panel"><div class="panel-head"><div><b>Storage</b><small>Mounted volumes</small></div><button class="btn small" data-go="storage">Details →</button></div><div id="dDisks"></div></article>
    </div>`;
    root.querySelectorAll('[data-go]').forEach((b) => (b.onclick = () => go(b.dataset.go)));
  },
  update() {
    const s = store.snap;
    if (!s || !el) return;
    const h = lastN(300);
    const mem = ratio(s.memory.used, s.memory.total);
    const g = s.gpus[0];
    const vram = g ? ratio(g.vram_used, g.vram_total) : null;
    const kpi = (label, val, sub, p, id, color) => `<article class="panel kpi"><div class="label">${label}</div><strong>${val}</strong><small>${sub}</small>${barHTML(p)}<canvas id="${id}"></canvas></article>`;
    $('#kpis', el).innerHTML =
      kpi('CPU', pct(s.cpu.total), `${s.cpu.per_core.length} logical · ${s.cpu.load_avg ? 'load ' + s.cpu.load_avg[0].toFixed(2) : esc(store.host?.cpu_brand || '')}`, s.cpu.total, 'k1') +
      kpi('MEMORY', pct(mem), `${bytes(s.memory.used)} / ${bytes(s.memory.total)}`, mem, 'k2') +
      kpi('DISK I/O', rate(s.disk_read_bps + s.disk_write_bps), `R ${rate(s.disk_read_bps)} · W ${rate(s.disk_write_bps)}`, null, 'k3') +
      kpi('NETWORK', rate(s.net_rx_bps + s.net_tx_bps), `↓ ${rate(s.net_rx_bps)} · ↑ ${rate(s.net_tx_bps)}`, null, 'k4') +
      kpi('GPU', g ? pct(g.util) : 'N/A', g ? `${esc(g.name)} · VRAM ${pct(vram, 0)} · ${temp(g.temp)}` : esc(s.gpu_status), g?.util, 'k5');
    spark($('#k1', el), h.map((p) => p.cpu), '--s1', 100);
    spark($('#k2', el), h.map((p) => p.mem), '--s2', 100);
    spark($('#k3', el), h.map((p) => p.disk_r + p.disk_w), '--s3');
    spark($('#k4', el), h.map((p) => p.net_rx + p.net_tx), '--s4');
    if (g) spark($('#k5', el), h.map((p) => p.gpu), '--s3', 100);

    $('#dGpuLeg', el).style.display = g ? '' : 'none';
    lineChart($('#dTimeline', el), {
      max: 100, fmt: (x) => `${x.toFixed(0)}%`, times: h.map((p) => p.ts),
      series: [{ name: 'CPU', color: '--s1', data: h.map((p) => p.cpu) }, { name: 'Memory', color: '--s2', data: h.map((p) => p.mem) },
        ...(g ? [{ name: 'GPU', color: '--s3', data: h.map((p) => p.gpu) }] : [])],
    });
    const col = s.health >= 80 ? 'var(--good)' : s.health >= 60 ? 'var(--warn)' : 'var(--crit)';
    $('#dRing', el).innerHTML = ring(s.health, 'HEALTH', col);
    const hst = store.host || {};
    $('#dHost', el).innerHTML = `<span>OS</span><b title="${esc(hst.os_name)}">${esc(hst.os_name || '—')}</b><span>Uptime</span><b>${dur(s.uptime)}</b>
      <span>Processes</span><b>${s.process_count}</b><span>Threads</span><b>${v(s.thread_count)}</b><span>Swap</span><b>${bytes(s.memory.swap_used)} / ${bytes(s.memory.swap_total)}</b>
      <span>Hottest sensor</span><b>${temp(h.at(-1)?.temp)}</b>`;
    $('#dHealthNote', el).textContent = s.health >= 80 ? 'No significant pressure detected.' : 'Pressure detected — open System Diagnostics for the Bottleneck Hunter report.';

    const top = [...s.processes].sort((a, b) => b.cpu - a.cpu).slice(0, 7);
    $('#dTop', el).innerHTML = top.map((p) => `<tr><td class="name">${esc(p.name)} ${p.ai_runtime ? '<span class="badge ai">AI</span>' : ''}</td><td>${pct(p.cpu)}</td><td>${bytes(p.mem)}</td></tr>`).join('');

    $('#dAi', el).innerHTML = store.ai.length
      ? store.ai.map((r) => {
          const loaded = r.models.filter((m) => m.loaded);
          return `<div class="finding" style="grid-template-columns:auto 1fr auto"><span class="dot ${r.online ? 'ok' : ''}"></span>
          <div><b>${esc(r.name)}</b><p>${r.online ? `${loaded.length ? loaded.map((m) => esc(m.name)).join(', ') : 'no model loaded'}` : esc(r.detail)}</p></div>
          <span class="badge ${r.online ? 'good' : ''}">${r.online ? 'ONLINE' : 'OFFLINE'}</span></div>`;
        }).join('')
      : '<div class="empty">No AI endpoints configured.</div>';

    $('#dDisks', el).innerHTML = s.disks.slice(0, 5).map((d) => {
      const u = ratio(d.total - d.available, d.total);
      return `<div style="margin-bottom:10px"><div style="display:flex;justify-content:space-between"><b>${esc(d.mount)}</b><span class="num" style="color:var(--muted)">${bytes(d.available)} free of ${bytes(d.total)}</span></div>${barHTML(u, 85, 95)}</div>`;
    }).join('') || '<div class="empty">No volumes reported.</div>';
    if (!isNum(s.health)) $('#dHealthNote', el).textContent = '';
  },
};

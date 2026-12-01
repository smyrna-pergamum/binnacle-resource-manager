import { store, lastN } from '../lib/store.js';
import { lineChart, SERIES } from '../lib/charts.js';
import { $ } from '../lib/ui.js';
import { pct, bytes, temp, watt, esc, v, ratio, barHTML } from '../lib/fmt.js';

let el;
export function vramMap(g, procs) {
  if (!g.vram_total) return '<div class="empty">VRAM size not reported</div>';
  const named = g.processes.filter((p) => p.vram).sort((a, b) => b.vram - a.vram);
  const known = named.reduce((a, p) => a + p.vram, 0);
  const other = Math.max(0, (g.vram_used || 0) - known);
  const free = Math.max(0, g.vram_total - (g.vram_used || 0));
  const segs = named.slice(0, 4).map((p, i) => {
    const pr = procs.find((x) => x.pid === p.pid);
    return { label: `${pr?.name || 'PID ' + p.pid} (${p.pid})`, val: p.vram, color: `var(${SERIES[i]})` };
  });
  const rest = named.slice(4).reduce((a, p) => a + p.vram, 0) + other;
  if (rest > 0) segs.push({ label: 'Other / driver', val: rest, color: 'var(--faint)' });
  segs.push({ label: 'Free', val: free, color: 'var(--panel2)' });
  return `<div class="vram-map">${segs.map((s) => `<div style="width:${(s.val / g.vram_total) * 100}%;background:${s.color}" title="${esc(s.label)}: ${bytes(s.val)}"></div>`).join('')}</div>
    <div class="legend mt">${segs.map((s) => `<span><i style="background:${s.color};${s.label === 'Free' ? 'border:1px solid var(--line2)' : ''}"></i>${esc(s.label)} · ${bytes(s.val)}</span>`).join('')}</div>`;
}

export default {
  id: 'gpu',
  title: 'GPU & Accelerators',
  mount(root) {
    el = root;
    root.innerHTML = `<div class="intro"><div><h2>GPU &amp; Accelerators</h2><p>NVIDIA via NVML (Windows / Linux), AMD via amdgpu sysfs (Linux), Apple GPU via IOAccelerator (macOS). Per-process VRAM where the driver reports it.</p></div><span class="badge" id="gStatus"></span></div><div id="gList"></div>`;
  },
  update() {
    const s = store.snap;
    if (!s || !el) return;
    $('#gStatus', el).textContent = s.gpu_status;
    if (!s.gpus.length) {
      $('#gList', el).innerHTML = `<article class="panel"><div class="empty"><b>No supported GPU telemetry</b><br>${esc(s.gpu_status)}<br><br>NVIDIA: install the proprietary driver (ships NVML). AMD: Linux amdgpu driver. Intel Arc / Windows AMD: planned via vendor SDKs.</div></article>`;
      return;
    }
    const h = lastN(600);
    if (!$('#gList', el).dataset.n || +$('#gList', el).dataset.n !== s.gpus.length) {
      $('#gList', el).dataset.n = s.gpus.length;
      $('#gList', el).innerHTML = s.gpus.map((g) => `
        <div class="grid g4" id="gk${g.index}"></div>
        <div class="grid mt" style="grid-template-columns:1.3fr 1fr;margin-bottom:22px">
          <article class="panel"><div class="panel-head"><div><b>${esc(g.vendor)} · ${esc(g.name)}</b><small>Utilisation · VRAM · temperature history (GPU ${g.index})</small></div>
            <div class="legend"><span><i style="background:var(--s1)"></i>Util %</span><span><i style="background:var(--s2)"></i>VRAM %</span></div></div><div class="chart-box"><canvas id="gl${g.index}"></canvas></div></article>
          <article class="panel"><div class="panel-head"><div><b>VRAM map</b><small>Who holds GPU memory</small></div></div><div id="gm${g.index}"></div>
            <div class="table-wrap mt" style="max-height:170px"><table><thead><tr><th>PROCESS</th><th>PID</th><th>TYPE</th><th>VRAM</th></tr></thead><tbody id="gp${g.index}"></tbody></table></div></article>
        </div>`).join('');
    }
    s.gpus.forEach((g) => {
      const vr = ratio(g.vram_used, g.vram_total);
      $(`#gk${g.index}`, el).innerHTML = `
        <article class="panel kpi"><div class="label">UTILISATION</div><strong>${pct(g.util)}</strong><small>memory controller ${pct(g.mem_util)}</small>${barHTML(g.util)}</article>
        <article class="panel kpi"><div class="label">VRAM</div><strong>${bytes(g.vram_used)}</strong><small>of ${bytes(g.vram_total)} (${pct(vr)})</small>${barHTML(vr, 85, 95)}</article>
        <article class="panel kpi"><div class="label">THERMAL / POWER</div><strong>${temp(g.temp)}</strong><small>${watt(g.power_w)} of ${watt(g.power_limit_w)} · fan ${v(g.fan_pct, (x) => x + '%')}</small></article>
        <article class="panel kpi"><div class="label">CLOCKS</div><strong>${v(g.clock_core_mhz, (x) => x + ' MHz')}</strong><small>mem ${v(g.clock_mem_mhz, (x) => x + ' MHz')} · P-state ${v(g.pstate)} · enc ${v(g.encoder, (x) => x + '%')} · dec ${v(g.decoder, (x) => x + '%')}</small></article>`;
      const series = [{ name: 'Util', color: '--s1', data: g.index === 0 ? h.map((p) => p.gpu) : [g.util] }, { name: 'VRAM', color: '--s2', data: g.index === 0 ? h.map((p) => p.vram) : [vr] }];
      lineChart($(`#gl${g.index}`, el), { max: 100, fmt: (x) => `${x.toFixed(0)}%`, times: h.map((p) => p.ts), series });
      $(`#gm${g.index}`, el).innerHTML = vramMap(g, s.processes);
      $(`#gp${g.index}`, el).innerHTML = g.processes.map((p) => {
        const pr = s.processes.find((x) => x.pid === p.pid);
        return `<tr><td class="name">${esc(pr?.name || '—')} ${pr?.ai_runtime ? '<span class="badge ai">AI</span>' : ''}</td><td>${p.pid}</td><td>${esc(p.kind)}</td><td>${p.vram == null ? '<i class="na">N/A (WDDM)</i>' : bytes(p.vram)}</td></tr>`;
      }).join('') || '<tr><td colspan="4" class="empty">No GPU processes reported</td></tr>';
    });
  },
};

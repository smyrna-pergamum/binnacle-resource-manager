import { store, lastN } from '../lib/store.js';
import { lineChart } from '../lib/charts.js';
import { $ } from '../lib/ui.js';
import { rate, bytes, esc, ratio, barHTML, pct } from '../lib/fmt.js';

let el, range = 300;
export default {
  id: 'storage',
  title: 'Storage & I/O',
  mount(root) {
    el = root;
    root.innerHTML = `
    <div class="intro"><div><h2>Storage &amp; I/O</h2><p>Volumes, capacity, per-volume throughput and the processes generating disk I/O.</p></div>
      <div class="seg" id="sRange"><button data-r="60">1 min</button><button data-r="300" class="on">5 min</button><button data-r="900">15 min</button><button data-r="3600">1 h</button></div></div>
    <div class="grid g3" id="sKpi"></div>
    <article class="panel mt"><div class="panel-head"><div><b>Throughput history</b><small>Aggregate read / write</small></div><div class="legend"><span><i style="background:var(--s1)"></i>Read</span><span><i style="background:var(--s3)"></i>Write</span></div></div><div class="chart-box tall"><canvas id="sLine"></canvas></div></article>
    <article class="panel mt"><div class="panel-head"><div><b>Volumes</b><small>Capacity and live I/O per mount point</small></div></div>
      <div class="table-wrap"><table><thead><tr><th>MOUNT</th><th>DEVICE</th><th>FS</th><th>TYPE</th><th>CAPACITY</th><th>USED</th><th style="width:180px"></th><th>READ</th><th>WRITE</th></tr></thead><tbody id="sVol"></tbody></table></div>
      <div class="hint">Queue depth and per-request latency need kernel ETW / blktrace / IOKit counters — shown when the OS exposes them (planned for the kernel service API).</div></article>
    <article class="panel mt"><div class="panel-head"><div><b>Top I/O processes</b><small>Bytes read + written per second</small></div></div>
      <div class="table-wrap" style="max-height:320px"><table><thead><tr><th>PROCESS</th><th>PID</th><th>READ</th><th>WRITE</th></tr></thead><tbody id="sProc"></tbody></table></div></article>`;
    $('#sRange', root).onclick = (e) => {
      const b = e.target.closest('[data-r]');
      if (!b) return;
      range = +b.dataset.r;
      root.querySelectorAll('#sRange button').forEach((x) => x.classList.toggle('on', x === b));
      this.update();
    };
  },
  update() {
    const s = store.snap;
    if (!s || !el) return;
    const total = s.disks.reduce((a, d) => a + d.total, 0), avail = s.disks.reduce((a, d) => a + d.available, 0);
    const h = lastN(range);
    const peak = Math.max(...h.map((p) => p.disk_r + p.disk_w), 0);
    $('#sKpi', el).innerHTML = `
      <article class="panel kpi"><div class="label">READ</div><strong>${rate(s.disk_read_bps)}</strong><small>aggregate across volumes</small></article>
      <article class="panel kpi"><div class="label">WRITE</div><strong>${rate(s.disk_write_bps)}</strong><small>peak in window ${rate(peak)}</small></article>
      <article class="panel kpi"><div class="label">CAPACITY</div><strong>${bytes(total - avail)}</strong><small>used of ${bytes(total)} (${pct(ratio(total - avail, total))})${s.pressure?.io_some != null ? ` · I/O PSI ${s.pressure.io_some.toFixed(1)}%` : ''}</small></article>`;
    lineChart($('#sLine', el), { fmt: (x) => rate(x), times: h.map((p) => p.ts), series: [{ name: 'Read', color: '--s1', data: h.map((p) => p.disk_r) }, { name: 'Write', color: '--s3', data: h.map((p) => p.disk_w) }] });
    $('#sVol', el).innerHTML = s.disks.map((d) => {
      const u = ratio(d.total - d.available, d.total);
      return `<tr><td><b>${esc(d.mount)}</b></td><td class="name">${esc(d.name)}</td><td>${esc(d.fs)}</td><td>${esc(d.kind)}${d.removable ? ' · removable' : ''}${d.read_only ? ' · RO' : ''}</td><td>${bytes(d.total)}</td><td>${pct(u)}</td><td>${barHTML(u, 85, 95)}</td><td>${rate(d.read_bps)}</td><td>${rate(d.write_bps)}</td></tr>`;
    }).join('') || '<tr><td colspan="9" class="empty">No volumes reported</td></tr>';
    const top = [...s.processes].filter((p) => p.read_bps + p.write_bps > 0).sort((a, b) => b.read_bps + b.write_bps - (a.read_bps + a.write_bps)).slice(0, 15);
    $('#sProc', el).innerHTML = top.map((p) => `<tr><td class="name">${esc(p.name)}</td><td>${p.pid}</td><td>${rate(p.read_bps)}</td><td>${rate(p.write_bps)}</td></tr>`).join('') || '<tr><td colspan="4" class="empty">No process I/O in the last sample</td></tr>';
  },
};

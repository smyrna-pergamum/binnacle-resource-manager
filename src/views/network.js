import { store, lastN } from '../lib/store.js';
import { lineChart } from '../lib/charts.js';
import { $, toast } from '../lib/ui.js';
import { call } from '../lib/api.js';
import { rate, bits, bytes, esc } from '../lib/fmt.js';

let el, conns = [], filter = '';
async function loadConns() {
  try { conns = await call('get_connections'); renderConns(); } catch (e) { toast(`Connections: ${e}`, 'err'); }
}
function renderConns() {
  const t = $('#nConn', el);
  if (!t) return;
  const q = filter.toLowerCase();
  const rows = conns.filter((c) => !q || `${c.proto} ${c.local} ${c.remote} ${c.state} ${c.process} ${c.pid}`.toLowerCase().includes(q));
  const listen = conns.filter((c) => /listen/i.test(c.state)).length;
  $('#nConnSum', el).textContent = `${conns.length} sockets · ${listen} listening · ${conns.filter((c) => /estab/i.test(c.state)).length} established`;
  t.innerHTML = rows.slice(0, 800).map((c) => `<tr><td>${esc(c.proto)}</td><td class="mono">${esc(c.local)}</td><td class="mono">${esc(c.remote)}</td><td>${/listen/i.test(c.state) ? '<span class="badge info">LISTEN</span>' : esc(c.state)}</td><td>${c.pid ?? '<i class="na">—</i>'}</td><td class="name">${esc(c.process || '')}</td></tr>`).join('') || '<tr><td colspan="6" class="empty">No sockets</td></tr>';
}

export default {
  id: 'network',
  title: 'Network Intelligence',
  mount(root) {
    el = root;
    root.innerHTML = `
    <div class="intro"><div><h2>Network Intelligence</h2><p>Interface throughput, addresses, errors and the socket table with owning processes.</p></div></div>
    <div class="grid g3" id="nKpi"></div>
    <article class="panel mt"><div class="panel-head"><div><b>Throughput history</b><small>Last 10 minutes · loopback excluded</small></div><div class="legend"><span><i style="background:var(--s1)"></i>Download</span><span><i style="background:var(--s2)"></i>Upload</span></div></div><div class="chart-box tall"><canvas id="nLine"></canvas></div></article>
    <article class="panel mt"><div class="panel-head"><div><b>Interfaces</b></div></div>
      <div class="table-wrap"><table><thead><tr><th>INTERFACE</th><th>ADDRESSES</th><th>MAC</th><th>MTU</th><th>↓ NOW</th><th>↑ NOW</th><th>TOTAL ↓</th><th>TOTAL ↑</th><th>ERRORS</th></tr></thead><tbody id="nIf"></tbody></table></div></article>
    <article class="panel mt"><div class="panel-head"><div><b>Connections</b><small id="nConnSum">—</small></div><div class="toolbar" style="margin:0"><input id="nFilter" class="search" placeholder="Filter by port, address, process…"><button class="btn small" id="nRefresh">Refresh</button></div></div>
      <div class="table-wrap"><table><thead><tr><th>PROTO</th><th>LOCAL</th><th>REMOTE</th><th>STATE</th><th>PID</th><th>PROCESS</th></tr></thead><tbody id="nConn"><tr><td colspan="6" class="empty">Loading…</td></tr></tbody></table></div></article>`;
    $('#nRefresh', root).onclick = loadConns;
    $('#nFilter', root).oninput = (e) => { filter = e.target.value; renderConns(); };
    loadConns();
  },
  update() {
    const s = store.snap;
    if (!s || !el) return;
    const h = lastN(600);
    const tot = s.networks.reduce((a, n) => [a[0] + n.total_rx, a[1] + n.total_tx], [0, 0]);
    $('#nKpi', el).innerHTML = `
      <article class="panel kpi"><div class="label">DOWNLOAD</div><strong>${rate(s.net_rx_bps)}</strong><small>${bits(s.net_rx_bps)}</small></article>
      <article class="panel kpi"><div class="label">UPLOAD</div><strong>${rate(s.net_tx_bps)}</strong><small>${bits(s.net_tx_bps)}</small></article>
      <article class="panel kpi"><div class="label">SINCE BOOT</div><strong>${bytes(tot[0] + tot[1])}</strong><small>↓ ${bytes(tot[0])} · ↑ ${bytes(tot[1])}</small></article>`;
    lineChart($('#nLine', el), { fmt: (x) => rate(x), times: h.map((p) => p.ts), series: [{ name: 'Download', color: '--s1', data: h.map((p) => p.net_rx) }, { name: 'Upload', color: '--s2', data: h.map((p) => p.net_tx) }] });
    $('#nIf', el).innerHTML = [...s.networks].sort((a, b) => b.total_rx - a.total_rx).map((n) => `<tr><td><b>${esc(n.name)}</b></td><td class="mono name" title="${esc(n.ips.join(', '))}">${esc(n.ips.join(', ') || '—')}</td><td class="mono">${esc(n.mac)}</td><td>${n.mtu || '—'}</td><td>${rate(n.rx_bps)}</td><td>${rate(n.tx_bps)}</td><td>${bytes(n.total_rx)}</td><td>${bytes(n.total_tx)}</td><td>${n.errors_rx + n.errors_tx}</td></tr>`).join('');
  },
};

import { store } from '../lib/store.js';
import { call } from '../lib/api.js';
import { $, toast, confirmBox, privileged } from '../lib/ui.js';
import { SERIES } from '../lib/charts.js';
import { pct, bytes, esc, v } from '../lib/fmt.js';
import { affinityDialog, detailDialog } from './processes.js';

let el;
const GROUPS = [
  ['AI runtimes', (p) => !!p.ai_runtime],
  ['Browsers', (p) => /chrome|msedge|firefox|brave|safari|opera|vivaldi/i.test(p.name)],
  ['Dev & build', (p) => /code|cargo|rustc|node|python|java|gcc|clang|msbuild|cl\.exe|link\.exe|go$|docker|wsl/i.test(p.name)],
  ['System', (p) => (p.user && /system|root|_|local service|network service/i.test(p.user)) || p.pid < 500],
];
function group(p) { for (const [n, f] of GROUPS) if (f(p)) return n; return 'Applications'; }

async function applyPlan(plan) {
  if (!plan.length) { toast('Nothing to change'); return; }
  const ok = await confirmBox('Apply allocation plan', `<ul style="margin:0;padding-left:18px">${plan.map((x) => `<li>${esc(x.label)}</li>`).join('')}</ul>`, `Apply ${plan.length} changes`);
  if (!ok) return;
  let done = 0;
  for (const x of plan) { if (await privileged(x.label, x.run)) done++; }
  toast(`${done}/${plan.length} allocation changes applied`);
}

function focusPlan() {
  const s = store.snap;
  const ai = s.processes.filter((p) => p.ai_runtime && p.cpu > 0.5);
  const hogs = s.processes.filter((p) => !p.ai_runtime && p.cpu > 8 && group(p) !== 'System');
  return [
    ...ai.map((p) => ({ pid: p.pid, name: p.name, label: `${p.name} (${p.pid}) → above normal`, run: (el2) => call('set_priority', { pid: p.pid, level: 'above_normal', elevated: el2 }) })),
    ...hogs.map((p) => ({ pid: p.pid, name: p.name, label: `${p.name} (${p.pid}) → below normal`, run: (el2) => call('set_priority', { pid: p.pid, level: 'below_normal', elevated: el2 }) })),
  ];
}

function balancePlan() {
  const s = store.snap;
  const n = s.cpu.per_core.length;
  if (n < 4 || store.host?.platform === 'macos') return [];
  const half = Math.floor(n / 2);
  const fg = [...Array(half).keys()], bg = [...Array(n - half).keys()].map((i) => i + half);
  const build = s.processes.filter((p) => group(p) === 'Dev & build' && p.cpu > 5);
  const ai = s.processes.filter((p) => p.ai_runtime && p.cpu > 1);
  return [
    ...build.map((p) => ({ label: `${p.name} (${p.pid}) → CPUs ${bg[0]}–${bg.at(-1)}`, run: () => call('set_affinity', { pid: p.pid, cores: bg }) })),
    ...ai.map((p) => ({ label: `${p.name} (${p.pid}) → CPUs ${fg[0]}–${fg.at(-1)}`, run: () => call('set_affinity', { pid: p.pid, cores: fg }) })),
  ];
}

export default {
  id: 'allocation',
  title: 'Resource Allocation',
  mount(root) {
    el = root;
    root.innerHTML = `
    <div class="intro"><div><h2>Resource Allocation</h2><p>Smart grouping, priority and affinity control, and one-click workload plans. Every plan is previewed before anything changes.</p></div></div>
    <div class="grid g2">
      <article class="panel"><div class="panel-head"><div><b>CPU share by workload group</b><small>Normalised to total capacity</small></div></div><div id="aShare"></div></article>
      <article class="panel"><div class="panel-head"><div><b>Workload plans</b><small>Workload Balancer &amp; Smart Allocation</small></div></div>
        <div class="finding"><div class="ico info">AI</div><div><b>AI focus</b><p>Raise priority of active AI runtimes, lower background CPU hogs (non-system).</p></div><button class="btn small" id="aFocus">Preview…</button></div>
        <div class="finding"><div class="ico info">⇆</div><div><b>Split cores</b><p>Pin build tools to the upper half of CPUs and AI runtimes to the lower half so they stop competing for caches.</p></div><button class="btn small" id="aBalance">Preview…</button></div>
        <div class="finding"><div class="ico info">↺</div><div><b>Reset priorities</b><p>Return every process changed in this session to normal priority.</p></div><button class="btn small" id="aReset">Preview…</button></div>
      </article>
    </div>
    <article class="panel mt"><div class="panel-head"><div><b>Allocation table</b><small>Top 30 consumers by CPU + memory pressure</small></div></div>
      <div class="table-wrap"><table><thead><tr><th>PROCESS</th><th>PID</th><th>GROUP</th><th>CPU</th><th>MEMORY</th><th>GPU MEM</th><th>THREADS</th><th>PRIORITY</th><th></th></tr></thead><tbody id="aTable"></tbody></table></div>
      <div class="hint">Priority mapping — Windows: priority classes · Linux/macOS: nice values (idle 19 · below 10 · normal 0 · above −5 · high −10). Raising priority needs administrator rights. Real-time priority is intentionally not offered.</div></article>`;
    const changed = new Map();
    root.addEventListener('change', async (e) => {
      const sel = e.target.closest('select[data-prio]');
      if (!sel || !sel.value) return;
      const pid = +sel.dataset.prio, p = store.snap.processes.find((x) => x.pid === pid);
      const ok = await privileged(`priority ${p?.name}`, (elev) => call('set_priority', { pid, level: sel.value, elevated: elev }).then(() => `${p?.name}: priority → ${sel.value.replace('_', ' ')}`));
      if (ok) changed.set(pid, p?.name);
      sel.value = '';
    });
    root.addEventListener('click', (e) => {
      const a = e.target.closest('[data-aff]'), d = e.target.closest('[data-det]');
      const find = (id) => store.snap.processes.find((x) => x.pid === +id);
      if (a) affinityDialog(find(a.dataset.aff));
      if (d) detailDialog(find(d.dataset.det));
    });
    $('#aFocus', root).onclick = () => { const pl = focusPlan(); pl.forEach((x) => changed.set(x.pid, x.name)); applyPlan(pl); };
    $('#aBalance', root).onclick = () => applyPlan(balancePlan());
    $('#aReset', root).onclick = () => applyPlan([...changed.entries()].map(([pid, name]) => ({ label: `${name} (${pid}) → normal`, run: (elev) => call('set_priority', { pid, level: 'normal', elevated: elev }) })));
  },
  update() {
    const s = store.snap;
    if (!s || !el) return;
    const agg = {};
    s.processes.forEach((p) => { const g = group(p); (agg[g] ||= { cpu: 0, mem: 0, vram: 0, n: 0 }); agg[g].cpu += p.cpu; agg[g].mem += p.mem; agg[g].vram += p.gpu_mem || 0; agg[g].n++; });
    const names = ['AI runtimes', 'Applications', 'Browsers', 'Dev & build', 'System'];
    const colors = [...SERIES.map((c) => `var(${c})`), 'var(--faint)'];
    const busy = names.reduce((a, n) => a + (agg[n]?.cpu || 0), 0);
    $('#aShare', el).innerHTML = `<div class="vram-map" style="height:30px">${names.map((n, i) => `<div style="width:${agg[n]?.cpu || 0}%;background:${colors[i]}" title="${n}: ${pct(agg[n]?.cpu || 0)}"></div>`).join('')}<div style="flex:1;background:var(--panel2)" title="Idle"></div></div>
      <div class="table-wrap mt"><table><thead><tr><th>GROUP</th><th>PROCS</th><th>CPU</th><th>MEMORY</th><th>VRAM</th></tr></thead><tbody>
      ${names.map((n, i) => `<tr><td><i style="display:inline-block;width:10px;height:10px;border-radius:3px;background:${colors[i]};margin-right:8px"></i>${n}</td><td>${agg[n]?.n || 0}</td><td>${pct(agg[n]?.cpu || 0)}</td><td>${bytes(agg[n]?.mem || 0)}</td><td>${agg[n]?.vram ? bytes(agg[n].vram) : '—'}</td></tr>`).join('')}
      <tr><td style="color:var(--muted)">Idle</td><td></td><td>${pct(Math.max(0, 100 - busy))}</td><td></td><td></td></tr></tbody></table></div>`;
    if (document.activeElement?.closest?.('#aTable')) return; // don't re-render under an open dropdown
    const memTot = s.memory.total || 1;
    const top = [...s.processes].sort((a, b) => b.cpu + (b.mem / memTot) * 100 - (a.cpu + (a.mem / memTot) * 100)).slice(0, 30);
    $('#aTable', el).innerHTML = top.map((p) => `<tr><td class="name">${esc(p.name)}</td><td>${p.pid}</td><td>${group(p)}</td><td>${pct(p.cpu)}</td><td>${bytes(p.mem)}</td><td>${p.gpu_mem ? bytes(p.gpu_mem) : '—'}</td><td>${v(p.threads)}</td>
      <td><select data-prio="${p.pid}"><option value="">Set…</option><option value="idle">Idle</option><option value="below_normal">Below normal</option><option value="normal">Normal</option><option value="above_normal">Above normal</option><option value="high">High</option></select></td>
      <td><button class="btn small" data-aff="${p.pid}">Affinity</button> <button class="btn small" data-det="${p.pid}">Details</button></td></tr>`).join('');
  },
};

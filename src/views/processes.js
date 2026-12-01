import { store } from '../lib/store.js';
import { call } from '../lib/api.js';
import { $, toast, modal, confirmBox, ctxMenu, privileged } from '../lib/ui.js';
import { spark } from '../lib/charts.js';
import { pct, bytes, rate, esc, v, dur, dateTime, num } from '../lib/fmt.js';

let el;
const st = { mode: 'tree', key: 'cpu', dir: -1, q: '', filter: 'all', collapsed: new Set(), sel: null, paused: false };
const PRIOS = [['idle', 'Idle'], ['below_normal', 'Below normal'], ['normal', 'Normal'], ['above_normal', 'Above normal'], ['high', 'High']];

const keyFn = {
  name: (p) => p.name.toLowerCase(), pid: (p) => p.pid, cpu: (p) => p.cpu, mem: (p) => p.mem, threads: (p) => p.threads ?? -1,
  io: (p) => p.read_bps + p.write_bps, gpu: (p) => p.gpu_mem ?? -1, user: (p) => p.user || '',
};
// dir -1 = descending, 1 = ascending
const sorter = (a, b) => { const x = keyFn[st.key](a), y = keyFn[st.key](b); return (x < y ? -1 : x > y ? 1 : 0) * st.dir; };

function rows() {
  const s = store.snap;
  let list = s.processes;
  if (st.filter === 'ai') list = list.filter((p) => p.ai_runtime);
  if (st.filter === 'gpu') list = list.filter((p) => p.gpu_mem);
  const q = st.q.toLowerCase();
  if (st.mode === 'flat' || q || st.filter !== 'all') {
    return list.filter((p) => !q || p.name.toLowerCase().includes(q) || String(p.pid).includes(q) || (p.exe || '').toLowerCase().includes(q))
      .sort(sorter).map((p) => ({ p, depth: 0, kids: 0 }));
  }
  const pids = new Set(list.map((p) => p.pid));
  const kids = new Map();
  list.forEach((p) => {
    const parent = p.ppid != null && pids.has(p.ppid) && p.ppid !== p.pid ? p.ppid : 0;
    if (!kids.has(parent)) kids.set(parent, []);
    kids.get(parent).push(p);
  });
  // In tree mode siblings are ordered by their whole subtree (so busy trees surface first).
  const agg = new Map();
  const total = (p, guard = new Set()) => {
    if (agg.has(p.pid)) return agg.get(p.pid);
    guard.add(p.pid);
    const t = { cpu: p.cpu, mem: p.mem };
    (kids.get(p.pid) || []).forEach((c) => { if (!guard.has(c.pid)) { const ct = total(c, guard); t.cpu += ct.cpu; t.mem += ct.mem; } });
    agg.set(p.pid, t);
    return t;
  };
  const treeSort = (a, b) => {
    if (st.key !== 'cpu' && st.key !== 'mem') return sorter(a, b);
    const x = total(a)[st.key], y = total(b)[st.key];
    return (x < y ? -1 : x > y ? 1 : 0) * st.dir;
  };
  const out = [];
  const seen = new Set();
  const walk = (parent, depth) => {
    (kids.get(parent) || []).sort(treeSort).forEach((p) => {
      if (seen.has(p.pid)) return;
      seen.add(p.pid);
      const n = (kids.get(p.pid) || []).length;
      out.push({ p, depth, kids: n });
      if (n && !st.collapsed.has(p.pid)) walk(p.pid, depth + 1);
    });
  };
  walk(0, 0);
  return out;
}

function subtreeTotals(pid) {
  const s = store.snap, acc = { cpu: 0, mem: 0 };
  const stack = [pid];
  const byParent = new Map();
  s.processes.forEach((p) => { if (p.ppid != null) { if (!byParent.has(p.ppid)) byParent.set(p.ppid, []); byParent.get(p.ppid).push(p); } });
  const self = s.processes.find((p) => p.pid === pid);
  if (self) { acc.cpu += self.cpu; acc.mem += self.mem; }
  const guard = new Set([pid]);
  while (stack.length) {
    const cur = stack.pop();
    (byParent.get(cur) || []).forEach((c) => { if (guard.has(c.pid)) return; guard.add(c.pid); acc.cpu += c.cpu; acc.mem += c.mem; stack.push(c.pid); });
  }
  return acc;
}

function render() {
  const s = store.snap;
  if (!s || !el || st.paused) return;
  const list = rows();
  $('#pCount', el).textContent = `${s.process_count} processes · ${s.thread_count ?? 'N/A'} threads · showing ${list.length}`;
  $('#pBody', el).innerHTML = list.map(({ p, depth, kids }) => {
    const collapsed = st.collapsed.has(p.pid);
    const tot = kids && collapsed ? subtreeTotals(p.pid) : null;
    return `<tr data-pid="${p.pid}" class="${st.sel === p.pid ? 'sel' : ''}">
      <td class="name" style="padding-left:${10 + depth * 16}px">${kids ? `<span class="tree-toggle" data-tog="${p.pid}">${collapsed ? '▸' : '▾'}</span>` : '<span class="tree-toggle"></span>'}${esc(p.name)} ${p.ai_runtime ? `<span class="badge ai">${esc(p.ai_runtime)}</span>` : ''}${p.status && !/run|sleep|idle|unknown/i.test(p.status) ? ` <span class="badge warn">${esc(p.status)}</span>` : ''}${tot ? ` <small style="color:var(--muted)">(+${kids})</small>` : ''}</td>
      <td>${p.pid}</td><td>${pct(tot ? tot.cpu : p.cpu)}</td><td>${bytes(tot ? tot.mem : p.mem)}</td><td>${v(p.threads)}</td><td>${p.read_bps + p.write_bps > 0 ? rate(p.read_bps + p.write_bps) : '—'}</td>
      <td>${p.gpu_mem != null ? bytes(p.gpu_mem) : '—'}</td><td class="name" style="max-width:120px">${esc(p.user || '')}</td></tr>`;
  }).join('') || '<tr><td colspan="8" class="empty">No matching processes</td></tr>';
  el.querySelectorAll('th[data-k]').forEach((th) => { th.textContent = th.dataset.l + (st.key === th.dataset.k ? (st.dir === -1 ? ' ↓' : ' ↑') : ''); });
}

const doAction = (pid, name, action) =>
  privileged(`${action} ${name}`, (elevated) => call('process_action', { pid, action, elevated }));

async function confirmAction(p, action) {
  const text = { terminate: 'Ask the process to exit gracefully (SIGTERM / taskkill).', kill: 'Force-kill immediately. Unsaved data is lost.', suspend: 'Freeze all threads of the process until resumed.' }[action];
  if (action !== 'resume' && !(await confirmBox(`${action[0].toUpperCase() + action.slice(1)} ${p.name}?`, `PID ${p.pid}. ${text}`, action, action !== 'suspend'))) return;
  doAction(p.pid, p.name, action);
}

async function setPrio(p, level) {
  privileged(`priority ${p.name}`, (elevated) => call('set_priority', { pid: p.pid, level, elevated }).then(() => `${p.name}: priority → ${level.replace('_', ' ')}`));
}

export async function affinityDialog(p) {
  let d = null;
  try { d = await call('get_process_detail', { pid: p.pid }); } catch { /* ignore */ }
  const n = store.snap.cpu.per_core.length;
  const cur = new Set(d?.affinity ?? [...Array(n).keys()]);
  const m = modal(`<h3>CPU affinity · ${esc(p.name)} (${p.pid})</h3><p style="color:var(--muted)">Restrict the logical processors this process may run on. ${store.host?.platform === 'macos' ? '<b>macOS does not support hard affinity.</b>' : ''}</p>
    <div class="pill-cores">${[...Array(n).keys()].map((i) => `<label><input type="checkbox" value="${i}" ${cur.has(i) ? 'checked' : ''}><span>CPU ${i}</span></label>`).join('')}</div>
    <div class="toolbar mt"><button class="btn small" id="afAll">All</button><button class="btn small" id="afHalf">First half</button><button class="btn small" id="afEven">Even (no SMT siblings)</button><span style="flex:1"></span><button class="btn primary" id="afOk">Apply</button></div>`);
  const boxes = () => [...m.el.querySelectorAll('input[type=checkbox]')];
  $('#afAll', m.el).onclick = () => boxes().forEach((b) => (b.checked = true));
  $('#afHalf', m.el).onclick = () => boxes().forEach((b, i) => (b.checked = i < n / 2));
  $('#afEven', m.el).onclick = () => boxes().forEach((b, i) => (b.checked = i % 2 === 0));
  $('#afOk', m.el).onclick = async () => {
    const cores = boxes().filter((b) => b.checked).map((b) => +b.value);
    try { await call('set_affinity', { pid: p.pid, cores }); toast(`${p.name}: affinity → ${cores.length} CPUs`); m.close(); } catch (e) { toast(String(e), 'err'); }
  };
}

export async function detailDialog(p, tab = 'overview') {
  const m = modal(`<h3>${esc(p.name)} <small style="color:var(--muted)">PID ${p.pid}</small></h3>
    <div class="seg mt" id="dTabs"><button data-t="overview">Overview</button><button data-t="threads">Threads</button><button data-t="dna">Process DNA</button></div><div id="dBody" class="mt">Loading…</div>`, { wide: true });
  const show = async (t) => {
    m.el.querySelectorAll('#dTabs button').forEach((b) => b.classList.toggle('on', b.dataset.t === t));
    const body = $('#dBody', m.el);
    body.innerHTML = 'Loading…';
    try {
      if (t === 'overview') {
        const d = await call('get_process_detail', { pid: p.pid });
        body.innerHTML = `<div class="grid g2"><div class="kv">
          <span>Executable</span><b class="mono" title="${esc(d.exe)}">${v(d.exe)}</b><span>Working dir</span><b class="mono">${v(d.cwd)}</b>
          <span>User</span><b>${v(d.user)}</b><span>Parent PID</span><b>${v(d.ppid)}</b><span>Status</span><b>${esc(d.status)}</b>
          <span>Started</span><b>${d.start_time ? dateTime(d.start_time * 1000) : 'N/A'}</b><span>Running for</span><b>${dur(d.run_time)}</b></div>
          <div class="kv"><span>CPU time</span><b>${dur(d.cpu_time_ms / 1000)}</b><span>Resident</span><b>${bytes(d.mem)}</b><span>Virtual</span><b>${bytes(d.virt)}</b>
          <span>Total read</span><b>${bytes(d.total_read)}</b><span>Total written</span><b>${bytes(d.total_written)}</b><span>Open files</span><b>${v(d.open_files)}</b>
          <span>Threads</span><b>${v(d.threads)}</b><span>Priority</span><b>${v(d.priority)}</b><span>Affinity</span><b>${d.affinity ? `${d.affinity.length} CPUs` : '<i class="na">N/A</i>'}</b></div></div>
          <div class="mt"><span style="color:var(--muted)">Command line</span><pre class="mono" style="white-space:pre-wrap;background:var(--panel2);padding:10px;border-radius:8px;border:1px solid var(--line);max-height:140px;overflow:auto">${esc(d.cmd.join(' ') || '—')}</pre></div>`;
      } else if (t === 'threads') {
        const th = await call('get_threads', { pid: p.pid });
        body.innerHTML = `<p style="color:var(--muted)">${th.length} threads · sorted by CPU time</p><div class="table-wrap" style="max-height:420px"><table><thead><tr><th>TID</th><th>NAME</th><th>STATE</th><th>PRIORITY</th><th>CPU TIME</th><th>LAST CPU</th></tr></thead><tbody>
          ${th.map((x) => `<tr><td>${x.tid}</td><td>${v(x.name)}</td><td>${v(x.state)}</td><td>${v(x.priority)}</td><td>${x.cpu_time_ms != null ? dur(x.cpu_time_ms / 1000) : 'N/A'}</td><td>${v(x.last_cpu, (c) => 'CPU ' + c)}</td></tr>`).join('')}</tbody></table></div>`;
      } else {
        const d = await call('get_dna', { pid: p.pid });
        if (!d) { body.innerHTML = '<div class="empty">Not enough history yet — Process DNA builds from 5-second samples.</div>'; return; }
        body.innerHTML = `<div style="display:flex;gap:6px;flex-wrap:wrap;margin-bottom:12px">${d.traits.map((t) => `<span class="badge ai">${esc(t)}</span>`).join('')}</div>
          <div class="grid g2"><div class="kv"><span>Observed</span><b>${num(d.minutes, 1)} min · ${d.samples} samples</b><span>CPU avg / peak</span><b>${pct(d.cpu_avg)} / ${pct(d.cpu_peak)}</b>
          <span>Burstiness (σ/μ)</span><b>${num(d.cpu_burstiness, 2)}</b><span>Memory avg / peak</span><b>${num(d.mem_avg_mb)} / ${num(d.mem_peak_mb)} MB</b>
          <span>Memory trend</span><b>${d.mem_slope_mb_min >= 0 ? '+' : ''}${num(d.mem_slope_mb_min, 2)} MB/min</b><span>Avg I/O</span><b>${rate(d.io_avg_bps)}</b>
          <span>Threads</span><b>${v(d.threads)}</b><span>GPU memory</span><b>${v(d.gpu_mem, bytes)}</b></div>
          <div><small style="color:var(--muted)">CPU %</small><canvas id="dnaCpu" style="width:100%;height:60px"></canvas><small style="color:var(--muted)">Resident memory MB</small><canvas id="dnaMem" style="width:100%;height:60px"></canvas></div></div>`;
        spark($('#dnaCpu', m.el), d.cpu_series, '--s1');
        spark($('#dnaMem', m.el), d.mem_series, '--s2');
      }
    } catch (e) { body.innerHTML = `<div class="empty">${esc(String(e))}</div>`; }
  };
  $('#dTabs', m.el).onclick = (e) => { const b = e.target.closest('[data-t]'); if (b) show(b.dataset.t); };
  show(tab);
}

function menu(p, x, y) {
  ctxMenu(x, y, [
    { label: 'Details…', run: () => detailDialog(p) },
    { label: 'Threads…', run: () => detailDialog(p, 'threads') },
    { label: 'Process DNA…', run: () => detailDialog(p, 'dna') },
    '-',
    ...PRIOS.map(([k, l]) => ({ label: `Priority: ${l}`, run: () => setPrio(p, k) })),
    { label: 'Set CPU affinity…', run: () => affinityDialog(p) },
    '-',
    { label: 'Suspend', run: () => confirmAction(p, 'suspend') },
    { label: 'Resume', run: () => confirmAction(p, 'resume') },
    { label: 'End task (graceful)', danger: true, run: () => confirmAction(p, 'terminate') },
    { label: 'Kill (force)', danger: true, run: () => confirmAction(p, 'kill') },
    '-',
    { label: 'Copy executable path', disabled: !p.exe, run: () => navigator.clipboard?.writeText(p.exe || '') },
  ]);
}

export default {
  id: 'processes',
  title: 'Process Explorer',
  mount(root) {
    el = root;
    root.innerHTML = `
    <div class="intro"><div><h2>Process Explorer</h2><p>Process tree, threads, priority, affinity and lifecycle control. Right-click a process for actions; double-click for details.</p></div></div>
    <article class="panel">
      <div class="toolbar">
        <input id="pSearch" class="search" placeholder="Filter by name, PID or path…" value="${esc(st.q)}">
        <div class="seg" id="pMode"><button data-m="tree">Tree</button><button data-m="flat">Flat</button></div>
        <div class="seg" id="pFilter"><button data-f="all">All</button><button data-f="ai">AI runtimes</button><button data-f="gpu">GPU users</button></div>
        <button class="btn small" id="pExpand">Expand all</button><button class="btn small" id="pCollapse">Collapse all</button>
        <button class="btn small" id="pPause">Pause</button><span style="flex:1"></span><small id="pCount" style="color:var(--muted)"></small>
      </div>
      <div class="table-wrap" style="max-height:calc(100vh - 260px)"><table><thead><tr>
        <th data-k="name" data-l="NAME">NAME</th><th data-k="pid" data-l="PID">PID</th><th data-k="cpu" data-l="CPU">CPU</th><th data-k="mem" data-l="MEMORY">MEMORY</th>
        <th data-k="threads" data-l="THREADS">THREADS</th><th data-k="io" data-l="DISK">DISK</th><th data-k="gpu" data-l="GPU MEM">GPU MEM</th><th data-k="user" data-l="USER">USER</th>
      </tr></thead><tbody id="pBody"></tbody></table></div>
    </article>`;
    const seg = (id, attr, val) => root.querySelectorAll(`#${id} button`).forEach((b) => b.classList.toggle('on', b.dataset[attr] === val));
    seg('pMode', 'm', st.mode); seg('pFilter', 'f', st.filter);
    $('#pSearch', root).oninput = (e) => { st.q = e.target.value; render(); };
    $('#pMode', root).onclick = (e) => { const b = e.target.closest('[data-m]'); if (b) { st.mode = b.dataset.m; seg('pMode', 'm', st.mode); render(); } };
    $('#pFilter', root).onclick = (e) => { const b = e.target.closest('[data-f]'); if (b) { st.filter = b.dataset.f; seg('pFilter', 'f', st.filter); render(); } };
    $('#pExpand', root).onclick = () => { st.collapsed.clear(); render(); };
    $('#pCollapse', root).onclick = () => { store.snap?.processes.forEach((p) => st.collapsed.add(p.pid)); render(); };
    $('#pPause', root).onclick = (e) => { st.paused = !st.paused; e.target.textContent = st.paused ? 'Resume' : 'Pause'; e.target.classList.toggle('primary', st.paused); if (!st.paused) render(); };
    root.querySelectorAll('th[data-k]').forEach((th) => (th.onclick = () => { st.dir = st.key === th.dataset.k ? -st.dir : -1; st.key = th.dataset.k; const pz = st.paused; st.paused = false; render(); st.paused = pz; }));
    const body = $('#pBody', root);
    const find = (e) => { const tr = e.target.closest('tr[data-pid]'); return tr ? store.snap.processes.find((p) => p.pid === +tr.dataset.pid) : null; };
    body.onclick = (e) => {
      const tog = e.target.closest('[data-tog]');
      if (tog) { const id = +tog.dataset.tog; st.collapsed.has(id) ? st.collapsed.delete(id) : st.collapsed.add(id); render(); return; }
      const p = find(e); if (p) { st.sel = p.pid; body.querySelectorAll('tr').forEach((r) => r.classList.toggle('sel', +r.dataset.pid === p.pid)); }
    };
    body.ondblclick = (e) => { const p = find(e); if (p) detailDialog(p); };
    body.oncontextmenu = (e) => { const p = find(e); if (p) { e.preventDefault(); st.sel = p.pid; menu(p, e.clientX, e.clientY); } };
  },
  update: render,
};

import { call } from '../lib/api.js';
import { store } from '../lib/store.js';
import { $, toast, confirmBox } from '../lib/ui.js';
import { esc, pct, mins, num } from '../lib/fmt.js';

let el, timer, stressTimer;
const ICO = { critical: '!', warning: '▲', info: 'i' };

export function findingHTML(f, action = '') {
  return `<div class="finding"><div class="ico ${f.severity}">${ICO[f.severity] || 'i'}</div><div><b>${esc(f.title)}</b><p>${esc(f.detail)}</p>${f.suggestion ? `<div class="sug">→ ${esc(f.suggestion)}</div>` : ''}</div>
    <div style="text-align:right"><span class="badge ${f.severity === 'critical' ? 'crit' : f.severity === 'warning' ? 'warn' : 'info'}">${esc(f.category)}</span>${f.pid ? `<div style="margin-top:6px;color:var(--muted);font-size:11px">PID ${f.pid}</div>` : ''}${action}</div></div>`;
}

async function loadInsights() {
  try {
    const ins = await call('get_insights');
    if (!el || !$('#dgFind', el)) return;
    const crit = ins.bottlenecks.filter((f) => f.severity !== 'info').length;
    const badge = document.getElementById('diagBadge');
    if (badge) { badge.style.display = crit ? '' : 'none'; badge.className = 'badge warn'; badge.textContent = crit; }
    $('#dgFind', el).innerHTML = ins.bottlenecks.length ? ins.bottlenecks.map((f) => findingHTML(f)).join('') : '<div class="empty">✓ No bottlenecks detected in the last 30 seconds.</div>';
    $('#dgPred', el).innerHTML = ins.predictions.length ? ins.predictions.map((p) => `
      <div class="finding" style="grid-template-columns:1fr auto"><div><b>${esc(p.label)}</b><p>${esc(p.note)}</p><small style="color:var(--faint)">now ${pct(p.current_pct)} · trend ${p.slope_pct_per_hour >= 0 ? '+' : ''}${num(p.slope_pct_per_hour, 2)} %/h · R² ${num(p.confidence, 2)}</small></div>
      <div style="text-align:right"><b class="num" style="font-size:18px">${p.eta_minutes != null ? mins(p.eta_minutes) : '∞'}</b><div style="color:var(--muted);font-size:11px">to exhaustion</div></div></div>`).join('')
      : '<div class="empty">Collecting history — predictions need ≥ 2 min of samples (≥ 3 min for volumes).</div>';
  } catch (e) { toast(String(e), 'err'); }
}

async function loadOptimizer() {
  try {
    const recs = await call('optimizer_scan');
    $('#dgOpt', el).innerHTML = recs.length ? recs.map((r, i) => `<div class="finding"><div class="ico ${r.risk === 'high' ? 'critical' : 'info'}">${r.risk === 'high' ? '!' : '✓'}</div>
      <div><b>${esc(r.title)}</b><p>${esc(r.detail)}</p><div class="sug">Impact: ${esc(r.impact)}</div></div>
      <div style="text-align:right"><span class="badge ${r.risk === 'high' ? 'crit' : r.risk === 'medium' ? 'warn' : 'good'}">${r.risk.toUpperCase()} RISK</span><div style="margin-top:8px"><button class="btn small ${r.risk === 'high' ? 'danger' : 'primary'}" data-rec="${i}">Apply</button></div></div></div>`).join('')
      : '<div class="empty">✓ Nothing to optimise right now.</div>';
    $('#dgOpt', el).onclick = async (e) => {
      const b = e.target.closest('[data-rec]');
      if (!b) return;
      const r = recs[+b.dataset.rec];
      if (!(await confirmBox(r.title, `${esc(r.detail)}<br><br><b>Risk:</b> ${r.risk}`, 'Apply', r.risk === 'high'))) return;
      try { toast(await call('optimizer_apply', { action: r.action })); loadOptimizer(); } catch (err) { toast(String(err), 'err'); }
    };
  } catch (e) { toast(String(e), 'err'); }
}

async function stressStatus() {
  try {
    const s = await call('stress_status');
    const box = $('#dgStressState', el);
    if (!box) return;
    $('#dgStart', el).disabled = s.running;
    $('#dgStop', el).disabled = !s.running;
    const left = s.running ? Math.max(0, s.duration_s - (Date.now() - s.started_ms) / 1000) : 0;
    box.innerHTML = s.running ? `<span class="badge warn">RUNNING</span> ${esc(s.kind)} · ${left.toFixed(0)} s left`
      : s.last ? `<span class="badge good">LAST RESULT</span> <b>${num(s.last.score, 1)} ${esc(s.last.unit)}</b> · ${esc(s.last.kind)} · ${s.last.threads} threads · ${num(s.last.seconds, 1)} s · avg CPU ${pct(s.last.avg_cpu)} · peak ${s.last.peak_temp != null ? s.last.peak_temp.toFixed(0) + ' °C' : 'temp N/A'} · ${esc(s.last.note)}`
      : 'Idle';
  } catch { /* preview */ }
}

export default {
  id: 'diagnostics',
  title: 'System Diagnostics',
  mount(root) {
    el = root;
    const n = store.host?.logical_cores || 4;
    root.innerHTML = `
    <div class="intro"><div><h2>System Diagnostics</h2><p>Bottleneck Hunter, Resource Prediction, Resource Optimizer and the System Stress Lab. Every finding shows the evidence it is based on.</p></div>
      <div class="toolbar" style="margin:0"><button class="btn" id="dgExport">Export report (JSON)</button><button class="btn primary" id="dgScan">Re-analyse</button></div></div>
    <div class="grid g2">
      <article class="panel"><div class="panel-head"><div><b>Bottleneck Hunter</b><small>CPU · memory · storage · GPU · thermal · AI offload · leaks</small></div></div><div id="dgFind">Analysing…</div></article>
      <div>
        <article class="panel"><div class="panel-head"><div><b>Resource Prediction</b><small>Linear trend → time to exhaustion</small></div></div><div id="dgPred"></div></article>
        <article class="panel mt"><div class="panel-head"><div><b>System Stress Lab</b><small>Bounded load tests (≤ 120 s, memory ≤ 50% of available)</small></div></div>
          <div class="toolbar"><select id="dgKind"><option value="cpu">CPU (floating-point)</option><option value="memory">Memory bandwidth</option></select>
            <label>Threads <input id="dgThreads" type="number" min="1" max="${n}" value="${n}" style="width:64px"></label>
            <label>Seconds <input id="dgSecs" type="number" min="5" max="120" value="20" style="width:64px"></label>
            <label>MB <input id="dgMb" type="number" min="64" value="1024" style="width:80px"></label>
            <button class="btn primary" id="dgStart">Start</button><button class="btn danger" id="dgStop" disabled>Stop</button></div>
          <div id="dgStressState" style="color:var(--muted)">Idle</div></article>
      </div>
    </div>
    <article class="panel mt"><div class="panel-head"><div><b>Resource Optimizer</b><small>Explainable recommendations — nothing is applied without your approval; PIDs are re-validated before acting</small></div><button class="btn small" id="dgOptBtn">Rescan</button></div><div id="dgOpt">Scanning…</div></article>`;
    $('#dgScan', root).onclick = () => { loadInsights(); loadOptimizer(); };
    $('#dgOptBtn', root).onclick = loadOptimizer;
    $('#dgExport', root).onclick = async () => { try { toast(`Saved: ${await call('export_telemetry', { format: 'json' })}`); } catch (e) { toast(String(e), 'err'); } };
    $('#dgStart', root).onclick = async () => {
      const kind = $('#dgKind', root).value;
      if (!(await confirmBox('Start stress test', `This puts deliberate ${kind} load on the system for up to ${$('#dgSecs', root).value} s. Watch temperatures in Power &amp; Thermal.`, 'Start'))) return;
      try { await call('stress_start', { kind, threads: +$('#dgThreads', root).value, seconds: +$('#dgSecs', root).value, mb: +$('#dgMb', root).value }); stressStatus(); } catch (e) { toast(String(e), 'err'); }
    };
    $('#dgStop', root).onclick = async () => { await call('stress_stop'); stressStatus(); };
    loadInsights(); loadOptimizer(); stressStatus();
    timer = setInterval(loadInsights, 5000);
    stressTimer = setInterval(stressStatus, 1000);
  },
  unmount() { clearInterval(timer); clearInterval(stressTimer); },
};

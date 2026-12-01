import { call } from '../lib/api.js';
import { $, toast } from '../lib/ui.js';
import { esc, time } from '../lib/fmt.js';

let el, cfg = { enabled: false, rules: [] };
const METRICS = [['cpu', 'CPU %'], ['memory', 'Memory %'], ['swap', 'Swap %'], ['gpu', 'GPU util %'], ['vram', 'VRAM %'], ['temp', 'Temperature °C'], ['process_cpu', 'Process CPU %'], ['process_memory_mb', 'Process memory MB']];
const ACTIONS = [['notify', 'Notify'], ['lower_priority', 'Lower priority'], ['trim_memory', 'Trim memory (Windows)'], ['unload_ai_models', 'Unload Ollama models'], ['terminate', 'Terminate process']];
const opt = (list, cur) => list.map(([k, l]) => `<option value="${k}" ${k === cur ? 'selected' : ''}>${l}</option>`).join('');

function draw() {
  $('#auEnabled', el).checked = cfg.enabled;
  $('#auState', el).innerHTML = cfg.enabled ? '<span class="badge good">ENGINE ON</span>' : '<span class="badge">ENGINE OFF</span>';
  $('#auRules', el).innerHTML = `<div class="rule-row" style="color:var(--faint);font-size:10px;letter-spacing:.1em;font-weight:700"><span>ON</span><span>NAME</span><span>METRIC</span><span>PROCESS MATCH</span><span>OP</span><span>THRESHOLD</span><span>FOR (s)</span><span>ACTION</span><span>DRY-RUN</span><span></span></div>` +
    cfg.rules.map((r, i) => `<div class="rule-row">
      <label class="switch"><input type="checkbox" data-i="${i}" data-f="enabled" ${r.enabled ? 'checked' : ''}><span></span></label>
      <input data-i="${i}" data-f="name" value="${esc(r.name)}">
      <select data-i="${i}" data-f="metric">${opt(METRICS, r.metric)}</select>
      <input data-i="${i}" data-f="process" value="${esc(r.process)}" placeholder="${r.metric.startsWith('process') ? 'any process' : 'n/a'}" ${r.metric.startsWith('process') ? '' : 'disabled'}>
      <select data-i="${i}" data-f="op">${opt([['gt', '>'], ['lt', '<']], r.op)}</select>
      <input type="number" data-i="${i}" data-f="threshold" value="${r.threshold}">
      <input type="number" data-i="${i}" data-f="duration_secs" value="${r.duration_secs}" min="0">
      <select data-i="${i}" data-f="action">${opt(ACTIONS, r.action)}</select>
      <label class="switch" title="Dry-run only logs what would happen"><input type="checkbox" data-i="${i}" data-f="dry_run" ${r.dry_run ? 'checked' : ''}><span></span></label>
      <button class="btn small danger" data-del="${i}">✕</button></div>`).join('');
}

async function loadLog() {
  try {
    const ev = (await call('get_events', { limit: 300 })).filter((e) => e.source === 'automation');
    $('#auLog', el).innerHTML = ev.slice(0, 50).map((e) => `<tr><td>${time(e.ts)}</td><td>${esc(e.level)}</td><td>${esc(e.message)}</td></tr>`).join('') || '<tr><td colspan="3" class="empty">No automation activity yet</td></tr>';
  } catch { /* ignore */ }
}

export default {
  id: 'automation',
  title: 'Automation Engine',
  async mount(root) {
    el = root;
    root.innerHTML = `
    <div class="intro"><div><h2>Automation Engine</h2><p>Auto-healing rules: when a condition holds for the given duration, run an action — with cooldowns, dry-run mode and the protected-process list as guard rails.</p></div>
      <div class="toolbar" style="margin:0"><span id="auState"></span><label class="switch" title="Master switch"><input type="checkbox" id="auEnabled"><span></span></label><button class="btn" id="auAdd">+ Rule</button><button class="btn primary" id="auSave">Save rules</button></div></div>
    <article class="panel"><div id="auRules"></div>
      <div class="hint">Safety: the engine is off by default and shipped rules are dry-runs. A live <b>terminate</b> rule must name a specific process. Protected processes (Settings) are never touched. Each rule fires at most once per cooldown (default 5 min).</div></article>
    <article class="panel mt"><div class="panel-head"><div><b>Activity log</b><small>Rule firings and actions</small></div><button class="btn small" id="auLogBtn">Refresh</button></div>
      <div class="table-wrap" style="max-height:300px"><table><thead><tr><th>TIME</th><th>LEVEL</th><th>MESSAGE</th></tr></thead><tbody id="auLog"></tbody></table></div></article>`;
    try { cfg = await call('automation_get'); } catch (e) { toast(String(e), 'err'); }
    draw();
    loadLog();
    root.addEventListener('input', (e) => {
      const t = e.target;
      if (t.id === 'auEnabled') { cfg.enabled = t.checked; return; }
      if (t.dataset.i == null) return;
      const r = cfg.rules[+t.dataset.i];
      r[t.dataset.f] = t.type === 'checkbox' ? t.checked : t.type === 'number' ? Number(t.value) : t.value;
      if (t.dataset.f === 'metric') draw();
    });
    root.addEventListener('click', (e) => { const d = e.target.closest('[data-del]'); if (d) { cfg.rules.splice(+d.dataset.del, 1); draw(); } });
    $('#auAdd', root).onclick = () => { cfg.rules.push({ id: `r-${Date.now().toString(36)}`, name: 'New rule', enabled: false, metric: 'cpu', process: '', op: 'gt', threshold: 90, duration_secs: 30, action: 'notify', cooldown_secs: 300, dry_run: true }); draw(); };
    $('#auSave', root).onclick = async () => {
      try { await call('automation_save', { enabled: cfg.enabled, rules: cfg.rules }); toast('Automation rules saved'); draw(); } catch (e) { toast(String(e), 'err'); }
    };
    $('#auLogBtn', root).onclick = loadLog;
    try { if ('Notification' in window && Notification.permission === 'default') Notification.requestPermission(); } catch { /* ignore */ }
  },
};

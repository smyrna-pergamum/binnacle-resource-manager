import { call } from '../lib/api.js';
import { $, toast } from '../lib/ui.js';
import { findingHTML } from './diagnostics.js';
import { time } from '../lib/fmt.js';

let el;
async function scan() {
  $('#inList', el).innerHTML = 'Scanning processes and sockets…';
  try {
    const f = await call('integrity_scan');
    const c = { critical: 0, warning: 0, info: 0 };
    f.forEach((x) => (c[x.severity] = (c[x.severity] || 0) + 1));
    $('#inSum', el).innerHTML = `<span class="badge crit">${c.critical} CRITICAL</span> <span class="badge warn">${c.warning} WARNING</span> <span class="badge info">${c.info} INFO</span> <small style="color:var(--muted);margin-left:8px">scanned ${time(Date.now())}</small>`;
    $('#inList', el).innerHTML = f.length ? f.map((x) => findingHTML(x)).join('') : '<div class="empty">✓ No integrity findings.</div>';
  } catch (e) { toast(String(e), 'err'); }
}

export default {
  id: 'integrity',
  title: 'System Integrity',
  mount(root) {
    el = root;
    root.innerHTML = `
    <div class="intro"><div><h2>System Integrity</h2><p>Resource-security triage: masquerading system binaries, unusual parents, binaries running from temp/download paths or deleted from disk, process explosions and AI model APIs exposed to the network.</p></div>
      <button class="btn primary" id="inScan">Run scan</button></div>
    <article class="panel"><div class="panel-head"><div id="inSum"></div></div><div id="inList"></div>
      <div class="hint">Heuristic triage, not an antivirus. Treat findings as leads and correlate with EDR / Sysmon / auditd logs.</div></article>`;
    $('#inScan', root).onclick = scan;
    scan();
  },
};

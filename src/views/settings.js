import { call } from '../lib/api.js';
import { store } from '../lib/store.js';
import { $, toast } from '../lib/ui.js';
import { esc, bytes, dateTime } from '../lib/fmt.js';

export default {
  id: 'settings',
  title: 'Settings',
  async mount(root) {
    root.innerHTML = `<div class="intro"><div><h2>Settings</h2><p>Sampling, analysis thresholds, protected processes and host information.</p></div></div><div class="grid g2"><article class="panel" id="stForm">Loading…</article><article class="panel" id="stHost"></article></div>`;
    let s;
    try { s = await call('get_settings'); } catch (e) { toast(String(e), 'err'); return; }
    $('#stForm', root).innerHTML = `<div class="panel-head"><div><b>Collector &amp; analysis</b><small>Saved to ${esc(s.config_path || 'config')}</small></div></div>
      <div class="kv" style="grid-template-columns:200px 1fr;align-items:center">
        <span>Sampling interval</span><select id="stInt">${[500, 1000, 2000, 5000].map((x) => `<option value="${x}" ${x === s.interval_ms ? 'selected' : ''}>${x / 1000} s</option>`).join('')}</select>
        <span>AI endpoint polling</span><select id="stAi">${[2, 5, 10, 30, 60].map((x) => `<option value="${x}" ${x === s.ai_poll_secs ? 'selected' : ''}>${x} s</option>`).join('')}</select>
        <span>Leak slope threshold</span><span><input id="stSlope" type="number" step="0.5" min="0.5" value="${s.leak_slope_mb_min}" style="width:90px"> MB/min</span>
        <span>Leak minimum R²</span><input id="stR2" type="number" step="0.05" min="0.3" max="0.99" value="${s.leak_min_r2}" style="width:90px">
      </div>
      <div class="mt"><b>Protected processes</b><p style="color:var(--muted);margin:4px 0 8px">Never terminated, suspended or modified by the Optimizer / Automation Engine. One name per line (case-insensitive).</p>
        <textarea id="stProt" rows="10" style="width:100%" class="mono">${esc(s.protected.join('\n'))}</textarea></div>
      <div class="toolbar mt"><span style="flex:1"></span><button class="btn primary" id="stSave">Save settings</button></div>`;
    const h = store.host || {};
    $('#stHost', root).innerHTML = `<div class="panel-head"><div><b>Host</b><small>Reported by the native service</small></div></div>
      <div class="kv"><span>Platform</span><b>${esc(h.platform)}</b><span>Operating system</span><b>${esc(h.os_name)}</b><span>Kernel</span><b>${esc(h.kernel || '—')}</b>
      <span>Hostname</span><b>${esc(h.hostname || '—')}</b><span>Architecture</span><b>${esc(h.arch)}</b><span>CPU</span><b title="${esc(h.cpu_brand)}">${esc(h.cpu_brand)}</b>
      <span>Cores</span><b>${h.physical_cores ?? 'N/A'} physical / ${h.logical_cores} logical</b><span>Memory</span><b>${bytes(h.total_memory)}</b>
      <span>Booted</span><b>${h.boot_time ? dateTime(h.boot_time * 1000) : '—'}</b><span>Privileges</span><b>${h.elevated ? 'Administrator / root' : 'Standard user'}</b>
      <span>Binnacle</span><b>v${esc(h.app_version)} · ${store.native ? 'native' : 'preview'}</b></div>
      <div class="hint">Binnacle runs unprivileged by default. Windows: “Elevate” relaunches through UAC. Linux: single actions are elevated through polkit (pkexec). macOS: single actions use the native administrator prompt.</div>`;
    $('#stSave', root).onclick = async () => {
      try {
        await call('save_settings', {
          intervalMs: +$('#stInt', root).value, aiPollSecs: +$('#stAi', root).value,
          leakSlopeMbMin: +$('#stSlope', root).value, leakMinR2: +$('#stR2', root).value,
          protected: $('#stProt', root).value.split('\n'),
        });
        toast('Settings saved');
      } catch (e) { toast(String(e), 'err'); }
    };
  },
};

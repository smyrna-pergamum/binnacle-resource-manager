import { store } from '../lib/store.js';
import { call } from '../lib/api.js';
import { $, toast, confirmBox, modal } from '../lib/ui.js';
import { bytes, pct, esc, v, num } from '../lib/fmt.js';
import { vramMap } from './gpu.js';

let el;
const KINDS = { ollama: 'Ollama', llamacpp: 'llama.cpp', lmstudio: 'LM Studio', vllm: 'vLLM', openai: 'OpenAI-compatible' };
const LOGO = { ollama: 'Ol', llamacpp: 'll', lmstudio: 'LM', vllm: 'vL', openai: 'AI' };

function attribution(kind) {
  const s = store.snap;
  if (!s) return null;
  const ps = s.processes.filter((p) => p.ai_runtime === kind);
  if (!ps.length) return null;
  return {
    n: ps.length,
    cpu: ps.reduce((a, p) => a + p.cpu, 0),
    mem: ps.reduce((a, p) => a + p.mem, 0),
    vram: ps.some((p) => p.gpu_mem != null) ? ps.reduce((a, p) => a + (p.gpu_mem || 0), 0) : null,
  };
}

async function refresh() {
  try { store.ai = await call('ai_refresh'); render(); toast('AI endpoints re-scanned'); } catch (e) { toast(String(e), 'err'); }
}

async function unload(id, model) {
  if (!(await confirmBox('Unload model', `Ask the runtime to evict <b>${esc(model)}</b> from RAM/VRAM? It is reloaded automatically on the next request.`, 'Unload'))) return;
  try { await call('ai_unload', { endpointId: id, model }); toast(`${model} unloaded`); store.ai = await call('ai_status'); render(); } catch (e) { toast(String(e), 'err'); }
}

async function endpoints() {
  let list = await call('ai_endpoints');
  const m = modal('<h3>AI endpoints</h3><p style="color:var(--muted)">Binnacle connects to AI services already running on this computer. Remote hosts are refused unless explicitly allowed — local model APIs usually have no authentication.</p><div id="epList"></div><div class="toolbar mt"><button class="btn" id="epAdd">+ Add endpoint</button><button class="btn" id="epDisc">Discover local services</button><span style="flex:1"></span><button class="btn primary" id="epSave">Save</button></div><div id="epDiscRes" class="hint"></div>', { wide: true });
  const draw = () => {
    $('#epList', m.el).innerHTML = `<table><thead><tr><th>ON</th><th>NAME</th><th>ENGINE</th><th>URL</th><th>API KEY</th><th>REMOTE</th><th></th></tr></thead><tbody>${list.map((e, i) => `<tr>
      <td><input type="checkbox" data-i="${i}" data-f="enabled" ${e.enabled ? 'checked' : ''}></td>
      <td><input data-i="${i}" data-f="name" value="${esc(e.name)}"></td>
      <td><select data-i="${i}" data-f="kind">${Object.entries(KINDS).map(([k, n]) => `<option value="${k}" ${e.kind === k ? 'selected' : ''}>${n}</option>`).join('')}</select></td>
      <td><input data-i="${i}" data-f="url" value="${esc(e.url)}" style="width:230px"></td>
      <td><input data-i="${i}" data-f="api_key" type="password" value="${esc(e.api_key || '')}" placeholder="optional" style="width:120px"></td>
      <td><input type="checkbox" data-i="${i}" data-f="allow_remote" ${e.allow_remote ? 'checked' : ''}></td>
      <td><button class="btn small danger" data-del="${i}">✕</button></td></tr>`).join('')}</tbody></table>`;
  };
  draw();
  m.el.addEventListener('input', (e) => {
    const t = e.target; if (t.dataset.i == null) return;
    list[+t.dataset.i][t.dataset.f] = t.type === 'checkbox' ? t.checked : t.value;
  });
  m.el.addEventListener('click', (e) => { const d = e.target.closest('[data-del]'); if (d) { list.splice(+d.dataset.del, 1); draw(); } });
  $('#epAdd', m.el).onclick = () => { list.push({ id: `ep-${Date.now().toString(36)}`, name: 'New endpoint', kind: 'openai', url: 'http://127.0.0.1:8000', enabled: true, api_key: null, allow_remote: false }); draw(); };
  $('#epDisc', m.el).onclick = async () => {
    $('#epDiscRes', m.el).textContent = 'Probing default local ports…';
    const res = await call('ai_discover');
    const found = res.filter((r) => r.online);
    found.forEach((r) => { if (!list.some((e) => e.url === r.url)) list.push({ id: r.id, name: r.name, kind: r.kind, url: r.url, enabled: true, api_key: null, allow_remote: false }); });
    draw();
    $('#epDiscRes', m.el).textContent = found.length ? `Found: ${found.map((r) => `${r.name} (${r.url})`).join(', ')}` : 'No running AI services found on default ports.';
  };
  $('#epSave', m.el).onclick = async () => {
    try { await call('ai_save_endpoints', { endpoints: list.map((e) => ({ ...e, api_key: e.api_key || null })) }); m.close(); refresh(); } catch (e) { toast(String(e), 'err'); }
  };
}

function render() {
  if (!el) return;
  const list = store.ai || [];
  const s = store.snap;
  $('#aiCards', el).innerHTML = list.map((r) => {
    const at = attribution(r.kind);
    const loaded = r.models.filter((m) => m.loaded);
    const mt = r.metrics || {};
    return `<article class="panel ai-card"><div class="head"><div class="logo">${LOGO[r.kind] || 'AI'}</div><div style="flex:1;min-width:0"><b>${esc(r.name)}</b><small style="display:block;color:var(--muted)" class="mono">${esc(r.url)}</small></div>
      <span class="badge ${r.online ? 'good' : ''}">${r.online ? 'ONLINE' : 'OFFLINE'}</span></div>
      <div class="meta">${esc(r.detail)}${r.version ? ` · v${esc(r.version)}` : ''}${r.latency_ms != null ? ` · ${r.latency_ms} ms` : ''}</div>
      <div class="kv mt">
        <span>Loaded models</span><b>${r.online ? loaded.length : '—'}</b>
        <span>Process CPU</span><b>${at ? pct(at.cpu) : '<i class="na">no process</i>'}</b>
        <span>Process RAM</span><b>${at ? bytes(at.mem) : '—'}</b>
        <span>Process VRAM</span><b>${at ? v(at.vram, bytes) : '—'}</b>
        ${mt.tokens_per_sec != null ? `<span>Generation</span><b>${num(mt.tokens_per_sec, 1)} tok/s</b>` : ''}
        ${mt.prompt_tokens_per_sec != null ? `<span>Prompt eval</span><b>${num(mt.prompt_tokens_per_sec, 0)} tok/s</b>` : ''}
        ${mt.kv_cache_pct != null ? `<span>KV cache</span><b>${pct(mt.kv_cache_pct)}</b>` : ''}
        ${mt.requests_running != null ? `<span>Active requests</span><b>${mt.requests_running}</b>` : ''}
      </div></article>`;
  }).join('') || '<div class="empty">No endpoints configured.</div>';

  const rows = list.flatMap((r) => r.models.map((m) => ({ r, m })));
  rows.sort((a, b) => Number(b.m.loaded) - Number(a.m.loaded));
  $('#aiModels', el).innerHTML = rows.map(({ r, m }) => `<tr>
    <td class="name"><b>${esc(m.name)}</b></td><td>${esc(r.name)}</td>
    <td>${m.loaded ? '<span class="badge good">LOADED</span>' : '<span class="badge">ON DISK</span>'}</td>
    <td>${v(m.params)}</td><td>${v(m.quant)}</td><td>${v(m.size, bytes)}</td><td>${v(m.context, (c) => c.toLocaleString())}</td>
    <td style="width:170px">${m.vram_pct != null ? `<div class="vram-map" style="height:8px"><div style="width:${m.vram_pct}%;background:var(--s1)"></div><div style="width:${100 - m.vram_pct}%;background:var(--s3)"></div></div><small style="color:var(--muted)">${pct(m.vram_pct, 0)} GPU · ${pct(100 - m.vram_pct, 0)} CPU/RAM</small>` : '<i class="na">N/A</i>'}</td>
    <td>${m.loaded && r.kind === 'ollama' ? `<button class="btn small" data-unload="${esc(r.id)}" data-model="${esc(m.name)}">Unload</button>` : ''}</td></tr>`).join('') || '<tr><td colspan="9" class="empty">No models discovered — start a runtime or add its endpoint.</td></tr>';

  const g = s?.gpus?.[0];
  $('#aiVram', el).innerHTML = g ? `<div class="panel-head"><div><b>VRAM map · ${esc(g.name)}</b><small>Which processes (incl. model runners) occupy GPU memory</small></div></div>${vramMap(g, s.processes)}` : '<div class="empty">No GPU telemetry — models run on CPU/system RAM or the GPU vendor is not supported yet.</div>';
  const b = document.getElementById('aiBadge');
  if (b) b.textContent = `${list.filter((x) => x.online).length}/${list.length}`;
}

export default {
  id: 'ai',
  title: 'AI Systems',
  mount(root) {
    el = root;
    root.innerHTML = `
    <div class="intro"><div><h2>AI Systems Observatory</h2><p>Connects to local AI services (no engine is embedded). Tracks models, VRAM residency, CPU offload, throughput and the resources each runtime consumes.</p></div>
      <div class="toolbar" style="margin:0"><button class="btn" id="aiEp">Manage endpoints</button><button class="btn primary" id="aiScan">Scan now</button></div></div>
    <div class="ai-grid" id="aiCards"></div>
    <article class="panel mt" id="aiVram"></article>
    <article class="panel mt"><div class="panel-head"><div><b>Model inventory</b><small>Installed and loaded models across runtimes</small></div></div>
      <div class="table-wrap"><table><thead><tr><th>MODEL</th><th>RUNTIME</th><th>STATE</th><th>PARAMS</th><th>QUANT</th><th>SIZE</th><th>CONTEXT</th><th>RESIDENCY</th><th></th></tr></thead><tbody id="aiModels"></tbody></table></div>
      <div class="hint">Residency comes from Ollama <code>/api/ps</code> (size_vram vs size). Partial residency means layers run on the CPU — the Bottleneck Hunter flags it. llama.cpp throughput needs <code>--metrics</code>.</div></article>`;
    $('#aiScan', root).onclick = refresh;
    $('#aiEp', root).onclick = endpoints;
    root.addEventListener('click', (e) => { const b = e.target.closest('[data-unload]'); if (b) unload(b.dataset.unload, b.dataset.model); });
    render();
  },
  update: render,
};

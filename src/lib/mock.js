// PREVIEW SIMULATOR — used only when the UI runs in a normal browser.
// Every value here is synthetic; the UI shows a permanent banner in this mode.
const subs = {};
export function subscribe(ev, cb) { (subs[ev] ||= []).push(cb); return () => {}; }
const emit = (ev, p) => (subs[ev] || []).forEach((cb) => cb(p));

const GB = 1024 ** 3, MB = 1024 ** 2;
const CORES = 16;
const host = {
  platform: 'windows', os_name: 'Windows 11 Pro 24H2 (simulated)', os_version: '24H2', kernel: '10.0.26100',
  hostname: 'PREVIEW-HOST', arch: 'x86_64', cpu_brand: 'Simulated 8-core / 16-thread CPU', cpu_vendor: 'Sim',
  physical_cores: 8, logical_cores: CORES, total_memory: 32 * GB, boot_time: Date.now() / 1000 - 93000, elevated: false, app_version: '0.2.0',
};
let pidSeq = 1000;
const P = (name, ppid, mem, cpu, extra = {}) => ({ pid: extra.pid ?? pidSeq++, ppid, name, mem: mem * MB, baseCpu: cpu, ...extra });
const procs = [
  P('System', 0, 4, 0.3, { pid: 4 }), P('Registry', 4, 60, 0, { pid: 120 }), P('smss.exe', 4, 1, 0, { pid: 480 }),
  P('wininit.exe', 0, 6, 0, { pid: 700 }), P('services.exe', 700, 12, 0.1, { pid: 760 }), P('lsass.exe', 700, 28, 0.1, { pid: 780 }),
  P('svchost.exe', 760, 40, 0.2), P('svchost.exe', 760, 22, 0.1), P('svchost.exe', 760, 85, 0.4), P('svchost.exe', 760, 18, 0),
  P('spoolsv.exe', 760, 14, 0), P('MsMpEng.exe', 760, 310, 1.2), P('winlogon.exe', 0, 9, 0, { pid: 820 }), P('dwm.exe', 820, 160, 1.4),
  P('explorer.exe', 0, 210, 0.6, { pid: 5100 }),
  P('ollama app.exe', 5100, 45, 0.1, { pid: 6100, ai: 'ollama' }), P('ollama.exe', 6100, 160, 0.4, { pid: 6120, ai: 'ollama' }),
  P('ollama.exe', 6120, 5200, 22, { pid: 6188, ai: 'ollama', gpu: 6.1 * GB }),
  P('llama-server.exe', 5100, 3900, 6, { pid: 7300, ai: 'llamacpp', gpu: 4.4 * GB }),
  P('chrome.exe', 5100, 380, 2.4, { pid: 8000 }), P('chrome.exe', 8000, 220, 1.1), P('chrome.exe', 8000, 160, 0.7), P('chrome.exe', 8000, 640, 3.8),
  P('Code.exe', 5100, 520, 1.8, { pid: 8800 }), P('Code.exe', 8800, 310, 0.9), P('cargo.exe', 8800, 180, 9, { pid: 9100 }), P('rustc.exe', 9100, 1400, 31),
  P('Teams.exe', 5100, 690, 1.3), P('leaky-agent.exe', 5100, 900, 0.8, { pid: 9900, leak: true }),
  P('WindowsTerminal.exe', 5100, 95, 0.2), P('pwsh.exe', 5100, 120, 0.1), P('binnacle.exe', 5100, 140, 1.1, { pid: 4242 }),
];
procs.forEach((p) => { p.start = Math.floor(Date.now() / 1000) - 3000 - (p.pid % 900); p.threads = 4 + (p.pid % 37); });
let seq = 0, net = { rx: 0, tx: 0 };
const rnd = (a, b) => a + Math.random() * (b - a);
const core = Array.from({ length: CORES }, () => rnd(5, 30));

function snapshot() {
  seq++;
  const t = Date.now();
  const wave = (Math.sin(t / 9000) + 1) / 2;
  for (let i = 0; i < CORES; i++) core[i] = Math.max(1, Math.min(100, core[i] * 0.6 + rnd(4, 40) * 0.4 + (i === 3 ? 45 * wave : 0)));
  const processes = procs.map((p) => {
    if (p.leak) p.mem += 0.25 * MB * (1 + Math.random());
    const cpu = Math.max(0, p.baseCpu * (0.6 + Math.random() * 0.8) * (p.ai ? 0.5 + wave : 1));
    return {
      pid: p.pid, ppid: p.ppid || null, name: p.name, exe: p.pid < 1000 ? null : `C:\\Program Files\\${p.name}`, user: p.pid < 5000 ? 'SYSTEM' : 'demo',
      status: 'Run', cpu, mem: p.mem * (0.98 + Math.random() * 0.04), virt: p.mem * 2.4, read_bps: Math.random() < 0.2 ? rnd(0, 4e6) : 0,
      write_bps: Math.random() < 0.15 ? rnd(0, 2e6) : 0, threads: p.threads, start_time: p.start, run_time: Math.floor(t / 1000) - p.start,
      gpu_mem: p.gpu ?? null, ai_runtime: p.ai ?? null,
    };
  });
  const total = core.reduce((a, b) => a + b, 0) / CORES;
  const sum = processes.reduce((a, p) => a + p.cpu, 0) || 1;
  processes.forEach((p) => (p.cpu *= (total * 0.9) / sum)); // keep per-process shares consistent with the total
  const used = processes.reduce((a, p) => a + p.mem, 0) + 9.5 * GB;
  net.rx += rnd(1e5, 9e6); net.tx += rnd(5e4, 2e6);
  const gutil = 30 + 60 * wave;
  return {
    ts: t, seq, uptime: Math.floor(t / 1000 - host.boot_time),
    cpu: { total, per_core: [...core], freq_mhz: core.map((c) => Math.round(2800 + c * 22)), load_avg: null },
    memory: { total: 32 * GB, used, available: 32 * GB - used, free: 32 * GB - used - 3 * GB, swap_total: 8 * GB, swap_used: 1.2 * GB,
      extras: { cached: 3.1 * GB, commit_total: used * 1.3, commit_limit: 40 * GB, kernel_paged: 610 * MB, kernel_nonpaged: 280 * MB, handle_count: 98234, thread_count: 3120 } },
    pressure: null,
    disks: [
      { name: 'Samsung SSD 990 PRO', mount: 'C:\\', fs: 'NTFS', kind: 'SSD', total: 1000 * 1e9, available: 312 * 1e9, removable: false, read_only: false, read_bps: rnd(0, 60e6), write_bps: rnd(0, 25e6) },
      { name: 'Models', mount: 'D:\\', fs: 'NTFS', kind: 'SSD', total: 2000 * 1e9, available: 410 * 1e9, removable: false, read_only: false, read_bps: rnd(0, 140e6) * wave, write_bps: rnd(0, 5e6) },
    ],
    disk_read_bps: rnd(0, 120e6), disk_write_bps: rnd(0, 30e6),
    networks: [
      { name: 'Ethernet', mac: '00:00:5e:00:53:01', ips: ['192.0.2.24/24', 'fe80::1/64'], mtu: 1500, rx_bps: rnd(1e5, 9e6), tx_bps: rnd(5e4, 2e6), total_rx: net.rx, total_tx: net.tx, errors_rx: 0, errors_tx: 0 },
      { name: 'Wi-Fi', mac: '00:00:5e:00:53:02', ips: [], mtu: 1500, rx_bps: 0, tx_bps: 0, total_rx: 0, total_tx: 0, errors_rx: 0, errors_tx: 0 },
    ],
    net_rx_bps: rnd(1e5, 9e6), net_tx_bps: rnd(5e4, 2e6),
    gpus: [{ index: 0, vendor: 'NVIDIA', name: 'Simulated RTX-class GPU', util: gutil, mem_util: gutil * 0.7, vram_used: 11.2 * GB + wave * GB, vram_total: 16 * GB,
      temp: 58 + wave * 18, power_w: 120 + wave * 160, power_limit_w: 320, clock_core_mhz: Math.round(1800 + wave * 900), clock_mem_mhz: 10501, fan_pct: Math.round(35 + wave * 30),
      pstate: 'Zero', encoder: 0, decoder: 0, processes: [{ pid: 6188, vram: 6.1 * GB, kind: 'compute' }, { pid: 7300, vram: 4.4 * GB, kind: 'compute' }, { pid: 820, vram: 0.4 * GB, kind: 'graphics' }] }],
    gpu_status: 'Simulated NVML', sensors: [{ label: 'CPU Package', temp: 52 + wave * 20, max: 88, critical: 100 }, { label: 'NVMe Composite', temp: 41, max: 50, critical: 84 }],
    battery: null, processes, process_count: processes.length, thread_count: 3120, health: 91,
  };
}

const ai = () => [
  { id: 'ollama', name: 'Ollama', kind: 'ollama', url: 'http://127.0.0.1:11434', online: true, version: '0.12.x', latency_ms: 4, detail: '3 models installed · 1 loaded', checked_at: Date.now(),
    metrics: {}, models: [
      { name: 'qwen3:14b', family: 'qwen3', params: '14.8B', quant: 'Q4_K_M', size: 10.9 * GB, loaded: true, size_vram: 6.1 * GB, vram_pct: 56, context: 8192, expires_at: '2026-11-30T12:41:00Z' },
      { name: 'llama3.2:3b', family: 'llama', params: '3.2B', quant: 'Q4_K_M', size: 2.0 * GB, loaded: false },
      { name: 'nomic-embed-text', family: 'nomic-bert', params: '137M', quant: 'F16', size: 0.27 * GB, loaded: false } ] },
  { id: 'llamacpp', name: 'llama.cpp server', kind: 'llamacpp', url: 'http://127.0.0.1:8080', online: true, version: 'b6xxx', latency_ms: 2, detail: 'status ok · metrics on', checked_at: Date.now(),
    metrics: { requests_running: 1, tokens_per_sec: 41.7, prompt_tokens_per_sec: 812, kv_cache_pct: 37, tokens_generated_total: 18234 },
    models: [{ name: 'gemma-3-12b-it-Q4_K_M.gguf', params: '11.8B', loaded: true, context: 16384, size: 7.3 * GB }] },
  { id: 'lmstudio', name: 'LM Studio', kind: 'lmstudio', url: 'http://127.0.0.1:1234', online: false, detail: 'not running (connection refused)', models: [], metrics: {}, checked_at: Date.now() },
  { id: 'vllm', name: 'vLLM', kind: 'vllm', url: 'http://127.0.0.1:8000', online: false, detail: 'not running (connection refused)', models: [], metrics: {}, checked_at: Date.now() },
];

const history = [];
let last = null;
let automation = { enabled: false, rules: [
  { id: 'cpu-sustained', name: 'CPU above 95% for 60 s → notify', enabled: true, metric: 'cpu', process: '', op: 'gt', threshold: 95, duration_secs: 60, action: 'notify', cooldown_secs: 300, dry_run: true },
  { id: 'mem-ai-unload', name: 'Memory above 92% for 30 s → unload Ollama models', enabled: true, metric: 'memory', process: '', op: 'gt', threshold: 92, duration_secs: 30, action: 'unload_ai_models', cooldown_secs: 300, dry_run: true },
] };
const events = [{ ts: Date.now(), level: 'warning', source: 'core', message: 'PREVIEW MODE — simulated telemetry, no system access' }];
function tick() {
  last = snapshot();
  const g = last.gpus[0];
  history.push({ ts: last.ts, cpu: last.cpu.total, mem: (last.memory.used / last.memory.total) * 100, swap: 15, disk_r: last.disk_read_bps, disk_w: last.disk_write_bps,
    net_rx: last.net_rx_bps, net_tx: last.net_tx_bps, gpu: g.util, vram: (g.vram_used / g.vram_total) * 100, temp: g.temp });
  if (history.length > 3600) history.shift();
  emit('telemetry', last);
}
for (let i = 0; i < 120; i++) { tick(); history[history.length - 1].ts = Date.now() - (120 - i) * 1000; }
setInterval(tick, 1000);
setTimeout(() => emit('ai-status', ai()), 300);

const deny = () => Promise.reject('Preview mode: system actions are disabled outside the desktop app');
export async function handle(cmd, a) {
  switch (cmd) {
    case 'get_host': return host;
    case 'get_snapshot': return last;
    case 'get_history': return history.slice(-(a.seconds || 300));
    case 'get_events': return [...events].reverse();
    case 'ai_status': case 'ai_refresh': case 'ai_discover': return ai();
    case 'ai_endpoints': return ai().map(({ id, name, kind, url }) => ({ id, name, kind, url, enabled: true, api_key: null, allow_remote: false }));
    case 'get_threads': return Array.from({ length: 12 }, (_, i) => ({ tid: a.pid * 10 + i, name: null, state: null, priority: 8, cpu_time_ms: Math.round(rnd(10, 90000)), last_cpu: null }));
    case 'get_process_detail': { const p = last.processes.find((x) => x.pid === a.pid) || {}; return { ...p, cmd: [p.exe || p.name], cwd: null, cpu_time_ms: 123456, total_read: 9e8, total_written: 2e8, open_files: null, priority: 'normal', affinity: [...Array(CORES).keys()] }; }
    case 'get_dna': { const p = last.processes.find((x) => x.pid === a.pid); if (!p) return null; return { pid: p.pid, name: p.name, samples: 60, minutes: 5, cpu_avg: p.cpu, cpu_peak: p.cpu * 1.8, cpu_burstiness: 0.4, mem_avg_mb: p.mem / MB, mem_peak_mb: (p.mem / MB) * 1.05, mem_slope_mb_min: p.name.startsWith('leaky') ? 15 : 0.1, io_avg_bps: 1e4, threads: p.threads, gpu_mem: p.gpu_mem, traits: p.ai_runtime ? ['AI runtime', 'GPU compute', 'Memory-heavy'] : ['Balanced'], cpu_series: Array.from({ length: 60 }, () => p.cpu * rnd(0.5, 1.5)), mem_series: Array.from({ length: 60 }, (_, i) => p.mem / MB + i) }; }
    case 'get_insights': return {
      bottlenecks: [
        { id: 'offload', severity: 'warning', category: 'AI', title: 'qwen3:14b is only 56% in VRAM', detail: 'Ollama keeps 44% of the model in system RAM, so those layers run on the CPU.', suggestion: 'Use a smaller quantisation, shorter context, or unload other models to fit fully in VRAM.', pid: null },
        { id: 'leak-9900', severity: 'warning', category: 'Memory', title: 'Possible memory leak: leaky-agent.exe', detail: '+15.2 MB/min over 14 min (R² 0.97, 94% monotonic)', suggestion: 'Restart the process if growth continues.', pid: 9900 },
        { id: 'single', severity: 'info', category: 'CPU', title: 'Single-thread bottleneck: rustc.exe', detail: 'PID uses ≈1 full core while overall CPU is 24%.', suggestion: null, pid: null } ],
      leaks: [{ pid: 9900, name: 'leaky-agent.exe', slope_mb_min: 15.2, r2: 0.97, growth_mb: 212, current_mb: 1112, minutes: 14, monotonic_pct: 94, eta_exhaust_min: 610, severity: 'warning' }],
      predictions: [
        { resource: 'memory', label: 'Physical memory', current_pct: 61, slope_pct_per_hour: 2.1, eta_minutes: 1110, confidence: 0.82, note: 'Trend reaches 100% in ~18.5 h' },
        { resource: 'disk:D:\\', label: 'Volume D:\\', current_pct: 79.5, slope_pct_per_hour: 0.4, eta_minutes: 3075, confidence: 0.9, note: 'Slow growth — more than a day of headroom' } ] };
    case 'optimizer_scan': return [
      { id: 'unload', title: 'Unload model qwen3:14b', detail: 'Resident 10.9 GB (56% in VRAM). Ollama reloads it automatically on the next request.', impact: 'Frees ≈10.9 GB RAM/VRAM', risk: 'low', category: 'AI', action: { type: 'ai_unload', endpoint_id: 'ollama', model: 'qwen3:14b' } },
      { id: 'prio', title: 'Lower priority of rustc.exe', detail: 'Averaged 31% CPU over 5 min.', impact: 'Smoother foreground responsiveness', risk: 'low', category: 'CPU', action: { type: 'set_priority', pid: 9101, start_time: 0, level: 'below_normal' } },
      { id: 'leak', title: 'Restart leaking process leaky-agent.exe', detail: 'Grows 15.2 MB/min for 14 min.', impact: 'Reclaims 1112 MB', risk: 'high', category: 'Memory', action: { type: 'terminate', pid: 9900, start_time: 0 } } ];
    case 'automation_get': return automation;
    case 'automation_save': automation = { enabled: a.enabled, rules: a.rules }; return null;
    case 'integrity_scan': return [
      { id: 'ai-exposed', severity: 'warning', category: 'AI exposure', title: 'Ollama port 11434 listens on all interfaces', detail: '0.0.0.0:11434 · owner ollama.exe', suggestion: 'Bind to 127.0.0.1 (OLLAMA_HOST=127.0.0.1).', pid: 6120 },
      { id: 'cov', severity: 'info', category: 'Coverage', title: 'Running without administrator rights', detail: 'Paths of system processes may be hidden.', suggestion: 'Elevate for a complete sweep.', pid: null } ];
    case 'get_connections': return [
      { proto: 'TCP', local: '0.0.0.0:11434', remote: '0.0.0.0:0', state: 'LISTENING', pid: 6120, process: 'ollama.exe' },
      { proto: 'TCP', local: '127.0.0.1:8080', remote: '0.0.0.0:0', state: 'LISTENING', pid: 7300, process: 'llama-server.exe' },
      { proto: 'TCP', local: '192.0.2.24:51544', remote: '198.51.100.7:443', state: 'ESTABLISHED', pid: 8000, process: 'chrome.exe' },
      { proto: 'UDP', local: '0.0.0.0:5353', remote: '*:*', state: '', pid: 1012, process: 'svchost.exe' } ];
    case 'get_power': return { supported: true, backend: 'powercfg (simulated)', plans: [{ id: '381b4222-f694-41f0-9685-ff5bb260df2e', name: 'Balanced', active: true }, { id: '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c', name: 'High performance', active: false }, { id: 'a1841308-3541-4fab-bc81-f71556f20b4a', name: 'Power saver', active: false }], note: null };
    case 'stress_status': return { running: false, kind: '', started_ms: 0, duration_s: 0, last: null };
    case 'get_settings': return { interval_ms: 1000, ai_poll_secs: 5, leak_slope_mb_min: 4, leak_min_r2: 0.8, protected: ['system', 'csrss.exe', 'lsass.exe', 'explorer.exe', 'dwm.exe'], config_path: '(preview)' };
    default: return deny();
  }
}

// Client-side state fed by the `telemetry` / `ai-status` events.
export const store = {
  host: null,
  snap: null,
  hist: [], // HistPoint[] (≤ 3600)
  cores: [], // per-core history: Array<number[]> (≤ 120 samples)
  ai: [],
  native: false,
};

export function pushSnapshot(s) {
  store.snap = s;
  const g = s.gpus?.[0];
  const temps = [...(s.sensors || []).map((x) => x.temp), ...(s.gpus || []).map((x) => x.temp)].filter((t) => Number.isFinite(t) && t > 0);
  store.hist.push({
    ts: s.ts,
    cpu: s.cpu.total,
    mem: s.memory.total ? (s.memory.used / s.memory.total) * 100 : 0,
    swap: s.memory.swap_total ? (s.memory.swap_used / s.memory.swap_total) * 100 : 0,
    disk_r: s.disk_read_bps, disk_w: s.disk_write_bps, net_rx: s.net_rx_bps, net_tx: s.net_tx_bps,
    gpu: g?.util ?? null,
    vram: g && g.vram_total ? (g.vram_used / g.vram_total) * 100 : null,
    temp: temps.length ? Math.max(...temps) : null,
  });
  if (store.hist.length > 3600) store.hist.shift();
  store.cores.push(s.cpu.per_core);
  if (store.cores.length > 120) store.cores.shift();
}

export const lastN = (n) => store.hist.slice(-n);

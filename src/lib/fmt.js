// Formatting helpers. `null`/`undefined` always render as N/A — never a fake value.
export const NA = '<i class="na">N/A</i>';
export const isNum = (v) => typeof v === 'number' && Number.isFinite(v);

export function bytes(n, d = 1) {
  if (!isNum(n)) return 'N/A';
  const u = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
  let i = 0;
  while (Math.abs(n) >= 1024 && i < u.length - 1) { n /= 1024; i++; }
  return `${n.toFixed(i ? d : 0)} ${u[i]}`;
}
export const rate = (n) => (isNum(n) ? `${bytes(n)}/s` : 'N/A');
export const bits = (n) => {
  if (!isNum(n)) return 'N/A';
  const b = n * 8, u = ['bps', 'Kbps', 'Mbps', 'Gbps'];
  let v = b, i = 0;
  while (v >= 1000 && i < u.length - 1) { v /= 1000; i++; }
  return `${v.toFixed(i ? 1 : 0)} ${u[i]}`;
};
export const pct = (n, d = 1) => (isNum(n) ? `${n.toFixed(d)}%` : 'N/A');
export const num = (n, d = 0) => (isNum(n) ? n.toLocaleString(undefined, { maximumFractionDigits: d, minimumFractionDigits: d }) : 'N/A');
export const temp = (n) => (isNum(n) ? `${n.toFixed(0)} °C` : 'N/A');
export const watt = (n) => (isNum(n) ? `${n.toFixed(1)} W` : 'N/A');
export const mhz = (n) => (isNum(n) && n > 0 ? (n >= 1000 ? `${(n / 1000).toFixed(2)} GHz` : `${n} MHz`) : 'N/A');
export function dur(sec) {
  if (!isNum(sec)) return 'N/A';
  sec = Math.max(0, Math.floor(sec));
  const d = Math.floor(sec / 86400), h = Math.floor((sec % 86400) / 3600), m = Math.floor((sec % 3600) / 60), s = sec % 60;
  if (d) return `${d}d ${h}h ${m}m`;
  if (h) return `${h}h ${m}m`;
  if (m) return `${m}m ${s}s`;
  return `${s}s`;
}
export const mins = (m) => (isNum(m) ? (m >= 120 ? `${(m / 60).toFixed(1)} h` : `${m.toFixed(0)} min`) : '—');
export const time = (ms) => new Date(ms).toLocaleTimeString([], { hour12: false });
export const dateTime = (ms) => new Date(ms).toLocaleString([], { hour12: false });
export const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
export const v = (x, f) => (x === null || x === undefined ? NA : f ? f(x) : esc(x));
export const ratio = (a, b) => (isNum(a) && isNum(b) && b > 0 ? (a / b) * 100 : null);
export const level = (p, warn = 75, crit = 90) => (!isNum(p) ? '' : p >= crit ? 'crit' : p >= warn ? 'warn' : '');
export function barHTML(p, warn, crit) {
  const w = isNum(p) ? Math.max(0, Math.min(100, p)) : 0;
  return `<div class="bar ${level(p, warn, crit)}"><i style="width:${w}%"></i></div>`;
}
export function sevBadge(s) {
  const map = { critical: ['crit', 'CRITICAL'], warning: ['warn', 'WARNING'], info: ['info', 'INFO'], error: ['crit', 'ERROR'] };
  const [c, t] = map[s] || ['', String(s).toUpperCase()];
  return `<span class="badge ${c}">${t}</span>`;
}

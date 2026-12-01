// Dependency-free canvas charts: single y-axis line/area charts with a
// crosshair tooltip, sparklines, SVG ring gauges and a sequential heat scale.
import { isNum, esc, time } from './fmt.js';

export const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
export const SERIES = ['--s1', '--s2', '--s3', '--s4'];

function setup(canvas) {
  const r = canvas.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  const w = Math.max(10, r.width), h = Math.max(10, r.height);
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  const ctx = canvas.getContext('2d');
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);
  return { ctx, w, h };
}

function niceMax(v) {
  if (!(v > 0)) return 1;
  const p = Math.pow(10, Math.floor(Math.log10(v)));
  for (const m of [1, 2, 2.5, 5, 10]) if (m * p >= v) return m * p;
  return 10 * p;
}

/**
 * cfg = { series:[{name, color:'--s1', data:[...]}], times:[ms], max?:number,
 *         fmt:(v)=>string, area?:bool }
 */
export function lineChart(canvas, cfg) {
  canvas._cfg = cfg;
  if (!canvas._hooked) {
    canvas._hooked = true;
    const box = canvas.parentElement;
    const tip = document.createElement('div');
    tip.className = 'tooltip';
    box.appendChild(tip);
    canvas._tip = tip;
    canvas.addEventListener('mousemove', (e) => {
      const r = canvas.getBoundingClientRect();
      canvas._hover = e.clientX - r.left;
      draw(canvas);
    });
    canvas.addEventListener('mouseleave', () => { canvas._hover = null; tip.style.display = 'none'; draw(canvas); });
  }
  draw(canvas);
}

function draw(canvas) {
  const cfg = canvas._cfg;
  if (!cfg) return;
  const { ctx, w, h } = setup(canvas);
  const padL = 44, padR = 10, padT = 10, padB = 20;
  const pw = w - padL - padR, ph = h - padT - padB;
  const n = Math.max(...cfg.series.map((s) => s.data.length), 2);
  const allVals = cfg.series.flatMap((s) => s.data.filter(isNum));
  const max = cfg.max ?? niceMax(Math.max(...allVals, 0) * 1.1);
  const fmt = cfg.fmt || ((x) => x.toFixed(0));
  const X = (i) => padL + (i / (n - 1)) * pw;
  const Y = (v) => padT + ph - (Math.min(v, max) / max) * ph;

  ctx.font = '10px "Segoe UI", system-ui, sans-serif';
  ctx.strokeStyle = css('--line');
  ctx.fillStyle = css('--faint');
  ctx.lineWidth = 1;
  for (let i = 0; i <= 4; i++) {
    const y = padT + (i * ph) / 4;
    ctx.beginPath(); ctx.moveTo(padL, y + 0.5); ctx.lineTo(w - padR, y + 0.5); ctx.stroke();
    ctx.textAlign = 'right';
    ctx.fillText(fmt(max * (1 - i / 4)), padL - 6, y + 3);
  }
  if (cfg.times && cfg.times.length > 1) {
    ctx.textAlign = 'center';
    for (const f of [0, 0.5, 1]) {
      const idx = Math.round(f * (cfg.times.length - 1));
      ctx.fillText(time(cfg.times[idx]), Math.min(Math.max(X(idx), padL + 22), w - padR - 22), h - 5);
    }
  }
  cfg.series.forEach((s) => {
    const col = css(s.color);
    const pts = s.data.map((v, i) => (isNum(v) ? [X(i + (n - s.data.length)), Y(v)] : null));
    if (cfg.area) {
      ctx.beginPath();
      let started = false, lastX = 0;
      pts.forEach((p) => { if (!p) return; if (!started) { ctx.moveTo(p[0], padT + ph); started = true; } ctx.lineTo(p[0], p[1]); lastX = p[0]; });
      if (started) {
        ctx.lineTo(lastX, padT + ph); ctx.closePath();
        const g = ctx.createLinearGradient(0, padT, 0, padT + ph);
        g.addColorStop(0, col + '40'); g.addColorStop(1, col + '05');
        ctx.fillStyle = g; ctx.fill();
      }
    }
    ctx.beginPath();
    ctx.strokeStyle = col; ctx.lineWidth = 2; ctx.lineJoin = 'round';
    let pen = false;
    pts.forEach((p) => { if (!p) { pen = false; return; } pen ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1]); pen = true; });
    ctx.stroke();
  });

  const tip = canvas._tip;
  if (canvas._hover != null && tip && canvas._hover >= padL) {
    const i = Math.round(((canvas._hover - padL) / pw) * (n - 1));
    if (i >= 0 && i < n) {
      const x = X(i);
      ctx.strokeStyle = css('--muted'); ctx.setLineDash([3, 3]);
      ctx.beginPath(); ctx.moveTo(x, padT); ctx.lineTo(x, padT + ph); ctx.stroke(); ctx.setLineDash([]);
      const rows = cfg.series.map((s) => {
        const val = s.data[i - (n - s.data.length)];
        if (isNum(val)) {
          ctx.beginPath(); ctx.fillStyle = css(s.color); ctx.strokeStyle = css('--panel'); ctx.lineWidth = 2;
          ctx.arc(x, Y(val), 4, 0, Math.PI * 2); ctx.fill(); ctx.stroke();
        }
        return `<div><i style="background:${css(s.color)}"></i>${esc(s.name)}: <b>${isNum(val) ? fmt(val) : 'N/A'}</b></div>`;
      });
      const t = cfg.times?.[i];
      tip.innerHTML = (t ? `<div class="t">${time(t)}</div>` : '') + rows.join('');
      tip.style.display = 'block';
      const tw = tip.offsetWidth;
      tip.style.left = `${x + 12 + tw > w ? x - tw - 12 : x + 12}px`;
      tip.style.top = `8px`;
    }
  }
}

export function spark(canvas, data, color = '--s1', max) {
  const { ctx, w, h } = setup(canvas);
  const vals = data.filter(isNum);
  if (vals.length < 2) return;
  const m = max ?? Math.max(...vals, 1e-9) * 1.15;
  const col = css(color);
  ctx.beginPath();
  data.forEach((v, i) => {
    const x = (i / (data.length - 1)) * w, y = h - 1 - (Math.min(isNum(v) ? v : 0, m) / m) * (h - 3);
    i ? ctx.lineTo(x, y) : ctx.moveTo(x, y);
  });
  ctx.strokeStyle = col; ctx.lineWidth = 1.6; ctx.stroke();
  ctx.lineTo(w, h); ctx.lineTo(0, h); ctx.closePath();
  ctx.fillStyle = col + '22'; ctx.fill();
}

export function ring(value, label, color = 'var(--s1)', size = 118) {
  const r = 46, c = 2 * Math.PI * r;
  const p = isNum(value) ? Math.max(0, Math.min(100, value)) : 0;
  return `<svg class="ring" viewBox="0 0 120 120" width="${size}" height="${size}" role="img" aria-label="${esc(label)} ${isNum(value) ? value.toFixed(0) : 'N/A'}">
    <circle cx="60" cy="60" r="${r}" fill="none" stroke="var(--line)" stroke-width="10"/>
    <circle cx="60" cy="60" r="${r}" fill="none" stroke="${color}" stroke-width="10" stroke-linecap="round"
      stroke-dasharray="${(p / 100) * c} ${c}" transform="rotate(-90 60 60)"/>
    <text x="60" y="62" text-anchor="middle" font-size="26">${isNum(value) ? value.toFixed(0) : 'N/A'}</text>
    <text x="60" y="80" text-anchor="middle" font-size="9" fill="var(--muted)" style="letter-spacing:.15em">${esc(label)}</text></svg>`;
}

/** Sequential single-hue scale (panel → s1) for heatmaps. */
export function heat(p) {
  const t = isNum(p) ? Math.max(0, Math.min(1, p / 100)) : 0;
  const a = Math.round(10 + t * 80);
  return `color-mix(in srgb, var(--s1) ${a}%, var(--panel2))`;
}

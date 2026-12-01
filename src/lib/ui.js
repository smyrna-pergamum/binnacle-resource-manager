import { call, needsElevation } from './api.js';
import { store } from './store.js';
import { esc } from './fmt.js';

export const $ = (sel, root = document) => root.querySelector(sel);
export const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];

export function toast(msg, kind = '') {
  const el = document.createElement('div');
  el.className = `toast ${kind}`;
  el.textContent = msg;
  $('#toasts').appendChild(el);
  setTimeout(() => el.remove(), kind === 'err' ? 6500 : 3800);
}

export function modal(html, { wide = false } = {}) {
  const back = $('#modal');
  back.innerHTML = `<div class="modal" style="${wide ? 'width:min(1100px,94vw)' : ''}"><button class="btn small close" data-close>✕</button>${html}</div>`;
  back.classList.add('show');
  const close = () => { back.classList.remove('show'); back.innerHTML = ''; };
  back.onclick = (e) => { if (e.target === back || e.target.closest('[data-close]')) close(); };
  return { el: back.firstElementChild, close };
}

export function confirmBox(title, body, ok = 'Confirm', danger = false) {
  return new Promise((resolve) => {
    const m = modal(`<h3>${esc(title)}</h3><p style="color:var(--muted);margin:8px 0 18px">${body}</p>
      <div style="display:flex;gap:8px;justify-content:flex-end"><button class="btn" data-close>Cancel</button>
      <button class="btn ${danger ? 'danger' : 'primary'}" id="cfmOk">${esc(ok)}</button></div>`);
    $('#cfmOk', m.el).onclick = () => { m.close(); resolve(true); };
    const back = $('#modal');
    const prev = back.onclick;
    back.onclick = (e) => { if (e.target === back || e.target.closest('[data-close]')) { resolve(false); } prev(e); };
  });
}

export function ctxMenu(x, y, items) {
  const m = $('#ctx');
  m.innerHTML = items
    .map((it, i) => (it === '-' ? '<hr>' : `<button data-i="${i}" class="${it.danger ? 'danger' : ''}" ${it.disabled ? 'disabled' : ''}>${esc(it.label)}</button>`))
    .join('');
  m.style.display = 'block';
  const w = m.offsetWidth, h = m.offsetHeight;
  m.style.left = `${Math.min(x, innerWidth - w - 8)}px`;
  m.style.top = `${Math.min(y, innerHeight - h - 8)}px`;
  m.onclick = (e) => {
    const b = e.target.closest('button[data-i]');
    if (!b) return;
    m.style.display = 'none';
    items[+b.dataset.i].run();
  };
}
document.addEventListener('click', (e) => { if (!e.target.closest('#ctx')) $('#ctx').style.display = 'none'; });

/**
 * Run a privileged operation. On "access denied" offer elevation:
 * Windows → relaunch through UAC; Linux → pkexec; macOS → admin prompt.
 */
export async function privileged(label, fn) {
  try {
    const r = await fn(false);
    toast(typeof r === 'string' ? r : `${label}: done`);
    return true;
  } catch (e) {
    if (!needsElevation(e)) { toast(`${label}: ${e}`, 'err'); return false; }
    const win = store.host?.platform === 'windows';
    const ok = await confirmBox(
      'Administrator rights required',
      `${esc(String(e))}<br><br>${win ? 'Restart Binnacle elevated through Windows UAC?' : store.host?.platform === 'macos' ? 'Retry with an administrator prompt?' : 'Retry through polkit (pkexec)?'}`,
      win ? 'Restart as administrator' : 'Retry elevated',
    );
    if (!ok) return false;
    try {
      if (win) { await call('relaunch_elevated'); return false; }
      const r = await fn(true);
      toast(typeof r === 'string' ? r : `${label}: done (elevated)`);
      return true;
    } catch (e2) { toast(`${label}: ${e2}`, 'err'); return false; }
  }
}

export function sortable(table, state, onChange) {
  table.querySelectorAll('th[data-k]').forEach((th) => {
    th.onclick = () => {
      const k = th.dataset.k;
      state.dir = state.key === k ? -state.dir : -1;
      state.key = k;
      onChange();
    };
  });
}

// IPC bridge to the Rust "Resource Management Service".
// Outside Tauri (plain browser / `npm run dev`) a clearly-labelled simulator
// is used so the UI can be developed — it is never used in the desktop app.
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export const native = isTauri();
let mock = null;

async function sim() {
  if (!mock) mock = await import('./mock.js');
  return mock;
}

export async function call(cmd, args = {}) {
  if (native) return invoke(cmd, args);
  return (await sim()).handle(cmd, args);
}

export async function on(event, cb) {
  if (native) return listen(event, (e) => cb(e.payload));
  return (await sim()).subscribe(event, cb);
}

/** True when an error string means "the OS denied this — elevation may help". */
export const needsElevation = (e) => /denied|permission|not permitted|ELEVATION_REQUIRED|EPERM|access/i.test(String(e));

// Thin bridge over Tauri 2 IPC commands and events.
const hasTauri = () => Boolean(window.__TAURI__?.core?.invoke);

export async function invoke(cmd, args = {}) {
  if (!hasTauri()) {
    throw new Error('This UI runs inside the lol-coach Tauri desktop app.');
  }
  return window.__TAURI__.core.invoke(cmd, args);
}

export async function listen(event, handler) {
  if (!window.__TAURI__?.event?.listen) return () => {};
  return window.__TAURI__.event.listen(event, (ev) => handler(ev.payload));
}

export async function openExternal(url) {
  if (window.__TAURI__?.opener?.openUrl) {
    return window.__TAURI__.opener.openUrl(url);
  }
  window.open(url, '_blank', 'noopener,noreferrer');
}

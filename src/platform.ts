/**
 * Тонкий слой над Tauri. Вне Tauri (npm run dev в обычном браузере) всё деградирует
 * до localStorage/fetch, чтобы UI можно было верстать без сборки Rust.
 */
import { invoke } from '@tauri-apps/api/core';
import { emit, listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow, LogicalSize } from '@tauri-apps/api/window';

export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export type ViewKind = 'widget' | 'settings';

export function currentView(): ViewKind {
  if (isTauri) return getCurrentWindow().label === 'settings' ? 'settings' : 'widget';
  return location.hash.includes('settings') ? 'settings' : 'widget';
}

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri) throw new Error(`Команда ${cmd} доступна только в приложении`);
  return invoke<T>(cmd, args);
}

export async function on<T>(event: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  if (!isTauri) return () => {};
  return listen<T>(event, (e) => cb(e.payload));
}

export async function broadcast(event: string, payload?: unknown) {
  if (isTauri) await emit(event, payload);
  else window.dispatchEvent(new CustomEvent(event, { detail: payload }));
}

export async function setWindowSize(w: number, h: number) {
  if (!isTauri) return;
  await getCurrentWindow().setSize(new LogicalSize(Math.ceil(w), Math.ceil(h)));
}

export async function startDrag() {
  if (isTauri) await getCurrentWindow().startDragging();
}

/** HTTP GET через Rust (без CORS, с таймаутами и белым списком хостов). */
export async function httpGet(url: string): Promise<string> {
  if (isTauri) return invoke<string>('http_get', { url });
  const r = await fetch(url);
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
  return r.text();
}

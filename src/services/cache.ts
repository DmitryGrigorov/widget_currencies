/**
 * Два уровня кэша:
 *  1) memo(key, ttl, fn) — TTL-кэш промисов в памяти + дедупликация параллельных запросов.
 *     С persist=true значение переживает перезапуск (localStorage) — для неизменяемых
 *     данных вроде архивных курсов ЦБ и спарклайнов.
 *  2) последние удачные котировки (loadQuotes/saveQuotes) — их виджет показывает сразу
 *     при старте и при сбоях сети.
 */
import type { QuoteMap } from '../types';

interface Entry { v: unknown; t: number }
const mem = new Map<string, Entry>();
const inflight = new Map<string, Promise<unknown>>();
const LS_PREFIX = 'qw:memo:';

export async function memo<T>(key: string, ttlMs: number, fn: () => Promise<T>, persist = false): Promise<T> {
  const now = Date.now();
  let e = mem.get(key);
  if (!e && persist) {
    const s = localStorage.getItem(LS_PREFIX + key);
    if (s) {
      try {
        e = JSON.parse(s) as Entry;
        mem.set(key, e);
      } catch { /* битая запись — игнорируем */ }
    }
  }
  if (e && now - e.t < ttlMs) return e.v as T;

  const running = inflight.get(key);
  if (running) return running as Promise<T>;

  const p = fn()
    .then((v) => {
      const entry = { v, t: Date.now() };
      mem.set(key, entry);
      if (persist) {
        try {
          localStorage.setItem(LS_PREFIX + key, JSON.stringify(entry));
        } catch {
          pruneMemo();
        }
      }
      return v;
    })
    .finally(() => inflight.delete(key));
  inflight.set(key, p);
  return p;
}

/** Если localStorage переполнен — выкидываем старые записи memo. */
function pruneMemo() {
  const keys = Object.keys(localStorage).filter((k) => k.startsWith(LS_PREFIX));
  keys
    .map((k) => ({ k, t: (JSON.parse(localStorage.getItem(k) || '{"t":0}') as Entry).t }))
    .sort((a, b) => a.t - b.t)
    .slice(0, Math.ceil(keys.length / 2))
    .forEach(({ k }) => localStorage.removeItem(k));
}

const QUOTES_KEY = 'qw:quotes:v1';

export function loadQuotes(): QuoteMap {
  try {
    return JSON.parse(localStorage.getItem(QUOTES_KEY) || '{}') as QuoteMap;
  } catch {
    return {};
  }
}

export function saveQuotes(q: QuoteMap) {
  try {
    localStorage.setItem(QUOTES_KEY, JSON.stringify(q));
  } catch { /* не критично */ }
}

export const QUOTES_STORAGE_KEY = QUOTES_KEY;

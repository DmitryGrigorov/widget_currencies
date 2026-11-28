import { httpGet } from '../platform';
import { t } from '../i18n';

/**
 * Защита от сбоев сети:
 *  - повтор с экспоненциальной задержкой для временных ошибок (таймаут, 5xx, 429);
 *  - «предохранитель» на хост: после серии ошибок хост временно не опрашивается,
 *    виджет показывает кэш, а не долбит упавший API.
 */
interface Breaker { fails: number; until: number }
const breakers = new Map<string, Breaker>();

export class NetError extends Error {
  constructor(message: string, public retryable: boolean) {
    super(message);
  }
}

function classify(e: unknown): NetError {
  const msg = e instanceof Error ? e.message : String(e);
  const m = /HTTP (\d{3})/.exec(msg);
  if (m) {
    const code = Number(m[1]);
    return new NetError(msg, code === 429 || code >= 500);
  }
  return new NetError(msg, true); // таймаут/обрыв/DNS
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function getText(url: string, retries = 2): Promise<string> {
  const host = new URL(url).host;
  const br = breakers.get(host);
  if (br && br.until > Date.now()) {
    throw new NetError(t('{h}: пауза после ошибок ({s} с)', { h: host, s: Math.ceil((br.until - Date.now()) / 1000) }), false);
  }
  let last: NetError | undefined;
  for (let attempt = 0; attempt <= retries; attempt++) {
    if (attempt > 0) await sleep(700 * 2 ** (attempt - 1) + Math.random() * 300);
    if (typeof navigator !== 'undefined' && navigator.onLine === false) {
      last = new NetError(t('нет подключения к сети'), true);
      break;
    }
    try {
      const text = await httpGet(url);
      breakers.delete(host);
      return text;
    } catch (e) {
      last = classify(e);
      if (!last.retryable) break;
    }
  }
  const fails = (br?.fails ?? 0) + 1;
  if (fails >= 2) {
    // 15 с, 30 с, 1 мин … максимум 5 мин
    breakers.set(host, { fails, until: Date.now() + Math.min(300_000, 15_000 * 2 ** (fails - 2)) });
  } else {
    breakers.set(host, { fails, until: 0 });
  }
  throw last ?? new NetError('unknown error', true);
}

export async function getJson<T>(url: string, retries?: number): Promise<T> {
  const text = await getText(url, retries);
  try {
    return JSON.parse(text) as T;
  } catch {
    throw new NetError(t('некорректный ответ сервера'), false);
  }
}

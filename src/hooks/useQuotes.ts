import { useCallback, useEffect, useRef, useState } from 'react';
import type { AppConfig, QuoteMap } from '../types';
import { loadQuotes, QUOTES_STORAGE_KEY, saveQuotes } from '../services/cache';
import { fetchQuotes, instrumentKey } from '../services/quotes';
import { on } from '../platform';

export interface QuotesStatus {
  loading: boolean;
  lastRun?: number;
  /** Сколько инструментов сейчас без свежих данных. */
  failed: number;
  offline: boolean;
}

/**
 * fetchEnabled=true — окно виджета: опрашивает API по таймеру и пишет кэш.
 * fetchEnabled=false — окно настроек: только читает общий кэш (localStorage общий
 * для окон одного приложения), чтобы превью не удваивало трафик.
 */
export function useQuotes(cfg: AppConfig | null, fetchEnabled: boolean) {
  const [quotes, setQuotes] = useState<QuoteMap>(loadQuotes);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [status, setStatus] = useState<QuotesStatus>({ loading: false, failed: 0, offline: !navigator.onLine });
  const quotesRef = useRef(quotes);
  const cfgRef = useRef(cfg);
  const running = useRef(false);
  cfgRef.current = cfg;

  const refresh = useCallback(async (force = false) => {
    const c = cfgRef.current;
    if (!c || running.current) return;
    running.current = true;
    setStatus((s) => ({ ...s, loading: true }));
    try {
      const r = await fetchQuotes(c.instruments, quotesRef.current, {
        spark: c.display.showSparkline,
        period: c.display.sparkPeriod,
        saveTraffic: c.update.saveTraffic,
        force,
      });
      quotesRef.current = r.quotes;
      setQuotes(r.quotes);
      setErrors(r.errors);
      saveQuotes(r.quotes);
      const failed = Object.keys(r.errors).length;
      setStatus({ loading: false, lastRun: Date.now(), failed, offline: !navigator.onLine || (failed > 0 && failed === r.requested) });
    } catch {
      setStatus((s) => ({ ...s, loading: false }));
    } finally {
      running.current = false;
    }
  }, []);

  const instKey = cfg
    ? `${cfg.instruments.map(instrumentKey).join(',')}|${cfg.display.showSparkline}|${cfg.display.sparkPeriod}`
    : '';
  const interval = cfg?.update.intervalSec ?? 60;

  // Таймер автообновления; при смене списка тикеров — сразу запрос.
  useEffect(() => {
    if (!fetchEnabled || !instKey) return;
    void refresh(true);
    const id = window.setInterval(() => void refresh(), interval * 1000);
    return () => window.clearInterval(id);
  }, [fetchEnabled, instKey, interval, refresh]);

  // «Обновить котировки сейчас» из трея/настроек, возврат сети, пробуждение ПК.
  useEffect(() => {
    if (!fetchEnabled) return;
    const un = on('refresh-quotes', () => void refresh(true));
    const online = () => void refresh(true);
    const offline = () => setStatus((s) => ({ ...s, offline: true }));
    const visible = () => document.visibilityState === 'visible' && void refresh();
    window.addEventListener('online', online);
    window.addEventListener('offline', offline);
    window.addEventListener('refresh-quotes', online);
    document.addEventListener('visibilitychange', visible);
    return () => {
      un.then((f) => f());
      window.removeEventListener('online', online);
      window.removeEventListener('offline', offline);
      window.removeEventListener('refresh-quotes', online);
      document.removeEventListener('visibilitychange', visible);
    };
  }, [fetchEnabled, refresh]);

  // Окно настроек: подхватываем свежие котировки, которые записал виджет.
  useEffect(() => {
    if (fetchEnabled) return;
    const onStorage = (e: StorageEvent) => {
      if (e.key === QUOTES_STORAGE_KEY) setQuotes(loadQuotes());
    };
    window.addEventListener('storage', onStorage);
    return () => window.removeEventListener('storage', onStorage);
  }, [fetchEnabled]);

  // В превью время статуса — время последней котировки из общего кэша.
  if (!fetchEnabled) {
    const last = Math.max(0, ...Object.values(quotes).map((q) => q.fetchedAt));
    return { quotes, errors, status: { ...status, lastRun: last || undefined }, refresh };
  }
  return { quotes, errors, status, refresh };
}

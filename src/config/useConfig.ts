import { useCallback, useEffect, useRef, useState } from 'react';
import type { AppConfig } from '../types';
import { call, currentView, isTauri, on } from '../platform';
import { defaultConfig, mergeConfig } from './defaults';

const LS_KEY = 'quotes-widget:config';

async function loadRaw(): Promise<unknown> {
  if (isTauri) return call<unknown>('get_config');
  const s = localStorage.getItem(LS_KEY);
  return s ? JSON.parse(s) : null;
}

export async function persistConfig(cfg: AppConfig) {
  if (isTauri) await call('save_config', { config: cfg });
  else localStorage.setItem(LS_KEY, JSON.stringify(cfg));
}

/**
 * Конфиг живёт в config.json (Rust). Любое окно может его менять: изменения сохраняются
 * с debounce, Rust рассылает событие config-changed — так работает Live Preview.
 */
export function useConfig() {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const timer = useRef<number>();

  useEffect(() => {
    let alive = true;
    loadRaw()
      .then((raw) => {
        if (!alive) return;
        const cfg = raw ? mergeConfig(raw) : defaultConfig();
        setConfig(cfg);
        if (!raw) void persistConfig(cfg); // первый запуск — создаём config.json
      })
      .catch(() => alive && setConfig(defaultConfig()));

    const self = currentView();
    const offs: Array<Promise<() => void>> = [
      on<{ source?: string; config?: unknown } | null>('config-changed', (p) => {
        if (!p || typeof p !== 'object' || !('config' in p)) return;
        if (p.source === self) return; // эхо нашего же сохранения — состояние уже новее
        setConfig(mergeConfig(p.config));
      }),
    ];
    const onStorage = (e: StorageEvent) => {
      if (e.key === LS_KEY && e.newValue) setConfig(mergeConfig(JSON.parse(e.newValue)));
    };
    if (!isTauri) window.addEventListener('storage', onStorage);
    return () => {
      alive = false;
      offs.forEach((p) => p.then((f) => f()));
      window.removeEventListener('storage', onStorage);
    };
  }, []);

  const update = useCallback((fn: (draft: AppConfig) => AppConfig) => {
    setConfig((prev) => {
      if (!prev) return prev;
      const next = fn(prev);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => void persistConfig(next), 200);
      return next;
    });
  }, []);

  /** Удобный сеттер для одной секции: set('layout', { gap: 8 }). */
  const set = useCallback(
    <K extends Exclude<keyof AppConfig, 'version' | 'instruments'>>(section: K, patch: Partial<AppConfig[K]>) =>
      update((c) => ({ ...c, [section]: { ...c[section], ...patch } })),
    [update],
  );

  return { config, update, set, replace: (c: AppConfig) => update(() => c) };
}

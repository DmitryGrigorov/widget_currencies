import { useEffect, useState, type RefObject } from 'react';
import { call, isTauri, setWindowSize } from '../platform';

/** Окно виджета всегда ровно по размеру содержимого (плюс поля под тень). */
export function useAutoSize(ref: RefObject<HTMLElement>, enabled: boolean) {
  useEffect(() => {
    const el = ref.current;
    if (!el || !enabled) return;
    let raf = 0;
    const ro = new ResizeObserver(() => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        const r = el.getBoundingClientRect();
        void setWindowSize(Math.max(r.width, 60), Math.max(r.height, 40));
      });
    });
    ro.observe(el);
    return () => {
      ro.disconnect();
      cancelAnimationFrame(raf);
    };
  }, [ref, enabled]);
}

/**
 * Режим «призрака»: в заблокированном (click-through) режиме webview не получает
 * событий мыши, поэтому положение курсора опрашивается у Rust.
 */
export function useCursorOver(enabled: boolean) {
  const [over, setOver] = useState(false);
  useEffect(() => {
    if (!enabled || !isTauri) {
      setOver(false);
      return;
    }
    const id = window.setInterval(() => {
      call<boolean>('cursor_over_widget').then(setOver).catch(() => {});
    }, 180);
    return () => window.clearInterval(id);
  }, [enabled]);
  return over;
}

export function useSystemDark() {
  const mq = window.matchMedia('(prefers-color-scheme: dark)');
  const [dark, setDark] = useState(mq.matches);
  useEffect(() => {
    const fn = (e: MediaQueryListEvent) => setDark(e.matches);
    mq.addEventListener('change', fn);
    return () => mq.removeEventListener('change', fn);
  }, [mq]);
  return dark;
}

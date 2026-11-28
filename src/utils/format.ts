import type { AppConfig, Instrument } from '../types';
import { dateLocale, t } from '../i18n';

const SYMBOLS: Record<string, { s: string; prefix: boolean }> = {
  RUB: { s: '₽', prefix: false },
  USD: { s: '$', prefix: true },
  EUR: { s: '€', prefix: true },
  GBP: { s: '£', prefix: true },
  CNY: { s: '¥', prefix: false },
  JPY: { s: '¥', prefix: true },
  KZT: { s: '₸', prefix: false },
  TRY: { s: '₺', prefix: false },
  UAH: { s: '₴', prefix: false },
  INR: { s: '₹', prefix: true },
  BYN: { s: 'Br', prefix: false },
  HKD: { s: 'HK$', prefix: true },
  AMD: { s: '֏', prefix: false },
  GEL: { s: '₾', prefix: false },
};

const fmtCache = new Map<string, Intl.NumberFormat>();
function nf(locale: string, d: number) {
  const k = `${locale}:${d}`;
  let f = fmtCache.get(k);
  if (!f) {
    f = new Intl.NumberFormat(locale === 'ru' ? 'ru-RU' : 'en-US', {
      minimumFractionDigits: d,
      maximumFractionDigits: d,
    });
    fmtCache.set(k, f);
  }
  return f;
}

const MINUS = '−'; // типографский минус той же ширины, что и плюс

export function formatNumber(v: number, d: number, locale: string) {
  return nf(locale, d).format(Math.abs(v));
}

export function formatPrice(v: number, currency: string, d: number, locale: string, withSymbol = true) {
  const n = (v < 0 ? MINUS : '') + formatNumber(v, d, locale);
  if (!withSymbol) return n;
  const sym = SYMBOLS[currency];
  if (!sym) return `${n} ${currency}`;
  return sym.prefix ? `${sym.s}${n}` : `${n} ${sym.s}`;
}

const sign = (v: number) => (v > 0 ? '+' : v < 0 ? MINUS : '');

export function formatChange(v: number, d: number, locale: string) {
  return sign(v) + formatNumber(v, d, locale);
}

export function formatPct(v: number, locale: string) {
  return `${sign(v)}${formatNumber(v, 2, locale)}%`;
}

/** Точность: своя у инструмента → по умолчанию для группы; мелкие цены получают больше знаков. */
export function decimalsFor(i: Instrument, cfg: AppConfig, price?: number) {
  if (i.decimals !== undefined && i.decimals !== null) return i.decimals;
  const base = i.group === 'fx' ? cfg.display.decimalsFx : i.group === 'crypto' ? cfg.display.decimalsCrypto : cfg.display.decimalsStock;
  if (price !== undefined && Math.abs(price) < 1 && price !== 0) return Math.max(base, 4);
  if (price !== undefined && Math.abs(price) < 10 && i.group === 'crypto') return Math.max(base, 2);
  return base;
}

export const displayName = (i: Instrument) => (i.displayName?.trim() ? t(i.displayName.trim()) : i.title ? t(i.title) : i.ticker);

export function formatClock(ts: number) {
  const d = new Date(ts);
  const sameDay = new Date().toDateString() === d.toDateString();
  return sameDay
    ? d.toLocaleTimeString(dateLocale(), { hour: '2-digit', minute: '2-digit', second: '2-digit' })
    : d.toLocaleString(dateLocale(), { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' });
}

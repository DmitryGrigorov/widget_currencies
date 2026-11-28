import type { AppConfig, Group, Instrument, Source } from '../types';

export const uid = () => Math.random().toString(36).slice(2, 10);

export function makeInstrument(p: Omit<Instrument, 'id'>): Instrument {
  return { id: uid(), ...p };
}

const fx = (pair: string, title: string) =>
  makeInstrument({ source: 'cbr', group: 'fx', symbol: pair, ticker: pair, title });
const ru = (secid: string, title: string, displayName?: string) =>
  makeInstrument({ source: 'moex', group: 'ru', symbol: secid, ticker: secid, title, displayName, market: 'shares', board: 'TQBR' });
const us = (sym: string, title: string) =>
  makeInstrument({ source: 'yahoo', group: 'us', symbol: sym, ticker: sym, title });
const cg = (id: string, ticker: string, title: string) =>
  makeInstrument({ source: 'coingecko', group: 'crypto', symbol: id, ticker, title, vs: 'usd' });

export function defaultInstruments(): Instrument[] {
  return [
    fx('USD/RUB', 'Доллар США'),
    fx('EUR/RUB', 'Евро'),
    fx('CNY/RUB', 'Китайский юань'),
    ru('SBER', 'Сбербанк', 'Сбер'),
    ru('GAZP', 'Газпром'),
    ru('LKOH', 'Лукойл'),
    ru('YDEX', 'Яндекс'),
    us('AAPL', 'Apple Inc.'),
    us('NVDA', 'NVIDIA Corporation'),
    us('SPY', 'SPDR S&P 500 ETF'),
    cg('bitcoin', 'BTC', 'Bitcoin'),
  ];
}

export function defaultConfig(): AppConfig {
  return {
    version: 1,
    instruments: defaultInstruments(),
    display: {
      decimalsStock: 2,
      decimalsFx: 4,
      decimalsCrypto: 0,
      showSparkline: true,
      sparkPeriod: 'day',
      showChangePct: true,
      showChangeAbs: false,
      changeStyle: 'chip',
      showTicker: true,
      showCurrency: true,
      showFooter: true,
      numberLocale: 'ru',
      language: 'ru',
    },
    appearance: {
      mode: 'system',
      seed: '#3F51B5',
      trend: 'pastel',
      upColor: '#2E7D32',
      downColor: '#C62828',
      bgOpacity: 72,
      textOpacity: 100,
      blur: 0,
      textShadow: 35,
      glass: 'none',
      cardShadow: true,
    },
    typography: {
      family: 'Roboto',
      tickerSize: 13,
      tickerWeight: 500,
      priceSize: 15,
      priceWeight: 500,
      changeSize: 12,
      changeWeight: 600,
    },
    layout: {
      mode: 'list',
      grouping: 'blocks',
      padding: 14,
      gap: 6,
      radius: 24,
      columns: 3,
      tickerWidth: 720,
      tickerAnimate: true,
      tickerSpeed: 40,
    },
    update: { intervalSec: 60, saveTraffic: true },
    window: { locked: false, level: 'top', ghost: false, ghostOpacity: 25 },
  };
}

export const GROUP_LABELS: Record<Group, string> = {
  fx: 'Валюты',
  ru: 'Акции РФ (₽)',
  us: 'Акции США ($)',
  crypto: 'Криптовалюты',
};

export const GROUP_ORDER: Group[] = ['fx', 'ru', 'us', 'crypto'];

export const SOURCE_LABELS: Record<Source, string> = {
  cbr: 'ЦБ РФ',
  moex: 'Мосбиржа',
  yahoo: 'Yahoo Finance',
  coingecko: 'CoinGecko',
};

/** Глубокое слияние: недостающие поля старого/импортированного конфига берутся из defaults. */
export function mergeConfig(raw: unknown): AppConfig {
  const def = defaultConfig();
  if (!raw || typeof raw !== 'object') return def;
  const r = raw as Partial<AppConfig>;
  const pick = <K extends keyof AppConfig>(k: K) =>
    ({ ...(def[k] as object), ...((r[k] as object) ?? {}) }) as AppConfig[K];
  return {
    version: 1,
    instruments: Array.isArray(r.instruments)
      ? r.instruments.filter((i) => i && i.source && i.symbol).map((i) => ({ ...i, id: i.id || uid() }))
      : def.instruments,
    display: pick('display'),
    appearance: pick('appearance'),
    typography: pick('typography'),
    layout: pick('layout'),
    update: pick('update'),
    window: pick('window'),
  };
}

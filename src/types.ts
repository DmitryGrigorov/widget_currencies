export type Source = 'cbr' | 'moex' | 'yahoo' | 'coingecko';
export type Group = 'fx' | 'ru' | 'us' | 'crypto';

/** Инструмент, который пользователь добавил в виджет. */
export interface Instrument {
  id: string;
  source: Source;
  group: Group;
  /** cbr: 'USD/RUB'; moex: 'SBER'; yahoo: 'AAPL'; coingecko: 'bitcoin' */
  symbol: string;
  /** Тикер для отображения (BTC вместо bitcoin). */
  ticker: string;
  /** Полное название из источника. */
  title: string;
  /** Своё короткое имя («Сбер» вместо SBER). */
  displayName?: string;
  /** null/undefined — точность по умолчанию для группы. */
  decimals?: number | null;
  /** MOEX: рынок и режим торгов. */
  market?: 'shares' | 'index';
  board?: string;
  /** CoinGecko: валюта котировки. */
  vs?: 'usd' | 'rub';
}

export type MarketState = 'open' | 'closed' | 'pre' | 'post' | 'na';

/** Нормализованная котировка — одинаковая для всех источников. */
export interface Quote {
  price: number;
  change: number;
  changePct: number;
  /** ISO-код валюты цены: RUB, USD, KZT… */
  currency: string;
  spark?: number[];
  /** Время котировки на бирже/в источнике, мс. */
  updatedAt: number;
  /** Когда мы её получили, мс. */
  fetchedAt: number;
  market: MarketState;
  /** Данные из кэша: последний запрос завершился ошибкой. */
  stale?: boolean;
  error?: string;
}

export type QuoteMap = Record<string, Quote>;

export type ThemeMode = 'light' | 'dark' | 'system';
export type TrendPalette = 'classic' | 'pastel' | 'mono' | 'custom';
export type Glass = 'none' | 'acrylic' | 'blur' | 'mica';
export type LayoutMode = 'list' | 'table' | 'ticker' | 'grid';
export type Grouping = 'none' | 'blocks' | 'tabs';
export type WindowLevel = 'top' | 'normal' | 'desktop';

export interface AppConfig {
  version: 1;
  instruments: Instrument[];
  display: {
    decimalsStock: number;
    decimalsFx: number;
    decimalsCrypto: number;
    showSparkline: boolean;
    sparkPeriod: 'day' | 'week';
    showChangePct: boolean;
    showChangeAbs: boolean;
    changeStyle: 'chip' | 'text';
    showTicker: boolean;
    showCurrency: boolean;
    showFooter: boolean;
    numberLocale: 'ru' | 'en';
    /** Язык интерфейса виджета, настроек и трея. */
    language: 'ru' | 'en';
  };
  appearance: {
    mode: ThemeMode;
    seed: string;
    trend: TrendPalette;
    upColor: string;
    downColor: string;
    /** 0..100 — непрозрачность фона карточки. 0 = только «парящие» цифры. */
    bgOpacity: number;
    /** 20..100 */
    textOpacity: number;
    /** 0..40 px — CSS backdrop-filter внутри карточки. */
    blur: number;
    /** 0..100 — сила тени под текстом. */
    textShadow: number;
    /** Нативное стекло Windows под окном. */
    glass: Glass;
    cardShadow: boolean;
  };
  typography: {
    family: string;
    tickerSize: number;
    tickerWeight: number;
    priceSize: number;
    priceWeight: number;
    changeSize: number;
    changeWeight: number;
  };
  layout: {
    mode: LayoutMode;
    grouping: Grouping;
    padding: number;
    gap: number;
    radius: number;
    columns: number;
    tickerWidth: number;
    tickerAnimate: boolean;
    tickerSpeed: number;
  };
  update: {
    intervalSec: number;
    saveTraffic: boolean;
  };
  window: {
    locked: boolean;
    level: WindowLevel;
    ghost: boolean;
    ghostOpacity: number;
  };
}

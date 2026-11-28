/**
 * Yahoo Finance (неофициальный публичный chart API v8). Работает без ключа, но:
 *  - нужен браузерный User-Agent (его ставит Rust-клиент);
 *  - один запрос на тикер, поэтому параллелим не больше 4 и кэшируем;
 *  - query1 и query2 — взаимные резервы.
 */
import type { MarketState } from '../../types';
import { memo } from '../cache';
import { getJson } from '../net';
import { downsample, instrumentKey, mapLimit, num, pctOf, type Provider, type QuoteCore, type SearchHit } from './common';
import { t } from '../../i18n';

const HOSTS = ['https://query1.finance.yahoo.com', 'https://query2.finance.yahoo.com'];

interface Period { start: number; end: number }
interface ChartResult {
  meta: {
    currency?: string;
    symbol: string;
    instrumentType?: string;
    regularMarketPrice?: number;
    chartPreviousClose?: number;
    previousClose?: number;
    regularMarketTime?: number;
    currentTradingPeriod?: { pre?: Period; regular?: Period; post?: Period };
  };
  indicators?: { quote?: Array<{ close?: Array<number | null> }> };
}
interface ChartResponse { chart: { result?: ChartResult[] | null; error?: { description?: string } | null } }

async function yget<T>(path: string): Promise<T> {
  let lastErr: unknown;
  for (const host of HOSTS) {
    try {
      return await getJson<T>(host + path, 1);
    } catch (e) {
      lastErr = e;
    }
  }
  throw lastErr;
}

async function chart(symbol: string, range: string, interval: string, ttl: number): Promise<ChartResult> {
  const path = `/v8/finance/chart/${encodeURIComponent(symbol)}?range=${range}&interval=${interval}&includePrePost=false`;
  return memo(`yahoo:${path}`, ttl, async () => {
    const r = await yget<ChartResponse>(path);
    const res = r.chart.result?.[0];
    if (!res) throw new Error(r.chart.error?.description ?? t('тикер не найден'));
    return res;
  });
}

function marketState(meta: ChartResult['meta']): MarketState {
  if (meta.instrumentType === 'CRYPTOCURRENCY') return 'open';
  const p = meta.currentTradingPeriod;
  const now = Date.now() / 1000;
  const inside = (x?: Period) => !!x && now >= x.start && now < x.end;
  if (inside(p?.regular)) return 'open';
  if (inside(p?.pre)) return 'pre';
  if (inside(p?.post)) return 'post';
  return p ? 'closed' : 'na';
}

const closes = (r: ChartResult) =>
  downsample((r.indicators?.quote?.[0]?.close ?? []).filter((x): x is number => typeof x === 'number'));

export const yahooProvider: Provider = async (list, opts) => {
  const res: Record<string, QuoteCore> = {};
  const settled = await mapLimit(list, 4, async (i) => {
    const day = await chart(i.symbol, '1d', '5m', 10_000);
    const m = day.meta;
    const price = num(m.regularMarketPrice);
    if (price === undefined) return;
    // при range=1d chartPreviousClose — закрытие предыдущей сессии
    const prev = num(m.chartPreviousClose) ?? num(m.previousClose) ?? price;
    let spark: number[] | undefined;
    if (opts.spark) {
      spark = opts.period === 'day'
        ? closes(day)
        : await chart(i.symbol, '5d', '30m', 15 * 60_000).then(closes).catch(() => closes(day));
    }
    res[instrumentKey(i)] = {
      price,
      change: price - prev,
      changePct: pctOf(price - prev, prev),
      currency: m.currency?.toUpperCase() ?? 'USD',
      spark,
      updatedAt: (m.regularMarketTime ?? Date.now() / 1000) * 1000,
      market: marketState(m),
    };
  });
  if (settled.length && settled.every((s) => s.status === 'rejected')) {
    throw (settled[0] as PromiseRejectedResult).reason;
  }
  return res;
};

interface SearchResponse {
  quotes?: Array<{ symbol?: string; shortname?: string; longname?: string; quoteType?: string; exchDisp?: string }>;
}
const ALLOWED = new Set(['EQUITY', 'ETF', 'INDEX', 'MUTUALFUND', 'CRYPTOCURRENCY', 'CURRENCY', 'FUTURE']);

export async function searchYahoo(q: string): Promise<SearchHit[]> {
  if (!q.trim()) return [];
  const path = `/v1/finance/search?q=${encodeURIComponent(q.trim())}&quotesCount=15&newsCount=0&listsCount=0`;
  const r = await memo(`yahoo:${path}`, 600_000, () => yget<SearchResponse>(path));
  return (r.quotes ?? [])
    .filter((x) => x.symbol && ALLOWED.has(x.quoteType ?? ''))
    .map((x) => {
      const group = x.quoteType === 'CRYPTOCURRENCY' ? 'crypto' : x.quoteType === 'CURRENCY' ? 'fx' : 'us';
      const title = x.longname || x.shortname || x.symbol!;
      return {
        label: x.symbol!,
        sub: `${title} · ${x.exchDisp ?? x.quoteType}`,
        instrument: { source: 'yahoo' as const, group, symbol: x.symbol!, ticker: x.symbol!.replace(/-USD$/, ''), title },
      };
    });
}

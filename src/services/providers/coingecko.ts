/**
 * CoinGecko public API: один запрос /coins/markets отдаёт цены, изменение за 24 ч
 * и 7-дневный спарклайн сразу для всех монет. Бесплатный лимит небольшой,
 * поэтому кэшируем минимум на 55 секунд даже при интервале 15 с.
 */
import type { Instrument } from '../../types';
import { memo } from '../cache';
import { getJson } from '../net';
import { downsample, instrumentKey, num, type Provider, type QuoteCore, type SearchHit } from './common';

const BASE = 'https://api.coingecko.com/api/v3';

interface Market {
  id: string;
  current_price?: number;
  price_change_24h?: number;
  price_change_percentage_24h?: number;
  last_updated?: string;
  sparkline_in_7d?: { price?: number[] };
}

export const coingeckoProvider: Provider = async (list, opts) => {
  const res: Record<string, QuoteCore> = {};
  const byVs = new Map<string, Instrument[]>();
  for (const i of list) byVs.set(i.vs ?? 'usd', [...(byVs.get(i.vs ?? 'usd') ?? []), i]);

  for (const [vs, items] of byVs) {
    const ids = [...new Set(items.map((i) => i.symbol))].sort().join(',');
    const url = `${BASE}/coins/markets?vs_currency=${vs}&ids=${encodeURIComponent(ids)}&sparkline=true&price_change_percentage=24h`;
    const data = await memo(url, 55_000, () => getJson<Market[]>(url, 1));
    for (const m of data) {
      const price = num(m.current_price);
      if (price === undefined) continue;
      const spark7d = m.sparkline_in_7d?.price ?? [];
      for (const i of items.filter((x) => x.symbol === m.id)) {
        res[instrumentKey(i)] = {
          price,
          change: num(m.price_change_24h) ?? 0,
          changePct: num(m.price_change_percentage_24h) ?? 0,
          currency: vs.toUpperCase(),
          spark: opts.spark ? downsample(opts.period === 'day' ? spark7d.slice(-24) : spark7d) : undefined,
          updatedAt: m.last_updated ? Date.parse(m.last_updated) : Date.now(),
          market: 'open', // крипторынок 24/7
        };
      }
    }
  }
  return res;
};

interface SearchResponse { coins?: Array<{ id: string; name: string; symbol: string; market_cap_rank?: number | null }> }

export async function searchCoingecko(q: string): Promise<SearchHit[]> {
  if (q.trim().length < 2) return [];
  const url = `${BASE}/search?query=${encodeURIComponent(q.trim())}`;
  const r = await memo(url, 600_000, () => getJson<SearchResponse>(url, 1));
  return (r.coins ?? []).slice(0, 15).map((c) => ({
    label: `${c.symbol.toUpperCase()}/USD`,
    sub: `${c.name}${c.market_cap_rank ? ` · #${c.market_cap_rank}` : ''}`,
    instrument: { source: 'coingecko', group: 'crypto', symbol: c.id, ticker: c.symbol.toUpperCase(), title: c.name, vs: 'usd' },
  }));
}

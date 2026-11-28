/**
 * Московская биржа, публичный ISS API (iss.moex.com). Без подписки данные идут
 * с задержкой ~15 минут — это ограничение биржи.
 * Один запрос на режим торгов (TQBR, SNDX…) отдаёт котировки сразу всех бумаг.
 */
import type { Instrument, MarketState } from '../../types';
import { memo } from '../cache';
import { getJson } from '../net';
import {
  daysAgo, downsample, instrumentKey, isoDate, mapLimit, num, pctOf,
  type Provider, type QuoteCore, type SearchHit,
} from './common';
import { t } from '../../i18n';

const BASE = 'https://iss.moex.com/iss';

interface Table { columns: string[]; data: unknown[][] }
type Row = Record<string, unknown>;

const rows = (t?: Table): Row[] =>
  (t?.data ?? []).map((r) => Object.fromEntries(t!.columns.map((c, i) => [c, r[i]])));

/** Время Москвы (UTC+3, без перехода на летнее время). */
function moscowNow() {
  const d = new Date(Date.now() + 3 * 3_600_000);
  return { day: d.getUTCDay(), minutes: d.getUTCHours() * 60 + d.getUTCMinutes() };
}

/** Расписание фондового рынка: утренняя + основная + вечерняя сессии 06:50–23:50 МСК. */
export function moexSchedule(): MarketState {
  const { day, minutes } = moscowNow();
  if (day === 0 || day === 6) return minutes >= 600 && minutes < 1140 ? 'open' : 'closed'; // сессии выходного дня
  return minutes >= 410 && minutes < 1430 ? 'open' : 'closed';
}

const parseMsk = (date?: unknown, time?: unknown) =>
  typeof date === 'string' && typeof time === 'string'
    ? Date.parse(`${date.slice(0, 10)}T${time}+03:00`)
    : Date.now();

async function board(market: string, boardId: string, secids: string[]) {
  const url =
    `${BASE}/engines/stock/markets/${market}/boards/${boardId}/securities.json` +
    `?securities=${secids.map(encodeURIComponent).join(',')}&iss.meta=off&iss.only=securities,marketdata`;
  return memo(url, 10_000, () => getJson<{ securities: Table; marketdata: Table }>(url));
}

async function candles(i: Instrument, period: 'day' | 'week'): Promise<number[]> {
  const market = i.market ?? 'shares';
  const interval = period === 'day' ? 10 : 60;
  const from = isoDate(daysAgo(period === 'day' ? 6 : 8));
  const url =
    `${BASE}/engines/stock/markets/${market}/boards/${i.board ?? 'TQBR'}/securities/${encodeURIComponent(i.symbol)}` +
    `/candles.json?interval=${interval}&from=${from}&iss.meta=off&iss.reverse=true&candles.columns=close,begin`;
  return memo(url, period === 'day' ? 120_000 : 20 * 60_000, async () => {
    const data = rows((await getJson<{ candles: Table }>(url, 1)).candles); // новые сверху
    if (!data.length) return [];
    const lastDay = String(data[0].begin).slice(0, 10);
    const picked = period === 'day' ? data.filter((r) => String(r.begin).startsWith(lastDay)) : data;
    return downsample(picked.reverse().map((r) => Number(r.close)));
  });
}

export const moexProvider: Provider = async (list, opts) => {
  const res: Record<string, QuoteCore> = {};
  const groups = new Map<string, Instrument[]>();
  for (const i of list) {
    const k = `${i.market ?? 'shares'}|${i.board ?? 'TQBR'}`;
    groups.set(k, [...(groups.get(k) ?? []), i]);
  }

  const settled = await Promise.allSettled(
    [...groups.entries()].map(async ([k, items]) => {
      const [market, boardId] = k.split('|');
      const data = await board(market, boardId, items.map((i) => i.symbol));
      const sec = new Map(rows(data.securities).map((r) => [r.SECID, r]));
      for (const md of rows(data.marketdata)) {
        const inst = items.find((i) => i.symbol === md.SECID);
        if (!inst) continue;
        const s = sec.get(md.SECID) ?? {};
        let price: number | undefined;
        let prev: number | undefined;
        let market_: MarketState;
        if (market === 'index') {
          price = num(md.CURRENTVALUE) ?? num(md.LASTVALUE);
          prev = num(md.LASTVALUE);
          market_ = moexSchedule();
        } else {
          price = num(md.LAST) ?? num(md.LCURRENTPRICE) ?? num(md.MARKETPRICE) ?? num(s.PREVPRICE);
          prev = num(s.PREVPRICE) ?? (price !== undefined && num(md.CHANGE) !== undefined ? price - num(md.CHANGE)! : undefined);
          market_ = md.TRADINGSTATUS === 'T' ? 'open' : md.TRADINGSTATUS ? 'closed' : moexSchedule();
        }
        if (price === undefined) continue;
        const change = prev !== undefined ? price - prev : 0;
        res[instrumentKey(inst)] = {
          price,
          change,
          changePct: prev ? pctOf(change, prev) : 0,
          currency: 'RUB',
          updatedAt: parseMsk(md.SYSTIME ?? md.TRADEDATE, md.UPDATETIME ?? md.TIME),
          market: market_,
        };
      }
    }),
  );
  // Если не ответил ни один режим торгов — это сбой источника целиком.
  if (settled.length && settled.every((s) => s.status === 'rejected')) {
    throw (settled[0] as PromiseRejectedResult).reason;
  }

  if (opts.spark) {
    const withQuote = list.filter((i) => res[instrumentKey(i)]);
    const sparks = await mapLimit(withQuote, 4, (i) => candles(i, opts.period));
    sparks.forEach((s, idx) => {
      if (s.status === 'fulfilled' && s.value.length > 1) res[instrumentKey(withQuote[idx])].spark = s.value;
    });
  }
  return res;
};

const SHARE_BOARDS = new Set(['TQBR', 'TQTF', 'TQPI', 'TQIF', 'TQTD']);
const SHARE_GROUPS = new Set(['stock_shares', 'stock_dr', 'stock_ppif', 'stock_etf']);
const INDEX_BOARDS = new Set(['SNDX', 'RTSI']);

export async function searchMoex(q: string): Promise<SearchHit[]> {
  if (q.trim().length < 2) return [];
  const url =
    `${BASE}/securities.json?q=${encodeURIComponent(q.trim())}&is_trading=1&iss.meta=off&limit=60` +
    `&securities.columns=secid,shortname,name,group,primary_boardid,is_traded`;
  const data = rows((await memo(url, 600_000, () => getJson<{ securities: Table }>(url))).securities);
  const hits: SearchHit[] = [];
  for (const r of data) {
    const boardId = String(r.primary_boardid);
    const group = String(r.group);
    const isShare = SHARE_GROUPS.has(group) && SHARE_BOARDS.has(boardId);
    const isIndex = group === 'stock_index' && INDEX_BOARDS.has(boardId);
    if (!isShare && !isIndex) continue;
    hits.push({
      label: String(r.secid),
      sub: `${r.shortname} · ${isIndex ? t('индекс') : boardId}`,
      instrument: {
        source: 'moex', group: 'ru', symbol: String(r.secid), ticker: String(r.secid),
        title: String(r.shortname || r.name), market: isIndex ? 'index' : 'shares', board: boardId,
      },
    });
  }
  return hits.slice(0, 25);
}

/**
 * Официальные курсы ЦБ РФ (зеркало cbr-xml-daily.ru).
 * Пара A/B считается кросс-курсом через рубль: USD/KZT = (USD→RUB) / (KZT→RUB).
 * Спарклайн — история официальных курсов по цепочке PreviousURL (архивы неизменны,
 * поэтому кэшируются навсегда).
 */
import { memo } from '../cache';
import { getJson } from '../net';
import { instrumentKey, type Provider, type QuoteCore, type SearchHit } from './common';

const DAILY = 'https://www.cbr-xml-daily.ru/daily_json.js';
const HISTORY_POINTS = 12;

interface Valute { CharCode: string; Nominal: number; Name: string; Value: number; Previous: number }
interface Daily { Date: string; PreviousURL?: string; Valute: Record<string, Valute> }

const daily = () => memo('cbr:daily', 10 * 60_000, () => getJson<Daily>(DAILY));
const archive = (url: string) => memo(`cbr:${url}`, 365 * 86_400_000, () => getJson<Daily>(url, 1), true);

function rubPer(d: Daily, code: string, previous = false): number {
  if (code === 'RUB') return 1;
  const v = d.Valute[code];
  if (!v) return NaN;
  return (previous ? v.Previous : v.Value) / v.Nominal;
}

export function parsePair(symbol: string): [string, string] {
  const [a, b = 'RUB'] = symbol.toUpperCase().split(/[/\s-]+/);
  return [a, b];
}

function pairRate(d: Daily, symbol: string, previous = false) {
  const [a, b] = parsePair(symbol);
  return rubPer(d, a, previous) / rubPer(d, b, previous);
}

async function history(d: Daily): Promise<Daily[]> {
  return memo(`cbr:hist:${d.Date}`, 6 * 3_600_000, async () => {
    const out: Daily[] = [d];
    let url = d.PreviousURL;
    while (out.length < HISTORY_POINTS && url) {
      const full = url.startsWith('//') ? `https:${url}` : url;
      try {
        const a = await archive(full);
        out.push(a);
        url = a.PreviousURL;
      } catch {
        break; // нет архива — рисуем то, что есть
      }
    }
    return out.reverse();
  });
}

export const cbrProvider: Provider = async (list, opts) => {
  const d = await daily();
  const hist = opts.spark ? await history(d).catch(() => [d]) : [];
  const res: Record<string, QuoteCore> = {};
  for (const i of list) {
    const price = pairRate(d, i.symbol);
    const prev = pairRate(d, i.symbol, true);
    if (!Number.isFinite(price)) continue;
    const change = Number.isFinite(prev) ? price - prev : 0;
    res[instrumentKey(i)] = {
      price,
      change,
      changePct: prev ? (change / prev) * 100 : 0,
      currency: parsePair(i.symbol)[1],
      spark: opts.spark ? hist.map((h) => pairRate(h, i.symbol)).filter(Number.isFinite) : undefined,
      updatedAt: Date.parse(d.Date),
      market: 'na', // официальный курс устанавливается раз в день
    };
  }
  return res;
};

export async function searchCbr(q: string): Promise<SearchHit[]> {
  const d = await daily();
  const query = q.trim().toUpperCase();
  const hits: SearchHit[] = [];
  // Пользователь ввёл кросс-пару вида USD/KZT
  const m = /^([A-Z]{3})\s*[/\s-]\s*([A-Z]{3})$/.exec(query);
  if (m && (m[1] === 'RUB' || d.Valute[m[1]]) && (m[2] === 'RUB' || d.Valute[m[2]])) {
    const pair = `${m[1]}/${m[2]}`;
    hits.push({
      label: pair,
      sub: `Кросс-курс ЦБ: ${d.Valute[m[1]]?.Name ?? 'Рубль'} → ${d.Valute[m[2]]?.Name ?? 'рубль'}`,
      instrument: { source: 'cbr', group: 'fx', symbol: pair, ticker: pair, title: d.Valute[m[1]]?.Name ?? pair },
    });
  }
  for (const v of Object.values(d.Valute)) {
    if (query && !v.CharCode.includes(query) && !v.Name.toUpperCase().includes(query)) continue;
    const pair = `${v.CharCode}/RUB`;
    hits.push({
      label: pair,
      sub: `${v.Name}${v.Nominal > 1 ? ` (за ${v.Nominal})` : ''}`,
      instrument: { source: 'cbr', group: 'fx', symbol: pair, ticker: pair, title: v.Name },
    });
  }
  return hits.slice(0, 40);
}

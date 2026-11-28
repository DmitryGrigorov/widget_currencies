import type { Instrument, Quote } from '../../types';

/** Котировка до того, как оркестратор проставит fetchedAt. */
export type QuoteCore = Omit<Quote, 'fetchedAt' | 'stale' | 'error'>;

export interface ProviderOpts {
  spark: boolean;
  period: 'day' | 'week';
}

/** Провайдер получает пачку инструментов своего источника и возвращает котировки по ключу. */
export type Provider = (list: Instrument[], opts: ProviderOpts) => Promise<Record<string, QuoteCore>>;

export interface SearchHit {
  label: string;
  sub: string;
  instrument: Omit<Instrument, 'id'>;
}

export const instrumentKey = (i: Pick<Instrument, 'source' | 'symbol' | 'board' | 'vs'>) =>
  `${i.source}|${i.symbol}|${i.board ?? ''}|${i.vs ?? ''}`;

export const num = (v: unknown): number | undefined =>
  typeof v === 'number' && Number.isFinite(v) ? v : undefined;

export function pctOf(change: number, prev: number) {
  return prev ? (change / prev) * 100 : 0;
}

/** Не больше max точек в спарклайне — SVG остаётся лёгким. */
export function downsample(values: number[], max = 90): number[] {
  const v = values.filter((x) => Number.isFinite(x));
  if (v.length <= max) return v;
  const step = (v.length - 1) / (max - 1);
  return Array.from({ length: max }, (_, i) => v[Math.round(i * step)]);
}

/** Параллельно, но не больше limit запросов одновременно (бережём API). */
export async function mapLimit<T, R>(items: T[], limit: number, fn: (t: T) => Promise<R>): Promise<PromiseSettledResult<R>[]> {
  const out: PromiseSettledResult<R>[] = new Array(items.length);
  let next = 0;
  async function worker() {
    while (next < items.length) {
      const i = next++;
      try {
        out[i] = { status: 'fulfilled', value: await fn(items[i]) };
      } catch (reason) {
        out[i] = { status: 'rejected', reason };
      }
    }
  }
  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, worker));
  return out;
}

export const isoDate = (d: Date) => d.toISOString().slice(0, 10);
export const daysAgo = (n: number) => new Date(Date.now() - n * 86_400_000);

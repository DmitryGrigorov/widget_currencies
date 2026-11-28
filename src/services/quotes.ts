/**
 * Оркестратор котировок: группирует инструменты по источникам, опрашивает их
 * параллельно и независимо (падение Yahoo не ломает рублёвые тикеры), а при ошибке
 * отдаёт последнюю удачную котировку с флагом stale.
 */
import type { Instrument, QuoteMap, Source } from '../types';
import { cbrProvider, searchCbr } from './providers/cbr';
import { coingeckoProvider, searchCoingecko } from './providers/coingecko';
import { instrumentKey, type Provider, type ProviderOpts, type SearchHit } from './providers/common';
import { moexProvider, searchMoex } from './providers/moex';
import { searchYahoo, yahooProvider } from './providers/yahoo';
import { t } from '../i18n';

export { instrumentKey };
export type { SearchHit };

const PROVIDERS: Record<Source, Provider> = {
  cbr: cbrProvider,
  moex: moexProvider,
  yahoo: yahooProvider,
  coingecko: coingeckoProvider,
};

/** В режиме экономии закрытый рынок опрашивается не чаще раза в 30 минут. */
const CLOSED_MARKET_TTL = 30 * 60_000;

export interface RefreshOptions extends ProviderOpts {
  force?: boolean;
  saveTraffic: boolean;
}

export interface RefreshResult {
  quotes: QuoteMap;
  errors: Record<string, string>;
  /** Сколько инструментов реально запрашивалось (для индикатора). */
  requested: number;
}

export async function fetchQuotes(list: Instrument[], prev: QuoteMap, opts: RefreshOptions): Promise<RefreshResult> {
  const now = Date.now();
  const due = list.filter((i) => {
    if (opts.force) return true;
    const q = prev[instrumentKey(i)];
    if (!q || q.stale) return true;
    if (opts.spark && !q.spark) return true;
    if (opts.saveTraffic && q.market === 'closed' && now - q.fetchedAt < CLOSED_MARKET_TTL) return false;
    return true;
  });

  const bySource = new Map<Source, Instrument[]>();
  for (const i of due) bySource.set(i.source, [...(bySource.get(i.source) ?? []), i]);

  const entries = [...bySource.entries()];
  const settled = await Promise.allSettled(entries.map(([src, items]) => PROVIDERS[src](items, opts)));

  const quotes: QuoteMap = {};
  const errors: Record<string, string> = {};
  // переносим только актуальные инструменты — удалённые из списка не копятся в кэше
  for (const i of list) {
    const k = instrumentKey(i);
    if (prev[k]) quotes[k] = prev[k];
  }

  settled.forEach((r, idx) => {
    const items = entries[idx][1];
    for (const i of items) {
      const k = instrumentKey(i);
      if (r.status === 'fulfilled' && r.value[k]) {
        const q = r.value[k];
        // спарклайн мог не загрузиться — оставляем прошлый, чтобы линия не мигала
        quotes[k] = { ...q, spark: q.spark ?? (opts.spark ? prev[k]?.spark : undefined), fetchedAt: now };
      } else {
        const msg = r.status === 'rejected'
          ? (r.reason instanceof Error ? r.reason.message : String(r.reason))
          : t('нет данных по тикеру');
        errors[k] = msg;
        if (quotes[k]) quotes[k] = { ...quotes[k], stale: true, error: msg };
      }
    }
  });

  return { quotes, errors, requested: due.length };
}

export type SearchKind = 'fx' | 'moex' | 'us' | 'crypto';

export function searchInstruments(kind: SearchKind, q: string): Promise<SearchHit[]> {
  switch (kind) {
    case 'fx': return searchCbr(q);
    case 'moex': return searchMoex(q);
    case 'us': return searchYahoo(q);
    case 'crypto': return searchCoingecko(q);
  }
}

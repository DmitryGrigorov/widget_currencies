//! Котировки: нормализованная модель, оркестратор (источники параллельно и независимо,
//! при ошибке — последняя удачная котировка с флагом stale) и поиск инструментов.
pub mod cache;
mod cbr;
mod coingecko;
mod moex;
pub mod net;
mod yahoo;

use crate::config::{data_dir, Group, Instrument, Source};
use crate::format::now_ms;
use crate::i18n::t;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Market {
    Open,
    Closed,
    Pre,
    Post,
    #[default]
    Na,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Quote {
    pub price: f64,
    pub change: f64,
    pub change_pct: f64,
    /// ISO-код валюты цены: RUB, USD, KZT…
    pub currency: String,
    pub spark: Option<Vec<f64>>,
    /// Время котировки в источнике, мс.
    pub updated_at: i64,
    /// Когда мы её получили, мс.
    pub fetched_at: i64,
    pub market: Market,
    pub stale: bool,
    pub error: Option<String>,
}

pub type QuoteMap = HashMap<String, Quote>;

#[derive(Clone, Copy, Debug)]
pub struct Opts {
    pub spark: bool,
    pub week: bool,
}

pub type ProviderResult = Result<HashMap<String, Quote>, String>;

/// Не больше `max` точек в спарклайне.
pub fn downsample(values: &[f64], max: usize) -> Vec<f64> {
    let v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.len() <= max {
        return v;
    }
    let step = (v.len() - 1) as f64 / (max - 1) as f64;
    (0..max).map(|i| v[(i as f64 * step).round() as usize]).collect()
}

pub fn pct_of(change: f64, prev: f64) -> f64 {
    if prev != 0.0 { change / prev * 100.0 } else { 0.0 }
}

/// Параллельно, но не больше `limit` задач одновременно (бережём API).
pub fn map_limit<T: Sync, R: Send>(items: &[T], limit: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<R>>> = Mutex::new((0..items.len()).map(|_| None).collect());
    std::thread::scope(|s| {
        for _ in 0..limit.min(items.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= items.len() {
                    break;
                }
                let r = f(&items[i]);
                out.lock().unwrap()[i] = Some(r);
            });
        }
    });
    out.into_inner().unwrap().into_iter().map(|r| r.expect("task result")).collect()
}

/// В режиме экономии закрытый рынок опрашивается не чаще раза в 30 минут.
const CLOSED_MARKET_TTL: i64 = 30 * 60_000;

pub struct RefreshResult {
    pub quotes: QuoteMap,
    pub errors: HashMap<String, String>,
    pub requested: usize,
}

pub fn fetch_quotes(list: &[Instrument], prev: &QuoteMap, opts: Opts, save_traffic: bool, force: bool) -> RefreshResult {
    let now = now_ms();
    let due: Vec<&Instrument> = list
        .iter()
        .filter(|i| {
            if force {
                return true;
            }
            let Some(q) = prev.get(&i.key()) else { return true };
            if q.stale || (opts.spark && q.spark.is_none()) {
                return true;
            }
            !(save_traffic && q.market == Market::Closed && now - q.fetched_at < CLOSED_MARKET_TTL)
        })
        .collect();

    let mut by_source: Vec<(Source, Vec<Instrument>)> = Vec::new();
    for i in &due {
        match by_source.iter_mut().find(|(s, _)| *s == i.source) {
            Some((_, v)) => v.push((*i).clone()),
            None => by_source.push((i.source, vec![(*i).clone()])),
        }
    }

    let results: Vec<ProviderResult> = std::thread::scope(|s| {
        let handles: Vec<_> = by_source
            .iter()
            .map(|(src, items)| {
                s.spawn(move || match src {
                    Source::Cbr => cbr::provider(items, opts),
                    Source::Moex => moex::provider(items, opts),
                    Source::Yahoo => yahoo::provider(items, opts),
                    Source::Coingecko => coingecko::provider(items, opts),
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("panic".into()))).collect()
    });

    // переносим только актуальные инструменты — удалённые из списка не копятся в кэше
    let mut quotes: QuoteMap = HashMap::new();
    for i in list {
        if let Some(q) = prev.get(&i.key()) {
            quotes.insert(i.key(), q.clone());
        }
    }
    let mut errors = HashMap::new();
    for ((_, items), res) in by_source.iter().zip(results) {
        for i in items {
            let k = i.key();
            match res.as_ref().ok().and_then(|m| m.get(&k)) {
                Some(q) => {
                    let mut q = q.clone();
                    if q.spark.is_none() && opts.spark {
                        // спарклайн мог не загрузиться — оставляем прошлый, чтобы линия не мигала
                        q.spark = prev.get(&k).and_then(|p| p.spark.clone());
                    }
                    q.fetched_at = now;
                    q.stale = false;
                    q.error = None;
                    quotes.insert(k, q);
                }
                None => {
                    let msg = match &res {
                        Err(e) => e.clone(),
                        Ok(_) => t("нет данных по тикеру"),
                    };
                    if let Some(q) = quotes.get_mut(&k) {
                        q.stale = true;
                        q.error = Some(msg.clone());
                    }
                    errors.insert(k, msg);
                }
            }
        }
    }
    RefreshResult { quotes, errors, requested: due.len() }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKind {
    Fx,
    Moex,
    Us,
    Crypto,
}

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub label: String,
    pub sub: String,
    pub instrument: Instrument,
}

pub fn search(kind: SearchKind, q: &str) -> Result<Vec<SearchHit>, String> {
    match kind {
        SearchKind::Fx => cbr::search(q),
        SearchKind::Moex => moex::search(q),
        SearchKind::Us => yahoo::search(q),
        SearchKind::Crypto => coingecko::search(q),
    }
}

/// Последние удачные котировки на диске — показываются сразу при старте и при сбоях сети.
pub fn load_cached() -> QuoteMap {
    std::fs::read_to_string(data_dir().join("quotes.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_cached(q: &QuoteMap) {
    let _ = std::fs::write(data_dir().join("quotes.json"), serde_json::to_string(q).unwrap_or_default());
}

pub(crate) fn num(v: Option<&serde_json::Value>) -> Option<f64> {
    v.and_then(|x| x.as_f64()).filter(|x| x.is_finite())
}

pub(crate) fn group_for_yahoo(quote_type: &str) -> Group {
    match quote_type {
        "CRYPTOCURRENCY" => Group::Crypto,
        "CURRENCY" => Group::Fx,
        _ => Group::Us,
    }
}

#[cfg(test)]
mod live {
    use super::*;
    /// Сетевой тест: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn search_all_sources() {
        for (kind, q) in [(SearchKind::Fx, "usd/kzt"), (SearchKind::Moex, "сбер"), (SearchKind::Us, "apple"), (SearchKind::Crypto, "toncoin")] {
            let hits = search(kind, q).expect("search");
            println!("{kind:?} {q}: {:?}", hits.iter().take(3).map(|h| (&h.label, &h.sub)).collect::<Vec<_>>());
            assert!(!hits.is_empty(), "{kind:?}");
        }
    }
}

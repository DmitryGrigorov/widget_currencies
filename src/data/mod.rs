//! Рыночные данные: модель, общий интерфейс источников (`MarketDataProvider`), асинхронная
//! среда tokio, кэш SQLite и фоновый сервис. UI работает с этим модулем только через
//! неблокирующие вызовы и общие структуры — сеть никогда не ждёт в кадре.
pub mod cache;
mod cbr;
mod coingecko;
mod moex;
pub mod net;
pub mod service;
pub mod store;
mod yahoo;

use crate::config::{Group, Instrument, Source};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

/* ───────────────────────────── модель ───────────────────────────── */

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

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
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
    /// Ключевые показатели (если источник их отдаёт).
    pub open: Option<f64>,
    pub prev_close: Option<f64>,
    pub day_low: Option<f64>,
    pub day_high: Option<f64>,
    pub w52_low: Option<f64>,
    pub w52_high: Option<f64>,
    /// Биржа / площадка, как её называет источник.
    pub exchange: Option<String>,
}

pub type QuoteMap = HashMap<String, Quote>;

#[derive(Clone, Copy, Debug)]
pub struct Opts {
    pub spark: bool,
    pub week: bool,
}

pub type ProviderResult = Result<HashMap<String, Quote>, String>;

/// Периоды графика, как в «Акциях» macOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Timeframe {
    #[default]
    D1,
    W1,
    M1,
    M3,
    M6,
    Ytd,
    Y1,
    Y5,
}

impl Timeframe {
    pub const ALL: [Timeframe; 8] =
        [Timeframe::D1, Timeframe::W1, Timeframe::M1, Timeframe::M3, Timeframe::M6, Timeframe::Ytd, Timeframe::Y1, Timeframe::Y5];

    pub fn label(self) -> &'static str {
        match self {
            Timeframe::D1 => "1D",
            Timeframe::W1 => "1W",
            Timeframe::M1 => "1M",
            Timeframe::M3 => "3M",
            Timeframe::M6 => "6M",
            Timeframe::Ytd => "YTD",
            Timeframe::Y1 => "1Y",
            Timeframe::Y5 => "5Y",
        }
    }

    pub fn code(self) -> &'static str {
        self.label()
    }

    /// Сколько живёт кэш ряда: внутри дня — минуты, длинные периоды — часы.
    pub fn ttl_ms(self) -> i64 {
        match self {
            Timeframe::D1 => 90_000,
            Timeframe::W1 => 15 * 60_000,
            Timeframe::M1 => 60 * 60_000,
            Timeframe::M3 | Timeframe::M6 | Timeframe::Ytd => 3 * 3_600_000,
            Timeframe::Y1 | Timeframe::Y5 => 6 * 3_600_000,
        }
    }

    /// Внутридневной период: подписи по времени, базовая линия — закрытие прошлого дня.
    pub fn intraday(self) -> bool {
        matches!(self, Timeframe::D1 | Timeframe::W1)
    }

    /// Сколько дней покрывает период (YTD — от 1 января).
    pub fn days(self) -> i64 {
        use chrono::Datelike;
        match self {
            Timeframe::D1 => 1,
            Timeframe::W1 => 7,
            Timeframe::M1 => 31,
            Timeframe::M3 => 92,
            Timeframe::M6 => 183,
            Timeframe::Ytd => chrono::Local::now().ordinal() as i64,
            Timeframe::Y1 => 366,
            Timeframe::Y5 => 5 * 366,
        }
    }
}

/// Ряд цен для графика.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Series {
    /// (время, мс; цена закрытия) по возрастанию времени.
    pub points: Vec<(i64, f64)>,
    /// Цена закрытия прошлого дня (база для 1D), если известна.
    pub prev_close: Option<f64>,
    pub currency: String,
    /// Откуда фактически взяты данные (может отличаться от источника инструмента — запасной путь).
    pub source: String,
}

impl Series {
    /// Базовая линия: для 1D — закрытие прошлого дня, иначе — первая точка периода.
    pub fn baseline(&self, tf: Timeframe) -> Option<f64> {
        if tf == Timeframe::D1 {
            if let Some(p) = self.prev_close {
                return Some(p);
            }
        }
        self.points.first().map(|p| p.1)
    }

    pub fn last(&self) -> Option<f64> {
        self.points.last().map(|p| p.1)
    }

    pub fn min_max(&self) -> Option<(f64, f64)> {
        let mut it = self.points.iter().map(|p| p.1);
        let first = it.next()?;
        Some(it.fold((first, first), |(lo, hi), v| (lo.min(v), hi.max(v))))
    }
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

/* ───────────────────────────── источники ───────────────────────────── */

/// Источник рыночных данных. Все методы асинхронные и не паникуют — ошибки возвращаются строкой.
#[async_trait]
pub trait MarketDataProvider: Send + Sync {
    /// Текущие котировки пачки инструментов этого источника (ключ — `Instrument::key`).
    async fn quotes(&self, list: &[Instrument], opts: Opts) -> ProviderResult;
    /// История цен за период.
    async fn history(&self, inst: &Instrument, tf: Timeframe) -> Result<Series, String>;
    /// Поиск инструментов для добавления.
    async fn search(&self, q: &str) -> Result<Vec<SearchHit>, String>;
}

pub fn provider(source: Source) -> &'static dyn MarketDataProvider {
    static CBR: cbr::Cbr = cbr::Cbr;
    static MOEX: moex::Moex = moex::Moex;
    static YAHOO: yahoo::Yahoo = yahoo::Yahoo;
    static CG: coingecko::CoinGecko = coingecko::CoinGecko;
    match source {
        Source::Cbr => &CBR,
        Source::Moex => &MOEX,
        Source::Yahoo => &YAHOO,
        Source::Coingecko => &CG,
    }
}

/// Общая среда tokio: два рабочих потока, вся сеть и SQLite — здесь.
pub fn rt() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("data")
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}

/* ───────────────────────────── утилиты ───────────────────────────── */

/// Не больше `max` точек.
pub fn downsample(values: &[f64], max: usize) -> Vec<f64> {
    let v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.len() <= max {
        return v;
    }
    let step = (v.len() - 1) as f64 / (max - 1) as f64;
    (0..max).map(|i| v[(i as f64 * step).round() as usize]).collect()
}

/// То же для точек ряда; первая и последняя точки сохраняются всегда.
pub fn downsample_points(p: &[(i64, f64)], max: usize) -> Vec<(i64, f64)> {
    if p.len() <= max {
        return p.to_vec();
    }
    let step = (p.len() - 1) as f64 / (max - 1) as f64;
    (0..max).map(|i| p[(i as f64 * step).round() as usize]).collect()
}

pub fn pct_of(change: f64, prev: f64) -> f64 {
    if prev != 0.0 { change / prev * 100.0 } else { 0.0 }
}

/// Параллельно, но не больше `limit` задач одновременно (бережём API).
pub async fn map_limit<T, R, F, Fut>(items: Vec<T>, limit: usize, f: F) -> Vec<R>
where
    T: Send + 'static,
    R: Send + 'static,
    F: Fn(T) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = R> + Send + 'static,
{
    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(limit.max(1)));
    let f = std::sync::Arc::new(f);
    let mut set = tokio::task::JoinSet::new();
    for (i, item) in items.into_iter().enumerate() {
        let sem = sem.clone();
        let f = f.clone();
        set.spawn(async move {
            let _permit = sem.acquire_owned().await;
            (i, f(item).await)
        });
    }
    let mut out: Vec<(usize, R)> = Vec::new();
    while let Some(r) = set.join_next().await {
        if let Ok(v) = r {
            out.push(v);
        }
    }
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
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

/// Поиск инструментов (асинхронно).
pub async fn search(kind: SearchKind, q: &str) -> Result<Vec<SearchHit>, String> {
    let src = match kind {
        SearchKind::Fx => Source::Cbr,
        SearchKind::Moex => Source::Moex,
        SearchKind::Us => Source::Yahoo,
        SearchKind::Crypto => Source::Coingecko,
    };
    provider(src).search(q).await
}

#[cfg(test)]
mod live {
    use super::*;
    use crate::config::Instrument;

    /// Сетевой тест: `cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn search_all_sources() {
        for (kind, q) in [(SearchKind::Fx, "usd/kzt"), (SearchKind::Moex, "сбер"), (SearchKind::Us, "apple"), (SearchKind::Crypto, "toncoin")] {
            let hits = rt().block_on(search(kind, q)).expect("search");
            println!("{kind:?} {q}: {:?}", hits.iter().take(3).map(|h| (&h.label, &h.sub)).collect::<Vec<_>>());
            assert!(!hits.is_empty(), "{kind:?}");
        }
    }

    #[test]
    #[ignore]
    fn quotes_all_sources() {
        let list = crate::config::default_instruments();
        let r = rt().block_on(service::fetch_quotes(&list, &Default::default(), Opts { spark: true, week: false }, false, true));
        for i in &list {
            let q = r.quotes.get(&i.key());
            println!("{:10} {:?}", i.ticker, q.map(|q| (q.price, q.change_pct, q.open, q.day_low, q.day_high, q.w52_low, q.w52_high, q.market)));
            assert!(q.is_some(), "{}", i.ticker);
        }
    }

    #[test]
    #[ignore]
    fn history_all_timeframes() {
        let list = vec![
            Instrument::fx("USD/RUB", "Доллар США"),
            Instrument::fx("USD/KZT", "Доллар → тенге"),
            Instrument::moex("SBER", "Сбербанк", false),
            Instrument::moex("IMOEX", "Индекс МосБиржи", true),
            Instrument::us("AAPL", "Apple"),
            Instrument::crypto("bitcoin", "BTC", "Bitcoin"),
        ];
        for i in &list {
            for tf in Timeframe::ALL {
                let r = rt().block_on(provider(i.source).history(i, tf));
                match r {
                    Ok(s) => {
                        println!("{:8} {:4} {:4} pts via {:9} first={:?} last={:?} prev={:?}", i.ticker, tf.label(), s.points.len(), s.source, s.points.first(), s.points.last(), s.prev_close);
                        assert!(s.points.len() >= 2, "{} {}", i.ticker, tf.label());
                    }
                    Err(e) => panic!("{} {}: {e}", i.ticker, tf.label()),
                }
            }
        }
    }
}

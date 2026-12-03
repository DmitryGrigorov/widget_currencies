//! Фоновый сервис данных на tokio:
//!  - опрос котировок по таймеру и по команде (источники параллельно и независимо, при ошибке —
//!    последняя удачная котировка с флагом stale), пауза, когда окно свёрнуто;
//!  - ряды для графиков: мгновенно из SQLite, затем фоновое обновление, если кэш устарел.
use super::{provider, rt, store, Market, Opts, QuoteMap, Series, Timeframe};
use crate::config::{AppConfig, Instrument, Source};
use crate::format::now_ms;
use crate::i18n::t;
use crate::view::Status;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

/// Котировки и состояние загрузки — общие для UI и сервиса.
#[derive(Default)]
pub struct Shared {
    pub quotes: QuoteMap,
    pub errors: HashMap<String, String>,
    pub status: Status,
}

pub enum Cmd {
    Config(Box<AppConfig>),
    Refresh,
    /// false — окно скрыто/свёрнуто и данные никто не видит: таймер на паузе.
    Active(bool),
}

/// В режиме экономии закрытый рынок опрашивается не чаще раза в 30 минут.
const CLOSED_MARKET_TTL: i64 = 30 * 60_000;

pub struct RefreshResult {
    pub quotes: QuoteMap,
    pub errors: HashMap<String, String>,
    pub requested: usize,
}

/// Набор параметров, при смене которых котировки нужно запросить заново.
fn fetch_key(c: &AppConfig) -> String {
    let keys: Vec<String> = c.instruments.iter().map(|i| i.key()).collect();
    format!("{}|{}|{}", keys.join(","), c.display.show_sparkline, c.display.spark_period)
}

pub async fn fetch_quotes(list: &[Instrument], prev: &QuoteMap, opts: Opts, save_traffic: bool, force: bool) -> RefreshResult {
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
    // источники — параллельно; сбой одного не трогает остальные
    let mut set = tokio::task::JoinSet::new();
    for (idx, (src, items)) in by_source.iter().cloned().enumerate() {
        set.spawn(async move { (idx, provider(src).quotes(&items, opts).await) });
    }
    let mut results: Vec<Option<super::ProviderResult>> = (0..by_source.len()).map(|_| None).collect();
    while let Some(r) = set.join_next().await {
        if let Ok((idx, res)) = r {
            results[idx] = Some(res);
        }
    }

    // переносим только актуальные инструменты — удалённые из списка не копятся в кэше
    let mut quotes: QuoteMap = HashMap::new();
    for i in list {
        if let Some(q) = prev.get(&i.key()) {
            quotes.insert(i.key(), q.clone());
        }
    }
    let mut errors = HashMap::new();
    for ((_, items), res) in by_source.iter().zip(results) {
        let res = res.unwrap_or_else(|| Err("task failed".into()));
        for i in items {
            let k = i.key();
            match res.as_ref().ok().and_then(|m| m.get(&k)) {
                Some(q) => {
                    let mut q = q.clone();
                    if q.spark.is_none() && opts.spark {
                        // спарклайн мог не загрузиться — оставляем прошлый, чтобы линия не мигала
                        q.spark = prev.get(&k).and_then(|p| p.spark.clone());
                    }
                    enrich(&k, &mut q);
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

/// Показатели, которых нет у источника, — из кэшированных рядов: 52W из годового ряда,
/// дневной диапазон и открытие — из ряда 1D.
fn enrich(key: &str, q: &mut super::Quote) {
    if q.w52_low.is_none() || q.w52_high.is_none() {
        if let Some((_, s)) = store::series_get(key, Timeframe::Y1) {
            if let Some((lo, hi)) = s.min_max() {
                q.w52_low = Some(lo.min(q.price));
                q.w52_high = Some(hi.max(q.price));
            }
        }
    }
    if q.day_low.is_none() || q.day_high.is_none() || q.open.is_none() {
        if let Some((_, s)) = store::series_get(key, Timeframe::D1) {
            if let Some((lo, hi)) = s.min_max() {
                q.day_low.get_or_insert(lo.min(q.price));
                q.day_high.get_or_insert(hi.max(q.price));
            }
            if let Some(first) = s.points.first() {
                q.open.get_or_insert(first.1);
            }
        }
    }
}

/// Фоновая задача опроса котировок. Возвращает канал команд.
pub fn spawn_worker(ctx: egui::Context, shared: Arc<Mutex<Shared>>, mut cfg: AppConfig) -> UnboundedSender<Cmd> {
    let (tx, mut rx) = unbounded_channel::<Cmd>();
    rt().spawn(async move {
        let mut force = true;
        let mut active = true;
        let mut next = tokio::time::Instant::now();
        store::prune(&cfg.instruments.iter().map(|i| i.key()).collect::<Vec<_>>());
        loop {
            let interval = Duration::from_secs(cfg.update.interval_sec.max(10));
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    None => break,
                    Some(Cmd::Config(c)) => {
                        let changed = fetch_key(&c) != fetch_key(&cfg);
                        let interval_changed = c.update.interval_sec != cfg.update.interval_sec;
                        cfg = *c;
                        if changed {
                            force = true;
                            next = tokio::time::Instant::now();
                        } else if interval_changed {
                            next = tokio::time::Instant::now() + Duration::from_secs(cfg.update.interval_sec.max(10));
                        }
                        if !changed { continue; }
                    }
                    Some(Cmd::Refresh) => force = true,
                    Some(Cmd::Active(a)) => {
                        let resumed = a && !active;
                        active = a;
                        // вернулись к окну, а данные успели устареть — обновляем сразу
                        if !(resumed && tokio::time::Instant::now() >= next) { continue; }
                    }
                },
                _ = tokio::time::sleep_until(next) => {
                    if !active {
                        // никто не смотрит — проверим снова позже, без сети
                        next = tokio::time::Instant::now() + interval;
                        continue;
                    }
                }
            }
            let prev = {
                let mut s = shared.lock().unwrap();
                s.status.loading = true;
                s.quotes.clone()
            };
            ctx.request_repaint();
            let opts = Opts { spark: cfg.display.show_sparkline, week: cfg.display.spark_period == "week" };
            let r = fetch_quotes(&cfg.instruments, &prev, opts, cfg.update.save_traffic, force).await;
            let snapshot = r.quotes.clone();
            tokio::task::spawn_blocking(move || store::save_quotes(&snapshot));
            {
                let mut s = shared.lock().unwrap();
                let failed = r.errors.len();
                s.status = Status {
                    loading: false,
                    last_run: Some(now_ms()),
                    failed,
                    offline: failed > 0 && failed == r.requested,
                };
                s.quotes = r.quotes;
                s.errors = r.errors;
            }
            ctx.request_repaint();
            force = false;
            next = tokio::time::Instant::now() + Duration::from_secs(cfg.update.interval_sec.max(10));
        }
    });
    tx
}

/* ───────────────────────────── графики ───────────────────────────── */

#[derive(Clone, Debug, Default)]
pub struct ChartEntry {
    pub series: Option<Series>,
    pub fetched_at: i64,
    pub loading: bool,
    pub error: Option<String>,
}

/// Ряды для графиков: `get` вызывается из UI каждый кадр и никогда не ждёт сеть.
#[derive(Clone, Default)]
pub struct Charts {
    map: Arc<Mutex<HashMap<(String, Timeframe), ChartEntry>>>,
}

impl Charts {
    /// Текущее состояние ряда; при отсутствии или устаревании запускает загрузку в фоне.
    pub fn get(&self, inst: &Instrument, tf: Timeframe, ctx: &egui::Context) -> ChartEntry {
        let key = (inst.key(), tf);
        let mut map = self.map.lock().unwrap();
        let now = now_ms();
        let entry = map.entry(key.clone()).or_default();
        let stale = entry.series.is_none() || now - entry.fetched_at > tf.ttl_ms();
        // после ошибки не долбим источник каждый кадр — повтор через минуту
        let backoff = entry.error.is_some() && now - entry.fetched_at < 60_000;
        if stale && !entry.loading && !backoff {
            entry.loading = true;
            let first_load = entry.series.is_none();
            let (map2, inst, ctx) = (self.map.clone(), inst.clone(), ctx.clone());
            rt().spawn(async move {
                // 1) сразу из SQLite — переключение периодов и тикеров мгновенное
                if first_load {
                    let (k, tf_) = (inst.key(), tf);
                    if let Ok(Some((at, s))) = tokio::task::spawn_blocking(move || store::series_get(&k, tf_)).await {
                        let fresh = now_ms() - at <= tf.ttl_ms();
                        {
                            let mut m = map2.lock().unwrap();
                            let e = m.entry((inst.key(), tf)).or_default();
                            e.series = Some(s);
                            e.fetched_at = at;
                            if fresh {
                                e.loading = false;
                            }
                        }
                        ctx.request_repaint();
                        if fresh {
                            return;
                        }
                    }
                }
                // 2) из сети, с записью в кэш
                let res = provider(inst.source).history(&inst, tf).await;
                let at = now_ms();
                if let Ok(s) = &res {
                    let (k, s2) = (inst.key(), s.clone());
                    let _ = tokio::task::spawn_blocking(move || store::series_put(&k, tf, at, &s2)).await;
                }
                {
                    let mut m = map2.lock().unwrap();
                    let e = m.entry((inst.key(), tf)).or_default();
                    e.loading = false;
                    e.fetched_at = at;
                    match res {
                        Ok(s) => {
                            e.series = Some(s);
                            e.error = None;
                        }
                        // при ошибке остаётся ряд из кэша, если был
                        Err(err) => e.error = Some(err),
                    }
                }
                ctx.request_repaint();
            });
        }
        entry.clone()
    }

    /// Сбросить ряды инструмента (после удаления из списка).
    pub fn forget(&self, key: &str) {
        self.map.lock().unwrap().retain(|(k, _), _| k != key);
    }
}

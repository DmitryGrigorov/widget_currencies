//! Московская биржа, публичный ISS API (iss.moex.com). Без подписки данные идут с задержкой
//! ~15 минут. Один запрос на режим торгов отдаёт котировки сразу всех бумаг; история — свечи
//! (10 мин / 1 ч / день / неделя) с постраничной загрузкой по 500 строк.
use super::cache::memo;
use super::net::{enc, get_json};
use super::{
    downsample, map_limit, num, pct_of, Market, MarketDataProvider, Opts, ProviderResult, Quote, SearchHit, Series,
    Timeframe,
};
use crate::config::{Group, Instrument, Source};
use crate::i18n::t;
use async_trait::async_trait;
use chrono::{Datelike, Duration, FixedOffset, NaiveDateTime, TimeZone, Timelike, Utc};
use serde_json::{Map, Value};
use std::collections::HashMap;

const BASE: &str = "https://iss.moex.com/iss";

pub struct Moex;

type Row = Map<String, Value>;

fn rows(t: &Value) -> Vec<Row> {
    let cols: Vec<String> =
        t["columns"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_string)).collect();
    t["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r.as_array())
        .map(|r| cols.iter().cloned().zip(r.iter().cloned()).collect())
        .collect()
}

fn msk() -> FixedOffset {
    FixedOffset::east_opt(3 * 3600).unwrap()
}

/// Расписание фондового рынка: утренняя + основная + вечерняя сессии 06:50–23:50 МСК.
pub fn schedule() -> Market {
    let now = Utc::now().with_timezone(&msk());
    let minutes = now.hour() * 60 + now.minute();
    let weekend = now.weekday().num_days_from_monday() >= 5;
    let open = if weekend { (600..1140).contains(&minutes) } else { (410..1430).contains(&minutes) };
    if open { Market::Open } else { Market::Closed }
}

fn parse_msk_dt(s: &str) -> Option<i64> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
        .ok()
        .and_then(|n| msk().from_local_datetime(&n).single())
        .map(|d| d.timestamp_millis())
}

fn parse_msk(date: Option<&Value>, time: Option<&Value>) -> i64 {
    let (Some(d), Some(t)) = (date.and_then(|v| v.as_str()), time.and_then(|v| v.as_str())) else {
        return crate::format::now_ms();
    };
    parse_msk_dt(&format!("{} {}", &d[..d.len().min(10)], t)).unwrap_or_else(crate::format::now_ms)
}

/// Код свечи ISS и глубина запроса для периода.
fn candle_plan(tf: Timeframe) -> (u32, i64) {
    match tf {
        Timeframe::D1 => (10, 6),
        Timeframe::W1 => (60, 8),
        Timeframe::M1 => (60, 32),
        Timeframe::M3 => (24, 93),
        Timeframe::M6 => (24, 184),
        Timeframe::Ytd => (24, tf.days() + 1),
        Timeframe::Y1 => (24, 367),
        Timeframe::Y5 => (7, 5 * 366),
    }
}

/// Свечи по адресу бумаги (`…/securities/SECID`), все страницы.
async fn candles(path: &str, tf: Timeframe) -> Result<Vec<(i64, f64)>, String> {
    let (interval, days) = candle_plan(tf);
    let from = (Utc::now() - Duration::days(days)).format("%Y-%m-%d");
    let mut out: Vec<(i64, f64)> = Vec::new();
    for page in 0..8 {
        let url = format!(
            "{BASE}/{path}/candles.json?interval={interval}&from={from}&start={}&iss.meta=off&candles.columns=close,begin",
            page * 500
        );
        let data = memo(&url, tf.ttl_ms().min(10 * 60_000), false, async { get_json(&url, 1).await.map_err(|e| e.msg) }).await?;
        let batch = rows(&data["candles"]);
        let n = batch.len();
        out.extend(batch.iter().filter_map(|r| {
            Some((parse_msk_dt(r.get("begin")?.as_str()?)?, r.get("close")?.as_f64()?))
        }));
        if n < 500 {
            break;
        }
    }
    out.sort_by_key(|p| p.0);
    out.dedup_by_key(|p| p.0);
    Ok(out)
}

/// Ряд периода из свечей: для 1D — последний торговый день и закрытие предыдущего.
fn to_series(pts: Vec<(i64, f64)>, tf: Timeframe, currency: &str, source: &str) -> Result<Series, String> {
    if pts.is_empty() {
        return Err(t("нет данных по тикеру"));
    }
    let day_of = |ts: i64| Utc.timestamp_millis_opt(ts).single().map(|d| d.with_timezone(&msk()).date_naive());
    let (points, prev_close) = if tf == Timeframe::D1 {
        let last_day = day_of(pts.last().unwrap().0);
        let prev = pts.iter().rev().find(|p| day_of(p.0) != last_day).map(|p| p.1);
        (pts.into_iter().filter(|p| day_of(p.0) == last_day).collect::<Vec<_>>(), prev)
    } else {
        (pts, None)
    };
    Ok(Series { points, prev_close, currency: currency.into(), source: source.into() })
}

/// Биржевой курс валюты к рублю (валютный рынок, режим CETS) — для пар ЦБ внутри дня.
pub async fn fx_history(code: &str, tf: Timeframe) -> Result<Series, String> {
    let secid = match code {
        "USD" => "USD000UTSTOM".to_string(),
        "EUR" => "EUR_RUB__TOM".to_string(),
        "CNY" => "CNYRUB_TOM".to_string(),
        other => format!("{other}RUB_TOM"),
    };
    let path = format!("engines/currency/markets/selt/boards/CETS/securities/{secid}");
    to_series(candles(&path, tf).await?, tf, "RUB", "Мосбиржа, валютный рынок")
}

fn sec_path(i: &Instrument) -> String {
    format!(
        "engines/stock/markets/{}/boards/{}/securities/{}",
        i.market.as_deref().unwrap_or("shares"),
        i.board.as_deref().unwrap_or("TQBR"),
        enc(&i.symbol)
    )
}

#[async_trait]
impl MarketDataProvider for Moex {
    async fn quotes(&self, list: &[Instrument], opts: Opts) -> ProviderResult {
        let mut res: HashMap<String, Quote> = HashMap::new();
        let mut groups: Vec<((String, String), Vec<&Instrument>)> = Vec::new();
        for i in list {
            let k = (i.market.clone().unwrap_or_else(|| "shares".into()), i.board.clone().unwrap_or_else(|| "TQBR".into()));
            match groups.iter_mut().find(|(g, _)| *g == k) {
                Some((_, v)) => v.push(i),
                None => groups.push((k, vec![i])),
            }
        }
        let mut first_err = None;
        let mut ok_any = false;
        for ((market, board), items) in &groups {
            let secids: Vec<String> = items.iter().map(|i| enc(&i.symbol)).collect();
            let url = format!(
                "{BASE}/engines/stock/markets/{market}/boards/{board}/securities.json?securities={}&iss.meta=off&iss.only=securities,marketdata",
                secids.join(",")
            );
            let data = match memo(&url, 10_000, false, async { get_json(&url, 2).await.map_err(|e| e.msg) }).await {
                Ok(d) => {
                    ok_any = true;
                    d
                }
                Err(e) => {
                    first_err.get_or_insert(e);
                    continue;
                }
            };
            let sec: HashMap<String, Row> = rows(&data["securities"])
                .into_iter()
                .filter_map(|r| Some((r.get("SECID")?.as_str()?.to_string(), r)))
                .collect();
            for md in rows(&data["marketdata"]) {
                let Some(secid) = md.get("SECID").and_then(|v| v.as_str()) else { continue };
                let Some(inst) = items.iter().find(|i| i.symbol == secid) else { continue };
                let empty = Row::new();
                let s = sec.get(secid).unwrap_or(&empty);
                let is_index = market == "index";
                let (price, prev, mstate, open) = if is_index {
                    (
                        num(md.get("CURRENTVALUE")).or(num(md.get("LASTVALUE"))),
                        num(md.get("LASTVALUE")),
                        schedule(),
                        num(md.get("OPENVALUE")),
                    )
                } else {
                    let price = num(md.get("LAST"))
                        .or(num(md.get("LCURRENTPRICE")))
                        .or(num(md.get("MARKETPRICE")))
                        .or(num(s.get("PREVPRICE")));
                    let prev = num(s.get("PREVPRICE")).or_else(|| Some(price? - num(md.get("CHANGE"))?));
                    let st = match md.get("TRADINGSTATUS").and_then(|v| v.as_str()) {
                        Some("T") => Market::Open,
                        Some(_) => Market::Closed,
                        None => schedule(),
                    };
                    (price, prev, st, num(md.get("OPEN")))
                };
                let Some(price) = price else { continue };
                let change = prev.map(|p| price - p).unwrap_or(0.0);
                res.insert(
                    inst.key(),
                    Quote {
                        price,
                        change,
                        change_pct: prev.map(|p| pct_of(change, p)).unwrap_or(0.0),
                        currency: "RUB".into(),
                        updated_at: parse_msk(
                            md.get("SYSTIME").or(md.get("TRADEDATE")),
                            md.get("UPDATETIME").or(md.get("TIME")),
                        ),
                        market: mstate,
                        open,
                        prev_close: prev,
                        day_low: num(md.get("LOW")),
                        day_high: num(md.get("HIGH")),
                        exchange: Some(if is_index { t("Мосбиржа · индекс") } else { t("Мосбиржа") }),
                        ..Default::default()
                    },
                );
            }
        }
        // если не ответил ни один режим торгов — это сбой источника целиком
        if !ok_any {
            if let Some(e) = first_err {
                return Err(e);
            }
        }
        if opts.spark {
            let tf = if opts.week { Timeframe::W1 } else { Timeframe::D1 };
            let with_quote: Vec<Instrument> = list.iter().filter(|i| res.contains_key(&i.key())).cloned().collect();
            let sparks = map_limit(with_quote.clone(), 4, move |i| async move { candles(&sec_path(&i), tf).await }).await;
            for (i, s) in with_quote.iter().zip(sparks) {
                if let Ok(pts) = s {
                    if let Ok(series) = to_series(pts, tf, "RUB", "MOEX") {
                        let v: Vec<f64> = series.points.iter().map(|p| p.1).collect();
                        if v.len() > 1 {
                            if let Some(q) = res.get_mut(&i.key()) {
                                q.spark = Some(downsample(&v, 90));
                            }
                        }
                    }
                }
            }
        }
        Ok(res)
    }

    async fn history(&self, inst: &Instrument, tf: Timeframe) -> Result<Series, String> {
        to_series(candles(&sec_path(inst), tf).await?, tf, "RUB", "Мосбиржа")
    }

    async fn search(&self, q: &str) -> Result<Vec<SearchHit>, String> {
        const SHARE_BOARDS: &[&str] = &["TQBR", "TQTF", "TQPI", "TQIF", "TQTD"];
        const SHARE_GROUPS: &[&str] = &["stock_shares", "stock_dr", "stock_ppif", "stock_etf"];
        const INDEX_BOARDS: &[&str] = &["SNDX", "RTSI"];
        let q = q.trim();
        if q.chars().count() < 2 {
            return Ok(vec![]);
        }
        let url = format!(
            "{BASE}/securities.json?q={}&is_trading=1&iss.meta=off&limit=60&securities.columns=secid,shortname,name,group,primary_boardid,is_traded",
            enc(q)
        );
        let data = memo(&url, 600_000, true, async { get_json(&url, 2).await.map_err(|e| e.msg) }).await?;
        let mut hits = Vec::new();
        for r in rows(&data["securities"]) {
            let board = r.get("primary_boardid").and_then(|v| v.as_str()).unwrap_or("");
            let group = r.get("group").and_then(|v| v.as_str()).unwrap_or("");
            let is_share = SHARE_GROUPS.contains(&group) && SHARE_BOARDS.contains(&board);
            let is_index = group == "stock_index" && INDEX_BOARDS.contains(&board);
            if !is_share && !is_index {
                continue;
            }
            let secid = r.get("secid").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let short = r.get("shortname").and_then(|v| v.as_str()).unwrap_or("");
            let name = if short.is_empty() { r.get("name").and_then(|v| v.as_str()).unwrap_or(&secid) } else { short };
            let mut inst = Instrument::new(Source::Moex, Group::Ru, &secid, &secid, name);
            inst.market = Some(if is_index { "index" } else { "shares" }.into());
            inst.board = Some(board.into());
            hits.push(SearchHit {
                label: secid,
                sub: if is_index { format!("{short} · {}", t("индекс")) } else { short.to_string() },
                instrument: inst,
            });
        }
        hits.truncate(25);
        Ok(hits)
    }
}

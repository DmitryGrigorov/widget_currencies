//! Московская биржа, публичный ISS API (iss.moex.com). Без подписки данные идут с задержкой
//! ~15 минут. Один запрос на режим торгов (TQBR, SNDX…) отдаёт котировки сразу всех бумаг.
use super::cache::memo;
use super::net::{enc, get_json};
use super::{downsample, map_limit, num, pct_of, Market, Opts, ProviderResult, Quote, SearchHit};
use crate::config::{Group, Instrument, Source};
use crate::i18n::t;
use chrono::{Datelike, Duration, FixedOffset, NaiveDateTime, TimeZone, Timelike, Utc};
use serde_json::{Map, Value};
use std::collections::HashMap;

const BASE: &str = "https://iss.moex.com/iss";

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

fn parse_msk(date: Option<&Value>, time: Option<&Value>) -> i64 {
    let (Some(d), Some(t)) = (date.and_then(|v| v.as_str()), time.and_then(|v| v.as_str())) else {
        return crate::format::now_ms();
    };
    let s = format!("{} {}", &d[..d.len().min(10)], t);
    NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M:%S")
        .ok()
        .and_then(|n| msk().from_local_datetime(&n).single())
        .map(|d| d.timestamp_millis())
        .unwrap_or_else(crate::format::now_ms)
}

fn candles(i: &Instrument, week: bool) -> Result<Vec<f64>, String> {
    let market = i.market.as_deref().unwrap_or("shares");
    let interval = if week { 60 } else { 10 };
    let from = (Utc::now() - Duration::days(if week { 8 } else { 6 })).format("%Y-%m-%d");
    let url = format!(
        "{BASE}/engines/stock/markets/{market}/boards/{}/securities/{}/candles.json?interval={interval}&from={from}&iss.meta=off&iss.reverse=true&candles.columns=close,begin",
        i.board.as_deref().unwrap_or("TQBR"),
        enc(&i.symbol)
    );
    let data = memo(&url, if week { 20 * 60_000 } else { 120_000 }, false, || get_json(&url, 1).map_err(|e| e.msg))?;
    let data = rows(&data["candles"]); // новые сверху
    let Some(first) = data.first() else { return Ok(vec![]) };
    let last_day: String = first["begin"].as_str().unwrap_or("").chars().take(10).collect();
    let mut picked: Vec<f64> = data
        .iter()
        .filter(|r| week || r["begin"].as_str().unwrap_or("").starts_with(&last_day))
        .filter_map(|r| r["close"].as_f64())
        .collect();
    picked.reverse();
    Ok(downsample(&picked, 90))
}

pub fn provider(list: &[Instrument], opts: Opts) -> ProviderResult {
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
        let data = match memo(&url, 10_000, false, || get_json(&url, 2).map_err(|e| e.msg)) {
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
            let (price, prev, mstate) = if market == "index" {
                (num(md.get("CURRENTVALUE")).or(num(md.get("LASTVALUE"))), num(md.get("LASTVALUE")), schedule())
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
                (price, prev, st)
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
                    ..Default::default()
                },
            );
        }
    }
    // Если не ответил ни один режим торгов — это сбой источника целиком.
    if !ok_any {
        if let Some(e) = first_err {
            return Err(e);
        }
    }
    if opts.spark {
        let with_quote: Vec<&Instrument> = list.iter().filter(|i| res.contains_key(&i.key())).collect();
        let sparks = map_limit(&with_quote, 4, |i| candles(i, opts.week));
        for (i, s) in with_quote.iter().zip(sparks) {
            if let Ok(v) = s {
                if v.len() > 1 {
                    if let Some(q) = res.get_mut(&i.key()) {
                        q.spark = Some(v);
                    }
                }
            }
        }
    }
    Ok(res)
}

const SHARE_BOARDS: &[&str] = &["TQBR", "TQTF", "TQPI", "TQIF", "TQTD"];
const SHARE_GROUPS: &[&str] = &["stock_shares", "stock_dr", "stock_ppif", "stock_etf"];
const INDEX_BOARDS: &[&str] = &["SNDX", "RTSI"];

pub fn search(q: &str) -> Result<Vec<SearchHit>, String> {
    let q = q.trim();
    if q.chars().count() < 2 {
        return Ok(vec![]);
    }
    let url = format!(
        "{BASE}/securities.json?q={}&is_trading=1&iss.meta=off&limit=60&securities.columns=secid,shortname,name,group,primary_boardid,is_traded",
        enc(q)
    );
    let data = memo(&url, 600_000, false, || get_json(&url, 2).map_err(|e| e.msg))?;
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
            sub: format!("{short} · {}", if is_index { t("индекс") } else { board.to_string() }),
            instrument: inst,
        });
    }
    hits.truncate(25);
    Ok(hits)
}

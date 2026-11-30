//! Yahoo Finance (неофициальный chart API v8). Работает без ключа, но нужен браузерный
//! User-Agent, один запрос на тикер (не больше 4 параллельно), query1 и query2 — взаимные резервы.
use super::cache::memo;
use super::net::{enc, get_json, NetError};
use super::{downsample, group_for_yahoo, map_limit, num, pct_of, Market, Opts, ProviderResult, Quote, SearchHit};
use crate::config::{Instrument, Source};
use crate::i18n::t;
use serde_json::Value;
use std::collections::HashMap;

const HOSTS: &[&str] = &["https://query1.finance.yahoo.com", "https://query2.finance.yahoo.com"];

fn yget(path: &str) -> Result<Value, NetError> {
    let mut last = None;
    for host in HOSTS {
        match get_json(&format!("{host}{path}"), 1) {
            Ok(v) => return Ok(v),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap())
}

fn chart(symbol: &str, range: &str, interval: &str, ttl: i64) -> Result<Value, String> {
    let path = format!("/v8/finance/chart/{}?range={range}&interval={interval}&includePrePost=false", enc(symbol));
    memo(&format!("yahoo:{path}"), ttl, false, || {
        let r = yget(&path).map_err(|e| e.msg)?;
        let res = &r["chart"]["result"][0];
        if res.is_null() {
            return Err(r["chart"]["error"]["description"].as_str().map(str::to_string).unwrap_or_else(|| t("тикер не найден")));
        }
        Ok(res.clone())
    })
}

fn market_state(meta: &Value) -> Market {
    if meta["instrumentType"].as_str() == Some("CRYPTOCURRENCY") {
        return Market::Open;
    }
    let p = &meta["currentTradingPeriod"];
    if p.is_null() {
        return Market::Na;
    }
    let now = crate::format::now_ms() / 1000;
    let inside = |x: &Value| match (x["start"].as_i64(), x["end"].as_i64()) {
        (Some(s), Some(e)) => now >= s && now < e,
        _ => false,
    };
    if inside(&p["regular"]) {
        Market::Open
    } else if inside(&p["pre"]) {
        Market::Pre
    } else if inside(&p["post"]) {
        Market::Post
    } else {
        Market::Closed
    }
}

fn closes(r: &Value) -> Vec<f64> {
    let v: Vec<f64> = r["indicators"]["quote"][0]["close"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_f64()).collect())
        .unwrap_or_default();
    downsample(&v, 90)
}

pub fn provider(list: &[Instrument], opts: Opts) -> ProviderResult {
    let results = map_limit(list, 4, |i| -> Result<Option<(String, Quote)>, String> {
        let day = chart(&i.symbol, "1d", "5m", 10_000)?;
        let m = &day["meta"];
        let Some(price) = num(m.get("regularMarketPrice")) else { return Ok(None) };
        // при range=1d chartPreviousClose — закрытие предыдущей сессии
        let prev = num(m.get("chartPreviousClose")).or(num(m.get("previousClose"))).unwrap_or(price);
        let spark = opts.spark.then(|| {
            if opts.week {
                chart(&i.symbol, "5d", "30m", 15 * 60_000).map(|w| closes(&w)).unwrap_or_else(|_| closes(&day))
            } else {
                closes(&day)
            }
        });
        let q = Quote {
            price,
            change: price - prev,
            change_pct: pct_of(price - prev, prev),
            currency: m["currency"].as_str().map(|s| s.to_uppercase()).unwrap_or_else(|| "USD".into()),
            spark,
            updated_at: m["regularMarketTime"].as_i64().map(|s| s * 1000).unwrap_or_else(crate::format::now_ms),
            market: market_state(m),
            ..Default::default()
        };
        Ok(Some((i.key(), q)))
    });
    if !results.is_empty() && results.iter().all(|r| r.is_err()) {
        return Err(results.into_iter().find_map(|r| r.err()).unwrap_or_default());
    }
    Ok(results.into_iter().filter_map(|r| r.ok().flatten()).collect::<HashMap<_, _>>())
}

const ALLOWED: &[&str] = &["EQUITY", "ETF", "INDEX", "MUTUALFUND", "CRYPTOCURRENCY", "CURRENCY", "FUTURE"];

pub fn search(q: &str) -> Result<Vec<SearchHit>, String> {
    let q = q.trim();
    if q.is_empty() {
        return Ok(vec![]);
    }
    let path = format!("/v1/finance/search?q={}&quotesCount=15&newsCount=0&listsCount=0", enc(q));
    let r = memo(&format!("yahoo:{path}"), 600_000, false, || yget(&path).map_err(|e| e.msg))?;
    Ok(r["quotes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let sym = x["symbol"].as_str()?;
            let qt = x["quoteType"].as_str().unwrap_or("");
            if !ALLOWED.contains(&qt) {
                return None;
            }
            let title = x["longname"].as_str().or(x["shortname"].as_str()).unwrap_or(sym);
            let exch = x["exchDisp"].as_str().unwrap_or(qt);
            let ticker = sym.strip_suffix("-USD").unwrap_or(sym);
            Some(SearchHit {
                label: sym.to_string(),
                sub: format!("{title} · {exch}"),
                instrument: Instrument::new(Source::Yahoo, group_for_yahoo(qt), sym, ticker, title),
            })
        })
        .collect())
}

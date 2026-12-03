//! Yahoo Finance (неофициальный chart API v8). Работает без ключа, но нужен браузерный
//! User-Agent, один запрос на тикер (не больше 4 параллельно), query1 и query2 — взаимные резервы.
//! В `meta` ответа есть дневной диапазон, 52-недельный диапазон, биржа и название.
use super::cache::memo;
use super::net::{enc, get_json, NetError};
use super::{
    downsample, group_for_yahoo, map_limit, num, pct_of, Market, MarketDataProvider, Opts, ProviderResult, Quote,
    SearchHit, Series, Timeframe,
};
use crate::config::{Instrument, Source};
use crate::i18n::t;
use async_trait::async_trait;
use serde_json::Value;
use std::collections::HashMap;

const HOSTS: &[&str] = &["https://query1.finance.yahoo.com", "https://query2.finance.yahoo.com"];

pub struct Yahoo;

async fn yget(path: &str) -> Result<Value, NetError> {
    let mut last = None;
    for host in HOSTS {
        match get_json(&format!("{host}{path}"), 1).await {
            Ok(v) => return Ok(v),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap())
}

pub async fn chart(symbol: &str, range: &str, interval: &str, ttl: i64) -> Result<Value, String> {
    let path = format!("/v8/finance/chart/{}?range={range}&interval={interval}&includePrePost=false", enc(symbol));
    memo(&format!("yahoo:{path}"), ttl, false, async {
        let r = yget(&path).await.map_err(|e| e.msg)?;
        let res = &r["chart"]["result"][0];
        if res.is_null() {
            return Err(r["chart"]["error"]["description"].as_str().map(str::to_string).unwrap_or_else(|| t("тикер не найден")));
        }
        Ok(res.clone())
    })
    .await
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

/// Точки (время, закрытие) из ответа chart; пропуски (null) отбрасываются.
fn points(r: &Value) -> Vec<(i64, f64)> {
    let ts = r["timestamp"].as_array().cloned().unwrap_or_default();
    let close = r["indicators"]["quote"][0]["close"].as_array().cloned().unwrap_or_default();
    ts.iter()
        .zip(close.iter())
        .filter_map(|(t, c)| Some((t.as_i64()? * 1000, c.as_f64().filter(|v| v.is_finite())?)))
        .collect()
}

/// Диапазон и интервал Yahoo для периода.
fn plan(tf: Timeframe) -> (&'static str, &'static str) {
    match tf {
        Timeframe::D1 => ("1d", "5m"),
        Timeframe::W1 => ("5d", "15m"),
        Timeframe::M1 => ("1mo", "60m"),
        Timeframe::M3 => ("3mo", "1d"),
        Timeframe::M6 => ("6mo", "1d"),
        Timeframe::Ytd => ("ytd", "1d"),
        Timeframe::Y1 => ("1y", "1d"),
        Timeframe::Y5 => ("5y", "1wk"),
    }
}

/// История по символу Yahoo (используется и как запасной путь для крипты 5Y).
pub async fn history_symbol(symbol: &str, tf: Timeframe) -> Result<Series, String> {
    let (range, interval) = plan(tf);
    let r = chart(symbol, range, interval, tf.ttl_ms().min(10 * 60_000)).await?;
    let meta = &r["meta"];
    Ok(Series {
        points: points(&r),
        // при range=1d chartPreviousClose — закрытие предыдущей сессии
        prev_close: if tf == Timeframe::D1 { num(meta.get("chartPreviousClose")).or(num(meta.get("previousClose"))) } else { None },
        currency: meta["currency"].as_str().map(|s| s.to_uppercase()).unwrap_or_else(|| "USD".into()),
        source: "Yahoo Finance".into(),
    })
}

#[async_trait]
impl MarketDataProvider for Yahoo {
    async fn quotes(&self, list: &[Instrument], opts: Opts) -> ProviderResult {
        let items: Vec<Instrument> = list.to_vec();
        let results = map_limit(items, 4, move |i| async move {
            let day = chart(&i.symbol, "1d", "5m", 10_000).await?;
            let m = &day["meta"];
            let Some(price) = num(m.get("regularMarketPrice")) else { return Ok::<_, String>(None) };
            let prev = num(m.get("chartPreviousClose")).or(num(m.get("previousClose"))).unwrap_or(price);
            let spark = if !opts.spark {
                None
            } else if opts.week {
                Some(match chart(&i.symbol, "5d", "30m", 15 * 60_000).await {
                    Ok(w) => downsample(&points(&w).iter().map(|p| p.1).collect::<Vec<_>>(), 90),
                    Err(_) => downsample(&points(&day).iter().map(|p| p.1).collect::<Vec<_>>(), 90),
                })
            } else {
                Some(downsample(&points(&day).iter().map(|p| p.1).collect::<Vec<_>>(), 90))
            };
            let open = day["indicators"]["quote"][0]["open"]
                .as_array()
                .and_then(|a| a.iter().find_map(|v| v.as_f64()));
            let exchange = m["fullExchangeName"].as_str().or(m["exchangeName"].as_str()).map(str::to_string);
            let q = Quote {
                price,
                change: price - prev,
                change_pct: pct_of(price - prev, prev),
                currency: m["currency"].as_str().map(|s| s.to_uppercase()).unwrap_or_else(|| "USD".into()),
                spark,
                updated_at: m["regularMarketTime"].as_i64().map(|s| s * 1000).unwrap_or_else(crate::format::now_ms),
                market: market_state(m),
                open,
                prev_close: Some(prev),
                day_low: num(m.get("regularMarketDayLow")),
                day_high: num(m.get("regularMarketDayHigh")),
                w52_low: num(m.get("fiftyTwoWeekLow")),
                w52_high: num(m.get("fiftyTwoWeekHigh")),
                exchange,
                ..Default::default()
            };
            Ok(Some((i.key(), q)))
        })
        .await;
        if !results.is_empty() && results.iter().all(|r| r.is_err()) {
            return Err(results.into_iter().find_map(|r| r.err()).unwrap_or_default());
        }
        Ok(results.into_iter().filter_map(|r| r.ok().flatten()).collect::<HashMap<_, _>>())
    }

    async fn history(&self, inst: &Instrument, tf: Timeframe) -> Result<Series, String> {
        history_symbol(&inst.symbol, tf).await
    }

    async fn search(&self, q: &str) -> Result<Vec<SearchHit>, String> {
        const ALLOWED: &[&str] = &["EQUITY", "ETF", "INDEX", "MUTUALFUND", "CRYPTOCURRENCY", "CURRENCY", "FUTURE"];
        let q = q.trim();
        if q.is_empty() {
            return Ok(vec![]);
        }
        let path = format!("/v1/finance/search?q={}&quotesCount=15&newsCount=0&listsCount=0", enc(q));
        let r = memo(&format!("yahoo:{path}"), 600_000, true, async { yget(&path).await.map_err(|e| e.msg) }).await?;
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
}

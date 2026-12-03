//! CoinGecko public API: `/coins/markets` отдаёт цены, изменение и диапазон за 24 ч и 7-дневный
//! спарклайн сразу для всех монет; история — `/coins/{id}/market_chart`. Бесплатный доступ
//! ограничен 365 днями истории, поэтому 5Y берётся у Yahoo (`BTC-USD`). Кэш минимум 55 с.
use super::cache::memo;
use super::net::{enc, get_json};
use super::{downsample, num, yahoo, Market, MarketDataProvider, Opts, ProviderResult, Quote, SearchHit, Series, Timeframe};
use crate::config::Instrument;
use async_trait::async_trait;
use std::collections::HashMap;

const BASE: &str = "https://api.coingecko.com/api/v3";

pub struct CoinGecko;

/// Символ Yahoo для монеты: BTC-USD.
fn yahoo_symbol(i: &Instrument) -> String {
    format!("{}-{}", i.ticker.to_uppercase(), i.vs.clone().unwrap_or_else(|| "usd".into()).to_uppercase())
}

/// Запасной путь: котировки монет через Yahoo, ключи — как у исходных инструментов.
async fn quotes_via_yahoo(list: &[Instrument], opts: Opts) -> ProviderResult {
    let proxies: Vec<Instrument> = list.iter().map(|i| Instrument::us(&yahoo_symbol(i), &i.title)).collect();
    let got = yahoo::Yahoo.quotes(&proxies, opts).await?;
    let mut out = HashMap::new();
    for (orig, proxy) in list.iter().zip(&proxies) {
        if let Some(mut q) = got.get(&proxy.key()).cloned() {
            q.market = Market::Open;
            q.exchange = Some("Yahoo Finance".into());
            out.insert(orig.key(), q);
        }
    }
    if out.is_empty() {
        return Err("CoinGecko/Yahoo: нет данных".into());
    }
    Ok(out)
}

#[async_trait]
impl MarketDataProvider for CoinGecko {
    async fn quotes(&self, list: &[Instrument], opts: Opts) -> ProviderResult {
        match self.quotes_cg(list, opts).await {
            Ok(r) if !r.is_empty() => Ok(r),
            // лимит бесплатного API (429) или сбой — берём котировки у Yahoo
            Ok(_) | Err(_) => quotes_via_yahoo(list, opts).await,
        }
    }

    async fn history(&self, inst: &Instrument, tf: Timeframe) -> Result<Series, String> {
        match self.history_cg(inst, tf).await {
            Ok(s) => Ok(s),
            Err(_) => yahoo::history_symbol(&yahoo_symbol(inst), tf).await,
        }
    }

    async fn search(&self, q: &str) -> Result<Vec<SearchHit>, String> {
        match self.search_cg(q).await {
            Ok(v) => Ok(v),
            // лимит CoinGecko — ищем монеты через Yahoo (BTC-USD и т. п.)
            Err(e) => {
                let hits = yahoo::Yahoo.search(q).await.unwrap_or_default();
                let crypto: Vec<SearchHit> = hits.into_iter().filter(|h| h.instrument.group == crate::config::Group::Crypto).collect();
                if crypto.is_empty() { Err(e) } else { Ok(crypto) }
            }
        }
    }
}

impl CoinGecko {
    async fn quotes_cg(&self, list: &[Instrument], opts: Opts) -> ProviderResult {
        let mut res = HashMap::new();
        let mut by_vs: HashMap<String, Vec<&Instrument>> = HashMap::new();
        for i in list {
            by_vs.entry(i.vs.clone().unwrap_or_else(|| "usd".into())).or_default().push(i);
        }
        for (vs, items) in by_vs {
            let mut ids: Vec<&str> = items.iter().map(|i| i.symbol.as_str()).collect();
            ids.sort();
            ids.dedup();
            let url = format!(
                "{BASE}/coins/markets?vs_currency={vs}&ids={}&sparkline=true&price_change_percentage=24h",
                enc(&ids.join(","))
            );
            let data = memo(&url, 55_000, false, async { get_json(&url, 1).await.map_err(|e| e.msg) }).await?;
            for m in data.as_array().into_iter().flatten() {
                let Some(price) = num(m.get("current_price")) else { continue };
                let spark7d: Vec<f64> = m["sparkline_in_7d"]["price"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|x| x.as_f64()).collect())
                    .unwrap_or_default();
                let updated = m["last_updated"]
                    .as_str()
                    .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                    .map(|d| d.timestamp_millis())
                    .unwrap_or_else(crate::format::now_ms);
                let change = num(m.get("price_change_24h")).unwrap_or(0.0);
                for i in items.iter().filter(|x| m["id"].as_str() == Some(x.symbol.as_str())) {
                    let spark = opts.spark.then(|| {
                        let src = if opts.week { &spark7d[..] } else { &spark7d[spark7d.len().saturating_sub(24)..] };
                        downsample(src, 90)
                    });
                    res.insert(
                        i.key(),
                        Quote {
                            price,
                            change,
                            change_pct: num(m.get("price_change_percentage_24h")).unwrap_or(0.0),
                            currency: vs.to_uppercase(),
                            spark,
                            updated_at: updated,
                            market: Market::Open, // крипторынок 24/7
                            prev_close: Some(price - change),
                            day_low: num(m.get("low_24h")),
                            day_high: num(m.get("high_24h")),
                            exchange: Some("CoinGecko".into()),
                            ..Default::default()
                        },
                    );
                }
            }
        }
        Ok(res)
    }

    async fn history_cg(&self, inst: &Instrument, tf: Timeframe) -> Result<Series, String> {
        let vs = inst.vs.clone().unwrap_or_else(|| "usd".into());
        if tf == Timeframe::Y5 {
            // бесплатный CoinGecko не отдаёт больше года — запасной путь через Yahoo
            return yahoo::history_symbol(&yahoo_symbol(inst), tf).await;
        }
        let days = tf.days().min(365);
        let url = format!("{BASE}/coins/{}/market_chart?vs_currency={vs}&days={days}", enc(&inst.symbol));
        let data = memo(&url, tf.ttl_ms().max(120_000), false, async { get_json(&url, 1).await.map_err(|e| e.msg) }).await?;
        let points: Vec<(i64, f64)> = data["prices"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p[0].as_f64()? as i64, p[1].as_f64()?)))
            .collect();
        if points.len() < 2 {
            return Err("CoinGecko: нет истории".into());
        }
        let prev_close = (tf == Timeframe::D1).then(|| points[0].1);
        Ok(Series { points, prev_close, currency: vs.to_uppercase(), source: "CoinGecko".into() })
    }

    async fn search_cg(&self, q: &str) -> Result<Vec<SearchHit>, String> {
        let q = q.trim();
        if q.chars().count() < 2 {
            return Ok(vec![]);
        }
        let url = format!("{BASE}/search?query={}", enc(q));
        let r = memo(&url, 600_000, true, async { get_json(&url, 1).await.map_err(|e| e.msg) }).await?;
        Ok(r["coins"]
            .as_array()
            .into_iter()
            .flatten()
            .take(15)
            .filter_map(|c| {
                let id = c["id"].as_str()?;
                let name = c["name"].as_str().unwrap_or(id);
                let sym = c["symbol"].as_str().unwrap_or(id).to_uppercase();
                let rank = c["market_cap_rank"].as_u64().map(|r| format!(" · #{r}")).unwrap_or_default();
                Some(SearchHit { label: format!("{sym}/USD"), sub: format!("{name}{rank}"), instrument: Instrument::crypto(id, &sym, name) })
            })
            .collect())
    }
}

//! CoinGecko public API: один запрос /coins/markets отдаёт цены, изменение за 24 ч и
//! 7-дневный спарклайн сразу для всех монет. Бесплатный лимит невелик — кэш минимум 55 с.
use super::cache::memo;
use super::net::{enc, get_json};
use super::{downsample, num, Market, Opts, ProviderResult, Quote, SearchHit};
use crate::config::Instrument;
use std::collections::HashMap;

const BASE: &str = "https://api.coingecko.com/api/v3";

pub fn provider(list: &[Instrument], opts: Opts) -> ProviderResult {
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
        let data = memo(&url, 55_000, false, || get_json(&url, 1).map_err(|e| e.msg))?;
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
            for i in items.iter().filter(|x| m["id"].as_str() == Some(x.symbol.as_str())) {
                let spark = opts.spark.then(|| {
                    let src = if opts.week { &spark7d[..] } else { &spark7d[spark7d.len().saturating_sub(24)..] };
                    downsample(src, 90)
                });
                res.insert(
                    i.key(),
                    Quote {
                        price,
                        change: num(m.get("price_change_24h")).unwrap_or(0.0),
                        change_pct: num(m.get("price_change_percentage_24h")).unwrap_or(0.0),
                        currency: vs.to_uppercase(),
                        spark,
                        updated_at: updated,
                        market: Market::Open, // крипторынок 24/7
                        ..Default::default()
                    },
                );
            }
        }
    }
    Ok(res)
}

pub fn search(q: &str) -> Result<Vec<SearchHit>, String> {
    let q = q.trim();
    if q.chars().count() < 2 {
        return Ok(vec![]);
    }
    let url = format!("{BASE}/search?query={}", enc(q));
    let r = memo(&url, 600_000, false, || get_json(&url, 1).map_err(|e| e.msg))?;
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
            Some(SearchHit {
                label: format!("{sym}/USD"),
                sub: format!("{name}{rank}"),
                instrument: Instrument::crypto(id, &sym, name),
            })
        })
        .collect())
}

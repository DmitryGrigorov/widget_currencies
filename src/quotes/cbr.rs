//! Официальные курсы ЦБ РФ (зеркало cbr-xml-daily.ru).
//! Пара A/B считается кросс-курсом через рубль: USD/KZT = (USD→RUB) / (KZT→RUB).
//! Спарклайн — история официальных курсов по цепочке PreviousURL (архивы неизменны,
//! поэтому кэшируются на диске).
use super::cache::memo;
use super::net::get_json;
use super::{Market, Opts, ProviderResult, Quote, SearchHit};
use crate::config::Instrument;
use crate::i18n::is_en;
use serde_json::Value;
use std::collections::HashMap;

const DAILY: &str = "https://www.cbr-xml-daily.ru/daily_json.js";
const HISTORY_POINTS: usize = 12;

fn daily() -> Result<Value, String> {
    memo("cbr:daily", 10 * 60_000, false, || get_json(DAILY, 2).map_err(|e| e.msg))
}

fn archive(url: &str) -> Result<Value, String> {
    memo(&format!("cbr:{url}"), 365 * 86_400_000, true, || get_json(url, 1).map_err(|e| e.msg))
}

fn rub_per(d: &Value, code: &str, previous: bool) -> f64 {
    if code == "RUB" {
        return 1.0;
    }
    let v = &d["Valute"][code];
    let val = v[if previous { "Previous" } else { "Value" }].as_f64();
    let nominal = v["Nominal"].as_f64();
    match (val, nominal) {
        (Some(x), Some(n)) if n != 0.0 => x / n,
        _ => f64::NAN,
    }
}

pub fn parse_pair(symbol: &str) -> (String, String) {
    let up = symbol.to_uppercase();
    let mut parts = up.split(|c: char| c == '/' || c == '-' || c.is_whitespace()).filter(|s| !s.is_empty());
    let a = parts.next().unwrap_or("").to_string();
    let b = parts.next().unwrap_or("RUB").to_string();
    (a, b)
}

fn pair_rate(d: &Value, symbol: &str, previous: bool) -> f64 {
    let (a, b) = parse_pair(symbol);
    rub_per(d, &a, previous) / rub_per(d, &b, previous)
}

fn history(d: &Value) -> Vec<Value> {
    let mut out = vec![d.clone()];
    let mut url = d["PreviousURL"].as_str().map(str::to_string);
    while out.len() < HISTORY_POINTS {
        let Some(u) = url.take() else { break };
        let full = if u.starts_with("//") { format!("https:{u}") } else { u };
        match archive(&full) {
            Ok(a) => {
                url = a["PreviousURL"].as_str().map(str::to_string);
                out.push(a);
            }
            Err(_) => break, // нет архива — рисуем то, что есть
        }
    }
    out.reverse();
    out
}

fn parse_date(s: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(s).map(|d| d.timestamp_millis()).unwrap_or_else(|_| crate::format::now_ms())
}

pub fn provider(list: &[Instrument], opts: Opts) -> ProviderResult {
    let d = daily()?;
    let hist = if opts.spark { history(&d) } else { vec![] };
    let mut res = HashMap::new();
    for i in list {
        let price = pair_rate(&d, &i.symbol, false);
        if !price.is_finite() {
            continue;
        }
        let prev = pair_rate(&d, &i.symbol, true);
        let change = if prev.is_finite() { price - prev } else { 0.0 };
        let spark = opts.spark.then(|| {
            hist.iter().map(|h| pair_rate(h, &i.symbol, false)).filter(|x| x.is_finite()).collect::<Vec<_>>()
        });
        res.insert(
            i.key(),
            Quote {
                price,
                change,
                change_pct: if prev.is_finite() && prev != 0.0 { change / prev * 100.0 } else { 0.0 },
                currency: parse_pair(&i.symbol).1,
                spark,
                updated_at: parse_date(d["Date"].as_str().unwrap_or("")),
                market: Market::Na, // официальный курс устанавливается раз в день
                ..Default::default()
            },
        );
    }
    Ok(res)
}

pub fn search(q: &str) -> Result<Vec<SearchHit>, String> {
    let d = daily()?;
    let query = q.trim().to_uppercase();
    let valutes = d["Valute"].as_object().cloned().unwrap_or_default();
    let name = |code: &str| -> Option<String> {
        if code == "RUB" {
            return Some(if is_en() { "Russian ruble".into() } else { "Рубль".into() });
        }
        valutes.get(code).and_then(|v| v["Name"].as_str()).map(str::to_string)
    };
    let mut hits = Vec::new();
    // Пользователь ввёл кросс-пару вида USD/KZT
    let (a, b) = parse_pair(&query);
    if a.len() == 3 && b.len() == 3 && query.len() > 3 && a != b {
        if let (Some(na), Some(nb)) = (name(&a), name(&b)) {
            let pair = format!("{a}/{b}");
            hits.push(SearchHit {
                label: pair.clone(),
                sub: format!("{}: {na} → {nb}", if is_en() { "CBR cross rate" } else { "Кросс-курс ЦБ" }),
                instrument: Instrument::fx(&pair, &na),
            });
        }
    }
    for (code, v) in &valutes {
        let vname = v["Name"].as_str().unwrap_or("");
        if !query.is_empty() && !code.contains(&query) && !vname.to_uppercase().contains(&query) {
            continue;
        }
        let pair = format!("{code}/RUB");
        let nominal = v["Nominal"].as_f64().unwrap_or(1.0);
        let sub = if nominal > 1.0 {
            format!("{vname} ({} {nominal})", if is_en() { "per" } else { "за" })
        } else {
            vname.to_string()
        };
        hits.push(SearchHit { label: pair.clone(), sub, instrument: Instrument::fx(&pair, vname) });
    }
    hits.truncate(40);
    Ok(hits)
}

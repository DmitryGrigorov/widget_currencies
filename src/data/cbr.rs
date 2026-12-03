//! Официальные курсы ЦБ РФ.
//!  - текущий курс и вчерашний — зеркало cbr-xml-daily.ru (JSON);
//!  - история 1M…5Y — официальный `cbr.ru/scripts/XML_dynamic.asp` (без ключа);
//!  - 1D/1W для пар к рублю — валютный рынок Мосбиржи (CETS), у ЦБ внутри дня одна точка.
//! Пара A/B считается кросс-курсом через рубль: USD/KZT = (USD→RUB) / (KZT→RUB).
use super::cache::memo;
use super::net::get_json;
use super::{moex, Market, MarketDataProvider, Opts, ProviderResult, Quote, SearchHit, Series, Timeframe};
use crate::config::Instrument;
use crate::i18n::is_en;
use async_trait::async_trait;
use chrono::{Duration, NaiveDate, TimeZone, Utc};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

const DAILY: &str = "https://www.cbr-xml-daily.ru/daily_json.js";
const SPARK_POINTS: usize = 12;

pub struct Cbr;

async fn daily() -> Result<Value, String> {
    memo("cbr:daily", 10 * 60_000, false, async { get_json(DAILY, 2).await.map_err(|e| e.msg) }).await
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

fn parse_date(s: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(s).map(|d| d.timestamp_millis()).unwrap_or_else(|_| crate::format::now_ms())
}

/// Дневные курсы валюты к рублю за `days` дней: дата → рублей за 1 единицу.
async fn dynamic(d: &Value, code: &str, days: i64) -> Result<BTreeMap<NaiveDate, f64>, String> {
    let id = d["Valute"][code]["ID"].as_str().ok_or_else(|| format!("{code}: нет в справочнике ЦБ"))?.to_string();
    let to = Utc::now().date_naive();
    let from = to - Duration::days(days.max(10));
    let url = format!(
        "https://www.cbr.ru/scripts/XML_dynamic.asp?date_req1={}&date_req2={}&VAL_NM_RQ={id}",
        from.format("%d/%m/%Y"),
        to.format("%d/%m/%Y")
    );
    // архив за прошлые дни не меняется — кэшируем на диске, свежие дни подтянутся через 6 часов
    let body = memo(&format!("cbr:dyn:{url}"), 6 * 3_600_000, true, async {
        let text = super::net::get_text(&url, 2).await.map_err(|e| e.msg)?;
        Ok(Value::String(text))
    })
    .await?;
    let xml = body.as_str().unwrap_or("");
    let mut out = BTreeMap::new();
    for rec in xml.split("<Record ").skip(1) {
        let date = rec.split("Date=\"").nth(1).and_then(|s| s.get(..10));
        let nominal = between(rec, "<Nominal>", "</Nominal>").and_then(|s| s.replace(',', ".").parse::<f64>().ok());
        let value = between(rec, "<Value>", "</Value>").and_then(|s| s.replace(',', ".").parse::<f64>().ok());
        if let (Some(date), Some(n), Some(v)) = (date, nominal, value) {
            if let Ok(dt) = NaiveDate::parse_from_str(date, "%d.%m.%Y") {
                if n > 0.0 {
                    out.insert(dt, v / n);
                }
            }
        }
    }
    if out.is_empty() {
        return Err("ЦБ: пустая история".into());
    }
    Ok(out)
}

fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let start = s.find(a)? + a.len();
    let end = s[start..].find(b)? + start;
    Some(&s[start..end])
}

fn date_ms(d: NaiveDate) -> i64 {
    // официальный курс устанавливается на дату — ставим полдень по Москве
    let msk = chrono::FixedOffset::east_opt(3 * 3600).unwrap();
    msk.from_local_datetime(&d.and_hms_opt(12, 0, 0).unwrap()).single().map(|t| t.timestamp_millis()).unwrap_or(0)
}

/// Ряд курса пары по дням (кросс через рубль).
async fn cbr_series(d: &Value, symbol: &str, days: i64) -> Result<Series, String> {
    let (a, b) = parse_pair(symbol);
    let sa = if a == "RUB" { None } else { Some(dynamic(d, &a, days).await?) };
    let sb = if b == "RUB" { None } else { Some(dynamic(d, &b, days).await?) };
    let dates: Vec<NaiveDate> = match (&sa, &sb) {
        (Some(x), _) => x.keys().copied().collect(),
        (None, Some(y)) => y.keys().copied().collect(),
        _ => vec![],
    };
    let points: Vec<(i64, f64)> = dates
        .into_iter()
        .filter_map(|dt| {
            let va = sa.as_ref().map(|m| m.get(&dt).copied()).unwrap_or(Some(1.0))?;
            let vb = sb.as_ref().map(|m| m.get(&dt).copied()).unwrap_or(Some(1.0))?;
            (vb != 0.0).then(|| (date_ms(dt), va / vb))
        })
        .collect();
    Ok(Series { points, prev_close: None, currency: b, source: "ЦБ РФ".into() })
}

#[async_trait]
impl MarketDataProvider for Cbr {
    async fn quotes(&self, list: &[Instrument], opts: Opts) -> ProviderResult {
        let d = daily().await?;
        let mut res = HashMap::new();
        for i in list {
            let price = pair_rate(&d, &i.symbol, false);
            if !price.is_finite() {
                continue;
            }
            let prev = pair_rate(&d, &i.symbol, true);
            let change = if prev.is_finite() { price - prev } else { 0.0 };
            // спарклайн — последние ~12 официальных курсов
            let spark = if opts.spark {
                cbr_series(&d, &i.symbol, 20).await.ok().map(|s| {
                    let v: Vec<f64> = s.points.iter().map(|p| p.1).collect();
                    v[v.len().saturating_sub(SPARK_POINTS)..].to_vec()
                })
            } else {
                None
            };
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
                    prev_close: prev.is_finite().then_some(prev),
                    exchange: Some(if is_en() { "Bank of Russia".into() } else { "ЦБ РФ".into() }),
                    ..Default::default()
                },
            );
        }
        Ok(res)
    }

    async fn history(&self, inst: &Instrument, tf: Timeframe) -> Result<Series, String> {
        let (a, b) = parse_pair(&inst.symbol);
        // внутри дня — биржевой курс Мосбиржи, если пара к рублю там торгуется
        if tf.intraday() && b == "RUB" {
            if let Ok(s) = moex::fx_history(&a, tf).await {
                if s.points.len() >= 2 {
                    return Ok(s);
                }
            }
        }
        let d = daily().await?;
        let mut s = cbr_series(&d, &inst.symbol, tf.days()).await?;
        if tf.intraday() {
            // у ЦБ внутри дня одна точка — показываем последние официальные курсы
            let keep = if tf == Timeframe::D1 { 2 } else { 6 };
            s.points = s.points[s.points.len().saturating_sub(keep)..].to_vec();
        }
        Ok(s)
    }

    async fn search(&self, q: &str) -> Result<Vec<SearchHit>, String> {
        let d = daily().await?;
        let query = q.trim().to_uppercase();
        let valutes = d["Valute"].as_object().cloned().unwrap_or_default();
        let name = |code: &str| -> Option<String> {
            if code == "RUB" {
                return Some(if is_en() { "Russian ruble".into() } else { "Рубль".into() });
            }
            valutes.get(code).and_then(|v| v["Name"].as_str()).map(str::to_string)
        };
        let mut hits = Vec::new();
        // пользователь ввёл кросс-пару вида USD/KZT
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
}

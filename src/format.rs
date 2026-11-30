//! Форматирование цен, изменений и времени для RU (1 234,56) и EN (1,234.56).
use crate::config::{AppConfig, Group, Instrument};
use crate::i18n::{is_en, t};
use chrono::{Local, TimeZone};

/// Типографский минус той же ширины, что и плюс.
pub const MINUS: char = '−';

fn currency_symbol(code: &str) -> Option<(&'static str, bool)> {
    Some(match code {
        "RUB" => ("₽", false),
        "USD" => ("$", true),
        "EUR" => ("€", true),
        "GBP" => ("£", true),
        "CNY" => ("¥", false),
        "JPY" => ("¥", true),
        "KZT" => ("₸", false),
        "TRY" => ("₺", false),
        "UAH" => ("₴", false),
        "INR" => ("₹", true),
        "BYN" => ("Br", false),
        "HKD" => ("HK$", true),
        "AMD" => ("֏", false),
        "GEL" => ("₾", false),
        _ => return None,
    })
}

/// Модуль числа с разделителями разрядов.
pub fn number(v: f64, decimals: u32, locale: &str) -> String {
    let s = format!("{:.*}", decimals as usize, v.abs());
    let (int, frac) = match s.split_once('.') {
        Some((i, f)) => (i.to_string(), Some(f.to_string())),
        None => (s, None),
    };
    let (group_sep, dec_sep) = if locale == "en" { (',', '.') } else { ('\u{00A0}', ',') };
    let mut out = String::new();
    let digits: Vec<char> = int.chars().collect();
    for (i, c) in digits.iter().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(group_sep);
        }
        out.push(*c);
    }
    if let Some(f) = frac {
        out.push(dec_sep);
        out.push_str(&f);
    }
    out
}

pub fn price(v: f64, currency: &str, decimals: u32, locale: &str, with_symbol: bool) -> String {
    let n = format!("{}{}", if v < 0.0 { MINUS.to_string() } else { String::new() }, number(v, decimals, locale));
    if !with_symbol {
        return n;
    }
    match currency_symbol(currency) {
        Some((s, true)) => format!("{s}{n}"),
        Some((s, false)) => format!("{n} {s}"),
        None => format!("{n} {currency}"),
    }
}

fn sign(v: f64) -> String {
    if v > 0.0 {
        "+".into()
    } else if v < 0.0 {
        MINUS.to_string()
    } else {
        String::new()
    }
}

pub fn change(v: f64, decimals: u32, locale: &str) -> String {
    format!("{}{}", sign(v), number(v, decimals, locale))
}

pub fn pct(v: f64, locale: &str) -> String {
    format!("{}{}%", sign(v), number(v, 2, locale))
}

/// Точность: своя у инструмента → по умолчанию для группы; мелкие цены получают больше знаков.
pub fn decimals_for(i: &Instrument, cfg: &AppConfig, price: Option<f64>) -> u32 {
    if let Some(d) = i.decimals {
        return d;
    }
    let base = match i.group {
        Group::Fx => cfg.display.decimals_fx,
        Group::Crypto => cfg.display.decimals_crypto,
        _ => cfg.display.decimals_stock,
    };
    match price {
        Some(p) if p != 0.0 && p.abs() < 1.0 => base.max(4),
        Some(p) if p.abs() < 10.0 && i.group == Group::Crypto => base.max(2),
        _ => base,
    }
}

/// Имя в виджете: своё имя → название → тикер (встроенные названия переводятся).
pub fn display_name(i: &Instrument) -> String {
    if let Some(n) = i.display_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return t(n);
    }
    if !i.title.is_empty() {
        return t(&i.title);
    }
    i.ticker.clone()
}

/// Время: сегодня — только часы, иначе дата и время.
pub fn clock(ts_ms: i64) -> String {
    let Some(d) = Local.timestamp_millis_opt(ts_ms).single() else { return String::new() };
    let today = Local::now().date_naive() == d.date_naive();
    match (today, is_en()) {
        (true, false) => d.format("%H:%M:%S").to_string(),
        (true, true) => d.format("%-I:%M:%S %p").to_string(),
        (false, false) => d.format("%d.%m, %H:%M").to_string(),
        (false, true) => d.format("%-m/%-d, %-I:%M %p").to_string(),
    }
}

/// Короткая дата для статуса ЦБ: 28.11 / 11/28.
pub fn short_date(ts_ms: i64) -> String {
    let Some(d) = Local.timestamp_millis_opt(ts_ms).single() else { return String::new() };
    if is_en() { d.format("%-m/%-d").to_string() } else { d.format("%d.%m").to_string() }
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers() {
        assert_eq!(number(1234.5, 2, "en"), "1,234.50");
        assert_eq!(number(1234567.0, 0, "ru"), "1\u{00A0}234\u{00A0}567");
        assert_eq!(price(-3.0, "USD", 1, "en", true), "$−3.0");
        assert_eq!(price(285.7, "RUB", 2, "ru", true), "285,70 ₽");
        assert_eq!(pct(-0.5, "ru"), "−0,50%");
        assert_eq!(price(1631.2, "USD", 0, "ru", true), "$1\u{00A0}631");
    }
}

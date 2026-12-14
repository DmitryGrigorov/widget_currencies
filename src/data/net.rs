//! Асинхронный HTTP (reqwest + TLS Windows) с защитой от сбоев:
//!  - повтор с экспоненциальной задержкой для временных ошибок (таймаут, 5xx, 429);
//!  - «предохранитель» на хост: после серии ошибок хост временно не опрашивается;
//!  - MOEX: если TLS к iss.moex.com не проходит (Russian Trusted Root CA не установлен
//!    в Windows), публичные данные берутся по HTTP.
use crate::i18n::{t, tv};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(UA)
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(15))
            .gzip(true)
            .build()
            .expect("http client")
    })
}

#[derive(Debug, Clone)]
pub struct NetError {
    pub msg: String,
    pub retryable: bool,
    /// Ошибка соединения/TLS, а не HTTP-статус.
    pub transport: bool,
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.msg)
    }
}

struct Breaker {
    fails: u32,
    until: Option<Instant>,
}

fn breakers() -> &'static Mutex<HashMap<String, Breaker>> {
    static B: OnceLock<Mutex<HashMap<String, Breaker>>> = OnceLock::new();
    B.get_or_init(Default::default)
}

/// После первой TLS-ошибки к MOEX сразу идём по HTTP.
static MOEX_TLS_BROKEN: AtomicBool = AtomicBool::new(false);

fn host_of(url: &str) -> String {
    url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or("").to_string()
}

async fn once(url: &str) -> Result<String, NetError> {
    let resp = client().get(url).send().await.map_err(|e| NetError {
        msg: if e.is_connect() || e.is_timeout() { t("нет подключения к сети") } else { e.to_string() },
        retryable: true,
        transport: true,
    })?;
    let code = resp.status().as_u16();
    if !(200..300).contains(&code) {
        return Err(NetError { msg: format!("HTTP {code}"), retryable: code == 429 || code >= 500, transport: false });
    }
    resp.text().await.map_err(|e| NetError { msg: e.to_string(), retryable: true, transport: true })
}

async fn fetch(url: &str) -> Result<String, NetError> {
    if host_of(url) == "iss.moex.com" {
        if !MOEX_TLS_BROKEN.load(Ordering::Relaxed) {
            match once(url).await {
                Ok(text) => return Ok(text),
                Err(e) if !e.transport => return Err(e),
                Err(_) => MOEX_TLS_BROKEN.store(true, Ordering::Relaxed),
            }
        }
        return once(&url.replacen("https://", "http://", 1)).await;
    }
    once(url).await
}

pub async fn get_text(url: &str, retries: u32) -> Result<String, NetError> {
    let host = host_of(url);
    let prev_fails = {
        let map = breakers().lock().unwrap();
        if let Some(Breaker { until: Some(until), .. }) = map.get(&host) {
            if *until > Instant::now() {
                let secs = (*until - Instant::now()).as_secs() + 1;
                return Err(NetError {
                    msg: tv("источник временно недоступен, повтор через {s} с", &[("s", &secs.to_string())]),
                    retryable: false,
                    transport: false,
                });
            }
        }
        map.get(&host).map(|b| b.fails).unwrap_or(0)
    };

    let mut last = None;
    for attempt in 0..=retries {
        if attempt > 0 {
            let jitter = (crate::format::now_ms() % 300) as u64;
            tokio::time::sleep(Duration::from_millis(700 * 2u64.pow(attempt - 1) + jitter)).await;
        }
        match fetch(url).await {
            Ok(text) => {
                breakers().lock().unwrap().remove(&host);
                return Ok(text);
            }
            Err(e) => {
                let retry = e.retryable;
                last = Some(e);
                if !retry {
                    break;
                }
            }
        }
    }
    let fails = prev_fails + 1;
    // 15 с, 30 с, 1 мин … максимум 5 мин
    let until = (fails >= 2)
        .then(|| Instant::now() + Duration::from_millis((15_000u64 * 2u64.pow((fails - 2).min(5))).min(300_000)));
    breakers().lock().unwrap().insert(host, Breaker { fails, until });
    Err(last.unwrap_or(NetError { msg: "unknown error".into(), retryable: true, transport: true }))
}

pub async fn get_json(url: &str, retries: u32) -> Result<Value, NetError> {
    let text = get_text(url, retries).await?;
    serde_json::from_str(&text).map_err(|_| NetError { msg: t("некорректный ответ сервера"), retryable: false, transport: false })
}

/// Процентное кодирование для параметров запроса.
pub fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

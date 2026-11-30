//! HTTP с защитой от сбоев:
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

fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        ureq::Agent::config_builder()
            .user_agent(UA)
            .timeout_connect(Some(Duration::from_secs(6)))
            .timeout_global(Some(Duration::from_secs(15)))
            .http_status_as_error(false)
            .tls_config(tls)
            .build()
            .into()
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

fn once(url: &str) -> Result<String, NetError> {
    let mut resp = agent().get(url).call().map_err(|e| NetError {
        msg: if matches!(e, ureq::Error::Io(_) | ureq::Error::HostNotFound | ureq::Error::ConnectionFailed) {
            t("нет подключения к сети")
        } else {
            e.to_string()
        },
        retryable: true,
        transport: true,
    })?;
    let code = resp.status().as_u16();
    if !(200..300).contains(&code) {
        return Err(NetError { msg: format!("HTTP {code}"), retryable: code == 429 || code >= 500, transport: false });
    }
    resp.body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| NetError { msg: e.to_string(), retryable: true, transport: true })
}

fn fetch(url: &str) -> Result<String, NetError> {
    if host_of(url) == "iss.moex.com" {
        if !MOEX_TLS_BROKEN.load(Ordering::Relaxed) {
            match once(url) {
                Ok(text) => return Ok(text),
                Err(e) if !e.transport => return Err(e),
                Err(_) => MOEX_TLS_BROKEN.store(true, Ordering::Relaxed),
            }
        }
        return once(&url.replacen("https://", "http://", 1));
    }
    once(url)
}

pub fn get_text(url: &str, retries: u32) -> Result<String, NetError> {
    let host = host_of(url);
    let prev_fails = {
        let map = breakers().lock().unwrap();
        if let Some(b) = map.get(&host) {
            if let Some(until) = b.until {
                if until > Instant::now() {
                    let secs = (until - Instant::now()).as_secs() + 1;
                    return Err(NetError {
                        msg: tv("{h}: пауза после ошибок ({s} с)", &[("h", &host), ("s", &secs.to_string())]),
                        retryable: false,
                        transport: false,
                    });
                }
            }
        }
        map.get(&host).map(|b| b.fails).unwrap_or(0)
    };

    let mut last = None;
    for attempt in 0..=retries {
        if attempt > 0 {
            let jitter = (crate::format::now_ms() % 300) as u64;
            std::thread::sleep(Duration::from_millis(700 * 2u64.pow(attempt - 1) + jitter));
        }
        match fetch(url) {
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
    let until = (fails >= 2).then(|| {
        Instant::now() + Duration::from_millis((15_000u64 * 2u64.pow((fails - 2).min(5))).min(300_000))
    });
    breakers().lock().unwrap().insert(host, Breaker { fails, until });
    Err(last.unwrap_or(NetError { msg: "unknown error".into(), retryable: true, transport: true }))
}

pub fn get_json(url: &str, retries: u32) -> Result<Value, NetError> {
    let text = get_text(url, retries)?;
    serde_json::from_str(&text).map_err(|_| NetError {
        msg: t("некорректный ответ сервера"),
        retryable: false,
        transport: false,
    })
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

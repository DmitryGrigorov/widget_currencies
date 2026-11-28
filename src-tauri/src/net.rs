//! HTTP-запросы к биржевым API выполняются из Rust: так нет проблем с CORS у Yahoo/MOEX,
//! можно задать User-Agent и таймауты, а webview не может ходить куда попало.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use tauri::{AppHandle, Manager};

use crate::AppState;

const ALLOWED_HOSTS: &[&str] = &[
    "www.cbr-xml-daily.ru",
    "cbr-xml-daily.ru",
    "iss.moex.com",
    "query1.finance.yahoo.com",
    "query2.finance.yahoo.com",
    "api.coingecko.com",
];

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                 (KHTML, like Gecko) Chrome/131.0 Safari/537.36",
            )
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(12))
            .build()
            .expect("reqwest client")
    })
}

/// iss.moex.com подписан «Russian Trusted Root CA» (Минцифры), которого нет в webpki-roots
/// и в Windows по умолчанию. Если положить сертификат (DER или PEM) в папку конфига как
/// `russian_trusted_root_ca.cer`, он будет доверенным только для запросов к MOEX.
fn moex_client(app: &AppHandle) -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        let mut b = reqwest::Client::builder()
            .user_agent("QuotesWidget/1.0")
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(12));
        let path = app.state::<AppState>().config_path.with_file_name("russian_trusted_root_ca.cer");
        if let Ok(bytes) = std::fs::read(path) {
            let cert = reqwest::Certificate::from_der(&bytes)
                .or_else(|_| reqwest::Certificate::from_pem(&bytes));
            if let Ok(cert) = cert {
                b = b.add_root_certificate(cert);
            }
        }
        b.build().expect("reqwest client")
    })
}

/// После первой TLS-ошибки к MOEX сразу идём по HTTP, чтобы не тратить время на рукопожатие.
static MOEX_TLS_BROKEN: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub async fn http_get(app: AppHandle, url: String) -> Result<String, String> {
    let parsed = reqwest::Url::parse(&url).map_err(|e| format!("bad url: {e}"))?;
    let host = parsed.host_str().unwrap_or_default().to_string();
    if parsed.scheme() != "https" || !ALLOWED_HOSTS.contains(&host.as_str()) {
        return Err(format!("host not allowed: {host}"));
    }

    if host == "iss.moex.com" {
        if !MOEX_TLS_BROKEN.load(Ordering::Relaxed) {
            match get(moex_client(&app), parsed.clone()).await {
                Ok(text) => return Ok(text),
                Err(e) if e.starts_with("HTTP ") => return Err(e),
                Err(_) => MOEX_TLS_BROKEN.store(true, Ordering::Relaxed),
            }
        }
        // Публичные рыночные данные ISS доступны и по HTTP — запасной путь.
        let mut plain = parsed;
        let _ = plain.set_scheme("http");
        return get(client(), plain).await;
    }

    get(client(), parsed).await
}

async fn get(client: &reqwest::Client, url: reqwest::Url) -> Result<String, String> {
    let resp = client
        .get(url)
        .header("Accept", "application/json, text/javascript, */*")
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "timeout".to_string()
            } else {
                format!("network: {e}")
            }
        })?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    resp.text().await.map_err(|e| format!("read: {e}"))
}

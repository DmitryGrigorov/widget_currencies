//! Конфиг приложения: тот же `config.json`, что и у версии на Tauri, — поля в camelCase,
//! недостающие берутся из значений по умолчанию, так что старые и импортированные файлы читаются.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    Cbr,
    Moex,
    Yahoo,
    Coingecko,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    #[default]
    Fx,
    Ru,
    Us,
    Crypto,
}

pub const GROUP_ORDER: [Group; 4] = [Group::Fx, Group::Ru, Group::Us, Group::Crypto];

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Fx => "Валюты",
            Group::Ru => "Акции РФ (₽)",
            Group::Us => "Акции США ($)",
            Group::Crypto => "Криптовалюты",
        }
    }
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Cbr => "ЦБ РФ",
            Source::Moex => "Мосбиржа",
            Source::Yahoo => "Yahoo Finance",
            Source::Coingecko => "CoinGecko",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Instrument {
    pub id: String,
    pub source: Source,
    pub group: Group,
    /// cbr: 'USD/RUB'; moex: 'SBER'; yahoo: 'AAPL'; coingecko: 'bitcoin'
    pub symbol: String,
    pub ticker: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub market: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vs: Option<String>,
}

impl Instrument {
    /// Уникальный ключ котировки: источник + символ + режим торгов + валюта.
    pub fn key(&self) -> String {
        format!(
            "{:?}|{}|{}|{}",
            self.source,
            self.symbol,
            self.board.as_deref().unwrap_or(""),
            self.vs.as_deref().unwrap_or("")
        )
        .to_lowercase()
    }

    pub fn new(source: Source, group: Group, symbol: &str, ticker: &str, title: &str) -> Self {
        Self {
            id: uid(),
            source,
            group,
            symbol: symbol.into(),
            ticker: ticker.into(),
            title: title.into(),
            ..Default::default()
        }
    }

    pub fn fx(pair: &str, title: &str) -> Self {
        Self::new(Source::Cbr, Group::Fx, pair, pair, title)
    }
    pub fn moex(secid: &str, title: &str, index: bool) -> Self {
        let mut i = Self::new(Source::Moex, Group::Ru, secid, secid, title);
        i.market = Some(if index { "index" } else { "shares" }.into());
        i.board = Some(if index { "SNDX" } else { "TQBR" }.into());
        i
    }
    pub fn us(sym: &str, title: &str) -> Self {
        Self::new(Source::Yahoo, Group::Us, sym, sym, title)
    }
    pub fn crypto(id: &str, ticker: &str, title: &str) -> Self {
        let mut i = Self::new(Source::Coingecko, Group::Crypto, id, ticker, title);
        i.vs = Some("usd".into());
        i
    }
}

pub fn uid() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    format!("{:x}", t ^ (N.fetch_add(1, Ordering::Relaxed) << 48))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Display {
    pub decimals_stock: u32,
    pub decimals_fx: u32,
    pub decimals_crypto: u32,
    pub show_sparkline: bool,
    /// "day" | "week"
    pub spark_period: String,
    pub show_change_pct: bool,
    pub show_change_abs: bool,
    /// "chip" | "text"
    pub change_style: String,
    pub show_ticker: bool,
    pub show_currency: bool,
    pub show_footer: bool,
    /// "ru" | "en"
    pub number_locale: String,
    /// Язык интерфейса: "ru" | "en"
    pub language: String,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            decimals_stock: 2,
            decimals_fx: 4,
            decimals_crypto: 0,
            show_sparkline: true,
            spark_period: "day".into(),
            show_change_pct: true,
            show_change_abs: false,
            change_style: "chip".into(),
            show_ticker: true,
            show_currency: true,
            show_footer: true,
            number_locale: "ru".into(),
            language: "ru".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Appearance {
    /// "light" | "dark" | "system"
    pub mode: String,
    pub seed: String,
    /// "classic" | "pastel" | "mono" | "custom"
    pub trend: String,
    pub up_color: String,
    pub down_color: String,
    /// 0..100 — непрозрачность фона карточки
    pub bg_opacity: u32,
    /// 20..100
    pub text_opacity: u32,
    /// Сохраняется для совместимости с прежним конфигом; в нативной версии не используется.
    pub blur: u32,
    /// 0..100
    pub text_shadow: u32,
    /// "none" | "acrylic" | "blur" | "mica"
    pub glass: String,
    pub card_shadow: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            mode: "system".into(),
            seed: "#3F51B5".into(),
            trend: "pastel".into(),
            up_color: "#2E7D32".into(),
            down_color: "#C62828".into(),
            bg_opacity: 72,
            text_opacity: 100,
            blur: 0,
            text_shadow: 35,
            glass: "none".into(),
            card_shadow: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Typography {
    pub family: String,
    pub ticker_size: f32,
    pub ticker_weight: u32,
    pub price_size: f32,
    pub price_weight: u32,
    pub change_size: f32,
    pub change_weight: u32,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            family: "Segoe UI".into(),
            ticker_size: 13.0,
            ticker_weight: 500,
            price_size: 15.0,
            price_weight: 500,
            change_size: 12.0,
            change_weight: 600,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Layout {
    /// "list" | "table" | "ticker" | "grid"
    pub mode: String,
    /// "none" | "blocks" | "tabs"
    pub grouping: String,
    pub padding: f32,
    pub gap: f32,
    pub radius: f32,
    pub columns: u32,
    pub ticker_width: f32,
    pub ticker_animate: bool,
    pub ticker_speed: f32,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            mode: "list".into(),
            grouping: "blocks".into(),
            padding: 14.0,
            gap: 6.0,
            radius: 24.0,
            columns: 3,
            ticker_width: 720.0,
            ticker_animate: true,
            ticker_speed: 40.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Update {
    pub interval_sec: u64,
    pub save_traffic: bool,
}

impl Default for Update {
    fn default() -> Self {
        Self { interval_sec: 60, save_traffic: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WindowCfg {
    pub locked: bool,
    /// "top" | "normal" | "desktop"
    pub level: String,
    pub ghost: bool,
    pub ghost_opacity: u32,
    /// Позиция окна виджета (логические пиксели); None — правый верхний угол.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    /// Режим окна: "compact" — виджет, "expanded" — полное окно со списком и графиком.
    pub mode: String,
    /// Полное окно: позиция и размер (логические пиксели); None — по центру экрана.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expanded: Option<[f32; 4]>,
    pub expanded_maximized: bool,
    /// Полное окно поверх всех окон.
    pub expanded_on_top: bool,
    /// Крестик в полном окне прячет его в трей, а не завершает программу.
    pub close_to_tray: bool,
    /// Глобальная горячая клавиша показать/спрятать, например "Alt+Shift+C"; пусто — выключена.
    pub hotkey: String,
}

impl Default for WindowCfg {
    fn default() -> Self {
        Self {
            locked: false,
            level: "top".into(),
            ghost: false,
            ghost_opacity: 25,
            x: None,
            y: None,
            mode: "expanded".into(),
            expanded: None,
            expanded_maximized: false,
            expanded_on_top: false,
            close_to_tray: true,
            hotkey: "Alt+Shift+C".into(),
        }
    }
}

/// Состояние полного окна: выбранный инструмент, период, режим плашек.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DetailCfg {
    /// id выбранного инструмента.
    pub selected: String,
    /// "1D" | "1W" | "1M" | "3M" | "6M" | "YTD" | "1Y" | "5Y"
    pub timeframe: String,
    /// Плашки изменения в списке: "pct" | "abs" | "range".
    pub badge: String,
    /// id инструмента, цена которого показывается в подсказке значка трея; пусто — первый в списке.
    pub tray_ticker: String,
    /// Ширина списка слева.
    pub sidebar: f32,
}

impl Default for DetailCfg {
    fn default() -> Self {
        Self { selected: String::new(), timeframe: "1D".into(), badge: "pct".into(), tray_ticker: String::new(), sidebar: 330.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub version: u32,
    pub instruments: Vec<Instrument>,
    pub display: Display,
    pub appearance: Appearance,
    pub typography: Typography,
    pub layout: Layout,
    pub update: Update,
    pub window: WindowCfg,
    pub detail: DetailCfg,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: 1,
            instruments: default_instruments(),
            display: Display::default(),
            appearance: Appearance::default(),
            typography: Typography::default(),
            layout: Layout::default(),
            update: Update::default(),
            window: WindowCfg::default(),
            detail: DetailCfg::default(),
        }
    }
}

pub fn default_instruments() -> Vec<Instrument> {
    let mut sber = Instrument::moex("SBER", "Сбербанк", false);
    sber.display_name = Some("Сбер".into());
    vec![
        Instrument::fx("USD/RUB", "Доллар США"),
        Instrument::fx("EUR/RUB", "Евро"),
        Instrument::fx("CNY/RUB", "Китайский юань"),
        sber,
        Instrument::moex("GAZP", "Газпром", false),
        Instrument::moex("LKOH", "Лукойл", false),
        Instrument::moex("YDEX", "Яндекс", false),
        Instrument::us("AAPL", "Apple Inc."),
        Instrument::us("NVDA", "NVIDIA Corporation"),
        Instrument::us("SPY", "SPDR S&P 500 ETF"),
        Instrument::crypto("bitcoin", "BTC", "Bitcoin"),
    ]
}

impl AppConfig {
    /// Разбор JSON с подстановкой значений по умолчанию; битые инструменты отбрасываются.
    pub fn from_json(text: &str) -> Result<Self, String> {
        let mut cfg: AppConfig = serde_json::from_str(text).map_err(|e| e.to_string())?;
        cfg.instruments.retain(|i| !i.symbol.is_empty());
        for i in &mut cfg.instruments {
            if i.id.is_empty() {
                i.id = uid();
            }
            if i.ticker.is_empty() {
                i.ticker = i.symbol.clone();
            }
        }
        if cfg.typography.family.trim().is_empty() {
            cfg.typography.family = Typography::default().family;
        }
        Ok(cfg)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

/// %APPDATA%\com.quoteswidget.desktop — та же папка, что у прежней версии.
/// %APPDATA%\widget_currencies — настройки и кэш. При первом запуске версии 3 конфиг
/// переносится из старой папки `com.quoteswidget.desktop` (сама старая папка не трогается).
pub fn data_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join("widget_currencies");
        let _ = std::fs::create_dir_all(&dir);
        let old = base.join("com.quoteswidget.desktop").join("config.json");
        let new = dir.join("config.json");
        if !new.exists() && old.exists() {
            let _ = std::fs::copy(&old, &new);
        }
        dir
    })
    .clone()
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

/// Загрузка: при первом запуске создаём файл с настройками по умолчанию.
pub fn load() -> AppConfig {
    let path = config_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => AppConfig::from_json(&text).unwrap_or_default(),
        Err(_) => {
            let cfg = AppConfig::default();
            save(&cfg);
            cfg
        }
    }
}

/// Атомарная запись: во временный файл, затем переименование.
pub fn save(cfg: &AppConfig) {
    let path = config_path();
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, cfg.to_json()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

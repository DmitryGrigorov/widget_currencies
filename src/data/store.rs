//! Локальный кэш в SQLite (`%APPDATA%\widget_currencies\cache.db`):
//!  - `http_cache` — долгоживущие ответы API (архивы курсов ЦБ и т. п.);
//!  - `quotes` — последние котировки (показываются сразу при старте и без сети);
//!  - `candles` + `series_meta` — ряды для графиков по периодам, с временем загрузки для TTL.
use super::{Quote, QuoteMap, Series, Timeframe};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::sync::{Mutex, OnceLock};

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
CREATE TABLE IF NOT EXISTS http_cache (
    key        TEXT PRIMARY KEY,
    fetched_at INTEGER NOT NULL,
    body       TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS quotes (
    key        TEXT PRIMARY KEY,
    json       TEXT NOT NULL,
    fetched_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS series_meta (
    key        TEXT NOT NULL,
    tf         TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    prev_close REAL,
    currency   TEXT NOT NULL DEFAULT '',
    source     TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (key, tf)
);
CREATE TABLE IF NOT EXISTS candles (
    key   TEXT NOT NULL,
    tf    TEXT NOT NULL,
    ts    INTEGER NOT NULL,
    close REAL NOT NULL,
    PRIMARY KEY (key, tf, ts)
) WITHOUT ROWID;
";

fn conn() -> Option<&'static Mutex<Connection>> {
    static C: OnceLock<Option<Mutex<Connection>>> = OnceLock::new();
    C.get_or_init(|| {
        let path = crate::config::data_dir().join("cache.db");
        let open = || -> rusqlite::Result<Connection> {
            let c = Connection::open(&path)?;
            c.busy_timeout(std::time::Duration::from_secs(3))?;
            c.execute_batch(SCHEMA)?;
            Ok(c)
        };
        match open() {
            Ok(c) => Some(Mutex::new(c)),
            Err(_) => {
                // повреждённая база — начинаем с чистой, кэш не критичен
                let _ = std::fs::remove_file(&path);
                open().ok().map(Mutex::new)
            }
        }
    })
    .as_ref()
}

fn with<R>(f: impl FnOnce(&Connection) -> rusqlite::Result<R>) -> Option<R> {
    let c = conn()?;
    let guard = c.lock().ok()?;
    f(&guard).ok()
}

pub fn http_get(key: &str) -> Option<(i64, Value)> {
    with(|c| {
        c.query_row("SELECT fetched_at, body FROM http_cache WHERE key = ?1", params![key], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })
        .optional()
    })
    .flatten()
    .and_then(|(t, body)| serde_json::from_str(&body).ok().map(|v| (t, v)))
}

pub fn http_put(key: &str, fetched_at: i64, v: &Value) {
    with(|c| {
        c.execute(
            "INSERT OR REPLACE INTO http_cache (key, fetched_at, body) VALUES (?1, ?2, ?3)",
            params![key, fetched_at, v.to_string()],
        )
    });
}

pub fn load_quotes() -> QuoteMap {
    with(|c| {
        let mut st = c.prepare("SELECT key, json FROM quotes")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.flatten().filter_map(|(k, j)| serde_json::from_str::<Quote>(&j).ok().map(|q| (k, q))).collect())
    })
    .unwrap_or_default()
}

pub fn save_quotes(q: &QuoteMap) {
    with(|c| {
        let tx = c.unchecked_transaction()?;
        tx.execute("DELETE FROM quotes", [])?;
        {
            let mut st = tx.prepare("INSERT INTO quotes (key, json, fetched_at) VALUES (?1, ?2, ?3)")?;
            for (k, v) in q {
                st.execute(params![k, serde_json::to_string(v).unwrap_or_default(), v.fetched_at])?;
            }
        }
        tx.commit()
    });
}

/// Ряд из кэша и время его загрузки.
pub fn series_get(key: &str, tf: Timeframe) -> Option<(i64, Series)> {
    with(|c| {
        let meta = c
            .query_row(
                "SELECT fetched_at, prev_close, currency, source FROM series_meta WHERE key = ?1 AND tf = ?2",
                params![key, tf.code()],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<f64>>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)),
            )
            .optional()?;
        let Some((fetched_at, prev_close, currency, source)) = meta else { return Ok(None) };
        let mut st = c.prepare("SELECT ts, close FROM candles WHERE key = ?1 AND tf = ?2 ORDER BY ts")?;
        let points: Vec<(i64, f64)> =
            st.query_map(params![key, tf.code()], |r| Ok((r.get(0)?, r.get(1)?)))?.flatten().collect();
        Ok(Some((fetched_at, Series { points, prev_close, currency, source })))
    })
    .flatten()
}

pub fn series_put(key: &str, tf: Timeframe, fetched_at: i64, s: &Series) {
    with(|c| {
        let tx = c.unchecked_transaction()?;
        tx.execute("DELETE FROM candles WHERE key = ?1 AND tf = ?2", params![key, tf.code()])?;
        {
            let mut st = tx.prepare("INSERT OR REPLACE INTO candles (key, tf, ts, close) VALUES (?1, ?2, ?3, ?4)")?;
            for (ts, v) in &s.points {
                st.execute(params![key, tf.code(), ts, v])?;
            }
        }
        tx.execute(
            "INSERT OR REPLACE INTO series_meta (key, tf, fetched_at, prev_close, currency, source) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![key, tf.code(), fetched_at, s.prev_close, s.currency, s.source],
        )?;
        tx.commit()
    });
}

/// Чистка: ряды инструментов, которых больше нет в списке, и старые ответы API.
pub fn prune(keep_keys: &[String]) {
    with(|c| {
        let all: Vec<String> = {
            let mut st = c.prepare("SELECT DISTINCT key FROM series_meta")?;
            let v = st.query_map([], |r| r.get::<_, String>(0))?.flatten().collect();
            v
        };
        for k in all.iter().filter(|k| !keep_keys.contains(k)) {
            c.execute("DELETE FROM candles WHERE key = ?1", params![k])?;
            c.execute("DELETE FROM series_meta WHERE key = ?1", params![k])?;
        }
        let month_ago = crate::format::now_ms() - 400 * 86_400_000;
        c.execute("DELETE FROM http_cache WHERE fetched_at < ?1", params![month_ago])
    });
}

//! TTL-мемоизация ответов API: в памяти, а с `persist` — ещё и в SQLite (переживает перезапуск;
//! так кэшируются неизменные архивы курсов ЦБ и поиск, чтобы не бить по лимитам бесплатных API).
use super::store;
use crate::format::now_ms;
use serde_json::Value;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Mutex, OnceLock};

fn mem() -> &'static Mutex<HashMap<String, (i64, Value)>> {
    static M: OnceLock<Mutex<HashMap<String, (i64, Value)>>> = OnceLock::new();
    M.get_or_init(Default::default)
}

pub async fn memo<F>(key: &str, ttl_ms: i64, persist: bool, f: F) -> Result<Value, String>
where
    F: Future<Output = Result<Value, String>>,
{
    let now = now_ms();
    if let Some((t, v)) = mem().lock().unwrap().get(key) {
        if now - t < ttl_ms {
            return Ok(v.clone());
        }
    }
    if persist {
        if let Some((t, v)) = store::http_get(key) {
            if now - t < ttl_ms {
                mem().lock().unwrap().insert(key.to_string(), (t, v.clone()));
                return Ok(v);
            }
        }
    }
    let v = f.await?;
    {
        let mut m = mem().lock().unwrap();
        // память не растёт бесконечно: при переполнении выкидываем старую половину
        if m.len() > 400 {
            let mut keys: Vec<(i64, String)> = m.iter().map(|(k, (t, _))| (*t, k.clone())).collect();
            keys.sort();
            for (_, k) in keys.into_iter().take(200) {
                m.remove(&k);
            }
        }
        m.insert(key.to_string(), (now, v.clone()));
    }
    if persist {
        store::http_put(key, now, &v);
    }
    Ok(v)
}

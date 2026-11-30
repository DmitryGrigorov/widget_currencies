//! TTL-кэш ответов API в памяти. С `persist` значение сохраняется на диск (memo.json) и
//! переживает перезапуск — для неизменяемых данных вроде архивных курсов ЦБ.
use crate::config::data_dir;
use crate::format::now_ms;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

struct Store {
    mem: HashMap<String, (i64, Value)>,
    disk: HashMap<String, (i64, Value)>,
    disk_loaded: bool,
}

fn store() -> &'static Mutex<Store> {
    static S: OnceLock<Mutex<Store>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Store { mem: HashMap::new(), disk: HashMap::new(), disk_loaded: false }))
}

fn disk_path() -> std::path::PathBuf {
    data_dir().join("memo.json")
}

pub fn memo<E>(key: &str, ttl_ms: i64, persist: bool, f: impl FnOnce() -> Result<Value, E>) -> Result<Value, E> {
    let now = now_ms();
    {
        let mut s = store().lock().unwrap();
        if persist && !s.disk_loaded {
            s.disk_loaded = true;
            if let Ok(text) = std::fs::read_to_string(disk_path()) {
                s.disk = serde_json::from_str(&text).unwrap_or_default();
            }
        }
        let hit = s.mem.get(key).or_else(|| if persist { s.disk.get(key) } else { None });
        if let Some((t, v)) = hit {
            if now - t < ttl_ms {
                return Ok(v.clone());
            }
        }
    }
    let v = f()?;
    let mut s = store().lock().unwrap();
    s.mem.insert(key.to_string(), (now, v.clone()));
    if persist {
        s.disk.insert(key.to_string(), (now, v.clone()));
        // держим файл компактным: не больше 200 записей, старые выкидываем
        if s.disk.len() > 200 {
            let mut keys: Vec<_> = s.disk.iter().map(|(k, (t, _))| (*t, k.clone())).collect();
            keys.sort();
            for (_, k) in keys.into_iter().take(100) {
                s.disk.remove(&k);
            }
        }
        let _ = std::fs::write(disk_path(), serde_json::to_string(&s.disk).unwrap_or_default());
    }
    Ok(v)
}

use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    pub default_value_type: String,
    pub pool_page_size: usize,
    pub max_pool_entries: usize,
    pub max_work_entries: usize,
    pub auto_refresh_interval: f64,
    pub split_ratio: u8,
    pub thread_cap: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            default_value_type: "i32".to_string(),
            pool_page_size: 25,
            max_pool_entries: 500000,
            max_work_entries: 1000,
            auto_refresh_interval: 2.0,
            split_ratio: 60,
            thread_cap: 8,
        }
    }
}

impl Config {
    pub fn path() -> std::path::PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
        base.join("memscan").join("config.toml")
    }

    pub fn load() -> Self {
        let p = Self::path();
        if !p.exists() {
            let cfg = Config::default();
            cfg.save();
            return cfg;
        }
        match std::fs::read_to_string(&p) {
            Ok(s) => toml::from_str(&s).unwrap_or_default(),
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self) {
        let p = Self::path();
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(s) = toml::to_string_pretty(self) { let _ = std::fs::write(&p, &s); }
    }
}

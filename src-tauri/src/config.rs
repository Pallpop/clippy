use serde::{Deserialize, Serialize};

/// Runtime configuration. Persisted in the `settings` table and cached here.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub hotkey: String,
    pub max_retention_days: u64,
    pub max_storage_mb: u64,
    pub polling_interval_ms: u64,
    pub max_items: u64,
    pub theme: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: "CmdOrCtrl+Shift+V".into(),
            max_retention_days: 30,
            max_storage_mb: 50,
            polling_interval_ms: 500,
            max_items: 1000,
            theme: "dark".into(),
        }
    }
}

impl Config {
    pub fn from_settings(get: impl Fn(&str) -> Option<String>) -> Self {
        let mut c = Config::default();
        if let Some(v) = get("hotkey") {
            c.hotkey = v;
        }
        if let Some(v) = get("max_retention_days").and_then(|s| s.parse().ok()) {
            c.max_retention_days = v;
        }
        if let Some(v) = get("max_storage_mb").and_then(|s| s.parse().ok()) {
            c.max_storage_mb = v;
        }
        if let Some(v) = get("polling_interval_ms").and_then(|s| s.parse::<u64>().ok()) {
            c.polling_interval_ms = v.max(100);
        }
        if let Some(v) = get("max_items").and_then(|s| s.parse().ok()) {
            c.max_items = v;
        }
        if let Some(v) = get("theme") {
            c.theme = v;
        }
        c
    }
}

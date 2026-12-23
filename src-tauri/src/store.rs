//! Shannon's own settings and the last swarm set up, kept as JSON in ~/.config/shannon-v2 (the first Shannon's
//! settings are in ~/.config/shannon, and stay its own).

use crate::swarm::write_private;
use serde_json::Value;
use std::path::PathBuf;

pub fn dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
        .unwrap_or_default()
        .join("shannon-v2")
}

fn file(name: &str) -> Option<PathBuf> {
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-')
        .then(|| dir().join(format!("{name}.json")))
}

pub fn load(name: &str) -> Value {
    file(name)
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

pub fn save(name: &str, value: &Value) -> Result<(), String> {
    let path = file(name).ok_or("bad name")?;
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    write_private(&path, &text)
}

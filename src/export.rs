//! Writing maps and settings to disk.

use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::mapgen::Generated;

/// Expand a leading `~/` to the home directory.
pub fn expand_home(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\"))
        && let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"))
    {
        return Path::new(&home).join(rest);
    }
    PathBuf::from(p)
}

pub fn map_path(cfg: &Config) -> PathBuf {
    expand_home(&cfg.output_dir).join(format!("{}.wz", cfg.file_stem()))
}

/// Save the map as a `.wz` archive (the flat `level.json` layout used by
/// Warzone 2100 4.1+).
pub fn save_map(g: &Generated, path: &Path) -> Result<(), String> {
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
    }
    wz_maplib::io_wz::save_to_wz_archive(&g.map, path, wz_maplib::OutputFormat::Ver3)
        .map_err(|e| e.to_string())
}

fn settings_dir() -> Option<PathBuf> {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var("HOME").ok().map(|h| Path::new(&h).join(".config")))
        // Windows.
        .or_else(|| std::env::var("APPDATA").ok().map(PathBuf::from))?;
    Some(base.join("zonegen2100"))
}

pub fn load_config(path: &Path) -> Result<Config, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut cfg: Config = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    cfg.sanitize();
    Ok(cfg)
}

pub fn save_config(cfg: &Config, path: &Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn last_settings_path() -> Option<PathBuf> {
    settings_dir().map(|d| d.join("last.json"))
}

pub fn load_last() -> Option<Config> {
    load_config(&last_settings_path()?).ok()
}

pub fn save_last(cfg: &Config) {
    if let Some(p) = last_settings_path() {
        let _ = save_config(cfg, &p);
    }
}

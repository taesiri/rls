use crate::cli::{CacheMode, ColorMode, HyperlinkMode, Mode, PagerMode};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize, Serialize, Default)]
pub struct Config {
    pub mode: Option<Mode>,
    pub color: Option<ColorMode>,
    pub hyperlink: Option<HyperlinkMode>,
    pub group_directories_first: Option<bool>,
    pub cache: Option<CacheMode>,
    pub pager: Option<PagerMode>,
    pub modern: Option<ModernConfig>,
    pub locale: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Default)]
pub struct ModernConfig {
    pub max_details_entries: Option<usize>,
}

pub fn config_path() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("RLS_CONFIG") {
        return Some(PathBuf::from(path));
    }
    ProjectDirs::from("", "", "rls").map(|p| p.config_dir().join("config.toml"))
}

pub fn load_config() -> Option<Config> {
    let path = config_path()?;
    read_config(&path)
}

fn read_config(path: &Path) -> Option<Config> {
    let data = fs::read_to_string(path).ok()?;
    toml::from_str(&data).ok()
}

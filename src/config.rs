use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::export::CsvDelimiter;
use crate::i18n::Language;

const MAX_CONFIG_BYTES: u64 = 64 * 1024; // 64 KiB

/// Non-PHI user connection and display preferences saved between sessions.
/// Patient data and query results are never written here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub ip: String,
    pub port: String,
    pub calling_ae: String,
    pub called_ae: String,
    pub modality: String,
    pub timeout_secs: String,
    pub csv_delimiter: CsvDelimiter,
    pub hide_empty_fields: bool,
    pub language: Language,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            ip: String::new(),
            port: "104".to_string(),
            calling_ae: String::new(),
            called_ae: String::new(),
            modality: "ECG".to_string(),
            timeout_secs: "15".to_string(),
            csv_delimiter: CsvDelimiter::Semicolon,
            hide_empty_fields: true,
            language: Language::English,
        }
    }
}

impl AppConfig {
    /// Returns `%APPDATA%\mwl-query-tool\config.json` on Windows (no admin rights required).
    pub fn config_path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("LOCALAPPDATA"))
            .or_else(|| std::env::var_os("USERPROFILE"))?;
        Some(PathBuf::from(base).join("mwl-query-tool").join("config.json"))
    }

    /// Loads saved settings if present, or falls back to clean defaults.
    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            log::warn!("Could not determine user config directory; using default settings.");
            return Self::default();
        };

        let Ok(meta) = fs::metadata(&path) else {
            return Self::default();
        };

        if meta.len() > MAX_CONFIG_BYTES {
            log::warn!(
                "Ignoring oversized config.json ({} bytes > {MAX_CONFIG_BYTES} limit); using defaults.",
                meta.len()
            );
            return Self::default();
        }

        match fs::read_to_string(&path) {
            Ok(contents) => match serde_json::from_str::<Self>(&contents) {
                Ok(cfg) => {
                    log::info!("Loaded saved settings from config.json.");
                    cfg
                }
                Err(err) => {
                    log::warn!("Ignoring unreadable config.json ({err}); using defaults.");
                    Self::default()
                }
            },
            Err(err) => {
                log::warn!("Could not read config.json ({err}); using defaults.");
                Self::default()
            }
        }
    }

    /// Saves non-PHI settings to disk. Failures are logged as warnings and never block the UI.
    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            log::warn!("Could not determine user config directory; settings were not saved.");
            return;
        };

        if let Some(parent) = path.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                log::warn!("Could not create config folder ({err}).");
                return;
            }
        }

        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(err) = fs::write(&path, json) {
                    log::warn!("Could not save config.json ({err}).");
                }
            }
            Err(err) => {
                log::warn!("Could not serialize settings ({err}).");
            }
        }
    }
}
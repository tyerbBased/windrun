use crate::ai::Provider;
use crate::i18n::Lang;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub gemini: Gemini,
    #[serde(default)]
    pub apps: Vec<CatalogApp>,
    #[serde(default = "default_true")]
    pub register_autorun: bool,
    #[serde(default)]
    pub recent: Vec<String>,
    /// UI language: "en", "uk" or "pl".
    #[serde(default)]
    pub language: Lang,
    /// Which AI provider new chats use. Only "gemini" is implemented.
    #[serde(default)]
    pub provider: Provider,
    /// Visual style: "windows10" or "windows11". Missing = automatic (Windows 11
    /// look on Windows 11, Windows 10 look on everything older).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_style: Option<ThemeStyle>,
}

/// Which Windows design language the UI imitates. Light/dark always follows
/// the Windows app mode and is not stored here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeStyle {
    Windows10,
    Windows11,
}

impl ThemeStyle {
    pub fn other(self) -> Self {
        match self {
            ThemeStyle::Windows10 => ThemeStyle::Windows11,
            ThemeStyle::Windows11 => ThemeStyle::Windows10,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeStyle::Windows10 => "Windows 10",
            ThemeStyle::Windows11 => "Windows 11",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Gemini {
    #[serde(default)]
    pub api_key: String,
    #[serde(default = "default_model")]
    pub model: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CatalogApp {
    pub name: String,
    #[serde(default)]
    pub winget: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            gemini: Gemini::default(),
            apps: default_catalog(),
            register_autorun: true,
            recent: Vec::new(),
            language: Lang::default(),
            provider: Provider::default(),
            theme_style: None,
        }
    }
}

impl Default for Gemini {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            model: default_model(),
        }
    }
}

fn default_model() -> String {
    "gemini-flash-latest".to_string()
}

fn default_true() -> bool {
    true
}

fn default_catalog() -> Vec<CatalogApp> {
    vec![
        CatalogApp { name: "7-Zip".into(), winget: Some("7zip.7zip".into()), url: None, note: None },
        CatalogApp { name: "VLC".into(), winget: Some("VideoLAN.VLC".into()), url: None, note: None },
        CatalogApp { name: "Firefox".into(), winget: Some("Mozilla.Firefox".into()), url: None, note: None },
        CatalogApp { name: "VS Code".into(), winget: Some("Microsoft.VisualStudioCode".into()), url: None, note: None },
        CatalogApp { name: "Steam".into(), winget: Some("Valve.Steam".into()), url: None, note: None },
        CatalogApp {
            name: "Steam website".into(),
            winget: None,
            url: Some("https://store.steampowered.com/about/".into()),
            note: Some("URL entry example".into()),
        },
    ]
}

pub fn roaming_dir() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into())).join("WindRun")
}

pub fn local_dir() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())).join("WindRun")
}

pub fn config_path() -> PathBuf {
    roaming_dir().join("config.json")
}

pub fn index_path() -> PathBuf {
    local_dir().join("index.json")
}

pub fn log_path() -> PathBuf {
    local_dir().join("windrun.log")
}

pub fn chats_path() -> PathBuf {
    roaming_dir().join("chats.json")
}

pub fn load() -> Config {
    let path = config_path();
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(config) = serde_json::from_str::<Config>(&text) {
            return config;
        }
    }
    let config = Config::default();
    let _ = config.save();
    config
}

impl Config {
    pub fn save(&self) {
        let dir = roaming_dir();
        let _ = fs::create_dir_all(&dir);
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = fs::write(config_path(), text);
        }
    }
}

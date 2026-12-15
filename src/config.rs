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
    /// Global shortcuts, written like "Alt+X". An empty or invalid text turns
    /// that shortcut off.
    #[serde(default)]
    pub hotkeys: Hotkeys,
}

/// Number of configurable global shortcuts.
pub const HOTKEY_COUNT: usize = 6;

/// Defaults, in the order used everywhere: Launch, Essentials, AI chats,
/// Install, Uninstall, Settings.
pub const HOTKEY_DEFAULTS: [&str; HOTKEY_COUNT] =
    ["Win+Alt+Space", "Alt+Space", "Alt+X", "Alt+I", "Alt+U", "Alt+S"];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub launch: String,
    pub essentials: String,
    pub chats: String,
    pub install: String,
    pub uninstall: String,
    pub settings: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            launch: HOTKEY_DEFAULTS[0].to_string(),
            essentials: HOTKEY_DEFAULTS[1].to_string(),
            chats: HOTKEY_DEFAULTS[2].to_string(),
            install: HOTKEY_DEFAULTS[3].to_string(),
            uninstall: HOTKEY_DEFAULTS[4].to_string(),
            settings: HOTKEY_DEFAULTS[5].to_string(),
        }
    }
}

impl Hotkeys {
    pub fn get(&self, index: usize) -> &str {
        match index {
            0 => &self.launch,
            1 => &self.essentials,
            2 => &self.chats,
            3 => &self.install,
            4 => &self.uninstall,
            _ => &self.settings,
        }
    }

    pub fn set(&mut self, index: usize, value: String) {
        match index {
            0 => self.launch = value,
            1 => self.essentials = value,
            2 => self.chats = value,
            3 => self.install = value,
            4 => self.uninstall = value,
            _ => self.settings = value,
        }
    }

    pub fn reset(&mut self, index: usize) {
        self.set(index, HOTKEY_DEFAULTS[index.min(HOTKEY_COUNT - 1)].to_string());
    }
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
            hotkeys: Hotkeys::default(),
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

/// Seeded on first startup when no local config exists yet.
const DEFAULT_CONFIG_URL: &str =
    "https://raw.githubusercontent.com/tyerbBased/windrun/main/Roaming/WindRun/config.json";

fn fetch_remote_default() -> Option<Config> {
    // Fetch on a worker thread with a deadline so a hung network cannot
    // stall startup; on any failure the caller falls back to defaults.
    let (tx, rx) = std::sync::mpsc::channel::<Option<Config>>();
    std::thread::spawn(move || {
        let fetched = ureq::get(DEFAULT_CONFIG_URL)
            .call()
            .ok()
            .and_then(|response| response.into_body().read_to_string().ok())
            .and_then(|text| serde_json::from_str::<Config>(&text).ok());
        let _ = tx.send(fetched);
    });
    rx.recv_timeout(std::time::Duration::from_secs(10)).ok().flatten()
}

pub fn load() -> Config {
    let path = config_path();
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(config) = serde_json::from_str::<Config>(&text) {
            return config;
        }
    }
    // First startup (no usable local config): seed from the repo config.
    // Existing configs are never touched — this only runs when the file is
    // missing or unparsable.
    let config = match fetch_remote_default() {
        Some(config) => {
            crate::platform::log("first-run config downloaded from GitHub");
            config
        }
        None => {
            crate::platform::log("first-run config download failed, using defaults");
            Config::default()
        }
    };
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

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
    /// Which AI provider new chats use.
    #[serde(default)]
    pub provider: Provider,
    /// Per-provider credentials for the non-Gemini providers (the Gemini
    /// pair above stays for backwards compatibility).
    #[serde(default = "default_openrouter")]
    pub openrouter: ProviderCreds,
    #[serde(default = "default_agentrouter")]
    pub agentrouter: ProviderCreds,
    #[serde(default = "default_openai")]
    pub openai: ProviderCreds,
    #[serde(default = "default_claude")]
    pub claude: ProviderCreds,
    #[serde(default = "default_deepseek")]
    pub deepseek: ProviderCreds,
    /// Theme id: "windows10", "windows11", "nord", or the file stem of a
    /// user theme in `themes\`. Missing = automatic (Windows 11 look on
    /// Windows 11, Windows 10 look on everything older).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_style: Option<String>,
    /// Global shortcuts, written like "Alt+X". An empty or invalid text turns
    /// that shortcut off.
    #[serde(default)]
    pub hotkeys: Hotkeys,
}

/// Number of configurable global shortcuts.
pub const HOTKEY_COUNT: usize = 9;

/// Defaults, in the order used everywhere: Launch, Essentials, AI chats,
/// Install, Uninstall, Settings, then the three actions that do not open a
/// screen: Reindex, open the config folder, open the data folder.
pub const HOTKEY_DEFAULTS: [&str; HOTKEY_COUNT] = [
    "Win+Alt+Space",
    "Alt+Space",
    "Alt+X",
    "Alt+I",
    "Alt+U",
    "Alt+S",
    "Alt+R",
    "Alt+C",
    "Alt+D",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub launch: String,
    pub essentials: String,
    pub chats: String,
    pub install: String,
    pub uninstall: String,
    pub settings: String,
    #[serde(default = "default_hotkey_reindex")]
    pub reindex: String,
    #[serde(default = "default_hotkey_config")]
    pub config_folder: String,
    #[serde(default = "default_hotkey_data")]
    pub data_folder: String,
}

fn default_hotkey_reindex() -> String {
    HOTKEY_DEFAULTS[6].to_string()
}
fn default_hotkey_config() -> String {
    HOTKEY_DEFAULTS[7].to_string()
}
fn default_hotkey_data() -> String {
    HOTKEY_DEFAULTS[8].to_string()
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
            reindex: HOTKEY_DEFAULTS[6].to_string(),
            config_folder: HOTKEY_DEFAULTS[7].to_string(),
            data_folder: HOTKEY_DEFAULTS[8].to_string(),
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
            5 => &self.settings,
            6 => &self.reindex,
            7 => &self.config_folder,
            _ => &self.data_folder,
        }
    }

    pub fn set(&mut self, index: usize, value: String) {
        match index {
            0 => self.launch = value,
            1 => self.essentials = value,
            2 => self.chats = value,
            3 => self.install = value,
            4 => self.uninstall = value,
            5 => self.settings = value,
            6 => self.reindex = value,
            7 => self.config_folder = value,
            _ => self.data_folder = value,
        }
    }

    pub fn reset(&mut self, index: usize) {
        self.set(index, HOTKEY_DEFAULTS[index.min(HOTKEY_COUNT - 1)].to_string());
    }
}

/// API key + model for one non-Gemini provider.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderCreds {
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub model: String,
}

fn creds_with_model(model: &str) -> ProviderCreds {
    ProviderCreds { api_key: String::new(), model: model.to_string() }
}
fn default_openrouter() -> ProviderCreds {
    creds_with_model("openai/gpt-4o-mini")
}
fn default_agentrouter() -> ProviderCreds {
    creds_with_model("deepseek-v4.1-flash")
}
fn default_openai() -> ProviderCreds {
    creds_with_model("gpt-4o-mini")
}
fn default_claude() -> ProviderCreds {
    creds_with_model("claude-sonnet-4-5")
}
fn default_deepseek() -> ProviderCreds {
    creds_with_model("deepseek-chat")
}

/// Fresh default credentials (empty key, default model) for a provider.
pub fn default_creds(provider: Provider) -> ProviderCreds {
    match provider {
        Provider::Gemini => ProviderCreds {
            api_key: String::new(),
            model: default_model(),
        },
        Provider::OpenRouter => default_openrouter(),
        Provider::AgentRouter => default_agentrouter(),
        Provider::OpenAi => default_openai(),
        Provider::Claude => default_claude(),
        Provider::DeepSeek => default_deepseek(),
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
            openrouter: default_openrouter(),
            agentrouter: default_agentrouter(),
            openai: default_openai(),
            claude: default_claude(),
            deepseek: default_deepseek(),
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
/// Upper bound for the remote seed and for a local config we will parse.
const MAX_CONFIG_BYTES: u64 = 256 * 1024;

fn fetch_remote_default() -> Option<Config> {
    // Fetch on a worker thread with a deadline so a hung network cannot
    // stall startup; on any failure the caller falls back to defaults.
    // The body is read through a hard byte cap so a hostile or broken
    // server cannot exhaust memory.
    use std::io::Read;
    let (tx, rx) = std::sync::mpsc::channel::<Option<Config>>();
    std::thread::spawn(move || {
        let fetched = ureq::get(DEFAULT_CONFIG_URL)
            .call()
            .ok()
            .and_then(|mut response| {
                let mut text = String::new();
                let mut limited = response.body_mut().as_reader().take(MAX_CONFIG_BYTES + 1);
                limited.read_to_string(&mut text).ok()?;
                (text.len() as u64 <= MAX_CONFIG_BYTES).then_some(text)
            })
            .and_then(|text| serde_json::from_str::<Config>(&text).ok())
            .map(sanitize_remote_seed);
        let _ = tx.send(fetched);
    });
    rx.recv_timeout(std::time::Duration::from_secs(10)).ok().flatten()
}

/// The remote seed is data from a network service, not from the user: keep
/// only the parts that are safe to inherit. The API key and recents are
/// dropped (a compromised repo must not pre-seed them), the provider is
/// forced to the implemented one, invalid hotkeys fall back to defaults,
/// and catalog entries are kept only when their winget id / URL validates.
fn sanitize_remote_seed(mut config: Config) -> Config {
    config.gemini.api_key.clear();
    let model = config.gemini.model.trim();
    if model.is_empty() || model.len() > 100 || model.chars().any(|c| c.is_whitespace() || c.is_control()) {
        config.gemini.model = default_model();
    }
    // No provider inherits an API key from the network seed, and every
    // model name is re-validated against its built-in default.
    for provider in Provider::ALL {
        config.set_api_key(provider, String::new());
        if provider != Provider::Gemini {
            let name = config.model(provider).trim();
            if name.is_empty()
                || name.len() > 100
                || name.chars().any(|c| c.is_whitespace() || c.is_control())
            {
                config.set_model(provider, default_creds(provider).model);
            }
        }
    }
    config.provider = Provider::Gemini;
    // A theme id the seed names must actually be loadable here.
    if let Some(id) = &config.theme_style {
        let known = crate::themes::load_all().iter().any(|t| &t.id == id);
        if !known {
            config.theme_style = None;
        }
    }
    config.recent.clear();
    for index in 0..HOTKEY_COUNT {
        let text = config.hotkeys.get(index).to_string();
        if !text.is_empty() && crate::platform::parse_hotkey(&text).is_none() {
            config.hotkeys.set(index, HOTKEY_DEFAULTS[index].to_string());
        }
    }
    config.apps.retain(|app| {
        let name = app.name.trim();
        if name.is_empty() || name.len() > 200 {
            return false;
        }
        match (&app.winget, &app.url) {
            (Some(id), _) => crate::platform::valid_winget_id(id),
            (None, Some(url)) => crate::platform::valid_http_url(url),
            (None, None) => false,
        }
    });
    config.apps.truncate(500);
    config
}

pub fn load() -> Config {
    let path = config_path();
    match fs::read_to_string(&path) {
        Ok(text) if (text.len() as u64) <= MAX_CONFIG_BYTES => {
            if let Ok(config) = serde_json::from_str::<Config>(&text) {
                return config;
            }
            // A corrupt user config is backed up, never silently replaced
            // by the remote seed: fall back to built-in defaults and keep
            // the original file as config.json.bak for recovery.
            let backup = path.with_extension("json.bak");
            let _ = fs::copy(&path, &backup);
            crate::platform::log("config.json is unparsable; backed up to config.json.bak, using defaults");
            let config = Config::default();
            let _ = config.save();
            config
        }
        Ok(_) => {
            crate::platform::log("config.json exceeds size limit; using defaults");
            Config::default()
        }
        Err(_) if path.exists() => {
            // Exists but unreadable (permissions/lock): do not seed over it.
            crate::platform::log("config.json exists but could not be read; using defaults");
            Config::default()
        }
        Err(_) => {
            // First startup (no local config file): seed from the repo.
            // Also download the published themes when the `themes\`
            // subfolder itself is missing (regardless of whether the
            // roaming folder existed) — before the config fetch, so
            // `sanitize_remote_seed` can validate the seed's theme id
            // against the downloaded files. An existing `themes\` folder
            // is left alone, and a normal run (config present) never
            // downloads anything.
            if !crate::themes::themes_dir().exists() {
                crate::themes::download_remote_themes();
            }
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
    }
}

impl Config {
    /// Stored API key for a provider (Gemini uses the legacy field).
    pub fn api_key(&self, provider: Provider) -> &str {
        match provider {
            Provider::Gemini => &self.gemini.api_key,
            Provider::OpenRouter => &self.openrouter.api_key,
            Provider::AgentRouter => &self.agentrouter.api_key,
            Provider::OpenAi => &self.openai.api_key,
            Provider::Claude => &self.claude.api_key,
            Provider::DeepSeek => &self.deepseek.api_key,
        }
    }

    /// Stored model id for a provider (Gemini uses the legacy field).
    pub fn model(&self, provider: Provider) -> &str {
        match provider {
            Provider::Gemini => &self.gemini.model,
            Provider::OpenRouter => &self.openrouter.model,
            Provider::AgentRouter => &self.agentrouter.model,
            Provider::OpenAi => &self.openai.model,
            Provider::Claude => &self.claude.model,
            Provider::DeepSeek => &self.deepseek.model,
        }
    }

    pub fn set_api_key(&mut self, provider: Provider, value: String) {
        match provider {
            Provider::Gemini => self.gemini.api_key = value,
            Provider::OpenRouter => self.openrouter.api_key = value,
            Provider::AgentRouter => self.agentrouter.api_key = value,
            Provider::OpenAi => self.openai.api_key = value,
            Provider::Claude => self.claude.api_key = value,
            Provider::DeepSeek => self.deepseek.api_key = value,
        }
    }

    pub fn set_model(&mut self, provider: Provider, value: String) {
        match provider {
            Provider::Gemini => self.gemini.model = value,
            Provider::OpenRouter => self.openrouter.model = value,
            Provider::AgentRouter => self.agentrouter.model = value,
            Provider::OpenAi => self.openai.model = value,
            Provider::Claude => self.claude.model = value,
            Provider::DeepSeek => self.deepseek.model = value,
        }
    }

    pub fn save(&self) {
        let dir = roaming_dir();
        let _ = fs::create_dir_all(&dir);
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = fs::write(config_path(), text);
        }
    }
}

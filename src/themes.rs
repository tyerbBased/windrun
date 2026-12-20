//! Theme definitions and loading for WindRun.
//!
//! Built-in themes ("windows10", "windows11", "nord") are always available.
//! External, user-editable themes are loaded from JSON files placed in
//! %APPDATA%\WindRun\themes\*.json. Each file's id is its file stem.
//!
//! JSON file format:
//! - name: optional display label, defaults to the file stem id
//! - rounded: optional bool, default false
//! - radii: optional object with optional row, tile, and box fields;
//!   defaults are row 6, tile 5, box 6 when rounded, otherwise 0
//! - accent: optional color string
//! - dark: required variant object
//! - light: optional variant object; reuses dark when omitted
//!
//! A variant object has bg, alpha (optional, default 255), panel, border,
//! text, muted, and selected. All color fields accept "#RRGGBB", "RRGGBB",
//! or "0xRRGGBB". Files that fail to parse, or whose id collides with a
//! built-in theme replaces it in place.

use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Clone, Debug)]
pub struct ThemeVariant {
    pub bg: u32,
    pub alpha: u8,
    pub panel: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub selected_base: u32,
}

#[derive(Clone, Debug)]
pub struct ThemeDef {
    pub id: String,
    pub label: String,
    pub rounded: bool,
    pub r_row: f32,
    pub r_tile: f32,
    pub r_box: f32,
    pub accent: Option<u32>,
    pub dark: ThemeVariant,
    pub light: ThemeVariant,
}

impl ThemeDef {
    pub fn variant(&self, dark: bool) -> &ThemeVariant {
        if dark { &self.dark } else { &self.light }
    }
}

#[derive(Deserialize)]
struct RawTheme {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    rounded: Option<bool>,
    #[serde(default)]
    radii: Option<RawRadii>,
    #[serde(default)]
    accent: Option<String>,
    dark: RawVariant,
    #[serde(default)]
    light: Option<RawVariant>,
}

#[derive(Deserialize)]
struct RawRadii {
    #[serde(default)]
    row: Option<f32>,
    #[serde(default)]
    tile: Option<f32>,
    #[serde(default, rename = "box")]
    r_box: Option<f32>,
}

#[derive(Deserialize)]
struct RawVariant {
    bg: String,
    #[serde(default)]
    alpha: Option<u8>,
    panel: String,
    border: String,
    text: String,
    muted: String,
    selected: String,
}

pub fn themes_dir() -> PathBuf {
    crate::config::roaming_dir().join("themes")
}

/// GitHub repo paths the first-run seed comes from (same repo that seeds
/// `config.json`): the `Roaming/WindRun/themes` directory listing.
const THEMES_API_URL: &str =
    "https://api.github.com/repos/tyerbBased/windrun/contents/Roaming/WindRun/themes";
/// Hard caps for the remote seed: at most this many theme files, each at
/// most this many bytes.
const MAX_THEME_FILES: usize = 20;
const MAX_THEME_BYTES: u64 = 64 * 1024;

/// Download every theme file published in the repo into
/// `%APPDATA%\WindRun\themes\`. Called from `config::load` when seeding a
/// missing `config.json` and the `themes\` subfolder itself is absent; a
/// normal run (config present) never downloads, so a user who deletes
/// `themes\` afterwards is never touched again. Files that already exist
/// are never overwritten, and a file is written only if it parses as a
/// valid theme. Failures are logged to `windrun.log`; the built-in themes
/// remain available regardless.
pub fn download_remote_themes() {
    use std::io::Read;
    let fetch_file = |url: &str| -> Option<String> {
        let mut response = ureq::get(url)
            .header("User-Agent", "WindRun")
            .header("Accept", "application/vnd.github.raw+json")
            .call()
            .ok()?;
        let mut text = String::new();
        let mut limited = response.body_mut().as_reader().take(MAX_THEME_BYTES + 1);
        limited.read_to_string(&mut text).ok()?;
        (text.len() as u64 <= MAX_THEME_BYTES).then_some(text)
    };
    let work = move || {
        let listing: serde_json::Value = match ureq::get(THEMES_API_URL)
            .header("User-Agent", "WindRun")
            .call()
        {
            Ok(mut response) => match response.body_mut().read_json() {
                Ok(value) => value,
                Err(_) => {
                    crate::platform::log("theme seed: GitHub listing unreadable");
                    return None;
                }
            },
            Err(_) => {
                crate::platform::log("theme seed: GitHub listing request failed");
                return None;
            }
        };
        let Some(items) = listing.as_array() else {
            crate::platform::log("theme seed: GitHub listing is not an array");
            return None;
        };
        let dir = themes_dir();
        let mut written = 0usize;
        for item in items {
            if written >= MAX_THEME_FILES {
                break;
            }
            let (Some(name), Some(url)) = (
                item.get("name").and_then(|v| v.as_str()),
                item.get("download_url").and_then(|v| v.as_str()),
            ) else {
                continue;
            };
            // The file name must be a plain `<stem>.json` (no directories,
            // no traversal) — it comes from the network.
            let Some(stem) = name.strip_suffix(".json") else {
                continue;
            };
            if stem.is_empty()
                || !stem
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                continue;
            }
            let dest = dir.join(name);
            if dest.exists() {
                continue;
            }
            let Some(text) = fetch_file(url) else {
                crate::platform::log(&format!("theme seed: download failed for {name}"));
                continue;
            };
            // Keep only files that actually parse as a theme.
            let Ok(raw) = serde_json::from_str::<RawTheme>(&text) else {
                crate::platform::log(&format!("theme seed: {name} is not a valid theme"));
                continue;
            };
            if parse_variant(&raw.dark).is_none() {
                crate::platform::log(&format!("theme seed: {name} has an invalid dark variant"));
                continue;
            }
            if std::fs::create_dir_all(&dir).is_ok()
                && std::fs::write(&dest, text).is_ok()
            {
                written += 1;
            } else {
                crate::platform::log(&format!("theme seed: could not write {name}"));
            }
        }
        crate::platform::log(&format!("theme seed: downloaded {written} theme file(s) from GitHub"));
        Some(())
    };
    // Same pattern as the config seed: worker thread + deadline, so a hung
    // network cannot stall startup.
    let (tx, rx) = std::sync::mpsc::channel::<Option<()>>();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    if rx.recv_timeout(std::time::Duration::from_secs(15)).is_err() {
        crate::platform::log("theme seed: timed out after 15s");
    }
}

pub fn load_all() -> Vec<ThemeDef> {
    let mut themes = builtins();

    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(themes_dir()) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_json = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("json"))
                .unwrap_or(false);
            if is_json && path.is_file() {
                files.push(path);
            }
        }
    }

    files.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    });

    for path in files {
        if let Some(theme) = parse_file(&path) {
            // A user file may override a built-in theme (same id, kept in
            // the built-in's position) or append a brand-new one.
            if let Some(slot) = themes.iter_mut().find(|t| t.id == theme.id) {
                *slot = theme;
            } else {
                themes.push(theme);
            }
        }
    }

    themes
}

/// Returns the theme with the given id, falling back to "windows11" if
/// present, else the first entry. Precondition: `themes` must be non-empty.
pub fn find<'a>(themes: &'a [ThemeDef], id: &str) -> &'a ThemeDef {
    if let Some(t) = themes.iter().find(|t| t.id == id) {
        return t;
    }
    if let Some(t) = themes.iter().find(|t| t.id == "windows11") {
        return t;
    }
    themes.first().expect("theme list must not be empty")
}

pub fn next_id(themes: &[ThemeDef], current_id: &str) -> String {
    if themes.is_empty() {
        return String::new();
    }
    match themes.iter().position(|t| t.id == current_id) {
        Some(i) => themes[(i + 1) % themes.len()].id.clone(),
        None => themes[0].id.clone(),
    }
}

fn parse_color(s: &str) -> Option<u32> {
    let s = s.trim();
    let s = s.strip_prefix('#').unwrap_or(s);
    let s = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(s, 16).ok()
}

fn parse_variant(raw: &RawVariant) -> Option<ThemeVariant> {
    Some(ThemeVariant {
        bg: parse_color(&raw.bg)?,
        alpha: raw.alpha.unwrap_or(255),
        panel: parse_color(&raw.panel)?,
        border: parse_color(&raw.border)?,
        text: parse_color(&raw.text)?,
        muted: parse_color(&raw.muted)?,
        selected_base: parse_color(&raw.selected)?,
    })
}

fn parse_file(path: &Path) -> Option<ThemeDef> {
    let id = path.file_stem()?.to_string_lossy().into_owned();
    if id.is_empty() {
        return None;
    }

    let contents = std::fs::read_to_string(path).ok()?;
    let raw: RawTheme = serde_json::from_str(&contents).ok()?;

    let dark = parse_variant(&raw.dark)?;
    let light = match &raw.light {
        Some(l) => parse_variant(l)?,
        None => dark.clone(),
    };

    let rounded = raw.rounded.unwrap_or(false);
    let (def_row, def_tile, def_box) = if rounded {
        (6.0, 5.0, 6.0)
    } else {
        (0.0, 0.0, 0.0)
    };
    let (r_row, r_tile, r_box) = match &raw.radii {
        Some(r) => (
            r.row.unwrap_or(def_row),
            r.tile.unwrap_or(def_tile),
            r.r_box.unwrap_or(def_box),
        ),
        None => (def_row, def_tile, def_box),
    };

    let accent = raw.accent.as_deref().and_then(parse_color);
    let label = raw.name.unwrap_or_else(|| id.clone());

    Some(ThemeDef {
        id,
        label,
        rounded,
        r_row,
        r_tile,
        r_box,
        accent,
        dark,
        light,
    })
}

fn variant(
    bg: u32,
    alpha: u8,
    panel: u32,
    border: u32,
    text: u32,
    muted: u32,
    selected_base: u32,
) -> ThemeVariant {
    ThemeVariant {
        bg,
        alpha,
        panel,
        border,
        text,
        muted,
        selected_base,
    }
}

fn builtin(
    id: &str,
    label: &str,
    rounded: bool,
    radii: (f32, f32, f32),
    accent: Option<u32>,
    dark: ThemeVariant,
    light: ThemeVariant,
) -> ThemeDef {
    ThemeDef {
        id: id.to_string(),
        label: label.to_string(),
        rounded,
        r_row: radii.0,
        r_tile: radii.1,
        r_box: radii.2,
        accent,
        dark,
        light,
    }
}

fn builtins() -> Vec<ThemeDef> {
    vec![
        builtin(
            "windows10",
            "Windows 10",
            false,
            (0.0, 0.0, 0.0),
            None,
            variant(
                0x1F1F1F, 205, 0x2B2B2B, 0x3F3F3F, 0xFFFFFF, 0xA6A6A6, 0x333333,
            ),
            variant(
                0xF2F2F2, 215, 0xFFFFFF, 0xCCCCCC, 0x000000, 0x5C5C5C, 0xE1E1E1,
            ),
        ),
        builtin(
            "windows11",
            "Windows 11",
            true,
            (6.0, 5.0, 6.0),
            None,
            variant(
                0x202020, 210, 0x2C2C2C, 0x3A3A3A, 0xFFFFFF, 0x9D9D9D, 0x323232,
            ),
            variant(
                0xF3F3F3, 220, 0xFBFBFB, 0xE0E0E0, 0x1A1A1A, 0x616161, 0xE8E8E8,
            ),
        ),
        builtin(
            "nord",
            "Nord",
            true,
            (8.0, 6.0, 8.0),
            Some(0x88C0D0),
            variant(
                0x2E3440, 235, 0x3B4252, 0x4C566A, 0xECEFF4, 0x9EACBB, 0x434C5E,
            ),
            variant(
                0xECEFF4, 240, 0xFFFFFF, 0xD8DEE9, 0x2E3440, 0x5E6B7E, 0xD8DEE9,
            ),
        ),
    ]
}

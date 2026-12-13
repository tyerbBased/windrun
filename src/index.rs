use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaunchKind {
    Path,
    AppId,
    Url,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppEntry {
    pub name: String,
    pub target: String,
    pub kind: LaunchKind,
    #[serde(default)]
    pub folder: bool,
}

#[derive(Serialize, Deserialize)]
struct Cache {
    version: u32,
    entries: Vec<AppEntry>,
}

const CACHE_VERSION: u32 = 2;

pub fn load_or_build() -> Vec<AppEntry> {
    let path = crate::config::index_path();
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(cache) = serde_json::from_str::<Cache>(&text) {
            if cache.version == CACHE_VERSION && !cache.entries.is_empty() {
                return cache.entries;
            }
        }
    }
    rebuild()
}

pub fn rebuild() -> Vec<AppEntry> {
    let mut entries = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut seen_names = HashSet::new();

    for root in start_menu_roots() {
        walk(&root, 0, &mut entries, &mut seen_paths, &mut seen_names);
    }
    if let Some(apps) = apps_folder() {
        for app in apps {
            let key = app.name.to_lowercase();
            if !seen_names.insert(key) {
                continue;
            }
            let kind = if app.app_id.starts_with("http://") || app.app_id.starts_with("https://") {
                LaunchKind::Url
            } else if Path::new(&app.app_id).exists() {
                LaunchKind::Path
            } else {
                LaunchKind::AppId
            };
            entries.push(AppEntry { name: app.name, target: app.app_id, kind, folder: false });
        }
    }

    add_builtin(
        &mut entries,
        &mut seen_names,
        "Calculator",
        "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
        LaunchKind::AppId,
    );
    add_builtin(
        &mut entries,
        &mut seen_names,
        "Settings",
        "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
        LaunchKind::AppId,
    );
    add_builtin(&mut entries, &mut seen_names, "Control Panel", "control.exe", LaunchKind::Path);
    add_builtin(&mut entries, &mut seen_names, "Task Manager", "taskmgr.exe", LaunchKind::Path);
    add_builtin(&mut entries, &mut seen_names, "Registry Editor", "regedit.exe", LaunchKind::Path);

    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    let cache = Cache { version: CACHE_VERSION, entries: entries.clone() };
    let dir = crate::config::local_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(text) = serde_json::to_string(&cache) {
        let _ = fs::write(crate::config::index_path(), text);
    }
    crate::platform::log(&format!("index rebuilt: {} entries", entries.len()));
    entries
}

fn add_builtin(entries: &mut Vec<AppEntry>, seen: &mut HashSet<String>, name: &str, target: &str, kind: LaunchKind) {
    let key = name.to_lowercase();
    if seen.insert(key) {
        entries.push(AppEntry { name: name.to_string(), target: target.to_string(), kind, folder: false });
    }
}
fn start_menu_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        roots.push(PathBuf::from(appdata).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Ok(program_data) = std::env::var("PROGRAMDATA") {
        roots.push(PathBuf::from(program_data).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    roots
}

fn walk(
    dir: &Path,
    depth: usize,
    entries: &mut Vec<AppEntry>,
    seen_paths: &mut HashSet<String>,
    seen_names: &mut HashSet<String>,
) {
    if depth > 8 {
        return;
    }
    let Ok(read_dir) = fs::read_dir(dir) else { return };
    for item in read_dir.flatten() {
        let path = item.path();
        let Ok(meta) = item.metadata() else { continue };
        let path_key = path.to_string_lossy().to_lowercase();
        if !seen_paths.insert(path_key) {
            continue;
        }
        if meta.is_dir() {
            let name = item.file_name().to_string_lossy().to_string();
            if name == "desktop.ini" {
                continue;
            }
            seen_names.insert(name.to_lowercase());
            entries.push(AppEntry {
                name,
                target: path.to_string_lossy().to_string(),
                kind: LaunchKind::Path,
                folder: true,
            });
            walk(&path, depth + 1, entries, seen_paths, seen_names);
        } else if meta.is_file() {
            let name = item.file_name().to_string_lossy().to_string();
            if name.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            if !matches!(ext.as_str(), "lnk" | "url" | "appref-ms" | "exe") {
                continue;
            }
            let display = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(name);
            if display.is_empty() || display.to_lowercase().starts_with("uninstall ") {
                continue;
            }
            seen_names.insert(display.to_lowercase());
            entries.push(AppEntry {
                name: display,
                target: path.to_string_lossy().to_string(),
                kind: LaunchKind::Path,
                folder: false,
            });
        }
    }
}

#[derive(Deserialize)]
struct RawStartApp {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "AppID")]
    app_id: String,
}

fn apps_folder() -> Option<Vec<RawStartApp>> {
    let dir = crate::config::local_dir();
    let _ = fs::create_dir_all(&dir);
    let out_path = dir.join("startapps.json");
    let _ = fs::remove_file(&out_path);
    let escaped = out_path.to_string_lossy().replace('\'', "''");
    let script = format!(
        "$s=New-Object -ComObject Shell.Application; $a=@($s.NameSpace('shell:AppsFolder').Items() | ForEach-Object {{ [pscustomobject]@{{Name=$_.Name;AppID=$_.Path}} }}); [IO.File]::WriteAllText('{escaped}', (ConvertTo-Json -InputObject $a -Compress), [Text.Encoding]::UTF8)"
    );
    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .creation_flags(0x08000000)
        .status();
    if status.map(|s| !s.success()).unwrap_or(true) {
        crate::platform::log("apps folder query failed");
        return None;
    }
    let text = fs::read_to_string(&out_path).ok()?;
    let mut apps: Vec<RawStartApp> = serde_json::from_str(&text).ok()?;
    apps.retain(|app| !app.name.trim().is_empty() && !app.app_id.trim().is_empty());
    Some(apps)
}

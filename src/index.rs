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

const CACHE_VERSION: u32 = 3;

/// The cached index, if a valid cache file exists. Cheap enough for the
/// startup critical path; `None` means a rebuild is needed (which spawns
/// PowerShell for AppsFolder and should run off the startup path).
pub fn load_cache() -> Option<Vec<AppEntry>> {
    let path = crate::config::index_path();
    let text = fs::read_to_string(&path).ok()?;
    let cache: Cache = serde_json::from_str(&text).ok()?;
    if cache.version == CACHE_VERSION && !cache.entries.is_empty() {
        // Never surface folder entries (defence for stale caches).
        Some(cache.entries.into_iter().filter(|e| !e.folder).collect())
    } else {
        None
    }
}

pub fn load_or_build() -> Vec<AppEntry> {
    load_cache().unwrap_or_else(rebuild)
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

    // Lowercase keys are computed once per entry, not per comparison.
    entries.sort_by_cached_key(|entry| entry.name.to_lowercase());
    let dir = crate::config::local_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(file) = fs::File::create(crate::config::index_path()) {
        let cache = serde_json::json!({ "version": CACHE_VERSION, "entries": &entries });
        let _ = serde_json::to_writer(std::io::BufWriter::new(file), &cache);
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

/// Recursively indexes shortcuts/executables under `dir`. Folder entries
/// are never created: a folder named like an app (e.g. Start Menu's
/// "Windows PowerShell") would otherwise shadow the real app in search.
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
        // DirEntry::file_type comes from the directory enumeration (no
        // extra stat); only symlinks need a metadata() follow-up stat.
        let Ok(file_type) = item.file_type() else { continue };
        let is_dir = file_type.is_dir()
            || (file_type.is_symlink() && item.metadata().map(|m| m.is_dir()).unwrap_or(false));
        let is_file = file_type.is_file()
            || (file_type.is_symlink() && item.metadata().map(|m| m.is_file()).unwrap_or(false));
        let path_key = path.to_string_lossy().to_lowercase();
        if !seen_paths.insert(path_key) {
            continue;
        }
        if is_dir {
            walk(&path, depth + 1, entries, seen_paths, seen_names);
        } else if is_file {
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
    // The output path goes through an environment variable, never string
    // interpolation into the script, so a profile path containing quotes
    // or other punctuation cannot alter the command.
    let script = "$s=New-Object -ComObject Shell.Application; $a=@($s.NameSpace('shell:AppsFolder').Items() | ForEach-Object { [pscustomobject]@{Name=$_.Name;AppID=$_.Path} }); [IO.File]::WriteAllText($env:WINDRUN_OUT, (ConvertTo-Json -InputObject $a -Compress), [Text.Encoding]::UTF8)";
    let status = Command::new("powershell.exe")
        .env("WINDRUN_OUT", &out_path)
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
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

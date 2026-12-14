use crate::config;
use crate::index::{AppEntry, LaunchKind};
use crate::modes::Mode;
use std::ffi::OsStr;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, ERROR_NO_MORE_ITEMS, HWND, LPARAM, POINT, RECT,
    WIN32_ERROR,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegQueryValueExW, HKEY,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, REG_EXPAND_SZ, REG_SAM_FLAGS,
    REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, MOD_ALT, MOD_WIN, VK_RSHIFT, VK_SPACE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, IsWindowVisible, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, MSG, SET_WINDOW_POS_FLAGS, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE,
    SW_SHOWNORMAL, WM_HOTKEY, WS_BORDER, WS_CAPTION, WS_DLGFRAME, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_SYSMENU, WS_THICKFRAME, WS_EX_TOOLWINDOW,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
const PENDING_NONE: u8 = 255;

static HWND_RAW: AtomicIsize = AtomicIsize::new(0);
static PENDING_MODE: AtomicU8 = AtomicU8::new(PENDING_NONE);
static PENDING_SHOW: AtomicBool = AtomicBool::new(false);

pub fn log(message: &str) {
    let dir = config::local_dir();
    let _ = std::fs::create_dir_all(&dir);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(config::log_path()) {
        let _ = writeln!(file, "[{stamp}] {message}");
    }
}

pub fn log_path_string() -> String {
    config::log_path().to_string_lossy().to_string()
}

pub fn already_running() -> bool {
    unsafe {
        let name = wide("Local\\WindRun");
        match CreateMutexW(None, true, PCWSTR(name.as_ptr())) {
            Ok(_handle) => GetLastError() == ERROR_ALREADY_EXISTS,
            Err(_) => false,
        }
    }
}

pub fn init(window: &gpui::Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(handle) = HasWindowHandle::window_handle(window) {
        if let RawWindowHandle::Win32(win32) = handle.as_raw() {
            HWND_RAW.store(win32.hwnd.get() as isize, Ordering::SeqCst);
        }
    }
    remove_window_frame();
    start_hotkeys();
    start_focus_watcher();
}

/// WindRun draws its own borderless surface. GPUI leaves a native caption
/// frame around the popup, which shows up as translucent blur on the left,
/// right and bottom edges. Strip the frame and let the client area fill the
/// whole window.
fn remove_window_frame() {
    if HWND_RAW.load(Ordering::SeqCst) == 0 {
        return;
    }
    unsafe {
        let window = hwnd();
        let style = GetWindowLongPtrW(window, GWL_STYLE);
        let frame = (WS_CAPTION.0
            | WS_THICKFRAME.0
            | WS_BORDER.0
            | WS_DLGFRAME.0
            | WS_SYSMENU.0
            | WS_MINIMIZEBOX.0
            | WS_MAXIMIZEBOX.0) as isize;
        SetWindowLongPtrW(window, GWL_STYLE, style & !frame);
        let _ = SetWindowPos(
            window,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

fn hwnd() -> HWND {
    HWND(HWND_RAW.load(Ordering::SeqCst) as *mut core::ffi::c_void)
}

fn start_hotkeys() {
    std::thread::spawn(|| unsafe {
        let launch = RegisterHotKey(None, 1, MOD_WIN | MOD_ALT, VK_SPACE.0 as u32);
        let essentials = RegisterHotKey(None, 2, MOD_ALT, VK_SPACE.0 as u32);
        log(&format!(
            "hotkeys: launch={:?} essentials={:?}",
            launch.is_ok(),
            essentials.is_ok()
        ));
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if message.message == WM_HOTKEY {
                match message.wParam.0 {
                    1 => toggle(Mode::Launch),
                    2 => toggle(Mode::Essentials),
                    _ => {}
                }
            }
        }
    });
}

fn start_focus_watcher() {
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_millis(140));
        let raw = HWND_RAW.load(Ordering::SeqCst);
        if raw == 0 {
            continue;
        }
        unsafe {
            let window = hwnd();
            if IsWindowVisible(window).as_bool() && GetForegroundWindow() != window {
                let _ = ShowWindow(window, SW_HIDE);
            }
        }
    });
}

fn toggle(mode: Mode) {
    let raw = HWND_RAW.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    unsafe {
        let window = hwnd();
        if IsWindowVisible(window).as_bool() && GetForegroundWindow() == window {
            let _ = ShowWindow(window, SW_HIDE);
            PENDING_SHOW.store(false, Ordering::SeqCst);
            return;
        }
    }
    // Do not show the window here: the UI state must switch to `mode` first so
    // the first visible frame already contains the right content at the right
    // size. The app picks the pending mode up and calls `show_centered` once a
    // frame has been rendered.
    PENDING_MODE.store(mode.index(), Ordering::SeqCst);
    PENDING_SHOW.store(true, Ordering::SeqCst);
}

pub fn take_pending_mode() -> Option<Mode> {
    let value = PENDING_MODE.swap(PENDING_NONE, Ordering::SeqCst);
    Mode::from_index(value)
}

pub fn take_pending_show() -> bool {
    PENDING_SHOW.swap(false, Ordering::SeqCst)
}

pub fn apply_mode_size(mode: Mode) {
    let raw = HWND_RAW.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    unsafe {
        let (x, y, width, height) = centered_rect(mode.size());
        let _ = SetWindowPos(hwnd(), Some(HWND_TOPMOST), x, y, width, height, SET_WINDOW_POS_FLAGS(0));
    }
}

pub fn show_centered(mode: Mode) {
    let raw = HWND_RAW.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    let (x, y, width, height) = centered_rect(mode.size());
    unsafe {
        let window = hwnd();
        let _ = SetWindowPos(window, Some(HWND_TOPMOST), x, y, width, height, SWP_SHOWWINDOW);
        let _ = ShowWindow(window, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(window);
    }
}

/// Fallback for the rare case where a hidden window does not get a frame
/// callback; shows the window only if it is still hidden.
pub fn show_if_hidden(mode: Mode) {
    let raw = HWND_RAW.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    unsafe {
        if !IsWindowVisible(hwnd()).as_bool() {
            show_centered(mode);
        }
    }
}

pub fn is_window_visible() -> bool {
    let raw = HWND_RAW.load(Ordering::SeqCst);
    if raw == 0 {
        return false;
    }
    unsafe { IsWindowVisible(hwnd()).as_bool() }
}

pub fn hide_window() {
    let raw = HWND_RAW.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    unsafe {
        let _ = ShowWindow(hwnd(), SW_HIDE);
    }
}

fn centered_rect((width, height): (i32, i32)) -> (i32, i32, i32, i32) {
    unsafe {
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (left, top, right, bottom) = if GetMonitorInfoW(monitor, &mut info).as_bool() {
            (info.rcWork.left, info.rcWork.top, info.rcWork.right, info.rcWork.bottom)
        } else {
            (0, 0, 1920, 1080)
        };
        let x = left + (right - left - width) / 2;
        let y = top + (bottom - top - height) / 2;
        (x, y, width, height)
    }
}

pub fn right_shift_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_RSHIFT.0 as i32) as u16 & 0x8000) != 0 }
}

pub fn launch(entry: &AppEntry) {
    match entry.kind {
        LaunchKind::Path => {
            if entry.folder {
                open_path(&entry.target);
            } else {
                open_path(&entry.target);
            }
        }
        LaunchKind::Url => open_url(&entry.target),
        LaunchKind::AppId => {
            if entry.target.starts_with("shell:") {
                open_path(&entry.target);
            } else {
                let parameters = format!("shell:AppsFolder\\{}", entry.target);
                shell_execute("explorer.exe", &parameters);
            }
        }
    }
}

pub fn launch_pair(first: &AppEntry, second: &AppEntry) {
    let before = window_snapshot();
    launch(first);
    launch(second);
    std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(6);
        let mut found = Vec::new();
        while std::time::Instant::now() < deadline {
            for window in window_snapshot() {
                if !before.contains(&window) && !found.contains(&window) {
                    found.push(window);
                }
            }
            if found.len() >= 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if found.len() >= 2 {
            tile(found[0], found[1]);
        } else {
            log(&format!("split: found {} windows", found.len()));
        }
    });
}

fn tile(first: isize, second: isize) {
    let (x, y, width, height) = centered_rect(Mode::Launch.size());
    let monitor = work_area_for_window(first);
    let (x, y, width, height) = monitor.unwrap_or((x, y, width, height));
    let half = width / 2;
    unsafe {
        let a = HWND(first as *mut core::ffi::c_void);
        let b = HWND(second as *mut core::ffi::c_void);
        let _ = ShowWindow(a, SW_RESTORE);
        let _ = ShowWindow(b, SW_RESTORE);
        let _ = SetWindowPos(a, Some(HWND_TOPMOST), x, y, half, height, SWP_SHOWWINDOW);
        let _ = SetWindowPos(b, Some(HWND_TOPMOST), x + half, y, width - half, height, SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(a);
    }
}

fn work_area_for_window(raw: isize) -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let mut rect = RECT::default();
        GetWindowRect(HWND(raw as *mut core::ffi::c_void), &mut rect).ok()?;
        let point = POINT { x: (rect.left + rect.right) / 2, y: (rect.top + rect.bottom) / 2 };
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            Some((
                info.rcWork.left,
                info.rcWork.top,
                info.rcWork.right - info.rcWork.left,
                info.rcWork.bottom - info.rcWork.top,
            ))
        } else {
            None
        }
    }
}

fn window_snapshot() -> Vec<isize> {
    unsafe extern "system" fn callback(window: HWND, lparam: LPARAM) -> BOOL {
        let list = &mut *(lparam.0 as *mut Vec<isize>);
        let raw = window.0 as isize;
        if raw != HWND_RAW.load(Ordering::SeqCst) && IsWindowVisible(window).as_bool() {
            let mut rect = RECT::default();
            if GetWindowRect(window, &mut rect).is_ok()
                && rect.right - rect.left > 180
                && rect.bottom - rect.top > 120
                && GetWindowTextLengthW(window) > 0
            {
                let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
                if style & (WS_EX_TOOLWINDOW.0 as isize) == 0 {
                    list.push(raw);
                }
            }
        }
        BOOL(1)
    }
    let mut windows: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut windows as *mut _ as isize));
    }
    windows
}

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(std::iter::once(0)).collect()
}

/// Returns DisplayNames of up to 15 installed programs, newest `InstallDate` first.
pub fn recently_installed_names() -> Vec<String> {
    const ROOTS: [(HKEY, &str, REG_SAM_FLAGS); 3] = [
        (
            HKEY_LOCAL_MACHINE,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
            KEY_READ,
        ),
        (
            HKEY_LOCAL_MACHINE,
            "Software\\Wow6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
            REG_SAM_FLAGS(KEY_READ.0 | KEY_WOW64_32KEY.0),
        ),
        (
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
            KEY_READ,
        ),
    ];

    let mut entries: Vec<(String, String)> = Vec::new();
    for (root, path, access) in ROOTS {
        let subkey = wide(path);
        let mut uninstall_key = HKEY::default();
        let status = unsafe {
            RegOpenKeyExW(root, PCWSTR(subkey.as_ptr()), None, access, &mut uninstall_key)
        };
        if status != WIN32_ERROR(0) {
            continue;
        }
        let mut index = 0u32;
        loop {
            let mut name_buffer = [0u16; 512];
            let mut name_len = name_buffer.len() as u32;
            let status = unsafe {
                RegEnumKeyExW(
                    uninstall_key,
                    index,
                    Some(windows::core::PWSTR(name_buffer.as_mut_ptr())),
                    &mut name_len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status != WIN32_ERROR(0) {
                break;
            }
            index += 1;
            let name = String::from_utf16_lossy(&name_buffer[..name_len as usize]);
            let mut entry_key = HKEY::default();
            let child = wide(&name);
            let status = unsafe {
                RegOpenKeyExW(uninstall_key, PCWSTR(child.as_ptr()), None, access, &mut entry_key)
            };
            if status != WIN32_ERROR(0) {
                continue;
            }
            let display_name = reg_string(entry_key, "DisplayName");
            let install_date = reg_string(entry_key, "InstallDate");
            unsafe {
                let _ = RegCloseKey(entry_key);
            }
            if let (Some(display_name), Some(install_date)) = (display_name, install_date) {
                if !display_name.trim().is_empty() && !install_date.trim().is_empty() {
                    entries.push((display_name, install_date));
                }
            }
        }
        unsafe {
            let _ = RegCloseKey(uninstall_key);
        }
    }

    entries.sort_by(|a, b| b.1.cmp(&a.1));
    let mut seen: Vec<String> = Vec::new();
    let mut names = Vec::new();
    for (display_name, _) in entries {
        let key = display_name.to_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        names.push(display_name);
        if names.len() >= 15 {
            break;
        }
    }
    names
}

/// Reads a REG_SZ / REG_EXPAND_SZ value as a string.
fn reg_string(key: HKEY, name: &str) -> Option<String> {
    unsafe {
        let value_name = wide(name);
        let mut value_type = REG_VALUE_TYPE::default();
        let mut size: u32 = 0;
        let status = RegQueryValueExW(
            key,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&mut value_type),
            None,
            Some(&mut size),
        );
        if status != WIN32_ERROR(0) || size == 0 || size > 1024 * 1024 {
            return None;
        }
        if value_type != REG_SZ && value_type != REG_EXPAND_SZ {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        let status = RegQueryValueExW(
            key,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&mut value_type),
            Some(data.as_mut_ptr()),
            Some(&mut size),
        );
        if status != WIN32_ERROR(0) {
            return None;
        }
        let mut utf16: Vec<u16> = data
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        while utf16.last() == Some(&0) {
            utf16.pop();
        }
        Some(String::from_utf16_lossy(&utf16))
    }
}

fn shell_execute(file: &str, parameters: &str) {
    let file_wide = wide(file);
    let params_wide = wide(parameters);
    unsafe {
        let result = ShellExecuteW(
            None,
            windows::core::w!("open"),
            PCWSTR(file_wide.as_ptr()),
            PCWSTR(params_wide.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if result.0 as isize <= 32 {
            log(&format!("ShellExecute failed for {file} ({parameters})"));
        }
    }
}

pub fn open_path(path: &str) {
    if Path::new(path).exists() || path.starts_with("shell:") {
        shell_execute(path, "");
    } else {
        open_url(path);
    }
}

pub fn open_url(url: &str) {
    shell_execute(url, "");
}

pub fn open_folder(path: &std::path::Path) {
    shell_execute(&path.to_string_lossy(), "");
}

pub fn run_command(program: &str, args: &[&str]) {
    let _ = Command::new(program).args(args).creation_flags(CREATE_NO_WINDOW).status();
}

/// Opens a visible PowerShell window so the user can watch winget's progress.
pub fn winget_install_window(name: &str, id: &str) {
    winget_window(
        &format!("Installing {name}"),
        &format!(
            "winget install --id '{}' -e --accept-package-agreements --accept-source-agreements",
            escape_ps(id)
        ),
    );
}

/// Opens a visible PowerShell window so the user can watch winget's progress.
pub fn winget_uninstall_window(name: &str, id: &str) {
    winget_window(
        &format!("Uninstalling {name}"),
        &format!(
            "winget uninstall --id '{}' -e --accept-source-agreements",
            escape_ps(id)
        ),
    );
}

fn escape_ps(value: &str) -> String {
    value.replace('\'', "''")
}

fn winget_window(title: &str, command: &str) {
    let script = format!(
        "$Host.UI.RawUI.WindowTitle = 'WindRun - {title}'; \
         Write-Host 'WindRun: {title}' -ForegroundColor Cyan; Write-Host ''; \
         {command}; \
         Write-Host ''; Read-Host 'Press Enter to close'"
    );
    match Command::new("powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
    {
        Ok(_) => log(&format!("opened PowerShell for: {title}")),
        Err(error) => log(&format!("failed to open PowerShell for {title}: {error}")),
    }
}

#[derive(Clone, Debug)]
pub struct WingetPackage {
    pub name: String,
    pub id: String,
    pub version: String,
    pub available: String,
}

pub fn winget_list() -> Vec<WingetPackage> {
    let output = Command::new("winget.exe")
        .args(["list", "--source", "winget", "--disable-interactivity"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let Ok(output) = output else { return Vec::new() };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines = text.lines().map(|line| line.trim_end_matches('\r'));
    let Some(header) = lines.find(|line| line.starts_with("Name") && line.contains("Id")) else {
        return Vec::new();
    };
    let Some(id_pos) = header.find("Id") else { return Vec::new() };
    let version_pos = header.find("Version").unwrap_or(id_pos + 40);
    let available_pos = header.find("Available").unwrap_or(header.len());
    let _ = lines.next(); // separator
    let mut packages = Vec::new();
    for line in lines {
        if line.trim().is_empty() || line.starts_with('-') {
            continue;
        }
        let name = slice_chars(line, 0, id_pos).trim().to_string();
        let id = slice_chars(line, id_pos, version_pos).trim().to_string();
        let version = slice_chars(line, version_pos, available_pos).trim().to_string();
        let available = slice_chars(line, available_pos, line.chars().count()).trim().to_string();
        if !id.is_empty() && !name.is_empty() {
            packages.push(WingetPackage { name, id, version, available });
        }
    }
    packages
}

fn slice_chars(text: &str, start: usize, end: usize) -> String {
    text.chars().skip(start).take(end.saturating_sub(start)).collect()
}

pub fn power(action: &str) {
    match action {
        "lock" => run_command("rundll32.exe", &["user32.dll,LockWorkStation"]),
        "sleep" => run_command("rundll32.exe", &["powrprof.dll,SetSuspendState", "0,1,0"]),
        "logoff" => run_command("shutdown.exe", &["/l"]),
        "restart" => run_command("shutdown.exe", &["/r", "/t", "0"]),
        "shutdown" => run_command("shutdown.exe", &["/s", "/t", "0"]),
        _ => {}
    }
}

/// Schedules a restart or shutdown after `seconds`. Runs through `shutdown.exe`,
/// so the countdown can be cancelled with `shutdown /a`.
pub fn power_timer(restart: bool, seconds: u64) {
    let action = if restart { "/r" } else { "/s" };
    let delay = seconds.max(10).to_string();
    run_command("shutdown.exe", &[action, "/t", &delay]);
}

pub fn cancel_power_timer() {
    run_command("shutdown.exe", &["/a"]);
}

pub fn register_autorun() {
    let Ok(exe) = std::env::current_exe() else { return };
    let value = format!("\"{}\" --autostart", exe.display());
    let _ = Command::new("reg.exe")
        .args([
            "add",
            "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            "/v",
            "WindRun",
            "/t",
            "REG_SZ",
            "/d",
            &value,
            "/f",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    log(&format!("autorun registered: {value}"));
}

pub fn remove_autorun() {
    let _ = Command::new("reg.exe")
        .args([
            "delete",
            "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            "/v",
            "WindRun",
            "/f",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

const PERSONALIZE_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const DWM_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\DWM";
/// First Windows 11 build number (21H2).
const WINDOWS_11_BUILD: u32 = 22000;
/// Default Windows blue, used when the accent colour cannot be read.
const DEFAULT_ACCENT: u32 = 0x0078d4;

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    /// `AppsUseLightTheme == 0`. Windows versions without the value are light.
    pub dark: bool,
    pub blur: bool,
    /// Windows accent colour as 0xRRGGBB.
    pub accent: u32,
    /// True when this Windows is Windows 11 (build 22000 or newer); decides the
    /// default look when `config.theme_style` is not set.
    pub windows11: bool,
}

impl Theme {
    pub fn read() -> Self {
        Self {
            dark: reg_dword("AppsUseLightTheme").map(|value| value == 0).unwrap_or(false),
            blur: reg_dword("EnableTransparency").map(|value| value == 1).unwrap_or(false),
            accent: reg_dword_at(DWM_KEY, "AccentColor")
                .map(|abgr| {
                    // The registry stores 0xAABBGGRR.
                    let r = abgr & 0xff;
                    let g = (abgr >> 8) & 0xff;
                    let b = (abgr >> 16) & 0xff;
                    (r << 16) | (g << 8) | b
                })
                .unwrap_or(DEFAULT_ACCENT),
            windows11: windows_build().map(|build| build >= WINDOWS_11_BUILD).unwrap_or(false),
        }
    }
}

fn reg_dword(name: &str) -> Option<u32> {
    reg_dword_at(PERSONALIZE_KEY, name)
}

fn reg_dword_at(subkey: &str, name: &str) -> Option<u32> {
    unsafe {
        let subkey = wide(subkey);
        let value_name = wide(name);
        let mut value: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let result = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value_name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut _ as *mut core::ffi::c_void),
            Some(&mut size),
        );
        (result == WIN32_ERROR(0)).then_some(value)
    }
}

/// Windows build number, read from the `CurrentBuildNumber` value under
/// `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`.
fn windows_build() -> Option<u32> {
    unsafe {
        let subkey = wide("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
        let value_name = wide("CurrentBuildNumber");
        let mut buffer = [0u16; 32];
        let mut size = (buffer.len() * std::mem::size_of::<u16>()) as u32;
        let result = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value_name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut size),
        );
        if result != WIN32_ERROR(0) {
            return None;
        }
        let len = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..len]).trim().parse().ok()
    }
}

pub fn as_entry(entry: &AppEntry) -> AppEntry {
    entry.clone()
}

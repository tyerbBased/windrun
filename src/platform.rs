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
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, ERROR_NO_MORE_ITEMS, HWND, LPARAM, POINT, RECT,
    LRESULT, WIN32_ERROR, SIZE, WPARAM,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegQueryValueExW, HKEY,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, REG_EXPAND_SZ, REG_SAM_FLAGS,
    REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::System::Com::{CoInitializeEx, IBindCtx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
    MOD_SHIFT, MOD_WIN, VK_RSHIFT,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, ShellExecuteW, SIIGBF_ICONONLY,
};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, GetObjectW, MonitorFromPoint, ReleaseDC, BITMAP,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EnumWindows, GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, IsWindowVisible, PostThreadMessageW, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, SetWindowsHookExW,
    ShowWindow, KBDLLHOOKSTRUCT, WH_KEYBOARD_LL, GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, MSG, SET_WINDOW_POS_FLAGS, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE,
    SW_SHOWNORMAL, WM_APP, WM_HOTKEY, WS_BORDER, WS_CAPTION, WS_DLGFRAME, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_SYSMENU, WS_THICKFRAME, WS_EX_TOOLWINDOW,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
const PENDING_NONE: u8 = 255;

static HWND_RAW: AtomicIsize = AtomicIsize::new(0);
static PENDING_MODE: AtomicU8 = AtomicU8::new(PENDING_NONE);
static PENDING_SHOW: AtomicBool = AtomicBool::new(false);
/// Action shortcut pressed (indices 6..9: reindex, config folder, data
/// folder); these run without opening a screen. `PENDING_NONE` = none.
static PENDING_ACTION: AtomicU8 = AtomicU8::new(PENDING_NONE);
/// Mode the UI is showing; lets mode shortcuts switch screens instead of hiding.
static CURRENT_MODE: AtomicU8 = AtomicU8::new(0);

const HOTKEY_COUNT: usize = config::HOTKEY_COUNT;
/// Posted to the hotkey thread to (re)register every shortcut.
const WM_HOTKEYS_CHANGED: u32 = WM_APP + 1;

/// (modifier bits, virtual key) of each configurable shortcut; `None` = off.
type Binding = Option<(u32, u32)>;
static HOTKEY_BINDINGS: Mutex<[Binding; HOTKEY_COUNT]> = Mutex::new([None; HOTKEY_COUNT]);
/// Set by the keyboard hook when Alt+Esc is pressed in the Essentials screen.
static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static HOTKEYS_PAUSED: AtomicBool = AtomicBool::new(false);
static HOTKEY_THREAD: AtomicU32 = AtomicU32::new(0);
/// Shortcuts that could not be registered in the last pass (taken by the UI).
static HOTKEY_FAILED: Mutex<Option<Vec<usize>>> = Mutex::new(None);

static LOG_PATH: OnceLock<std::path::PathBuf> = OnceLock::new();
static LOG_LOCK: Mutex<()> = Mutex::new(());
const MAX_LOG_BYTES: u64 = 1024 * 1024;

fn cached_log_path() -> &'static std::path::PathBuf {
    LOG_PATH.get_or_init(|| {
        let path = config::log_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        path
    })
}

pub fn log(message: &str) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let path = cached_log_path();
    // Rotate once at ~1 MB so a long-running hidden process cannot grow
    // the log without bound. The previous log is kept as windrun.log.bak.
    if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) > MAX_LOG_BYTES {
        let backup = path.with_extension("log.bak");
        let _ = std::fs::remove_file(&backup);
        let _ = std::fs::rename(path, &backup);
    }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let message = message.replace('\n', " ").replace('\r', " ");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{stamp}] {message}");
    }
}

pub fn log_path_string() -> String {
    cached_log_path().to_string_lossy().to_string()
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

pub fn init(window: &gpui::Window, hotkeys: &config::Hotkeys) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(handle) = HasWindowHandle::window_handle(window) {
        if let RawWindowHandle::Win32(win32) = handle.as_raw() {
            HWND_RAW.store(win32.hwnd.get() as isize, Ordering::SeqCst);
        }
    }
    remove_window_frame();
    start_hotkeys(hotkeys);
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

/// Call once on the icon worker thread before the first `icon_png` (the shell
/// item factory needs COM).
pub fn icon_thread_init() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

/// The Explorer icon of a launch target as PNG bytes, `size` x `size` px:
/// the .exe or shortcut icon, the folder icon for folders, the app icon for
/// Store apps. `None` when Windows has no icon for it. Blocking; call it from
/// a worker thread only.
pub fn icon_png(entry: &AppEntry, size: i32) -> Option<Vec<u8>> {
    let name = match entry.kind {
        LaunchKind::Path => entry.target.clone(),
        LaunchKind::AppId if entry.target.starts_with("shell:") => entry.target.clone(),
        LaunchKind::AppId => format!("shell:AppsFolder\\{}", entry.target),
        LaunchKind::Url => return None,
    };
    let name = wide(&name);
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None::<&IBindCtx>).ok()?;
        let bitmap = factory.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY).ok()?;
        let pixels = bitmap_to_rgba(bitmap);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let (width, height, rgba) = pixels?;
        Some(encode_png(width, height, &rgba))
    }
}

/// Read a shell icon bitmap (32-bit BGRA, premultiplied) as straight RGBA.
unsafe fn bitmap_to_rgba(bitmap: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut info = BITMAP::default();
        let read = GetObjectW(
            HGDIOBJ(bitmap.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut info as *mut _ as *mut core::ffi::c_void),
        );
        if read == 0 || info.bmWidth <= 0 || info.bmHeight <= 0 || info.bmWidth > 256 || info.bmHeight > 256 {
            return None;
        }
        let (width, height) = (info.bmWidth, info.bmHeight);
        let mut header = BITMAPINFO::default();
        header.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // negative = top-down rows
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr() as *mut core::ffi::c_void),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        if lines == 0 {
            return None;
        }
        // Some icons come without an alpha channel (all zero): make them opaque.
        let has_alpha = pixels.chunks_exact(4).any(|px| px[3] != 0);
        for px in pixels.chunks_exact_mut(4) {
            let (b, g, r) = (px[0] as u32, px[1] as u32, px[2] as u32);
            let alpha = if has_alpha { px[3] as u32 } else { 255 };
            let unmultiply = |c: u32| -> u8 {
                if alpha == 0 || alpha == 255 { c as u8 } else { (c * 255 / alpha).min(255) as u8 }
            };
            px[0] = unmultiply(r);
            px[1] = unmultiply(g);
            px[2] = unmultiply(b);
            px[3] = alpha as u8;
        }
        Some((width as u32, height as u32, pixels))
    }
}

/// Minimal PNG writer (RGBA, no compression) so no image crate is needed.
fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in data {
            crc ^= byte as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    }

    let stride = width as usize * 4;
    let mut raw = Vec::with_capacity((stride + 1) * height as usize);
    for row in rgba.chunks(stride) {
        raw.push(0); // filter: none
        raw.extend_from_slice(row);
    }
    // zlib stream made of stored (uncompressed) deflate blocks.
    let mut z = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65535).peekable();
    while let Some(block) = blocks.next() {
        z.push(if blocks.peek().is_none() { 1 } else { 0 });
        let len = block.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut header = Vec::new();
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &z);
    chunk(&mut png, b"IEND", &[]);
    png
}

/// Which screen shortcut `index` opens: Launch, Essentials, AI chats, Install,
/// Uninstall, Settings (same order as `config::HOTKEY_DEFAULTS`).
pub fn hotkey_mode(index: usize) -> Mode {
    match index {
        0 => Mode::Launch,
        1 => Mode::Essentials,
        2 => Mode::Chats,
        3 => Mode::Install,
        4 => Mode::Uninstall,
        _ => Mode::Settings,
    }
}

pub fn set_current_mode(mode: Mode) {
    CURRENT_MODE.store(mode.index(), Ordering::SeqCst);
}

fn vk_from_name(name: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    if upper.len() == 1 {
        let byte = upper.as_bytes()[0];
        return (byte.is_ascii_uppercase() || byte.is_ascii_digit()).then_some(byte as u32);
    }
    if let Some(number) = upper.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        if (1..=12).contains(&number) {
            return Some(0x70 + number - 1);
        }
    }
    match upper.as_str() {
        "SPACE" => Some(0x20),
        "ENTER" => Some(0x0D),
        "TAB" => Some(0x09),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "PAGEUP" => Some(0x21),
        "PAGEDOWN" => Some(0x22),
        "INSERT" => Some(0x2D),
        "DELETE" => Some(0x2E),
        "UP" => Some(0x26),
        "DOWN" => Some(0x28),
        "LEFT" => Some(0x25),
        "RIGHT" => Some(0x27),
        _ => None,
    }
}

/// "Win+Alt+Space" -> (modifier bits, virtual key). At least one of
/// Win/Ctrl/Alt is required so a shortcut can never swallow plain typing.
pub fn parse_hotkey(text: &str) -> Option<(u32, u32)> {
    let mut modifiers = 0u32;
    let mut key = None;
    for part in text.split('+') {
        let part = part.trim();
        if part.is_empty() {
            return None;
        }
        match part.to_ascii_lowercase().as_str() {
            "win" | "windows" => modifiers |= MOD_WIN.0,
            "ctrl" | "control" => modifiers |= MOD_CONTROL.0,
            "alt" => modifiers |= MOD_ALT.0,
            "shift" => modifiers |= MOD_SHIFT.0,
            _ => {
                if key.is_some() {
                    return None;
                }
                key = Some(vk_from_name(part)?);
            }
        }
    }
    let key = key?;
    (modifiers & (MOD_WIN.0 | MOD_CONTROL.0 | MOD_ALT.0) != 0).then_some((modifiers, key))
}

/// Turn a pressed key combination (GPUI key name + modifiers) into the text
/// stored in `config.json`, e.g. "Alt+X". `None` when the combination is not
/// allowed (no Ctrl/Alt/Win, or a key that cannot be registered).
pub fn hotkey_from_keystroke(control: bool, alt: bool, shift: bool, win: bool, key: &str) -> Option<String> {
    if !(control || alt || win) {
        return None;
    }
    let lower = key.to_ascii_lowercase();
    vk_from_name(&lower)?;
    let name: String = match lower.as_str() {
        "space" => "Space".into(),
        "enter" => "Enter".into(),
        "tab" => "Tab".into(),
        "home" => "Home".into(),
        "end" => "End".into(),
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        "insert" => "Insert".into(),
        "delete" => "Delete".into(),
        "up" => "Up".into(),
        "down" => "Down".into(),
        "left" => "Left".into(),
        "right" => "Right".into(),
        other => other.to_ascii_uppercase(),
    };
    let mut text = String::new();
    if win {
        text.push_str("Win+");
    }
    if control {
        text.push_str("Ctrl+");
    }
    if alt {
        text.push_str("Alt+");
    }
    if shift {
        text.push_str("Shift+");
    }
    text.push_str(&name);
    Some(text)
}

/// Store the shortcuts and ask the hotkey thread to register them (Win32
/// shortcuts belong to the thread that registered them). While `paused` is
/// true nothing is registered, so a combination can be captured in the
/// Hotkeys screen without triggering the old action.
pub fn set_hotkeys(hotkeys: &config::Hotkeys, paused: bool) {
    if let Ok(mut bindings) = HOTKEY_BINDINGS.lock() {
        for (index, slot) in bindings.iter_mut().enumerate() {
            *slot = parse_hotkey(hotkeys.get(index));
        }
    }
    HOTKEYS_PAUSED.store(paused, Ordering::SeqCst);
    let thread = HOTKEY_THREAD.load(Ordering::SeqCst);
    if thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread, WM_HOTKEYS_CHANGED, WPARAM(0), LPARAM(0));
        }
    }
}

/// Shortcuts that failed to register in the latest pass (usually because
/// another program owns them). Returns `Some` once per pass.
pub fn take_hotkey_failures() -> Option<Vec<usize>> {
    HOTKEY_FAILED.lock().ok().and_then(|mut report| report.take())
}

/// Runs on the hotkey thread only.
fn register_hotkeys() {
    let bindings = match HOTKEY_BINDINGS.lock() {
        Ok(guard) => *guard,
        Err(poisoned) => *poisoned.into_inner(),
    };
    let paused = HOTKEYS_PAUSED.load(Ordering::SeqCst);
    let mut failed = Vec::new();
    for (index, binding) in bindings.iter().enumerate() {
        let id = index as i32 + 1;
        unsafe {
            let _ = UnregisterHotKey(None, id);
        }
        if paused {
            continue;
        }
        let Some((modifiers, key)) = binding else { continue };
        let result = unsafe { RegisterHotKey(None, id, HOT_KEY_MODIFIERS(*modifiers), *key) };
        if result.is_err() {
            failed.push(index);
        }
    }
    log(&format!("hotkeys registered: paused={paused} failed={failed:?}"));
    if let Ok(mut report) = HOTKEY_FAILED.lock() {
        *report = Some(failed);
    }
}

/// True once after Alt+Esc was pressed while the Essentials screen was in front.
pub fn take_quit_request() -> bool {
    QUIT_REQUESTED.swap(false, Ordering::SeqCst)
}

/// Low-level keyboard hook (runs on the hotkey thread). Windows handles Alt+Esc
/// itself before a window ever sees it, so the only way to use it is to catch
/// it here. It is swallowed only while the Essentials screen is open and in front.
unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        // 0 = HC_ACTION, 0x100/0x104 = WM_KEYDOWN/WM_SYSKEYDOWN
        if code == 0 && (wparam.0 == 0x100 || wparam.0 == 0x104) && lparam.0 != 0 {
            let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let alt_down = info.flags.0 & 0x20 != 0; // LLKHF_ALTDOWN
            if info.vkCode == 0x1B
                && alt_down
                && CURRENT_MODE.load(Ordering::SeqCst) == Mode::Essentials.index()
                && HWND_RAW.load(Ordering::SeqCst) != 0
                && IsWindowVisible(hwnd()).as_bool()
                && GetForegroundWindow() == hwnd()
            {
                QUIT_REQUESTED.store(true, Ordering::SeqCst);
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }
}

fn start_hotkeys(hotkeys: &config::Hotkeys) {
    set_hotkeys(hotkeys, false);
    std::thread::spawn(|| unsafe {
        HOTKEY_THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
        register_hotkeys();
        if SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), None, 0).is_err() {
            log("keyboard hook for Alt+Esc could not be installed");
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if message.message == WM_HOTKEY {
                let id = message.wParam.0;
                if (1..=HOTKEY_COUNT).contains(&id) {
                    hotkey_pressed(id - 1);
                }
            } else if message.message == WM_HOTKEYS_CHANGED {
                register_hotkeys();
            }
        }
    });
}

/// Launch (0) and Essentials (1) toggle the window. The other shortcuts open
/// their screen; while the window is already open on another screen they
/// switch to it, and on the same screen they hide it. The last three
/// shortcuts are actions (no screen): they are handed to the UI thread,
/// which runs them on a worker thread.
fn hotkey_pressed(index: usize) {
    if index >= 6 {
        PENDING_ACTION.store(index as u8, Ordering::SeqCst);
        return;
    }
    let mode = hotkey_mode(index);
    if index >= 2 && HWND_RAW.load(Ordering::SeqCst) != 0 {
        let open = unsafe { IsWindowVisible(hwnd()).as_bool() && GetForegroundWindow() == hwnd() };
        if open && CURRENT_MODE.load(Ordering::SeqCst) != mode.index() {
            PENDING_MODE.store(mode.index(), Ordering::SeqCst);
            return;
        }
    }
    toggle(mode);
}

fn start_focus_watcher() {
    std::thread::spawn(|| loop {
        let raw = HWND_RAW.load(Ordering::SeqCst);
        let visible = raw != 0 && unsafe { IsWindowVisible(hwnd()).as_bool() };
        // Poll quickly only while the window is up; while hidden there is
        // nothing to hide, so wake rarely instead of 7 times a second.
        std::thread::sleep(Duration::from_millis(if visible { 140 } else { 500 }));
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

/// The action shortcut pressed since the last check (6 = reindex,
/// 7 = config folder, 8 = data folder), if any.
pub fn take_pending_action() -> Option<usize> {
    let value = PENDING_ACTION.swap(PENDING_NONE, Ordering::SeqCst);
    (value != PENDING_NONE).then_some(value as usize)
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

/// A winget id must be one plain token: letters, digits and `. _ - +`,
/// starting alphanumeric, at most 200 chars. Anything else (spaces,
/// quotes, option-like leading `-`) is rejected before it reaches a shell.
pub fn valid_winget_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && id.chars().next().map(|c| c.is_ascii_alphanumeric()).unwrap_or(false)
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
}

/// Only http(s) URLs may be opened as catalog URL entries. Other schemes
/// (`shell:`, `mshta:`, `file:`, UNC paths) go through ShellExecute's
/// "open" verb and must never be reachable from config data.
pub fn valid_http_url(url: &str) -> bool {
    let lower = url.trim().to_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && url.len() <= 2048
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Opens a visible PowerShell window so the user can watch winget's progress.
/// Returns false (and opens nothing) when `id` is not a valid winget id.
pub fn winget_install_window(name: &str, id: &str) -> bool {
    winget_window(&format!("Installing {name}"), id, false)
}

/// Opens a visible PowerShell window so the user can watch winget's progress.
/// Returns false (and opens nothing) when `id` is not a valid winget id.
pub fn winget_uninstall_window(name: &str, id: &str) -> bool {
    winget_window(&format!("Uninstalling {name}"), id, true)
}

fn winget_window(title: &str, id: &str, uninstall: bool) -> bool {
    if !valid_winget_id(id) {
        log("refused winget window: invalid winget id");
        return false;
    }
    // The title and id are passed through environment variables, never
    // interpolated into the script text: a package DisplayName or catalog
    // name containing a quote or semicolon must not be able to break out
    // of a PowerShell string and run arbitrary commands. The script below
    // is a fixed literal.
    let verb = if uninstall {
        "winget uninstall --id $env:WINDRUN_WINGET_ID -e --accept-source-agreements"
    } else {
        "winget install --id $env:WINDRUN_WINGET_ID -e --accept-package-agreements --accept-source-agreements"
    };
    let script = format!(
        "$Host.UI.RawUI.WindowTitle = $env:WINDRUN_TITLE; \
         Write-Host $env:WINDRUN_TITLE -ForegroundColor Cyan; Write-Host ''; \
         {verb}; \
         Write-Host ''; Read-Host 'Press Enter to close'"
    );
    match Command::new("powershell.exe")
        .env("WINDRUN_TITLE", format!("WindRun - {title}"))
        .env("WINDRUN_WINGET_ID", id)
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
        Ok(_) => {
            log(&format!("opened PowerShell for: {title}"));
            true
        }
        Err(error) => {
            log(&format!("failed to open PowerShell for {title}: {error}"));
            false
        }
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

/// True when the Run value already points at `value` with `--autostart`,
/// so startup can skip spawning `reg.exe` entirely on every boot.
fn autorun_already_registered(value: &str) -> bool {
    unsafe {
        let subkey = wide("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run");
        let value_name = wide("WindRun");
        let mut buffer = [0u16; 1024];
        let mut size = (buffer.len() * std::mem::size_of::<u16>()) as u32;
        let result = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value_name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut size),
        );
        if result != WIN32_ERROR(0) {
            return false;
        }
        let len = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..len]) == value
    }
}

pub fn register_autorun() {
    let Ok(exe) = std::env::current_exe() else { return };
    let value = format!("\"{}\" --autostart", exe.display());
    if autorun_already_registered(&value) {
        return;
    }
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

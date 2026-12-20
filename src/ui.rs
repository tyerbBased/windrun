use crate::ai::{self, ChatMessage, Provider, Role};
use crate::chats::{self, Chat};
use crate::config::{self, CatalogApp};
use crate::themes::{self, ThemeDef};
use crate::i18n::{self, Key};
use crate::index::AppEntry;
use crate::modes::Mode;
use crate::{matcher, math, platform};
use gpui::{
    ClipboardItem, Context, FocusHandle, Image, ImageFormat, KeyDownEvent, ScrollHandle,
    SharedString, Window, div, img, prelude::*, px, rgb, rgba,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub enum UiEvent {
    Index(Vec<AppEntry>),
    /// Indices of recently installed apps, resolved off the startup path.
    Installed(Vec<usize>),
    WingetList(Vec<platform::WingetPackage>),
    /// (chat id, provider answer or error text)
    AiDone(u64, Result<String, String>),
    /// (launch target, PNG of its icon, or None when Windows has none)
    Icon(String, Option<Vec<u8>>),
}

#[derive(Clone)]
enum Row {
    App(usize),
    Math(String),
    Split { a: usize, b: usize, label: String },
    /// A folder typed by hand (e.g. `~/Documents`, `C:\Program Files`); Enter opens it.
    Folder(String),
}

#[derive(Clone, Copy)]
struct ActiveTimer {
    restart: bool,
    deadline: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsField {
    ApiKey,
    Model,
}

struct Palette {
    bg: u32,
    alpha: u8,
    panel: u32,
    border: u32,
    text: u32,
    muted: u32,
    /// Background of the selected row (base grey tinted with the accent).
    selected: u32,
    /// Accent used for fills: selection bar, selected tile, caret, borders.
    accent: u32,
    /// Accent adjusted to stay readable as text on `bg`.
    accent_text: u32,
    /// Text colour that is readable on top of `accent`.
    on_accent: u32,
    /// The 1 px outline drawn around the whole window.
    window_edge: u32,
    /// Corner radii in px; 0 for square themes.
    r_row: f32,
    r_tile: f32,
    r_box: f32,
    /// Rounded theme: pill selection indicator instead of a full-height bar.
    rounded: bool,
}

/// Linear blend of two 0xRRGGBB colours; `percent` is how much of `b` to use.
fn mix(a: u32, b: u32, percent: u32) -> u32 {
    let channel = |shift: u32| {
        let x = (a >> shift) & 0xff;
        let y = (b >> shift) & 0xff;
        ((x * (100 - percent) + y * percent) / 100) & 0xff
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// Rough perceived brightness of a 0xRRGGBB colour, 0..=255.
fn luminance(color: u32) -> u32 {
    let r = (color >> 16) & 0xff;
    let g = (color >> 8) & 0xff;
    let b = color & 0xff;
    (r * 299 + g * 587 + b * 114) / 1000
}

/// Light/dark comes from Windows (`theme.dark`); `def` is the resolved theme
/// (built-in or a user file from `themes\`). A theme may pin its own accent;
/// otherwise the Windows accent colour is used (adjusted to stay readable).
fn palette(theme: platform::Theme, def: &ThemeDef) -> Palette {
    let dark = theme.dark;
    let v = def.variant(dark);
    let (bg, alpha, panel, border, text, muted, base_selected) =
        (v.bg, v.alpha, v.panel, v.border, v.text, v.muted, v.selected_base);
    let base_accent = def.accent.unwrap_or(theme.accent);
    let lum = luminance(base_accent);
    let accent = if dark && lum < 70 {
        mix(base_accent, 0xffffff, 35)
    } else if !dark && lum > 200 {
        mix(base_accent, 0x000000, 25)
    } else {
        base_accent
    };
    let accent_text = if dark {
        mix(accent, 0xffffff, if lum < 110 { 45 } else { 25 })
    } else {
        mix(accent, 0x000000, if lum > 150 { 45 } else { 15 })
    };
    let on_accent = if luminance(accent) > 150 { 0x000000 } else { 0xffffff };
    let selected = mix(base_selected, accent, if dark { 18 } else { 12 });
    let window_edge = if def.rounded { border } else { mix(border, accent, 55) };
    Palette {
        bg,
        alpha,
        panel,
        border,
        text,
        muted,
        selected,
        accent,
        accent_text,
        on_accent,
        window_edge,
        r_row: def.r_row,
        r_tile: def.r_tile,
        r_box: def.r_box,
        rounded: def.rounded,
    }
}

/// The blinking text caret: a 2 px bar that keeps its space while hidden so
/// the layout does not jump.
fn caret(p: &Palette, on: bool, height: f32) -> gpui::Div {
    div()
        .flex_none()
        .w(px(2.))
        .h(px(height))
        .bg(if on { rgb(p.text) } else { rgba(0x00000000) })
}

/// Width of one character in em, deliberately a little generous so text that
/// is judged to fit really fits.
fn glyph_em(c: char) -> f32 {
    match c {
        ' ' | 'i' | 'l' | 'j' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' | 'і' | 'ї' => 0.3,
        'f' | 't' | 'r' | 'I' | '(' | ')' | '[' | ']' | '-' | '/' | '\\' | '"' => 0.42,
        'm' | 'w' | 'M' | 'W' | '@' | '%' | 'ш' | 'щ' | 'ж' | 'ю' | 'Ш' | 'Щ' | 'Ж' | 'Ю' => 0.95,
        c if (c as u32) >= 0x2E80 => 1.05,
        c if c.is_uppercase() => 0.72,
        _ => 0.6,
    }
}

fn text_px(text: &str, size: f32) -> f32 {
    text.chars().map(glyph_em).sum::<f32>() * size
}

/// Byte index of the char at `char_index` (clamped to the end of `text`).
fn byte_at_char(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

/// Insert `text` at `cursor` (a char index) and advance the cursor past it.
fn insert_at_cursor(text: &mut String, cursor: &mut usize, insert: &str) {
    let at = *cursor;
    let byte = byte_at_char(text, at);
    text.insert_str(byte, insert);
    *cursor = at + insert.chars().count();
}

/// Delete the char before `cursor`; returns true when something changed.
fn backspace_at_cursor(text: &mut String, cursor: &mut usize) -> bool {
    if *cursor == 0 {
        return false;
    }
    let byte = byte_at_char(text, *cursor - 1);
    text.remove(byte);
    *cursor -= 1;
    true
}

/// Delete the char at `cursor` (the Delete key); true when something changed.
fn delete_at_cursor(text: &mut String, cursor: &mut usize) -> bool {
    let byte = byte_at_char(text, *cursor);
    if byte >= text.len() {
        return false;
    }
    text.remove(byte);
    true
}

/// Move a char cursor one word left/right (Ctrl+arrows): skip spaces, then
/// the word characters. Word = not whitespace.
fn word_jump(text: &str, cursor: usize, right: bool) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut i = cursor.min(chars.len());
    if right {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        while i < chars.len() && !chars[i].is_whitespace() {
            i += 1;
        }
    } else {
        while i > 0 && chars[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
    }
    i
}

/// Handle the caret-movement keys (Left/Right, Ctrl+Left/Right, Home, End)
/// for a text box. Returns true when the key was one of them (consumed).
fn handle_cursor_key(text: &str, cursor: &mut usize, key: &str, control: bool) -> bool {
    let len = text.chars().count();
    *cursor = (*cursor).min(len);
    match key {
        "left" => {
            *cursor = if control {
                word_jump(text, *cursor, false)
            } else {
                cursor.saturating_sub(1)
            };
            true
        }
        "right" => {
            *cursor = if control {
                word_jump(text, *cursor, true)
            } else {
                (*cursor + 1).min(len)
            };
            true
        }
        "home" => {
            *cursor = 0;
            true
        }
        "end" => {
            *cursor = len;
            true
        }
        _ => false,
    }
}

/// Split `text` at the caret into (before, after) strings that fit `max_px`,
/// keeping the caret visible. Ellipses mark a cut-off left/right end. When
/// everything fits this is just the split at `cursor`.
fn fit_cursor(text: &str, cursor: usize, size: f32, max_px: f32) -> (String, String) {
    let chars: Vec<char> = text.chars().collect();
    let cursor = cursor.min(chars.len());
    if text_px(text, size) <= max_px {
        return (
            chars[..cursor].iter().collect(),
            chars[cursor..].iter().collect(),
        );
    }
    // Reserve room for a possible ellipsis at each end.
    let avail = (max_px - 2.0 * glyph_em('…') * size).max(glyph_em('…') * size);
    let width = |c: char| glyph_em(c) * size;
    let mut start = cursor;
    let mut end = cursor;
    let mut used = 0.0f32;
    // Grow the window around the caret, alternating sides.
    loop {
        let mut grew = false;
        if start > 0 {
            let w = width(chars[start - 1]);
            if used + w <= avail {
                start -= 1;
                used += w;
                grew = true;
            }
        }
        if end < chars.len() {
            let w = width(chars[end]);
            if used + w <= avail {
                end += 1;
                used += w;
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    let mut before = String::new();
    if start > 0 {
        before.push('…');
    }
    before.extend(&chars[start..cursor]);
    let mut after: String = chars[cursor..end].iter().collect();
    if end < chars.len() {
        after.push('…');
    }
    (before, after)
}

/// Selection indicator at the left edge of a row: a full-height bar in the
/// Windows 10 style, a short rounded pill in the Windows 11 style.
fn selection_bar(p: &Palette, selected: bool) -> gpui::Div {
    let bar = div()
        .flex_none()
        .w(px(3.))
        .bg(if selected { rgb(p.accent) } else { rgba(0x00000000) });
    if p.rounded {
        bar.h(px(16.)).rounded(px(2.))
    } else {
        bar.h(px(42.))
    }
}

pub struct WindRun {
    focus: FocusHandle,
    mode: Mode,
    query: String,
    /// Caret position in `query` as a char index (Left/Right move it).
    query_cursor: usize,
    /// Caret position in the Settings edit buffer, as a char index.
    edit_cursor: usize,
    entries: Vec<AppEntry>,
    installed: Vec<usize>,
    rows: Vec<Row>,
    selected: usize,
    theme: platform::Theme,
    /// Built-in plus user-loaded (`themes\`) theme definitions.
    themes: Vec<ThemeDef>,
    config: config::Config,
    tx: Sender<UiEvent>,
    status: Option<String>,
    busy: bool,
    menu_sel: usize,
    install: Vec<CatalogApp>,
    install_view: Vec<usize>,
    install_sel: usize,
    packages: Vec<platform::WingetPackage>,
    uninstall_view: Vec<usize>,
    uninstall_sel: usize,
    settings_sel: usize,
    edit: Option<(SettingsField, String)>,
    power_sel: usize,
    confirm_power: Option<&'static str>,
    power_timer_restart: bool,
    timer: [u32; 3],
    timer_field: usize,
    active_timer: Option<ActiveTimer>,
    timer_last: u64,
    pending_show: bool,
    chats: Vec<Chat>,
    chats_sel: usize,
    current_chat: Option<u64>,
    chat_from_list: bool,
    ai_busy: bool,
    ai_error: Option<String>,
    chat_scroll: ScrollHandle,
    /// Indices into `chats` that match the Chats search, best first.
    chats_view: Vec<usize>,
    hotkey_sel: usize,
    /// Hotkeys screen: the action whose new shortcut is being captured.
    hotkey_capture: Option<usize>,
    /// Actions whose shortcut could not be registered (another program owns it).
    hotkey_failed: Vec<usize>,
    caret_on: bool,
    blink_epoch: u64,
    /// Launch icons by target; `None` = Windows has no icon (letter fallback).
    icons: HashMap<String, Option<Arc<Image>>>,
    icon_pending: HashSet<String>,
    icon_tx: Sender<AppEntry>,
    /// Autostart boot: the registry installed-apps scan, icon warmup and a
    /// needed index rebuild are deferred until the window is first shown,
    /// so an autostarted hidden process does almost no work.
    deferred_installed: bool,
    deferred_icons: bool,
    deferred_index: bool,
}

impl WindRun {
    pub fn new(
        focus: FocusHandle,
        entries: Vec<AppEntry>,
        config: config::Config,
        theme: platform::Theme,
        tx: Sender<UiEvent>,
        autostart: bool,
        index_deferred: bool,
    ) -> Self {
        // On an autostart boot the installed-apps registry scan is deferred
        // to the first show; a manual launch still resolves it now.
        let installed = if autostart {
            Vec::new()
        } else {
            resolve_installed(&entries, &platform::recently_installed_names())
        };
        // A missing/invalid index cache means a rebuild (which spawns
        // PowerShell). Run it right away on a manual launch, but on an
        // autostart boot defer it to the first show as well.
        if index_deferred && !autostart {
            let rebuild_tx = tx.clone();
            std::thread::spawn(move || {
                let entries = crate::index::rebuild();
                let _ = rebuild_tx.send(UiEvent::Index(entries));
            });
        }
        // Icons are fetched on one worker thread so the UI never waits on the shell.
        let (icon_tx, icon_rx) = std::sync::mpsc::channel::<AppEntry>();
        let icon_events = tx.clone();
        std::thread::spawn(move || {
            platform::icon_thread_init();
            for entry in icon_rx {
                let png = platform::icon_png(&entry, 32);
                let _ = icon_events.send(UiEvent::Icon(entry.target.clone(), png));
            }
        });
        let mut app = Self {
            focus,
            mode: Mode::Launch,
            query: String::new(),
            query_cursor: 0,
            edit_cursor: 0,
            entries,
            installed,
            rows: Vec::new(),
            selected: 0,
            theme,
            themes: themes::load_all(),
            config,
            tx,
            status: None,
            busy: false,
            menu_sel: 0,
            install: Vec::new(),
            install_view: Vec::new(),
            install_sel: 0,
            packages: Vec::new(),
            uninstall_view: Vec::new(),
            uninstall_sel: 0,
            settings_sel: 0,
            edit: None,
            power_sel: 0,
            confirm_power: None,
            power_timer_restart: false,
            timer: [0, 30, 0],
            timer_field: 0,
            active_timer: None,
            timer_last: 0,
            pending_show: false,
            chats: chats::load(),
            chats_sel: 0,
            current_chat: None,
            chat_from_list: false,
            ai_busy: false,
            ai_error: None,
            chat_scroll: ScrollHandle::new(),
            chats_view: Vec::new(),
            hotkey_sel: 0,
            hotkey_capture: None,
            hotkey_failed: Vec::new(),
            caret_on: true,
            blink_epoch: chats::now_millis(),
            icons: HashMap::new(),
            icon_pending: HashSet::new(),
            icon_tx,
            deferred_installed: autostart,
            deferred_icons: autostart,
            deferred_index: index_deferred && autostart,
        };
        app.install = app.config.apps.clone();
        app.recompute_install();
        app.recompute_chats();
        app.recompute();
        app
    }

    fn tr(&self, key: Key) -> &'static str {
        i18n::t(self.config.language, key)
    }

    /// The theme in use: the user's choice, else Windows 11 on Windows 11
    /// and Windows 10 on anything older.
    fn theme_id(&self) -> String {
        self.config.theme_style.clone().unwrap_or_else(|| {
            if self.theme.windows11 {
                "windows11".to_string()
            } else {
                "windows10".to_string()
            }
        })
    }

    fn theme_def(&self) -> &ThemeDef {
        themes::find(&self.themes, &self.theme_id())
    }

    /// True while a text box with a caret is on screen.
    fn has_text_input(&self) -> bool {
        self.edit.is_some()
            || matches!(
                self.mode,
                Mode::Launch | Mode::Install | Mode::Uninstall | Mode::Chats | Mode::Ai
            )
    }

    /// Caret character for inline editing in Settings values.
    fn caret_char(&self) -> &'static str {
        if self.caret_on { "|" } else { " " }
    }

    /// Follow Windows live: dark/light and accent can change while WindRun runs.
    /// Blur is decided once when the window is created, so it is not refreshed.
    /// The theme list is also reloaded here (called on every hotkey show), so
    /// a theme file dropped into `themes\` while WindRun is running appears
    /// without a restart.
    fn refresh_theme(&mut self) {
        let fresh = platform::Theme::read();
        self.theme.dark = fresh.dark;
        self.theme.accent = fresh.accent;
        self.themes = themes::load_all();
    }

    fn timer_in(&self, restart: bool, remaining: u64) -> String {
        let key = if restart { Key::TimerRestartIn } else { Key::TimerShutdownIn };
        i18n::fmt1(self.tr(key), &format_hms(remaining))
    }

    pub fn start_events(&self, cx: &mut Context<Self>, rx: Receiver<UiEvent>) {
        cx.spawn(async move |this, cx| {
            let mut wait = Duration::from_millis(15);
            let mut hidden_polls = 0u32;
            loop {
                cx.background_executor().timer(wait).await;
                // Cheap pre-checks first (atomics, channel drain): the UI
                // closure below only runs when something actually changed,
                // the window is visible (caret blink / countdown need it),
                // or a deferred startup task has to be kicked off. While
                // hidden and idle the interval relaxes to 50 ms, so a
                // hidden autostarted process no longer wakes the UI thread
                // 66 times a second; a hotkey press is still picked up
                // within one relaxed interval.
                let visible = platform::is_window_visible();
                let pending = platform::take_pending_mode();
                let show = platform::take_pending_show();
                let action = platform::take_pending_action();
                let events: Vec<UiEvent> = rx.try_iter().collect();
                let quit = platform::take_quit_request();
                hidden_polls = hidden_polls.wrapping_add(1);
                let failures = if visible || hidden_polls % 10 == 0 {
                    platform::take_hotkey_failures()
                } else {
                    None
                };
                let first_show = pending.is_some() || show;
                let has_work =
                    first_show || quit || action.is_some() || failures.is_some() || !events.is_empty();
                if !visible && !has_work {
                    wait = Duration::from_millis(50);
                    continue;
                }
                wait = Duration::from_millis(15);
                let updated = this.update(cx, move |this, cx| {
                    let mut dirty = false;
                    if let Some(mode) = pending {
                        this.refresh_theme();
                        this.switch_mode(mode, cx);
                        dirty = true;
                    }
                    if let Some(action) = action {
                        this.run_action(action);
                        dirty = true;
                    }
                    if first_show {
                        // Autostart boot: do the deferred startup work now
                        // that the window is actually being shown.
                        if this.deferred_installed {
                            this.deferred_installed = false;
                            let entries = this.entries.clone();
                            let tx = this.tx.clone();
                            std::thread::spawn(move || {
                                let installed = resolve_installed(
                                    &entries,
                                    &platform::recently_installed_names(),
                                );
                                let _ = tx.send(UiEvent::Installed(installed));
                            });
                        }
                        if this.deferred_index {
                            this.deferred_index = false;
                            let tx = this.tx.clone();
                            std::thread::spawn(move || {
                                let entries = crate::index::rebuild();
                                let _ = tx.send(UiEvent::Index(entries));
                            });
                        }
                        if this.deferred_icons {
                            this.deferred_icons = false;
                            this.request_icons();
                        }
                    }
                    if show {
                        // The window is still hidden; the render pass will
                        // schedule it to appear once the new content has been
                        // laid out and drawn.
                        this.pending_show = true;
                        let mode = this.mode;
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(250));
                            platform::show_if_hidden(mode);
                        });
                        dirty = true;
                    }
                    for event in events {
                        this.handle_event(event, cx);
                        dirty = true;
                    }
                    if quit {
                        cx.quit();
                    }
                    if this.hotkey_capture.is_some() && !visible {
                        // The window lost focus while capturing: put the
                        // shortcuts back so they keep working.
                        this.hotkey_capture = None;
                        platform::set_hotkeys(&this.config.hotkeys, false);
                        dirty = true;
                    }
                    if let Some(failed) = failures {
                        this.hotkey_failed = failed;
                        dirty = true;
                    }
                    let caret_on = (chats::now_millis().saturating_sub(this.blink_epoch) / 530) % 2 == 0;
                    if caret_on != this.caret_on {
                        this.caret_on = caret_on;
                        if this.has_text_input() && visible {
                            dirty = true;
                        }
                    }
                    if this.tick_timer() {
                        dirty = true;
                    }
                    if dirty {
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn switch_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        let was_visible = platform::is_window_visible();
        // Refresh the theme list when opening Settings so a just-added
        // theme file is in the cycle without reopening the window.
        if mode == Mode::Settings {
            self.themes = themes::load_all();
        }
        self.mode = mode;
        platform::set_current_mode(mode);
        if self.hotkey_capture.take().is_some() {
            platform::set_hotkeys(&self.config.hotkeys, false);
        }
        self.caret_on = true;
        self.blink_epoch = chats::now_millis();
        self.query.clear();
        self.query_cursor = 0;
        self.selected = 0;
        self.rows.clear();
        self.status = None;
        self.edit = None;
        self.confirm_power = None;
        match mode {
            Mode::Launch => {
                self.recompute();
            }
            Mode::Essentials => {
                self.menu_sel = 0;
            }
            Mode::Install => {
                self.install = self.config.apps.clone();
                self.recompute_install();
            }
            Mode::Uninstall => {
                self.recompute_uninstall();
                if self.packages.is_empty() {
                    self.load_packages();
                }
            }
            Mode::Settings => {
                self.settings_sel = 0;
            }
            Mode::Power => {
                self.power_sel = 0;
            }
            Mode::PowerTimer => {
                self.timer_field = 0;
            }
            Mode::Ai => {
                self.chat_scroll.scroll_to_bottom();
            }
            Mode::Chats => {
                self.recompute_chats();
            }
            Mode::Hotkeys => {
                self.hotkey_sel = 0;
            }
        }
        if was_visible {
            // In-window navigation uses the same rule as opening the launcher:
            // hide the window, apply the new size, let the content lay out, and
            // only then show it again.
            platform::hide_window();
            self.pending_show = false;
            let next = self.mode;
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(15));
                platform::apply_mode_size(next);
                std::thread::sleep(Duration::from_millis(45));
                platform::show_centered(next);
            });
        } else {
            self.schedule_resize(cx);
        }
        cx.notify();
    }

    /// Resizing the HWND synchronously from inside a key handler makes GPUI miss
    /// the resulting `WM_SIZE` (the window update is already in progress), which
    /// left the old layout on screen. Do it from a worker thread instead so the
    /// message loop handles the resize while idle.
    fn schedule_resize(&self, _cx: &mut Context<Self>) {
        let mode = self.mode;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(15));
            platform::apply_mode_size(mode);
        });
    }

    fn handle_event(&mut self, event: UiEvent, cx: &mut Context<Self>) {
        match event {
            UiEvent::Index(entries) => {
                self.entries = entries;
                self.recompute();
                self.busy = false;
                self.status = Some(i18n::fmt1(
                    self.tr(Key::StIndexed),
                    &self.entries.len().to_string(),
                ));
            }
            UiEvent::Installed(installed) => {
                self.installed = installed;
                if self.mode == Mode::Launch && self.query.trim().is_empty() {
                    self.recompute();
                }
            }
            UiEvent::Icon(target, png) => {
                self.icon_pending.remove(&target);
                let image = png.map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes)));
                self.icons.insert(target, image);
            }
            UiEvent::WingetList(packages) => {
                self.packages = packages;
                self.busy = false;
                self.recompute_uninstall();
                self.status = None;
            }
            UiEvent::AiDone(id, result) => {
                self.ai_busy = false;
                match result {
                    Ok(answer) => {
                        if let Some(chat) = self.chats.iter_mut().find(|chat| chat.id == id) {
                            chat.messages.push(ChatMessage { role: Role::Assistant, text: answer });
                            chat.updated = chats::now_millis();
                        }
                        self.chats.sort_by(|a, b| b.updated.cmp(&a.updated));
                        chats::save(&self.chats);
                        self.chat_scroll.scroll_to_bottom();
                    }
                    Err(error) => {
                        // Take the unanswered question back out of the chat and
                        // put it into the input box so Enter retries it.
                        let mut restored = None;
                        let mut empty = false;
                        if let Some(chat) = self.chats.iter_mut().find(|chat| chat.id == id) {
                            if chat.messages.last().map(|m| m.role == Role::User).unwrap_or(false) {
                                restored = chat.messages.pop().map(|m| m.text);
                            }
                            empty = chat.messages.is_empty();
                        }
                        if empty {
                            self.chats.retain(|chat| chat.id != id);
                            if self.current_chat == Some(id) {
                                self.current_chat = None;
                            }
                        }
                        self.ai_error = Some(error);
                        if self.mode == Mode::Ai {
                            if let Some(text) = restored {
                                self.query_cursor = text.chars().count();
                                self.query = text;
                            }
                        }
                    }
                }
            }
        }
        if self.mode == Mode::Chats {
            self.recompute_chats();
        }
        cx.notify();
    }

    fn recompute(&mut self) {
        let query = self.query.trim().to_string();
        if query.is_empty() {
            let mut rows = self.recent_rows();
            if rows.is_empty() {
                rows = self.installed.iter().copied().take(8).collect();
            }
            if rows.is_empty() {
                // No usage history and no install-date data: fall back to the
                // start of the normal app list so the screen is never empty.
                rows = matcher::search(&self.entries, "", 8);
            }
            self.rows = rows.into_iter().map(Row::App).collect();
            self.selected = 0;
            self.request_icons();
            return;
        }
        let mut rows = Vec::new();
        if let Some(value) = math::eval(&query) {
            rows.push(Row::Math(math::format(value)));
        } else if let Some(folder) = folder_row(&query) {
            rows.push(Row::Folder(folder));
        } else if let Some(split) = self.find_split(&query) {
            rows.push(split);
        }
        for index in matcher::search(&self.entries, &query, 8) {
            rows.push(Row::App(index));
        }
        self.rows = rows;
        self.selected = 0;
        self.request_icons();
    }

    /// Ask the icon worker for every visible Launch row that has no icon yet.
    fn request_icons(&mut self) {
        if self.deferred_icons {
            return;
        }
        let mut wanted: Vec<usize> = Vec::new();
        for row in &self.rows {
            match row {
                Row::App(index) => wanted.push(*index),
                Row::Split { a, b, .. } => {
                    wanted.push(*a);
                    wanted.push(*b);
                }
                Row::Math(_) | Row::Folder(_) => {}
            }
        }
        for index in wanted {
            let Some(entry) = self.entries.get(index) else { continue };
            if self.icons.contains_key(&entry.target) || !self.icon_pending.insert(entry.target.clone()) {
                continue;
            }
            let _ = self.icon_tx.send(entry.clone());
        }
    }

    /// Rebuild the filtered Install list (indices into `self.install`) from the
    /// current query. An empty query keeps the config.json order.
    fn recompute_install(&mut self) {
        let items: Vec<(&str, &str)> = self
            .install
            .iter()
            .map(|app| {
                (
                    app.name.as_str(),
                    app.winget.as_deref().or(app.url.as_deref()).unwrap_or(""),
                )
            })
            .collect();
        let view = rank_items(&self.query, &items);
        self.install_view = view;
        self.install_sel = 0;
    }

    /// Rebuild the filtered Uninstall list (indices into `self.packages`) from
    /// the current query. Only already loaded winget packages are searched.
    fn recompute_uninstall(&mut self) {
        let items: Vec<(&str, &str)> = self
            .packages
            .iter()
            .map(|package| (package.name.as_str(), package.id.as_str()))
            .collect();
        let view = rank_items(&self.query, &items);
        self.uninstall_view = view;
        self.uninstall_sel = 0;
    }

    /// Rebuild the filtered AI chats list (indices into `self.chats`). The
    /// query matches chat titles first, then anything said in the chat.
    fn recompute_chats(&mut self) {
        let texts: Vec<String> = self
            .chats
            .iter()
            .map(|chat| {
                chat.messages
                    .iter()
                    .map(|message| message.text.as_str())
                    .collect::<Vec<&str>>()
                    .join("\n")
            })
            .collect();
        let items: Vec<(&str, &str)> = self
            .chats
            .iter()
            .zip(texts.iter())
            .map(|(chat, text)| (chat.title.as_str(), text.as_str()))
            .collect();
        let view = rank_items(&self.query, &items);
        self.chats_view = view;
        self.chats_sel = 0;
    }

    /// Shared text editing for the search line: caret movement (Left/Right,
    /// Ctrl+arrows, Home, End), Backspace/Delete at the caret, Ctrl+V and
    /// typed characters. Returns true only when the text changed (pure caret
    /// moves notify but do not recompute the caller's result list).
    fn edit_query(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        self.query_cursor = self.query_cursor.min(self.query.chars().count());
        if handle_cursor_key(&self.query, &mut self.query_cursor, key, modifiers.control) {
            self.caret_on = true;
            cx.notify();
            return false;
        }
        if key == "backspace" {
            return backspace_at_cursor(&mut self.query, &mut self.query_cursor);
        }
        if key == "delete" {
            return delete_at_cursor(&mut self.query, &mut self.query_cursor);
        }
        if modifiers.control && key == "v" {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
                if !cleaned.trim().is_empty() {
                    insert_at_cursor(&mut self.query, &mut self.query_cursor, cleaned.trim());
                    return true;
                }
            }
            return false;
        }
        if let Some(text) = &event.keystroke.key_char {
            if !modifiers.control
                && !modifiers.alt
                && !modifiers.platform
                && !text.chars().any(|c| c.is_control())
            {
                insert_at_cursor(&mut self.query, &mut self.query_cursor, text);
                return true;
            }
        }
        false
    }

    /// Resolve the persisted recent targets against the current index, newest
    /// first. Missing entries (uninstalled apps) are skipped.
    fn recent_rows(&self) -> Vec<usize> {
        let mut rows = Vec::new();
        for target in &self.config.recent {
            if rows.len() >= 8 {
                break;
            }
            if let Some(index) = self
                .entries
                .iter()
                .position(|entry| !entry.folder && entry.target.eq_ignore_ascii_case(target))
            {
                if !rows.contains(&index) {
                    rows.push(index);
                }
            }
        }
        rows
    }

    fn record_recent(&mut self, target: &str) {
        self.config.recent.retain(|value| !value.eq_ignore_ascii_case(target));
        self.config.recent.insert(0, target.to_string());
        self.config.recent.truncate(12);
        self.config.save();
    }

    fn find_split(&self, query: &str) -> Option<Row> {
        let mut parts = query.split('+');
        let left = parts.next()?.trim();
        let right = parts.next()?.trim();
        if parts.next().is_some() || left.is_empty() || right.is_empty() {
            return None;
        }
        if !left.chars().any(|c| c.is_alphabetic()) || !right.chars().any(|c| c.is_alphabetic()) {
            return None;
        }
        let (a, a_score) = matcher::best_match(&self.entries, left)?;
        let (b, b_score) = matcher::best_match(&self.entries, right)?;
        if a != b && a_score >= 500 && b_score >= 500 {
            Some(Row::Split {
                a,
                b,
                label: format!("{} + {}", self.entries[a].name, self.entries[b].name),
            })
        } else {
            None
        }
    }

    fn move_selection(&mut self, delta: isize, count: usize) {
        if count == 0 {
            return;
        }
        let count = count as isize;
        let next = (self.selected as isize + delta).rem_euclid(count);
        self.selected = next as usize;
    }

    fn activate(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(index).cloned() else { return };
        match row {
            Row::App(index) => {
                // ShellExecute can pump window messages, which may re-enter
                // GPUI while it still holds its mutable borrow (the key event
                // is being dispatched). Run it on a worker thread instead.
                if let Some(entry) = self.entries.get(index).cloned() {
                    if !entry.folder {
                        self.record_recent(&entry.target);
                    }
                    std::thread::spawn(move || platform::launch(&entry));
                }
                platform::hide_window();
            }
            Row::Math(value) => {
                cx.write_to_clipboard(ClipboardItem::new_string(value));
                platform::hide_window();
            }
            Row::Folder(path) => {
                let path = std::path::PathBuf::from(path);
                std::thread::spawn(move || platform::open_folder(&path));
                platform::hide_window();
            }
            Row::Split { a, b, .. } => {
                if let (Some(first), Some(second)) =
                    (self.entries.get(a).cloned(), self.entries.get(b).cloned())
                {
                    if !first.folder {
                        self.record_recent(&first.target);
                    }
                    if !second.folder {
                        self.record_recent(&second.target);
                    }
                    std::thread::spawn(move || platform::launch_pair(&first, &second));
                }
                platform::hide_window();
            }
        }
    }

    /// Key and model for a provider, or the status text explaining why the
    /// provider cannot be used.
    fn credentials(&self, provider: Provider) -> Result<(String, String), Key> {
        let key = self.config.api_key(provider).trim().to_string();
        if key.is_empty() {
            Err(Key::StNeedKey)
        } else {
            Ok((key, self.config.model(provider).to_string()))
        }
    }

    fn current_chat_index(&self) -> Option<usize> {
        let id = self.current_chat?;
        self.chats.iter().position(|chat| chat.id == id)
    }

    /// RightShift+Enter in Launch: start a new chat with the typed question.
    fn ask_ai(&mut self, cx: &mut Context<Self>) {
        let question = self.query.trim().to_string();
        if question.is_empty() {
            return;
        }
        if self.ai_busy {
            self.status = Some(self.tr(Key::StThinking).to_string());
            cx.notify();
            return;
        }
        if let Err(reason) = self.credentials(self.config.provider) {
            if reason == Key::StNeedKey {
                self.switch_mode(Mode::Settings, cx);
            }
            self.status = Some(self.tr(reason).to_string());
            cx.notify();
            return;
        }
        self.current_chat = None;
        self.chat_from_list = false;
        self.mode = Mode::Ai;
        platform::set_current_mode(Mode::Ai);
        self.schedule_resize(cx);
        self.send_message(question, cx);
    }

    /// Send `text` in the current chat, or start a new chat when there is none.
    /// The whole conversation goes to the provider so it keeps the context.
    fn send_message(&mut self, text: String, cx: &mut Context<Self>) {
        if self.ai_busy {
            return;
        }
        let existing = self.current_chat_index();
        let provider = existing
            .map(|index| self.chats[index].provider)
            .unwrap_or(self.config.provider);
        let (key, model) = match self.credentials(provider) {
            Ok(pair) => pair,
            Err(reason) => {
                self.status = Some(self.tr(reason).to_string());
                cx.notify();
                return;
            }
        };
        let index = match existing {
            Some(index) => {
                self.chats[index]
                    .messages
                    .push(ChatMessage { role: Role::User, text: text.clone() });
                index
            }
            None => {
                self.chats.insert(0, Chat::new(provider, &text));
                0
            }
        };
        let id = self.chats[index].id;
        let messages = self.chats[index].messages.clone();
        self.current_chat = Some(id);
        self.ai_busy = true;
        self.ai_error = None;
        self.status = None;
        self.query.clear();
        self.query_cursor = 0;
        self.chat_scroll.scroll_to_bottom();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = ai::ask(provider, &key, &model, &messages);
            let _ = tx.send(UiEvent::AiDone(id, result));
        });
        cx.notify();
    }

    fn open_chat(&mut self, cx: &mut Context<Self>) {
        let Some(&index) = self.chats_view.get(self.chats_sel) else { return };
        let Some(chat) = self.chats.get(index) else { return };
        self.current_chat = Some(chat.id);
        self.chat_from_list = true;
        self.ai_error = None;
        self.switch_mode(Mode::Ai, cx);
    }

    fn delete_selected_chat(&mut self) {
        let Some(&index) = self.chats_view.get(self.chats_sel) else { return };
        if index >= self.chats.len() {
            return;
        }
        let removed = self.chats.remove(index);
        if self.current_chat == Some(removed.id) {
            self.current_chat = None;
        }
        chats::save(&self.chats);
        let keep = self.chats_sel;
        self.recompute_chats();
        self.chats_sel = keep.min(self.chats_view.len().saturating_sub(1));
        self.status = Some(self.tr(Key::StChatDeleted).to_string());
    }

    fn copy_text(&mut self, text: String, done: Key, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status = Some(self.tr(done).to_string());
        cx.notify();
    }

    /// Copy button on a single message.
    fn copy_message(&mut self, message: usize, cx: &mut Context<Self>) {
        let text = self
            .current_chat_index()
            .and_then(|index| self.chats[index].messages.get(message))
            .map(|m| m.text.clone());
        if let Some(text) = text {
            self.copy_text(text, Key::StCopied, cx);
        }
    }

    fn copy_last_answer(&mut self, cx: &mut Context<Self>) {
        let text = self
            .current_chat_index()
            .and_then(|index| self.chats[index].messages.iter().rev().find(|m| m.role == Role::Assistant))
            .map(|m| m.text.clone());
        if let Some(text) = text {
            self.copy_text(text, Key::StCopied, cx);
        }
    }

    fn copy_chat(&mut self, cx: &mut Context<Self>) {
        let text = self
            .current_chat_index()
            .map(|index| self.chats[index].as_text(self.tr(Key::AiYou)));
        if let Some(text) = text {
            self.copy_text(text, Key::StChatCopied, cx);
        }
    }

    fn load_packages(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = Some(self.tr(Key::StLoadingPackages).to_string());
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let packages = platform::winget_list();
            let _ = tx.send(UiEvent::WingetList(packages));
        });
    }

    fn install_selected(&mut self) {
        let Some(&index) = self.install_view.get(self.install_sel) else { return };
        let Some(app) = self.install.get(index).cloned() else { return };
        if let Some(id) = app.winget {
            if !platform::valid_winget_id(&id) {
                self.status = Some(self.tr(Key::StInvalidWinget).to_string());
                return;
            }
            self.status = Some(i18n::fmt1(self.tr(Key::StInstalling), &app.name));
            if platform::winget_install_window(&app.name, &id) {
                platform::hide_window();
            } else {
                self.status = Some(self.tr(Key::StInvalidWinget).to_string());
            }
        } else if let Some(url) = app.url {
            std::thread::spawn(move || platform::open_url(&url));
            platform::hide_window();
        }
    }

    fn uninstall_selected(&mut self) {
        let Some(&index) = self.uninstall_view.get(self.uninstall_sel) else { return };
        let Some(package) = self.packages.get(index).cloned() else { return };
        if !platform::valid_winget_id(&package.id) {
            self.status = Some(self.tr(Key::StInvalidWinget).to_string());
            return;
        }
        self.status = Some(i18n::fmt1(self.tr(Key::StUninstalling), &package.name));
        if platform::winget_uninstall_window(&package.name, &package.id) {
            platform::hide_window();
        } else {
            self.status = Some(self.tr(Key::StInvalidWinget).to_string());
        }
    }

    /// Rebuild the app index on a worker thread (Settings used to own this;
    /// now the reindex shortcut does).
    fn start_reindex(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = Some(self.tr(Key::StReindexing).to_string());
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let entries = crate::index::rebuild();
            let _ = tx.send(UiEvent::Index(entries));
        });
    }

    /// Action shortcuts that open no screen (indices 6..9 in `config`):
    /// reindex, open the config folder, open the data folder. The folder
    /// opens run on worker threads because they pump window messages.
    fn run_action(&mut self, action: usize) {
        match action {
            6 => self.start_reindex(),
            7 => {
                let dir = config::roaming_dir();
                std::thread::spawn(move || platform::open_folder(&dir));
            }
            _ => {
                let dir = config::local_dir();
                std::thread::spawn(move || platform::open_folder(&dir));
            }
        }
    }

    fn activate_setting(&mut self, cx: &mut Context<Self>) {
        match self.settings_sel {
            0 => {
                self.config.provider = self.config.provider.next();
                self.config.save();
                self.status = Some(self.tr(Key::StSaved).to_string());
            }
            1 => {
                let provider = self.config.provider;
                let text = self.config.api_key(provider).to_string();
                self.edit_cursor = text.chars().count();
                self.edit = Some((SettingsField::ApiKey, text));
            }
            2 => {
                let provider = self.config.provider;
                let text = self.config.model(provider).to_string();
                self.edit_cursor = text.chars().count();
                self.edit = Some((SettingsField::Model, text));
            }
            3 => {
                self.config.language = self.config.language.next();
                self.config.save();
                self.status = Some(self.tr(Key::StSaved).to_string());
            }
            4 => {
                let next = themes::next_id(&self.themes, &self.theme_id());
                self.config.theme_style = Some(next);
                self.config.save();
                self.status = Some(self.tr(Key::StSaved).to_string());
            }
            5 => self.switch_mode(Mode::Hotkeys, cx),
            _ => {
                self.config.register_autorun = !self.config.register_autorun;
                let register = self.config.register_autorun;
                // reg.exe waits are blocking; keep them off the UI thread.
                std::thread::spawn(move || {
                    if register {
                        platform::register_autorun();
                    } else {
                        platform::remove_autorun();
                    }
                });
                self.config.save();
            }
        }
    }

    /// Enter on a row of the Hotkeys screen: start capturing a new shortcut.
    /// (Returning to Settings is Esc only; there is no Back row.)
    fn activate_hotkey_row(&mut self, cx: &mut Context<Self>) {
        self.hotkey_capture = Some(self.hotkey_sel);
        self.status = None;
        // Pause the global shortcuts so the combination is delivered to this
        // window instead of triggering its current action.
        platform::set_hotkeys(&self.config.hotkeys, true);
    }

    /// Keystroke while a new shortcut is being captured.
    fn capture_hotkey(&mut self, event: &KeyDownEvent, action: usize) {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        let plain = !modifiers.control && !modifiers.alt && !modifiers.platform && !modifiers.shift;
        if key == "escape" && plain {
            self.hotkey_capture = None;
            platform::set_hotkeys(&self.config.hotkeys, false);
            return;
        }
        let Some(text) = platform::hotkey_from_keystroke(
            modifiers.control,
            modifiers.alt,
            modifiers.shift,
            modifiers.platform,
            key,
        ) else {
            self.status = Some(self.tr(Key::StHotkeyInvalid).to_string());
            return;
        };
        let taken = (0..config::HOTKEY_COUNT)
            .any(|other| other != action && self.config.hotkeys.get(other).eq_ignore_ascii_case(&text));
        if taken {
            self.status = Some(self.tr(Key::StHotkeyDup).to_string());
            return;
        }
        self.config.hotkeys.set(action, text);
        self.config.save();
        self.hotkey_capture = None;
        self.status = Some(self.tr(Key::StSaved).to_string());
        platform::set_hotkeys(&self.config.hotkeys, false);
    }

    fn activate_essentials(&mut self, cx: &mut Context<Self>) {
        match self.menu_sel {
            0 => self.switch_mode(Mode::Launch, cx),
            1 => self.switch_mode(Mode::Chats, cx),
            2 => self.switch_mode(Mode::Install, cx),
            3 => self.switch_mode(Mode::Uninstall, cx),
            4 => self.switch_mode(Mode::Settings, cx),
            _ => self.switch_mode(Mode::Power, cx),
        }
    }

    fn activate_power_selection(&mut self, cx: &mut Context<Self>) {
        match self.power_sel {
            5 => self.switch_mode(Mode::PowerTimer, cx),
            _ => {
                self.activate_power();
                cx.notify();
            }
        }
    }

    fn activate_power(&mut self) {
        let action: &'static str = match self.power_sel {
            0 => "lock",
            1 => "sleep",
            2 => "logoff",
            3 => "restart",
            4 => "shutdown",
            _ => return,
        };
        let needs_confirm = matches!(action, "logoff" | "restart" | "shutdown");
        if needs_confirm && self.confirm_power != Some(action) {
            self.confirm_power = Some(action);
            self.status = Some(self.tr(Key::StConfirm).to_string());
            return;
        }
        self.confirm_power = None;
        platform::power(action);
        platform::hide_window();
    }

    fn start_power_timer(&mut self) {
        let total = self.timer[0] as u64 * 3600 + self.timer[1] as u64 * 60 + self.timer[2] as u64;
        if total == 0 {
            self.status = Some(self.tr(Key::StSetTime).to_string());
            return;
        }
        // Keep the window open so the running countdown stays visible.
        let effective = total.max(10);
        platform::power_timer(self.power_timer_restart, total);
        self.active_timer = Some(ActiveTimer {
            restart: self.power_timer_restart,
            deadline: now_secs() + effective,
        });
        self.timer_last = effective;
        self.status = Some(self.timer_in(self.power_timer_restart, effective));
    }

    fn cancel_power_timer(&mut self) {
        platform::cancel_power_timer();
        self.active_timer = None;
        self.timer_last = 0;
        self.status = Some(self.tr(Key::StTimerCancelled).to_string());
    }

    /// Returns true when the visible countdown changed and a repaint is needed.
    fn tick_timer(&mut self) -> bool {
        let Some(timer) = self.active_timer else { return false };
        let remaining = timer.deadline.saturating_sub(now_secs());
        if remaining == 0 {
            self.active_timer = None;
            self.timer_last = 0;
            self.status = Some(self.tr(Key::StTimerFinished).to_string());
            return true;
        }
        if remaining != self.timer_last {
            self.timer_last = remaining;
            return true;
        }
        false
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers.clone();
        self.caret_on = true;
        self.blink_epoch = chats::now_millis();

        if let Some(action) = self.hotkey_capture {
            self.capture_hotkey(event, action);
            cx.notify();
            return;
        }

        if let Some((field, buffer)) = self.edit.clone() {
            if key == "escape" {
                self.edit = None;
                cx.notify();
                return;
            }
            if key == "enter" {
                let provider = self.config.provider;
                match field {
                    SettingsField::ApiKey => {
                        self.config.set_api_key(provider, buffer.trim().to_string())
                    }
                    SettingsField::Model => {
                        self.config.set_model(provider, buffer.trim().to_string())
                    }
                }
                self.config.save();
                self.edit = None;
                self.status = Some(self.tr(Key::StSaved).to_string());
                cx.notify();
                return;
            }
            self.edit_cursor = self.edit_cursor.min(buffer.chars().count());
            if handle_cursor_key(&buffer, &mut self.edit_cursor, key, modifiers.control) {
                cx.notify();
                return;
            }
            if modifiers.control && key == "v" {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
                    let mut next = buffer;
                    insert_at_cursor(&mut next, &mut self.edit_cursor, cleaned.trim());
                    self.edit = Some((field, next));
                    cx.notify();
                }
                return;
            }
            if key == "backspace" {
                let mut next = buffer;
                backspace_at_cursor(&mut next, &mut self.edit_cursor);
                self.edit = Some((field, next));
                cx.notify();
                return;
            }
            if key == "delete" {
                let mut next = buffer;
                delete_at_cursor(&mut next, &mut self.edit_cursor);
                self.edit = Some((field, next));
                cx.notify();
                return;
            }
            if let Some(text) = &event.keystroke.key_char {
                if !modifiers.control && !modifiers.alt && !modifiers.platform && !text.chars().any(|c| c.is_control()) {
                    let text = text.clone();
                    let mut next = buffer;
                    insert_at_cursor(&mut next, &mut self.edit_cursor, &text);
                    self.edit = Some((field, next));
                    cx.notify();
                }
            }
            return;
        }

        if key == "escape" && modifiers.alt && self.mode == Mode::Essentials {
            cx.quit();
            return;
        }

        if key == "escape" {
            match self.mode {
                Mode::Launch | Mode::Essentials => platform::hide_window(),
                Mode::Hotkeys => self.switch_mode(Mode::Settings, cx),
                Mode::Ai if self.chat_from_list => self.switch_mode(Mode::Chats, cx),
                Mode::Ai => self.switch_mode(Mode::Launch, cx),
                Mode::PowerTimer => self.switch_mode(Mode::Power, cx),
                _ => self.switch_mode(Mode::Essentials, cx),
            }
            return;
        }

        match self.mode {
            Mode::Launch => {
                if key == "tab" {
                    self.switch_mode(Mode::Essentials, cx);
                    return;
                }
                if key == "up" {
                    self.move_selection(-1, self.rows.len());
                    cx.notify();
                    return;
                }
                if key == "down" {
                    self.move_selection(1, self.rows.len());
                    cx.notify();
                    return;
                }
                if key == "enter" {
                    if modifiers.shift && platform::right_shift_down() {
                        let strong_app = matcher::best_match(&self.entries, &self.query)
                            .map(|(_, score)| score >= 850)
                            .unwrap_or(false);
                        if strong_app {
                            self.activate(self.selected, cx);
                        } else {
                            self.ask_ai(cx);
                        }
                    } else {
                        self.activate(self.selected, cx);
                    }
                    return;
                }
                self.query_cursor = self.query_cursor.min(self.query.chars().count());
                if handle_cursor_key(&self.query, &mut self.query_cursor, key, modifiers.control) {
                    cx.notify();
                    return;
                }
                if key == "backspace" {
                    if backspace_at_cursor(&mut self.query, &mut self.query_cursor) {
                        self.recompute();
                    }
                    cx.notify();
                    return;
                }
                if key == "delete" {
                    if delete_at_cursor(&mut self.query, &mut self.query_cursor) {
                        self.recompute();
                    }
                    cx.notify();
                    return;
                }
                if modifiers.control && key == "v" {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        insert_at_cursor(&mut self.query, &mut self.query_cursor, text.trim());
                        self.recompute();
                        cx.notify();
                    }
                    return;
                }
                if let Some(text) = &event.keystroke.key_char {
                    if !modifiers.control && !modifiers.alt && !modifiers.platform && !text.chars().any(|c| c.is_control()) {
                        let text = text.clone();
                        insert_at_cursor(&mut self.query, &mut self.query_cursor, &text);
                        self.recompute();
                        cx.notify();
                    }
                }
            }
            Mode::Essentials => {
                if key == "up" {
                    self.menu_sel = step(self.menu_sel, -1, 6);
                    cx.notify();
                } else if key == "down" {
                    self.menu_sel = step(self.menu_sel, 1, 6);
                    cx.notify();
                } else if let Some(index) = number_key(key) {
                    if index < 6 {
                        self.menu_sel = index;
                        self.activate_essentials(cx);
                    }
                } else if key == "enter" {
                    self.activate_essentials(cx);
                } else if key == "tab" {
                    self.switch_mode(Mode::Launch, cx);
                }
            }
            Mode::Install => {
                if key == "up" {
                    self.install_sel = step(self.install_sel, -1, self.install_view.len());
                    cx.notify();
                } else if key == "down" {
                    self.install_sel = step(self.install_sel, 1, self.install_view.len());
                    cx.notify();
                } else if key == "enter" {
                    self.install_selected();
                    cx.notify();
                } else if self.edit_query(event, cx) {
                    self.recompute_install();
                    cx.notify();
                }
            }
            Mode::Uninstall => {
                if key == "up" {
                    self.uninstall_sel = step(self.uninstall_sel, -1, self.uninstall_view.len());
                    cx.notify();
                } else if key == "down" {
                    self.uninstall_sel = step(self.uninstall_sel, 1, self.uninstall_view.len());
                    cx.notify();
                } else if key == "enter" {
                    self.uninstall_selected();
                    cx.notify();
                } else if self.edit_query(event, cx) {
                    self.recompute_uninstall();
                    cx.notify();
                }
            }
            Mode::Settings => {
                if let Some(text) = &event.keystroke.key_char {
                    let _ = text;
                }
                if key == "up" {
                    self.settings_sel = step(self.settings_sel, -1, 7);
                    cx.notify();
                } else if key == "down" {
                    self.settings_sel = step(self.settings_sel, 1, 7);
                    cx.notify();
                } else if let Some(index) = number_key(key) {
                    if index < 7 {
                        self.settings_sel = index;
                        self.activate_setting(cx);
                        cx.notify();
                    }
                } else if key == "enter" {
                    self.activate_setting(cx);
                    cx.notify();
                }
            }
            Mode::Power => {
                if key == "up" {
                    self.power_sel = step(self.power_sel, -1, 6);
                    self.confirm_power = None;
                    cx.notify();
                } else if key == "down" {
                    self.power_sel = step(self.power_sel, 1, 6);
                    self.confirm_power = None;
                    cx.notify();
                } else if let Some(index) = number_key(key) {
                    if index < 6 {
                        self.power_sel = index;
                        self.activate_power_selection(cx);
                        cx.notify();
                    }
                } else if key == "enter" {
                    self.activate_power_selection(cx);
                }
            }
            Mode::PowerTimer => {
                let max = [23, 59, 59];
                if key == "left" {
                    self.timer_field = step(self.timer_field, -1, 3);
                    cx.notify();
                } else if key == "right" {
                    self.timer_field = step(self.timer_field, 1, 3);
                    cx.notify();
                } else if key == "up" {
                    let value = self.timer[self.timer_field];
                    self.timer[self.timer_field] = if value >= max[self.timer_field] { 0 } else { value + 1 };
                    cx.notify();
                } else if key == "down" {
                    let value = self.timer[self.timer_field];
                    self.timer[self.timer_field] = if value == 0 { max[self.timer_field] } else { value - 1 };
                    cx.notify();
                } else if key == "tab" {
                    self.power_timer_restart = !self.power_timer_restart;
                    cx.notify();
                } else if key == "enter" {
                    if self.active_timer.is_some() {
                        self.cancel_power_timer();
                    } else {
                        self.start_power_timer();
                    }
                    cx.notify();
                }
            }
            Mode::Ai => {
                if modifiers.control && key == "c" {
                    if modifiers.shift {
                        self.copy_chat(cx);
                    } else {
                        self.copy_last_answer(cx);
                    }
                } else if key == "enter" {
                    let text = self.query.trim().to_string();
                    if !text.is_empty() && !self.ai_busy {
                        self.send_message(text, cx);
                    }
                } else if self.edit_query(event, cx) {
                    cx.notify();
                }
            }
            Mode::Chats => {
                if key == "up" {
                    self.chats_sel = step(self.chats_sel, -1, self.chats_view.len());
                    cx.notify();
                } else if key == "down" {
                    self.chats_sel = step(self.chats_sel, 1, self.chats_view.len());
                    cx.notify();
                } else if key == "enter" {
                    self.open_chat(cx);
                } else if key == "delete" {
                    self.delete_selected_chat();
                    cx.notify();
                } else if self.edit_query(event, cx) {
                    self.recompute_chats();
                    cx.notify();
                }
            }
            Mode::Hotkeys => {
                let rows = config::HOTKEY_COUNT;
                if key == "up" {
                    self.hotkey_sel = step(self.hotkey_sel, -1, rows);
                    cx.notify();
                } else if key == "down" {
                    self.hotkey_sel = step(self.hotkey_sel, 1, rows);
                    cx.notify();
                } else if let Some(index) = number_key(key) {
                    if index < rows {
                        self.hotkey_sel = index;
                        self.activate_hotkey_row(cx);
                        cx.notify();
                    }
                } else if key == "enter" {
                    self.activate_hotkey_row(cx);
                    cx.notify();
                } else if key == "delete" && self.hotkey_sel < config::HOTKEY_COUNT {
                    self.config.hotkeys.reset(self.hotkey_sel);
                    self.config.save();
                    self.status = Some(self.tr(Key::StSaved).to_string());
                    platform::set_hotkeys(&self.config.hotkeys, false);
                    cx.notify();
                }
            }
        }
        let _ = window;
    }

    fn header(&self, p: &Palette) -> impl IntoElement {
        let title = if self.mode == Mode::Launch {
            i18n::APP_NAME.to_string()
        } else {
            self.mode.title(self.config.language).to_string()
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .px_5()
            .pt_2()
            .pb_2()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(p.accent_text))
                            .child(title.to_uppercase()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(p.muted))
                            .child(match self.mode {
                                Mode::Launch => "Win+Alt+Space",
                                Mode::Essentials => "Alt+Space",
                                _ => self.tr(Key::EscBack),
                            }),
                    ),
            )
            .child(match self.mode {
                Mode::Launch => self.search_line(p, self.tr(Key::SearchPlaceholder)).into_any_element(),
                Mode::Install => self.search_line(p, self.tr(Key::SearchInstallPlaceholder)).into_any_element(),
                Mode::Uninstall => self.search_line(p, self.tr(Key::SearchUninstallPlaceholder)).into_any_element(),
                Mode::Chats => self.search_line(p, self.tr(Key::SearchChatsPlaceholder)).into_any_element(),
                _ => div().into_any_element(),
            })
    }

    fn search_line(&self, p: &Palette, placeholder: &str) -> impl IntoElement {
        let empty = self.query.is_empty();
        // Room for the text: window width minus the header padding, box
        // border/padding, the ">" and the gaps (measured, plus a safety margin).
        let max_px = self.mode.size().0 as f32 - 125.0;
        let cursor = self.query_cursor.min(self.query.chars().count());
        let (before, after) = if empty {
            (String::new(), String::new())
        } else {
            fit_cursor(&self.query, cursor, 20., max_px)
        };
        let shown = if empty { placeholder.to_string() } else { before.clone() };
        let color = if empty { p.muted } else { p.text };
        let on = self.caret_on;
        // Windows 10: square box with an accent outline. Windows 11: rounded
        // box with a neutral outline and a thin accent line along the bottom.
        div()
            .flex()
            .flex_col()
            .w_full()
            .h(px(40.))
            .rounded(px(p.r_box))
            .border_1()
            .border_color(if p.rounded { rgb(p.border) } else { rgb(p.accent) })
            .bg(rgb(p.panel))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .px_3()
                    .child(div().flex_none().text_size(px(18.)).text_color(rgb(p.accent_text)).child(">"))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .items_center()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .when(empty, |this| this.child(caret(p, on, 22.)))
                            .child(
                                div()
                                    .flex_none()
                                    .whitespace_nowrap()
                                    .text_size(px(20.))
                                    .text_color(rgb(color))
                                    .child(shown),
                            )
                            .when(!empty, |this| this.child(caret(p, on, 22.)))
                            .when(!empty, |this| {
                                this.child(
                                    div()
                                        .flex_none()
                                        .whitespace_nowrap()
                                        .text_size(px(20.))
                                        .text_color(rgb(color))
                                        .child(after),
                                )
                            }),
                    ),
            )
            .when(p.rounded, |this| {
                this.child(div().flex_none().h(px(2.)).mx_2().rounded(px(1.)).bg(rgb(p.accent)))
            })
    }

    fn footer(&self, p: &Palette) -> impl IntoElement {
        let hint = match self.mode {
            Mode::Launch => self.tr(Key::HintLaunch),
            Mode::Essentials => self.tr(Key::HintEssentials),
            Mode::Install => self.tr(Key::HintInstall),
            Mode::Uninstall => self.tr(Key::HintUninstall),
            Mode::Settings => self.tr(Key::HintSettings),
            Mode::Power => self.tr(Key::HintPower),
            Mode::PowerTimer if self.active_timer.is_some() => self.tr(Key::HintTimerActive),
            Mode::PowerTimer => self.tr(Key::HintTimer),
            Mode::Ai => self.tr(Key::HintAi),
            Mode::Chats => self.tr(Key::HintChats),
            Mode::Hotkeys if self.hotkey_capture.is_some() => self.tr(Key::HintHotkeyCapture),
            Mode::Hotkeys => self.tr(Key::HintHotkeys),
        };
        let status = self
            .status
            .as_deref()
            .map(first_line)
            .or_else(|| self.ai_busy.then(|| self.tr(Key::StThinking).to_string()))
            .or_else(|| self.busy.then(|| self.tr(Key::Loading).to_string()));
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .w_full()
            .px_5()
            .h(px(30.))
            .border_t_1()
            .border_color(rgb(p.border))
            .text_size(px(11.))
            .text_color(rgb(p.muted))
            .child(hint)
            .child(div().text_color(rgb(p.accent_text)).child(status.unwrap_or_default()))
    }

    fn rows_view(&self, p: &Palette) -> impl IntoElement {
        let mut list = div().flex().flex_col().flex_1().gap_1().px_2().py_1().w_full();
        if self.rows.is_empty() {
            return list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(120.))
                    .text_color(rgb(p.muted))
                    .child(self.tr(Key::NoResults)),
            );
        }
        for (index, row) in self.rows.iter().enumerate() {
            let selected = index == self.selected;
            let background = if selected { rgb(p.selected) } else { rgba(0x00000000) };
            let mut image: Option<Arc<Image>> = None;
            let (icon, title, hint, mono) = match row {
                Row::App(entry_index) => {
                    let entry = &self.entries[*entry_index];
                    if let Some(Some(found)) = self.icons.get(&entry.target) {
                        image = Some(found.clone());
                    }
                    let icon = if entry.folder {
                        ">".to_string()
                    } else {
                        entry.name.chars().next().unwrap_or('?').to_uppercase().to_string()
                    };
                    (icon, entry.name.clone(), self.tr(Key::RowOpen).to_string(), false)
                }
                Row::Math(value) => ("=".to_string(), format!("= {value}"), self.tr(Key::RowCopy).to_string(), true),
                Row::Split { label, .. } => ("+".to_string(), label.clone(), self.tr(Key::RowSplit).to_string(), false),
                Row::Folder(path) => (">".to_string(), path.clone(), self.tr(Key::RowOpen).to_string(), false),
            };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .h(px(42.))
                    .pr_3()
                    .w_full()
                    .rounded(px(p.r_row))
                    .bg(background)
                    .child(selection_bar(p, selected))
                    .child({
                        let tile = div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(32.))
                            .rounded(px(p.r_tile));
                        match image {
                            // Real Explorer icon: no tile background, it has its own transparency.
                            Some(image) => tile.child(img(image).size(px(32.))),
                            None => tile
                                .bg(if selected { rgb(p.accent) } else { rgb(p.panel) })
                                .text_size(px(12.))
                                .text_color(if selected { rgb(p.on_accent) } else { rgb(p.muted) })
                                .child(icon),
                        }
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_ellipsis()
                            .when(mono, |this| this.font_family("Consolas").text_size(px(18.)))
                            .child(title),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(11.))
                            .text_color(if selected { rgb(p.accent_text) } else { rgb(p.muted) })
                            .child(hint),
                    ),
            );
        }
        list
    }

    fn simple_list(
        &self,
        p: &Palette,
        items: &[(String, String)],
        selected: usize,
        visible: usize,
        numbered: bool,
    ) -> impl IntoElement {
        let start = selected.saturating_sub(visible.saturating_sub(2));
        let mut list = div().flex().flex_col().flex_1().gap_1().px_2().py_1().w_full();
        for (index, (title, detail)) in items.iter().enumerate().skip(start).take(visible) {
            let is_selected = index == selected;
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .h(px(42.))
                    .pr_3()
                    .w_full()
                    .rounded(px(p.r_row))
                    .bg(if is_selected { rgb(p.selected) } else { rgba(0x00000000) })
                    .child(selection_bar(p, is_selected))
                    .when(numbered, |row| {
                        row.child(
                            div()
                                .flex_none()
                                .w(px(14.))
                                .text_size(px(11.))
                                .text_color(if is_selected { rgb(p.accent_text) } else { rgb(p.muted) })
                                .child(if index < 9 { (index + 1).to_string() } else { String::new() }),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_ellipsis()
                            .text_size(px(16.))
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(340.))
                            .text_ellipsis()
                            .text_size(px(11.))
                            .text_color(if is_selected { rgb(p.accent_text) } else { rgb(p.muted) })
                            .child(detail.clone()),
                    ),
            );
        }
        if items.is_empty() {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(120.))
                    .text_color(rgb(p.muted))
                    .child(self.tr(Key::NoResults)),
            );
        }
        list
    }

    /// Single-line text box at the bottom of a chat; typed text lives in `query`.
    fn chat_input(&self, p: &Palette) -> impl IntoElement {
        let empty = self.query.is_empty();
        let placeholder = self.tr(Key::ReplyPlaceholder);
        let max_px = self.mode.size().0 as f32 - 135.0;
        let cursor = self.query_cursor.min(self.query.chars().count());
        let (before, after) = if empty {
            (String::new(), String::new())
        } else {
            fit_cursor(&self.query, cursor, 15., max_px)
        };
        let shown = if empty { placeholder.to_string() } else { before };
        let on = self.caret_on;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .w_full()
            .h(px(40.))
            .px_3()
            .rounded(px(p.r_box))
            .border_1()
            .border_color(if p.rounded { rgb(p.border) } else { rgb(p.accent) })
            .bg(rgb(p.panel))
            .child(div().flex_none().text_size(px(16.)).text_color(rgb(p.accent_text)).child(">"))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .when(empty, |this| this.child(caret(p, on, 18.)))
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_size(px(15.))
                            .text_color(rgb(if empty { p.muted } else { p.text }))
                            .child(shown),
                    )
                    .when(!empty, |this| this.child(caret(p, on, 18.)))
                    .when(!empty, |this| {
                        this.child(
                            div()
                                .flex_none()
                                .whitespace_nowrap()
                                .text_size(px(15.))
                                .text_color(rgb(p.text))
                                .child(after),
                        )
                    }),
            )
    }

    /// The conversation: every message, a Copy button under each AI answer, and
    /// the text box for the next message.
    fn ai_body(&self, p: &Palette, cx: &mut Context<Self>) -> gpui::AnyElement {
        let chat = self.current_chat_index().map(|index| &self.chats[index]);
        let label = chat
            .map(|chat| chat.provider)
            .unwrap_or(self.config.provider)
            .label()
            .to_uppercase();
        let you = self.tr(Key::AiYou).to_uppercase();
        let copy_label = self.tr(Key::BtnCopy);
        let selected_bg = p.selected;
        let border = p.border;
        let muted = p.muted;

        let mut list = div().flex().flex_col().gap_3().w_full();
        if let Some(chat) = chat {
            for (index, message) in chat.messages.iter().enumerate() {
                match message.role {
                    Role::User => {
                        list = list.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .w_full()
                                .child(div().text_size(px(10.)).text_color(rgb(p.muted)).child(you.clone()))
                                .child(
                                    div()
                                        .w_full()
                                        .px_3()
                                        .py_2()
                                        .rounded(px(p.r_box))
                                        .bg(rgb(p.panel))
                                        .text_size(px(14.))
                                        .child(message.text.clone()),
                                ),
                        );
                    }
                    Role::Assistant => {
                        let button = div()
                            .id(SharedString::from(format!("copy-{index}")))
                            .flex()
                            .flex_none()
                            .items_center()
                            .px_2()
                            .h(px(22.))
                            .rounded(px(p.r_tile))
                            .border_1()
                            .border_color(rgb(border))
                            .text_size(px(11.))
                            .text_color(rgb(muted))
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(selected_bg)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.copy_message(index, cx);
                            }))
                            .child(copy_label);
                        list = list.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .w_full()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .w_full()
                                        .child(
                                            div()
                                                .text_size(px(10.))
                                                .text_color(rgb(p.accent_text))
                                                .child(label.clone()),
                                        )
                                        .child(button),
                                )
                                .child(div().w_full().text_size(px(16.)).child(message.text.clone())),
                        );
                    }
                }
            }
        }
        if self.ai_busy {
            list = list.child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(p.muted))
                    .child(self.tr(Key::StThinking)),
            );
        }
        if let Some(error) = &self.ai_error {
            list = list.child(div().w_full().text_size(px(14.)).child(error.clone()));
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .px_5()
            .pb_3()
            .gap_3()
            .child(
                div()
                    .id("chat-scroll")
                    .flex_1()
                    .w_full()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .track_scroll(&self.chat_scroll)
                    .child(list),
            )
            .child(self.chat_input(p))
            .into_any_element()
    }

    fn body(&self, p: &Palette, cx: &mut Context<Self>) -> gpui::AnyElement {
        match self.mode {
            Mode::Launch => self.rows_view(p).into_any_element(),
            Mode::Essentials => {
                let items = [
                    Key::LaunchApp,
                    Key::AiChats,
                    Key::InstallApps,
                    Key::UninstallApps,
                    Key::Settings,
                    Key::Power,
                ];
                let rows: Vec<(String, String)> = items
                    .iter()
                    .enumerate()
                    .map(|(index, key)| {
                        (
                            self.tr(*key).to_string(),
                            if index == self.menu_sel { self.tr(Key::ValEnter).to_string() } else { String::new() },
                        )
                    })
                    .collect();
                self.simple_list(p, &rows, self.menu_sel, 8, true).into_any_element()
            }
            Mode::Install => {
                if self.install.is_empty() {
                    return div()
                        .flex_1()
                        .p_5()
                        .text_color(rgb(p.muted))
                        .child(self.tr(Key::InstallEmpty))
                        .into_any_element();
                }
                let rows: Vec<(String, String)> = self
                    .install_view
                    .iter()
                    .filter_map(|index| self.install.get(*index))
                    .map(|app| {
                        (
                            app.name.clone(),
                            app.winget
                                .clone()
                                .or_else(|| app.url.clone())
                                .unwrap_or_else(|| "no target".to_string()),
                        )
                    })
                    .collect();
                self.simple_list(p, &rows, self.install_sel, 8, false).into_any_element()
            }
            Mode::Uninstall => {
                if self.busy && self.packages.is_empty() {
                    return div().flex_1().p_5().text_color(rgb(p.muted)).child(self.tr(Key::Loading)).into_any_element();
                }
                let rows: Vec<(String, String)> = self
                    .uninstall_view
                    .iter()
                    .filter_map(|index| self.packages.get(*index))
                    .map(|package| (package.name.clone(), format!("{}  {}", package.id, package.version)))
                    .collect();
                self.simple_list(p, &rows, self.uninstall_sel, 7, false).into_any_element()
            }
            Mode::Settings => {
                let provider = self.config.provider;
                let key = if self.config.api_key(provider).is_empty() {
                    self.tr(Key::ValNotSet).to_string()
                } else {
                    self.tr(Key::ValSet).to_string()
                };
                // While editing, the blinking caret sits at `edit_cursor`
                // (Left/Right move it); the shown window keeps it visible.
                let edit_shown = |buffer: &str| {
                    let cursor = self.edit_cursor.min(buffer.chars().count());
                    let (before, after) = fit_cursor(buffer, cursor, 11., 290.);
                    format!("{}{}{}", before, self.caret_char(), after)
                };
                let key_value = match &self.edit {
                    Some((SettingsField::ApiKey, buffer)) => edit_shown(buffer),
                    _ => key,
                };
                let model_value = match &self.edit {
                    Some((SettingsField::Model, buffer)) => edit_shown(buffer),
                    _ => self.config.model(provider).to_string(),
                };
                let theme_label = self.theme_def().label.clone();
                let theme_value = if self.config.theme_style.is_some() {
                    theme_label
                } else {
                    format!("{} ({})", theme_label, self.tr(Key::ValAuto))
                };
                let rows = vec![
                    (self.tr(Key::SetProvider).to_string(), provider.label().to_string()),
                    (self.tr(Key::SetApiKey).to_string(), key_value),
                    (self.tr(Key::SetModel).to_string(), model_value),
                    (self.tr(Key::SetLanguage).to_string(), self.config.language.native_name().to_string()),
                    (self.tr(Key::SetThemeStyle).to_string(), theme_value),
                    (self.tr(Key::SetHotkeys).to_string(), String::new()),
                    (
                        self.tr(Key::SetAutorun).to_string(),
                        if self.config.register_autorun { self.tr(Key::ValOn).to_string() } else { self.tr(Key::ValOff).to_string() },
                    ),
                ];
                self.simple_list(p, &rows, self.settings_sel, 7, true).into_any_element()
            }
            Mode::Power => {
                let timer_detail = match self.active_timer {
                    Some(timer) => self.timer_in(timer.restart, timer.deadline.saturating_sub(now_secs())),
                    None => "HH:MM:SS".to_string(),
                };
                let rows = vec![
                    (self.tr(Key::PwLock).to_string(), String::new()),
                    (self.tr(Key::PwSleep).to_string(), String::new()),
                    (self.tr(Key::PwSignOut).to_string(), self.tr(Key::PwConfirm).to_string()),
                    (self.tr(Key::PwRestart).to_string(), self.tr(Key::PwConfirm).to_string()),
                    (self.tr(Key::PwShutDown).to_string(), self.tr(Key::PwConfirm).to_string()),
                    (self.tr(Key::PwTimer).to_string(), timer_detail),
                ];
                self.simple_list(p, &rows, self.power_sel, 8, true).into_any_element()
            }
            Mode::PowerTimer => {
                let action = if self.power_timer_restart {
                    self.tr(Key::TimerRestartAfter)
                } else {
                    self.tr(Key::TimerShutdownAfter)
                };
                let labels = [Key::TimerHours, Key::TimerMinutes, Key::TimerSeconds];
                let mut clock = div().flex().items_center().gap_2();
                for i in 0..3 {
                    let selected = i == self.timer_field;
                    clock = clock.child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(96.))
                                    .h(px(68.))
                                    .rounded(px(p.r_box))
                                    .border_1()
                                    .border_color(if selected { rgb(p.accent) } else { rgb(p.border) })
                                    .bg(rgb(p.panel))
                                    .text_size(px(34.))
                                    .font_family("Consolas")
                                    .child(format!("{:02}", self.timer[i])),
                            )
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .text_color(rgb(p.muted))
                                    .child(self.tr(labels[i])),
                            ),
                    );
                    if i < 2 {
                        clock = clock.child(div().text_size(px(28.)).text_color(rgb(p.muted)).child(":"));
                    }
                }
                let active = self
                    .active_timer
                    .map(|timer| self.timer_in(timer.restart, timer.deadline.saturating_sub(now_secs())));
                let hint = if active.is_some() {
                    self.tr(Key::TimerHintCancel)
                } else {
                    self.tr(Key::TimerHintSwitch)
                };
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_5()
                    .px_5()
                    .pb_3()
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(rgb(p.text))
                            .child(action),
                    )
                    .child(clock)
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(if active.is_some() { rgb(p.accent_text) } else { rgb(p.muted) })
                            .child(active.unwrap_or_else(|| self.tr(Key::TimerNotScheduled).to_string())),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(p.muted))
                            .child(hint),
                    )
                    .into_any_element()
            }
            Mode::Ai => self.ai_body(p, cx),
            Mode::Chats => {
                if self.chats.is_empty() {
                    return div()
                        .flex_1()
                        .p_5()
                        .text_color(rgb(p.muted))
                        .child(self.tr(Key::ChatsEmpty))
                        .into_any_element();
                }
                let template = self.tr(Key::ChatMessages);
                let rows: Vec<(String, String)> = self
                    .chats_view
                    .iter()
                    .filter_map(|index| self.chats.get(*index))
                    .map(|chat| {
                        (
                            chat.title.clone(),
                            format!(
                                "{}  ·  {}",
                                chat.provider.label(),
                                i18n::fmt1(template, &chat.messages.len().to_string())
                            ),
                        )
                    })
                    .collect();
                self.simple_list(p, &rows, self.chats_sel, 8, false).into_any_element()
            }
            Mode::Hotkeys => {
                let actions = [
                    Key::LaunchApp,
                    Key::TitleEssentials,
                    Key::AiChats,
                    Key::InstallApps,
                    Key::UninstallApps,
                    Key::Settings,
                    Key::SetReindex,
                    Key::SetOpenConfig,
                    Key::SetOpenData,
                ];
                let rows: Vec<(String, String)> = actions
                    .iter()
                    .enumerate()
                    .map(|(index, key)| {
                        let combo = self.config.hotkeys.get(index);
                        let combo = if combo.is_empty() { "—" } else { combo };
                        let detail = if self.hotkey_capture == Some(index) {
                            self.tr(Key::ValPressKeys).to_string()
                        } else if self.hotkey_failed.contains(&index) {
                            format!("{combo}  ({})", self.tr(Key::ValInUse))
                        } else {
                            combo.to_string()
                        };
                        (self.tr(*key).to_string(), detail)
                    })
                    .collect();
                self.simple_list(p, &rows, self.hotkey_sel, 9, true).into_any_element()
            }
        }
    }
}

impl Render for WindRun {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.pending_show {
            // Wait until the next frame, i.e. after this content has been laid
            // out and presented, before making the hidden window visible.
            self.pending_show = false;
            let mode = self.mode;
            window.on_next_frame(move |_, _| platform::show_centered(mode));
        }
        let p = palette(self.theme, self.theme_def());
        let background = if self.theme.blur {
            rgba(((p.bg << 8) | p.alpha as u32) as u32)
        } else {
            rgb(p.bg)
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(background)
            .border_1()
            .border_color(rgb(p.window_edge))
            .overflow_hidden()
            .font_family("Segoe UI")
            .text_color(rgb(p.text))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .child(self.header(&p))
            .child(div().flex().flex_1().overflow_hidden().child(self.body(&p, cx)))
            .child(self.footer(&p))
    }
}

/// Filter and rank `(name, target)` pairs for the Install/Uninstall search.
/// Returns indices into `items`: best name match first, original order for
/// ties. A query that only appears inside the target (winget id or URL) still
/// matches, after the name matches. An empty query returns every item.
fn rank_items(query: &str, items: &[(&str, &str)]) -> Vec<usize> {
    let query = query.trim();
    if query.is_empty() {
        return (0..items.len()).collect();
    }
    let needle = query.to_lowercase();
    let mut scored: Vec<(i32, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(index, (name, target))| {
            let mut score = matcher::score(query, name);
            if score == 0 && target.to_lowercase().contains(&needle) {
                score = 400;
            }
            (score > 0).then_some((score, index))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, index)| index).collect()
}

fn first_line(text: &str) -> String {
    text.lines().find(|line| !line.trim().is_empty()).unwrap_or("").trim().to_string()
}

/// Resolve a hand-typed folder (`~/documents`, `desktop`, `C:\Program Files`,
/// `%USERPROFILE%\Downloads`) to an existing directory path. The named
/// shortcuts match exactly (case-insensitive); any other input must look like
/// a path and exist as a folder. Nothing is indexed — this is on-demand only.
fn folder_row(query: &str) -> Option<String> {
    use std::path::PathBuf;
    let typed = query.trim().trim_end_matches(['\\', '/']);
    if typed.is_empty() {
        return None;
    }
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let named = |tail: &str| (!home.is_empty()).then(|| PathBuf::from(&home).join(tail));
    let path: PathBuf = match typed.to_lowercase().as_str() {
        "~" | "home" => PathBuf::from(&home),
        "documents" | "my documents" => named("Documents")?,
        "desktop" => named("Desktop")?,
        "downloads" => named("Downloads")?,
        "pictures" => named("Pictures")?,
        "music" => named("Music")?,
        "videos" => named("Videos")?,
        "program files" => PathBuf::from(std::env::var("ProgramFiles").ok()?),
        "program files (x86)" => PathBuf::from(std::env::var("ProgramFiles(x86)").ok()?),
        _ => {
            // Expand `~/…`, `$HOME/…`, and a leading `%VAR%` segment.
            let expanded = if let Some(rest) = typed.strip_prefix("~/").or_else(|| typed.strip_prefix("~\\")) {
                PathBuf::from(&home).join(rest)
            } else if let Some(rest) = typed.strip_prefix("$HOME/").or_else(|| typed.strip_prefix("$HOME\\")) {
                PathBuf::from(&home).join(rest)
            } else if typed.starts_with('%') {
                let (var, rest) = typed[1..].split_once('%')?;
                PathBuf::from(std::env::var(var).ok()?).join(rest.trim_start_matches(['\\', '/']))
            } else if typed.contains(['\\', '/']) || typed.ends_with(':') {
                PathBuf::from(typed)
            } else {
                return None;
            };
            expanded
        }
    };
    path.is_dir().then(|| path.to_string_lossy().to_string())
}

fn step(current: usize, delta: isize, count: usize) -> usize {
    if count == 0 {
        return current;
    }
    (current as isize + delta).rem_euclid(count as isize) as usize
}

fn number_key(key: &str) -> Option<usize> {
    let mut chars = key.chars();
    let digit = chars.next()?.to_digit(10)?;
    if chars.next().is_some() || !(1..=9).contains(&digit) {
        return None;
    }
    Some(digit as usize - 1)
}

/// Map uninstall-registry display names (e.g. "7-Zip 24.09 (x64)") to indexed
/// launch entries (e.g. "7-Zip File Manager"), newest install first.
fn resolve_installed(entries: &[AppEntry], names: &[String]) -> Vec<usize> {
    let mut rows = Vec::new();
    for name in names {
        if rows.len() >= 8 {
            break;
        }
        let display = name.trim().to_lowercase();
        if display.is_empty() {
            continue;
        }
        let mut best: Option<(usize, i32)> = None;
        for (index, entry) in entries.iter().enumerate() {
            if entry.folder {
                continue;
            }
            let entry_name = entry.name.to_lowercase();
            let score = if entry_name == display {
                1000
            } else if entry_name.len() >= 3 && display.starts_with(&entry_name) {
                900 - (display.len() - entry_name.len()).min(80) as i32
            } else if display.len() >= 3 && entry_name.starts_with(&display) {
                850
            } else if entry_name.len() >= 4 && display.contains(&entry_name) {
                800
            } else {
                matcher::score(&display, &entry.name)
            };
            if score >= 650 && best.map(|(_, current)| score > current).unwrap_or(true) {
                best = Some((index, score));
            }
        }
        if let Some((index, _)) = best {
            if !rows.contains(&index) {
                rows.push(index);
            }
        }
    }
    rows
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn format_hms(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    format!("{hours:02}:{minutes:02}:{secs:02}")
}

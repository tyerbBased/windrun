# WindRun — project context for AI editors

WindRun is a Windows-only, keyboard-first desktop launcher written in Rust with
GPUI 0.3.0. It is one hidden, borderless, always-on-top window that resizes and
re-centers itself for every screen. It imitates Windows: a Windows 10 look
(square, accent bar) or a Windows 11 look (rounded, pill indicator), each in
light and dark, Segoe UI, Windows accent colour, optional acrylic blur.

The project is feature-complete for its v1.0 scope. Treat it as a working product,
not a greenfield prototype. Prefer small, surgical changes over rewrites.

## Non-negotiable rules

1. **Windows-only.** Do not add cross-platform abstractions, Linux/macOS code, or
   conditional compilation for other operating systems.
2. **GPUI is pinned to exactly `0.3.0`.** Its API differs from newer GPUI releases.
   Never upgrade it or copy examples from a newer GPUI version.
3. **Do not add dependencies** unless the user explicitly asks. Existing crates:
   `gpui`, `gpui_platform`, `raw-window-handle`, `serde`, `serde_json`, `ureq 3`,
   `windows 0.101`.
4. **Never call blocking Win32/GUI code from a GPUI key handler.** `ShellExecuteW`,
   PowerShell, winget and similar calls pump window messages and can re-enter GPUI,
   causing `RefCell already borrowed` panics. Run them on `std::thread::spawn`.
5. **The window starts hidden.** Never make it visible before the correct mode, size
   and content have been applied.
6. **One window for everything.** Do not create additional windows; switch `Mode`
   and resize the existing HWND.
7. **When used through claude.ai, output complete files, not snippets or diffs.**
   The user cannot apply patches automatically.
8. **Do not claim you built or tested it.** The user builds and tests locally.
9. **Preserve public function names and cross-module APIs** unless every call site
   is updated in the same answer.
10. **New `Config` fields need `#[serde(default)]`** so existing user configs still
    load. New index fields need the same treatment plus a `CACHE_VERSION` bump if
    the cached shape changes.
11. **Keep these docs current.** `CLAUDE.md` and `SKILL.md` are part of the
    project. Whenever a change alters anything they describe (mode sizes, keys,
    menu row counts, file responsibilities, key functions, config or cache shape,
    build steps, accepted limitations, or the workflow rules themselves), edit
    both files as needed and send the complete updated versions in the same
    answer, next to the code files. If neither file needs a change, say nothing
    about them. Never send a doc file that did not change.

## Stack and build facts

- Rust edition 2024, MSVC toolchain.
- Release profile: `opt-level = "s"`, LTO, `codegen-units = 1`, `panic = "abort"`,
  stripped. A release build takes about 1 minute.
- `src/main.rs` has `#![windows_subsystem = "windows"]`, so there is no console.
  All diagnostics go to `%LOCALAPPDATA%\WindRun\windrun.log`.
- There is no test suite beyond small unit tests in `math.rs` and `matcher.rs`.
  `cargo test` is possible but not part of the normal workflow.

## Runtime architecture

### Startup (`src/main.rs`)

1. `platform::already_running()` checks a named mutex (`Local\WindRun`). A second
   instance exits immediately.
2. Load `config.json`, read the Windows theme, and load the app index **cache
   only** (`index::load_cache`); detect `--autostart` in the arguments.
3. Optionally register autorun in `HKCU\...\Run` on a worker thread (skipped
   entirely when the Run value already matches).
4. Create a `WindowKind::PopUp` window, `titlebar: None`, 720x480, hidden
   (`show: false`), non-resizable, non-movable, `focus: true`.
5. `platform::init(window, &config.hotkeys)` stores the HWND, strips the native
   frame, registers hotkeys (using the already-loaded config — no second
   `config::load()`), and starts the focus watcher.
6. On an `--autostart` boot, the installed-apps registry scan, icon warmup and
   a needed index rebuild are deferred until the window is first shown
   (`deferred_installed`/`deferred_icons`/`deferred_index` in `ui.rs`, kicked
   off in `start_events` on the first hotkey show). A manual launch does the
   registry scan and any index rebuild immediately (still on worker threads).
7. `ui::WindRun::new(...)` builds the UI state and starts the event pump.
8. Hide the window and call `cx.activate(false)`.

### Window lifecycle (`src/platform.rs`)

- Nine global hotkeys are registered on a background thread with a Win32 message
  loop. Defaults (all changeable in Settings > Hotkeys, stored in
  `config.json` > `hotkeys`):
  - `Win+Alt+Space` → `Mode::Launch`, `Alt+Space` → `Mode::Essentials`
    (these two toggle: pressing them while the window is open hides it)
  - `Alt+X` → `Mode::Chats`, `Alt+I` → `Mode::Install`, `Alt+U` →
    `Mode::Uninstall`, `Alt+S` → `Mode::Settings` (when the window is open on
    another screen they switch to theirs, on the same screen they hide it; the
    UI reports its mode through `platform::set_current_mode`)
  - `Alt+R` → reindex, `Alt+C` → open config folder, `Alt+D` → open data
    folder (actions, no screen; handed over through `PENDING_ACTION` /
    `platform::take_pending_action` and run on worker threads). They are
    changeable like the others but are intentionally not shown in any
    footer hint.
  - Registration is owned by the hotkey thread. Changes go through
    `platform::set_hotkeys(&hotkeys, paused)`, which stores the parsed
    bindings and posts `WM_HOTKEYS_CHANGED` to that thread. Failed
    registrations (another program owns the combination) come back through
    `take_hotkey_failures` and show as "(in use)" in the Hotkeys screen.
  - While a new shortcut is being captured the hotkeys are paused, so the
    pressed combination reaches the window; they are restored on Esc, on a
    mode change and when the window hides.
  - A shortcut needs Ctrl, Alt or Win plus a letter, digit, F1–F12, Space or a
    navigation key; an empty or invalid text in `config.json` turns it off.
- A hotkey does **not** show the window directly. It stores `PENDING_MODE` and
  `PENDING_SHOW` atomics. The UI polls them every 15 ms while visible, and
  every 50 ms while hidden and idle (cheap atomic/channel pre-checks run
  before the UI closure; the closure only runs when something changed or the
  window is visible).
- The UI switches mode, applies the size, marks `pending_show`, renders once, and
  only then calls `show_centered(mode)` from `window.on_next_frame`.
  A 250 ms fallback (`show_if_hidden`) handles the rare missed frame callback.
- In-window mode navigation (Essentials → Settings, etc.) hides the window, waits
  15 ms, applies the new size, waits 45 ms for layout, then re-shows centered.
- The focus watcher checks every 140 ms while the window is visible (500 ms
  while hidden) and hides the window when it loses foreground focus.
- `remove_window_frame()` removes `WS_CAPTION`, `WS_THICKFRAME`, `WS_BORDER`,
  `WS_DLGFRAME`, `WS_SYSMENU`, `WS_MINIMIZEBOX`, `WS_MAXIMIZEBOX`, then calls
  `SetWindowPos(..., SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | ...)`. The
  client area fills the whole window; there must be no native frame/blur edge.
- `show_centered` and `apply_mode_size` use the monitor under the mouse cursor and
  its work area (`GetCursorPos` + `MonitorFromPoint` + `GetMonitorInfoW`).
- Blur is enabled only when
  `HKCU\...\Themes\Personalize\EnableTransparency == 1`. Otherwise the window is
  opaque. That blur decision is made once at startup; light/dark and the accent
  colour are re-read every time a hotkey opens the window (`refresh_theme`).

### UI event loop (`src/ui.rs`)

- `ui::WindRun` is the complete state machine.
- `start_events` runs a `cx.spawn` loop (15 ms visible / 50 ms hidden-idle).
  It pre-checks pending hotkey mode/show, drains `UiEvent` messages from
  `std::sync::mpsc`, takes the quit flag and hotkey-failure report, and only
  then enters the UI closure — which kicks off deferred autostart work on the
  first show, ticks the power-timer countdown and the caret blink, and calls
  `cx.notify()` when something changed.
- Background work sends `UiEvent` variants:
  - `Index(Vec<AppEntry>)` after a reindex or a deferred startup rebuild,
  - `Installed(Vec<usize>)` after the deferred installed-apps scan,
  - `WingetList(Vec<WingetPackage>)` after `winget list`,
  - `AiDone(u64, Result<String, String>)` (chat id, answer or error) after an AI request,
  - `Icon(String, Option<Vec<u8>>)` after a shell icon fetch.

## Modes and sizes

`Mode` lives in `src/modes.rs`. The values are passed directly to `SetWindowPos`;
at 100% display scaling they match pixels. No DPI conversion is applied (the code
comment calls them logical pixels, but the Win32 path uses them as-is).

| Mode | Size | Purpose |
| --- | --- | --- |
| `Launch` | 720x480 | Search, recents, math, split launch |
| `Essentials` | 480x368 | Six-item essentials menu (Alt+Esc quits WindRun) |
| `Install` | 760x488 | Searchable winget/URL catalog from `config.json` |
| `Uninstall` | 760x463 | Searchable list of installed winget packages |
| `Settings` | 620x500 | AI provider, API key/model (for that provider), language, theme, hotkeys, autorun (7 rows, all with number keys; no Back row, use Esc) |
| `Power` | 440x358 | Lock/sleep/sign out/restart/shutdown/timer (no Back row, use Esc) |
| `PowerTimer` | 500x330 | HH:MM:SS restart/shutdown timer |
| `Ai` | 760x560 | One AI conversation: messages, Copy buttons, reply box |
| `Chats` | 760x488 | Searchable list of saved AI chats (Essentials or Alt+X) |
| `Hotkeys` | 620x498 | Nine shortcut rows (no Back row, use Esc); Enter captures a new shortcut (opened from Settings) |

Adding a mode requires edits in **all** of these places:
`Mode` enum, `Mode::index`, `Mode::from_index`, `Mode::size`, `Mode::title`,
`WindRun::switch_mode`, `WindRun::on_key`, `WindRun::body`, and the footer
hint match in `WindRun::footer`.

## File map

| File | Responsibility | Edit here for |
| --- | --- | --- |
| `src/main.rs` | Bootstrap, window options, initial state, single instance | Window flags, startup order, initial size |
| `src/modes.rs` | `Mode` enum, index mapping, sizes, titles | New screens, resize values, titles |
| `src/ui.rs` | All state, keyboard handling, rendering, recents, timers, AI card | Nearly every user-facing feature |
| `src/platform.rs` | Win32: hotkeys, HWND, frame, show/hide, launching, split screen, registry, winget, power, autorun, theme | OS integration and window behavior |
| `src/index.rs` | Recursive Start Menu + `shell:AppsFolder` indexing, cache | What appears in search |
| `src/matcher.rs` | Fuzzy scoring and apps-before-folders ordering | Ranking and result order |
| `src/math.rs` | Recursive-descent arithmetic evaluator | Math syntax and formatting |
| `src/gemini.rs` | Gemini REST request (sends the whole chat history) and error mapping | Gemini behavior |
| `src/ai.rs` | `Provider`, `ChatMessage`, `Role`, `ai::ask` dispatch (Gemini, OpenRouter, AgentRouter, OpenAI, DeepSeek, Claude) | AI provider transports |
| `src/themes.rs` | Built-in + user (`themes\*.json`) theme definitions and loading | Colours, radii, new themes |
| `src/chats.rs` | `Chat` type, load/save of `chats.json` | Chat storage |
| `src/config.rs` | JSON config schema, defaults, paths, save/load | Settings and install catalog |
| `src/i18n.rs` | `Lang` (en/uk/pl), `Key` enum, `t(lang, key)`, `fmt1` | Every user-visible string |

### Key functions in `src/ui.rs`

Search for these names rather than relying on line numbers:

- `WindRun::new` — initial state; resolves the installed-app fallback.
- `start_events` — 15 ms poll loop.
- `switch_mode` — mode transition and hide/resize/show sequence.
- `recompute` — builds the Launch result rows.
- `recent_rows` / `record_recent` — recent-app history.
- `find_split` — `a+b` split-screen detection.
- `activate` — launch app, copy math result, or launch a split pair.
- `ask_ai` — RightShift+Enter in Launch: starts a **new** chat and opens `Mode::Ai`.
- `send_message` — sends the whole conversation (new chat or follow-up) on a worker thread.
- `credentials` — key/model per `Provider`; the place to wire new providers.
- `open_chat` / `delete_selected_chat` — Chats list actions (index into `chats_view`).
- `request_icons` — asks the icon worker thread for the icons of visible Launch rows;
  results arrive as `UiEvent::Icon` and are cached in `icons` by launch target.
- `recompute_chats` — rebuild `chats_view` from `query` (title first, then message text).
- `activate_hotkey_row` / `capture_hotkey` — Hotkeys screen: start capturing, store a shortcut.
- `caret` / `fit_cursor` / `glyph_em` / `has_text_input` — blinking caret kept visible
  inside the box (window around `query_cursor`/`edit_cursor`, ellipsis at a cut end);
  `insert_at_cursor` / `backspace_at_cursor` / `delete_at_cursor` / `handle_cursor_key`
  are the shared text-editing primitives (Left/Right, Ctrl+arrows, Home, End).
- `copy_message` / `copy_last_answer` / `copy_chat` / `copy_text` — clipboard helpers.
- `ai_body` / `chat_input` — conversation view and reply box.
- `tr` / `timer_in` — localized string lookup for the current language.
- `activate_setting` / `activate_essentials` / `activate_power_selection` — menu actions.
- `start_power_timer` / `cancel_power_timer` / `tick_timer` — timer state.
- `on_key` — every keyboard interaction.
- `header` / `search_line` / `footer` — chrome.
- `rows_view` / `simple_list` — result rendering.
- `body` — per-mode content.
- `render` — root layout and `on_key_down`.
- `palette` / `mix` / `luminance` / `selection_bar` — the look: four colour sets
  (Windows 10/11 × dark/light) plus the Windows accent; free functions.
- `theme_id` / `theme_def` / `refresh_theme` — effective theme; live re-read of dark/accent.
- `step` / `number_key` — wrap-around and 1–9 shortcuts.
- `body(p, cx)` takes the GPUI context because the Copy buttons register click listeners.
- `resolve_installed` — registry display names → indexed apps.
- `recompute_install` / `recompute_uninstall` — rebuild `install_view` /
  `uninstall_view` (indices into `install` / `packages`) from `query`.
- `edit_query` — shared Backspace / Ctrl+V / typed-text handling for search lines.
- `rank_items` — free function that filters and ranks `(name, target)` pairs.

### Key functions in `src/platform.rs`

- `init` — HWND capture, frame removal, hotkeys, focus watcher.
- `toggle` / `take_pending_mode` / `take_pending_show` — hotkey handoff.
- `keyboard_hook` / `take_quit_request` — Alt+Esc quit in Essentials (low-level hook).
- `icon_png` / `icon_thread_init` — Explorer icon of a launch target as PNG (via
  `IShellItemImageFactory`), blocking, worker thread only; `encode_png` is a tiny
  built-in PNG writer.
- `set_hotkeys` / `parse_hotkey` / `hotkey_from_keystroke` / `hotkey_mode` /
  `take_hotkey_failures` / `set_current_mode` — configurable global shortcuts.
- `apply_mode_size` / `show_centered` / `show_if_hidden` / `hide_window`.
- `launch` / `launch_pair` / `tile` — app launch and split screen.
- `recently_installed_names` — native uninstall-registry scan.
- `winget_install_window` / `winget_uninstall_window` / `winget_window` / `winget_list`.
- `power` / `power_timer` / `cancel_power_timer`.
- `register_autorun` / `remove_autorun`.
- `Theme::read` — dark mode, transparency, accent colour (`DWM\AccentColor`) and
  whether this is Windows 11 (build ≥ 22000, from `CurrentBuildNumber`).

## Launch-screen data flow

`recompute()` runs on every query change:

1. **Empty query** → recent targets from `config.recent`, resolved against the
   current index (newest first, max 8).
2. If there is no usable history → `installed` (latest 8 uninstall-registry apps,
   resolved to index entries).
3. If that is also empty → first 8 alphabetical apps from `matcher::search("")`.
4. **Non-empty query**:
   - If `math::eval` succeeds, the first row is `= result`.
   - Else if the query is exactly `left+right`, both sides match with score ≥ 500,
     and they are different apps, the first row is a split-launch row.
   - Then up to 8 `matcher::search` results.

Launching a non-folder app records its `target` at the front of `config.recent`
(deduplicated, max 12) and saves `config.json`. The actual `ShellExecuteW` runs on
a worker thread; the window is hidden immediately.

## Search and ranking rules

`matcher::score`:

- exact name: 1000
- prefix: 900 minus length penalty
- word prefix: 850 minus length penalty
- initials prefix: 800
- substring: 700 minus position penalty
- subsequence: 550 minus length penalty
- otherwise 0

`matcher::search` always puts real apps before Start Menu folders, then sorts by
score and name. The Launch screen shows 8 results.

## Important behavior contracts

- **Recents** are non-folder targets only, matched case-insensitively, stored newest
  first, capped at 12, displayed at 8.
- **No folder entries** in the index or search results (see Indexing details).
- **Arrow navigation wraps** in Essentials, Install, Uninstall, Chats, Settings,
  Hotkeys, Power, PowerTimer fields, and Launch results. Use `step(current, delta, count)`.
- **Number keys `1`–`9`** jump to and activate that row in Essentials, Settings,
  Hotkeys and Power only. Rows display their number. Essentials has 6 rows (Launch
  app, AI chats, Install, Uninstall, Settings, Power); there is no Quit row:
  **Alt+Esc in Essentials quits WindRun**. Settings has 7 rows (no Back row). Install, Uninstall and Chats have no number keys: digits
  are typed into their search line.
- **Launch icons**: each row shows a 32 px Explorer icon (.exe/shortcut icon,
  folder icon for folders, app icon for Store apps), fetched on a worker thread
  and cached per target. Until it arrives, or when Windows has none (URL
  entries), the first letter on a tile is shown. Never call the shell for icons
  from the UI thread.
- **Text boxes** (Launch/Install/Uninstall/Chats search, the AI reply box and
  Settings edit fields) show a blinking caret (530 ms; solid while typing) at a
  movable position: Left/Right (Ctrl = by word), Home, End, Delete, and
  Backspace/Ctrl+V/typing all act at the caret (`query_cursor` / `edit_cursor`,
  char indices). Text longer than the box shows a window around the caret with
  `…` at cut ends. Never render a text box without `fit_cursor`. PowerTimer's
  Left/Right still switch HH/MM/SS fields (it has no text box).
- **Math** supports `+ - * / ^`, parentheses, unary `+/-`, postfix `%`, decimals
  with `.` or `,`. `Enter` copies the result and hides the window.
- **Split screen** only works for `a+b` where both are alphabetic and both match
  strongly enough (score ≥ 500, different entries).
- **AI chats** are manual only: right Shift + Enter in Launch.
  `platform::right_shift_down()` checks the physical right Shift. If the typed
  text is already a strong app match (score ≥ 850), Enter launches the app
  instead. With no API key, it opens Settings. Each such request starts a **new**
  chat and shows it in `Mode::Ai`.
  - `Mode::Ai` lists every message. Each AI answer has a **Copy** button (mouse
    click). Keyboard: Ctrl+C copies the last answer, Ctrl+Shift+C the whole chat.
  - The text box at the bottom reuses `self.query`. Enter sends it as a follow-up;
    `ai::ask` receives the entire conversation (last `MAX_CONTEXT` = 40 messages),
    so the model keeps the context. Only one request runs at a time (`ai_busy`).
  - If a request fails, the unanswered question is removed from the chat and put
    back in the text box; the error is shown in the conversation. A new chat whose
    first request fails is discarded.
  - Chats are saved to `chats.json` after every successful answer, newest first
    (max 200). Essentials > AI chats or Alt+X (`Mode::Chats`) lists them with a
    search line (matches titles and message text): Enter opens, Delete removes. Esc in `Mode::Ai` goes back to the list if the chat was opened
    from it, otherwise to Launch.
  - Providers: Gemini (`gemini.rs`), OpenRouter, AgentRouter, OpenAI and
    DeepSeek (OpenAI-compatible `/chat/completions` in `ai.rs`; AgentRouter
    additionally sends a `claude-cli` User-Agent or it returns 401), and
    Claude (Anthropic Messages format in `ai.rs`). Settings > AI provider
    cycles them; key/model are stored per provider in `config.json`
    (`gemini`, `openrouter`, `agentrouter`, `openai`, `claude`, `deepseek`).
- **Language**: Settings > Language cycles English → Українська → Polski and saves
  `language` in `config.json`. All `ui.rs` text goes through `tr(Key::…)`; add a
  string by adding one `Key` row with all three texts in `i18n.rs`.
- **Winget install/uninstall** must open a visible PowerShell console with progress,
  and leave it open with `Press Enter to close`. **Injection safety:** the winget
  id is validated by `platform::valid_winget_id` both in the UI (`install_selected` /
  `uninstall_selected`, showing `Key::StInvalidWinget` and refusing to run) and
  again in `winget_window`; the title and id reach PowerShell only via the
  `WINDRUN_TITLE` / `WINDRUN_WINGET_ID` environment variables read by a fixed
  script literal — never interpolate names/ids into the `-Command` string. The
  AppsFolder query in `index.rs` likewise passes its output path via
  `WINDRUN_OUT`. The `valid_http_url` check (http/https only) is applied to the
  remote seed in `sanitize_remote_seed`; a user's own hand-edited config
  catalog is trusted as before.
- **Install/Uninstall search**: both modes show the same search line as Launch and
  reuse `self.query` (cleared on every mode switch). Install filters the
  `config.json` catalog (winget entries and URL entries); Uninstall filters only
  the already loaded winget packages and never reloads while typing. Matching
  uses `matcher::score` on the name, then a substring match on the winget id or
  URL (fixed score 400). An empty query shows everything in original order.
  Selection indexes `install_view` / `uninstall_view`, not the raw lists.
  Uninstall shows 7 rows and Install 8 (`simple_list` `visible` argument).
- **Power timer** accepts HH:MM:SS, clamps the effective countdown to at least 10 s,
  keeps the window open, shows a live countdown, and `Enter` cancels a running timer.
  Logoff/restart/shutdown from the Power menu require a second Enter to confirm.
- **Look and theme**: light/dark always follows
  `HKCU\...\Themes\Personalize\AppsUseLightTheme` (missing value = light) and is
  not a setting. Settings > Theme style cycles every available theme and saves
  its id in `theme_style` in `config.json`. While `theme_style` is absent, the
  look is automatic: Windows 11 on build ≥ 22000, Windows 10 on anything older.
  Themes are data, not code: built-ins `windows10`, `windows11` and `nord`
  live in `src/themes.rs`, and any `%APPDATA%\WindRun\themes\*.json` file adds
  a theme (id = file stem; same id as a built-in overrides it). The `themes\`
  folder is never created locally: only when `config::load` seeds a missing
  `config.json` and the `themes\` subfolder itself is absent are the repo's
  published themes downloaded into it (`themes::download_remote_themes`,
  capped/validated, never overwriting, outcomes logged to `windrun.log`);
  a normal run (config present) never downloads, so deleting `themes\`
  afterwards sticks. The theme list is reloaded on every hotkey show
  (`refresh_theme`) and when Settings opens, so a dropped-in theme appears
  without restarting. All colours
  and corner radii come from `palette(theme, def)` over the resolved
  `ThemeDef`; `ui.rs` must not hard-code colours or radii. Row height (42) and
  gap stay identical in every theme so mode sizes do not depend on the theme.
  The window itself stays rectangular in every theme; only inner elements are
  rounded in rounded themes.
- **Blur** only when Windows transparency is enabled; otherwise solid.
- **Focus loss hides the window** after about 140 ms.

## Configuration and data paths

- Config: `%APPDATA%\WindRun\config.json`. On first startup (file **missing**
  only) it is seeded from
  `https://raw.githubusercontent.com/tyerbBased/windrun/main/Roaming/WindRun/config.json`
  (`config::fetch_remote_default`, 10 s deadline on a worker thread, body
  hard-capped at 256 KB; any failure falls back to the built-in defaults).
  The seed is untrusted network data and is sanitized by
  `config::sanitize_remote_seed`: `gemini.api_key` and `recent` are dropped,
  `provider` is forced to Gemini, invalid hotkeys fall back to defaults, and
  catalog entries are kept only if `platform::valid_winget_id` /
  `valid_http_url` accept them (max 500). A present-but-unparsable config is
  backed up to `config.json.bak` and built-in defaults are used — it is
  **never** silently reseeded. An existing valid config is never overwritten.
- Chats: `%APPDATA%\WindRun\chats.json`
- Index cache: `%LOCALAPPDATA%\WindRun\index.json` (version 3)
- Log: `%LOCALAPPDATA%\WindRun\windrun.log` (rotated once at ~1 MB to
  `windrun.log.bak`; newlines in messages are flattened)
- AppsFolder query cache: `%LOCALAPPDATA%\WindRun\startapps.json` (regenerated)
- Autorun: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `WindRun`,
  pointing at the current exe with `--autostart`.

`config.json` shape:

```json
{
  "gemini": { "api_key": "", "model": "gemini-flash-latest" },
  "language": "en",
  "theme_style": "windows11",
  "hotkeys": { "launch": "Win+Alt+Space", "essentials": "Alt+Space", "chats": "Alt+X",
               "install": "Alt+I", "uninstall": "Alt+U", "settings": "Alt+S",
               "reindex": "Alt+R", "config_folder": "Alt+C", "data_folder": "Alt+D" },
  "openrouter": { "api_key": "", "model": "openai/gpt-4o-mini" },
  "agentrouter": { "api_key": "", "model": "deepseek-v4.1-flash" },
  "openai": { "api_key": "", "model": "gpt-4o-mini" },
  "claude": { "api_key": "", "model": "claude-sonnet-4-5" },
  "deepseek": { "api_key": "", "model": "deepseek-chat" },
  "provider": "gemini",
  "register_autorun": true,
  "recent": [],
  "apps": [
    { "name": "7-Zip", "winget": "7zip.7zip" },
    { "name": "Some site", "url": "https://example.com" }
  ]
}
```

Each `apps` entry needs either `winget` or `url`. `note` is optional.
`language` is `en`, `uk` or `pl`. `theme_style` is a theme id (`windows10`,
`windows11`, `nord`, or a `themes\*.json` file stem); omit it for the automatic
choice. `hotkeys` entries are `[Win+][Ctrl+][Alt+][Shift+]Key`
(missing entries use the defaults, `""` turns one off). `provider` is one of
`gemini`, `openrouter`, `agentrouter`, `openai`, `claude`, `deepseek`; each has
its own `{api_key, model}` block (Gemini's is the legacy `gemini` block).

## Indexing details

- Roots: `%APPDATA%\Microsoft\Windows\Start Menu\Programs` and
  `%PROGRAMDATA%\Microsoft\Windows\Start Menu\Programs` only (nothing else
  is indexed).
- Recurses to depth 8.
- Accepts `.lnk`, `.url`, `.appref-ms`, `.exe`.
- Typing a folder by hand in Launch (`~/Documents`, `desktop`, `documents`,
  `C:\Program Files`, `%USERPROFILE%\Downloads`, any existing path) resolves
  on demand via `folder_row` in `ui.rs` to a `Row::Folder` row; Enter opens
  it via `platform::open_folder` on a worker thread. Not indexed.
- Creates **no folder entries** (folders would shadow equally named apps,
  e.g. the Start Menu "Windows PowerShell" folder breaking split-screen);
  `matcher::search`/`best_match` also skip `folder` entries defensively.
- Deduplicates paths case-insensitively and names case-insensitively.
- Skips `desktop.ini` and shortcuts whose name starts with `uninstall `.
- Adds built-ins: Calculator, Settings, Control Panel, Task Manager, Registry Editor.
- Queries `shell:AppsFolder` through a hidden PowerShell process and caches the JSON.
- Sorts alphabetically and writes the cache. Bump `CACHE_VERSION` when changing the
  entry shape or indexing semantics.

## Build and run (the user does this)

```powershell
Get-Process windrun -ErrorAction SilentlyContinue | Stop-Process -Force
cd C:\Users\PC\launchapp
cargo check                 # fast syntax/type check
cargo build --release       # ~1 minute, LTO
Start-Process .\target\release\windrun.exe
```

If `cargo` is not on `PATH`, use
`& "$env:USERPROFILE\.cargo\bin\cargo.exe"`.

The release executable must not be running during the build; Windows locks the
file. Kill `windrun` first.

If `cargo build --release` says `Finished` in well under a second after new files
were copied in, Cargo considers the binary up to date (copied files can keep an
old timestamp). Refresh the timestamps and rebuild:
`Get-ChildItem src\*.rs | ForEach-Object { $_.LastWriteTime = Get-Date }`.

## Repository and CI

- The source lives in a GitHub repository; `target/` is git-ignored.
- `.github/workflows/ci.yml` runs `cargo check` and `cargo test` on
  `windows-latest` for every push to `main` and every pull request. A green run
  proves the code compiles; it does not prove the UI behaves, so the user still
  tests manually.
- The user is on the free claude.ai plan, so Claude is used in chat only. The user
  pastes CI errors back into the chat. No `@claude` GitHub Action is configured
  (it needs an API key or a paid plan). If that changes, update this section.

## Known rough edges / accepted limitations

- Moving the window by dragging is laggy; the user explicitly accepted this.
- Icons need the `Win32_System_Com` feature of the `windows` crate in Cargo.toml.
  They are 32 px bitmaps (no per-monitor DPI scaling) and are not refreshed
  until restart if an app's icon changes.
- Alt+I, Alt+U, Alt+S and Alt+X are global: while WindRun runs, other programs
  do not receive those combinations (change them in Settings > Hotkeys).
- Alt+Esc is a Windows window-switch shortcut that windows never receive as a key
  event, so it is caught by a low-level keyboard hook on the hotkey thread
  (`keyboard_hook`) and only while the Essentials screen is open and in front;
  the UI then quits via `take_quit_request`. Security software may block hooks.
- Input text width is estimated per character (`glyph_em`), not measured; very
  unusual text may leave extra space at the left of the box.
- The Windows 11 look has no rounded window corners (the frame is stripped and
  the HWND is rectangular); only inner controls are rounded.
- DPI scaling is not specially handled; mode sizes are physical pixels.
- Localization covers everything drawn by `ui.rs`. Still English only: error
  texts from `gemini.rs`/`ai.rs`, the text inside the winget PowerShell windows,
  and the "no target" placeholder. Counts are not pluralized (`Messages: N`).
- The Copy button needs the mouse; the keyboard equivalents are Ctrl+C and
  Ctrl+Shift+C. Chat auto-scroll uses `ScrollHandle::scroll_to_bottom`.
- The uninstall package list is cached for the session; there is no refresh action.
- Startup indexing may briefly run PowerShell for `shell:AppsFolder`.
- Recent/installed fallback lists are resolved once at startup; they do not refresh
  live when apps are installed or removed.
- The app hides on focus loss by design, including when a winget PowerShell window
  takes focus.

## What “done” means for a change

1. The code is internally consistent across all call sites.
2. New config/index fields have serde defaults; cache version is bumped if needed.
3. Blocking calls are off the UI thread.
4. Window size/mode transitions still use the hide → resize → render → show flow.
5. No new dependency or GPUI upgrade was introduced.
6. The user-facing build command is included in the answer.
7. The user is told what to test manually.
8. `CLAUDE.md` and `SKILL.md` were updated and sent in full if the change made
   either of them inaccurate (rule 11).

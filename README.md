# WindRun

A fast, keyboard-first launcher and "essentials" menu for Windows, written in Rust
with [GPUI](https://crates.io/crates/gpui). One borderless window that appears on a
hotkey, resizes itself for each screen and hides as soon as you click away.

Windows only. Licensed under **MIT OR Apache-2.0**.

<p align="center">
  <table>
    <tr>
      <td align="center" valign="top"><img src="docs/images/essentials.png" alt="WindRun Essentials menu (Alt+Space): Launch app, AI chats, Install apps, Uninstall, Settings, Power" width="100%"><br><sub>Essentials — <code>Alt+Space</code></sub></td>
      <td align="center" valign="top"><img src="docs/images/launch.png" alt="WindRun Launch screen (Win+Alt+Space) with search box and app results with icons" width="100%"><br><sub>Launch — <code>Win+Alt+Space</code></sub></td>
    </tr>
    <tr>
      <td align="center" valign="top"><img src="docs/images/power.png" alt="WindRun Power menu: Lock, Sleep, Sign out, Restart, Shut down, Timer" width="100%"><br><sub>Power</sub></td>
      <td align="center" valign="top"><img src="docs/images/power-timer.png" alt="WindRun power timer set to shut down after 30 minutes, with hours, minutes and seconds fields" width="100%"><br><sub>Power timer</sub></td>
    </tr>
    <tr>
      <td align="center" valign="top"><img src="docs/images/ai-chats.png" alt="WindRun AI chats list (Alt+X) with a search box and a saved AgentRouter conversation" width="100%"><br><sub>AI chats — <code>Alt+X</code></sub></td>
      <td align="center" valign="top"><img src="docs/images/ai-chat.png" alt="WindRun AI chat conversation with a user message, an AgentRouter reply with a Copy button, and the follow-up text box" width="100%"><br><sub>AI chat (AgentRouter)</sub></td>
    </tr>
  </table>
</p>

## What's new in 1.4

- **Six AI providers** — Gemini, OpenRouter, AgentRouter, OpenAI, Claude and DeepSeek,
  each with its own API key and model in Settings.
- **Themes are data, not code** — built-in Windows 10, Windows 11 and Nord looks, plus
  any `themes\*.json` file you drop in (see [Themes](#themes)). New themes appear
  without restarting.
- **Nine configurable hotkeys** — added action shortcuts `Alt+R` (reindex),
  `Alt+C` (open config folder) and `Alt+D` (open data folder).
- **Movable text caret** — `←`/`→` (and `Home`/`End`, `Ctrl`+arrows by word) work in
  every search box, the AI reply box and Settings edit fields.
- **Esc goes back everywhere** — the old Back rows are gone from Power and Hotkeys.
- First-run seeding now also downloads the published themes from this repo.

## Features

- Search-as-you-type over Start Menu apps and `shell:AppsFolder` (Store) entries,
  with 32 px Explorer icons. Folders are **not** indexed — but typing a folder by
  hand (`~/Documents`, `desktop`, `C:\Program Files`, any existing path) offers it
  as a row that opens on `Enter`.
- Recent apps when the search is empty; if there is no history yet, the most
  recently installed apps.
- Instant math: type `5*12` and the first row shows `= 60`; `Enter` copies it.
- Split screen: type `calc+paint` and press `Enter` to launch both and tile them
  side by side.
- AI chats with your choice of provider (bring your own API key): multi-message
  conversations, saved locally, with copy buttons. Start one from Launch with
  Right `Shift`+`Enter`.
- Install and uninstall apps through `winget`, in a visible PowerShell window so you
  can watch the progress. The install catalog is a list you edit in `config.json`.
- Nine configurable global hotkeys (see below), a Power menu (lock, sleep, sign out,
  restart, shut down) and a restart/shut down timer with a live countdown.
- Windows 10 / Windows 11 / Nord themes and your own JSON themes, each following
  your Windows light/dark setting and accent colour.
- Interface in English, Українська and Polski.
- Blurred background when Windows transparency is on, solid otherwise.
- Lightweight at autostart: on a `--autostart` boot the registry scan, icon warmup
  and any index rebuild are deferred until the window is first shown, and while
  hidden the process does almost no periodic work.

## Building from source

### Requirements

- Windows 10 or 11.
- [Rust](https://rustup.rs/) with the **MSVC** toolchain. Edition 2024 needs Rust
  1.85 or newer; the current stable release is fine.
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/)
  (2022 or later) with the **Desktop development with C++** workload. It provides
  the MSVC linker and the Windows SDK.
- [Git](https://git-scm.com/) to clone the repository.

To check your setup:

```powershell
rustc --version
cargo --version
rustup show      # the active toolchain should end in -pc-windows-msvc
```

### Build

```powershell
git clone https://github.com/tyerbBased/windrun.git
cd windrun
cargo build --release
```

The executable is `target\release\windrun.exe`. The first build downloads and
compiles GPUI and the other dependencies, so it can take several minutes; later
builds are much faster. Release builds use LTO, so even an incremental release
build takes about a minute.

Optional checks:

```powershell
cargo check     # fast compile check
cargo test      # the unit tests (math and matcher)
```

### Run

```powershell
.\target\release\windrun.exe
```

WindRun starts **hidden**, so nothing appears at first. Press `Win+Alt+Space` to
open the launcher or `Alt+Space` to open the Essentials menu. There is no console
window; if something goes wrong, look at the log (see [Data and logs](#data-and-logs)).

Things to know when running a build from the source folder:

- On first start WindRun registers itself to start with Windows, pointing at the
  exe you ran. Turn that off in **Essentials → Settings → Start with Windows**
  (or set `"register_autorun": false` in `config.json`). If you later move the exe,
  run it once from the new place so the startup entry is updated.
- Only one instance runs at a time; starting a second copy exits immediately.
- Windows locks a running exe, so stop WindRun before rebuilding:

  ```powershell
  Get-Process windrun -ErrorAction SilentlyContinue | Stop-Process -Force
  cargo build --release
  ```

- Global hotkeys are registered at startup. Restart WindRun after rebuilding.
- To quit: open Essentials with `Alt+Space` and press **Alt+Esc**, or stop the
  process as shown above. There is no Quit menu row.

## Using WindRun

### Hotkeys

| Hotkey (default) | Action |
| --- | --- |
| `Win+Alt+Space` | Open / close the launcher |
| `Alt+Space` | Open / close the Essentials menu |
| `Alt+X` | Open / close AI chats |
| `Alt+I` | Open / close Install apps |
| `Alt+U` | Open / close Uninstall |
| `Alt+S` | Open / close Settings |
| `Alt+R` | Reindex apps (action, no screen) |
| `Alt+C` | Open the config folder (action) |
| `Alt+D` | Open the data folder (action) |

All nine are changeable in **Settings → Hotkeys** (press `Enter` on a row to capture
a new combination; `Delete` resets it to the default). A shortcut needs Ctrl, Alt
or Win plus a key; an empty entry in `config.json` turns one off. While the window
is open on another screen, a hotkey switches to its screen; pressed on its own
screen it hides the window. The window also hides by itself when it loses focus.

### Keys inside the window

| Key | Action |
| --- | --- |
| `↑` / `↓` | Move the selection (wraps around at both ends) |
| `Enter` | Open / run the selected row |
| `Tab` | Switch between Launch and Essentials |
| `Esc` | Go back one level, or close the window |
| `Alt+Esc` | Quit WindRun (in Essentials) |
| `1`–`9` | Run that row in Essentials, Settings, Hotkeys and Power (the row shows its number) |
| Right `Shift`+`Enter` | In Launch: ask the AI about the typed text |

The footer at the bottom of every screen shows the keys that work on that screen.
There is no Back row anywhere — `Esc` always goes back.

### Editing text

Every text box (Launch / Install / Uninstall / AI chats searches, the AI reply box
and the Settings API key / model fields) has a real, movable caret:

| Key | Action |
| --- | --- |
| `←` / `→` | Move the caret one character |
| `Ctrl`+`←` / `Ctrl`+`→` | Move by word |
| `Home` / `End` | Start / end of the text |
| `Backspace` / `Delete` | Delete before / at the caret |
| `Ctrl+V` | Paste at the caret |

Typing inserts at the caret, and long text scrolls so the caret stays visible.

### Launch

The default screen. Start typing to search; up to 8 results are shown, each with
its app icon.

- **Launch an app:** select it and press `Enter`. The app is remembered in your
  recents (the last 8 are shown when the search box is empty).
- **Math:** supports `+ - * / ^`, parentheses, unary `+`/`-`, a postfix `%` and
  decimals with `.` or `,`. Example: `(12+8)*3` shows `= 60`. `Enter` copies the result and
  hides the window.
- **Split screen:** `name1+name2`, for example `code+firefox`. If both names match
  an app clearly, the first row becomes a split-screen row and `Enter` launches
  both and tiles them side by side.
- **Open a folder:** type a path such as `~/Documents`, `desktop`, `documents` or
  `C:\Program Files`. If the folder exists it appears as a row; `Enter` opens it
  in Explorer. Nothing is indexed — this resolves only what you typed.
- **Ask the AI:** type a question and press Right `Shift`+`Enter` (see
  [AI chats](#ai-chats)). If what you typed is already a strong app match, `Enter`
  launches the app instead.

### Essentials (`Alt+Space`)

A numbered menu of six items (digits or arrows + `Enter`):

| # | Item | What it does |
| --- | --- | --- |
| 1 | Launch app | Go to the launcher |
| 2 | AI chats | List your saved AI chats |
| 3 | Install apps | Search the winget / URL catalog |
| 4 | Uninstall | Search installed winget packages |
| 5 | Settings | Provider, key, language, theme, hotkeys, startup |
| 6 | Power | Lock, sleep, restart, shut down, timer |

There is no Quit row — press **Alt+Esc** here to exit WindRun.

### Install apps

Type to filter the catalog from `config.json` (the defaults are a few popular apps,
and you can add your own, see [Configuration](#configuration)). Matching looks at
the name first, then at the winget id or URL.

- Entries with a `winget` id run `winget install` in a **visible PowerShell window**.
  It stays open with *Press Enter to close* when it finishes. Ids are validated
  before anything runs, and the id/title are passed to PowerShell as data, never
  interpolated into the command — a catalog or package name containing quotes
  cannot inject commands.
- Entries with a `url` open that address in your browser.

Digits go into the search box here, so there are no number shortcuts.

### Uninstall

Type to filter the packages reported by `winget list` (loaded once per session).
`Enter` runs `winget uninstall` in a visible PowerShell window (with the same
validation as Install).

### Settings

Seven rows, all reachable with `↑`/`↓`, digit keys or `Enter`:

| # | Row | Action |
| --- | --- | --- |
| 1 | AI provider | Cycle Gemini → OpenRouter → AgentRouter → OpenAI → Claude → DeepSeek |
| 2 | API key (for the selected provider) | Edit (stored per provider in `config.json`) |
| 3 | Model (for the selected provider) | Edit (default depends on the provider) |
| 4 | Language | Cycle English → Українська → Polski |
| 5 | Theme style | Cycle every available theme (light/dark always follows Windows) |
| 6 | Hotkeys | Open the shortcut list (see [Hotkeys](#hotkeys)) |
| 7 | Start with Windows | Toggle autorun |

There is no Back row — press `Esc` to return. Reindex and the config/data folders
live on `Alt+R` / `Alt+C` / `Alt+D` now.

When editing a text row: type or paste with `Ctrl+V`, move the caret with the
arrow keys, `Enter` saves and `Esc` cancels.

### Power

| # | Row | Notes |
| --- | --- | --- |
| 1 | Lock | Runs immediately |
| 2 | Sleep | Runs immediately |
| 3 | Sign out | Press `Enter` twice to confirm |
| 4 | Restart | Press `Enter` twice to confirm |
| 5 | Shut down | Press `Enter` twice to confirm |
| 6 | Timer... | Opens the power timer |

**Power timer:** `←` / `→` pick hours, minutes or seconds, `↑` / `↓` change the
value, `Tab` switches between *restart* and *shut down*, and `Enter` starts it. The
countdown stays visible in the window (the shortest effective delay is 10 seconds).
Press `Enter` again to cancel. The timer uses Windows `shutdown.exe`; if you need
to cancel it by hand, run `shutdown /a`.

### AI chats

AI answers are manual and use the provider selected in Settings. Supported
providers, with their default models:

| Provider | Default model | Notes |
| --- | --- | --- |
| Gemini | `gemini-flash-latest` | Key from Google AI Studio |
| OpenRouter | `openai/gpt-4o-mini` | Any OpenRouter model id works |
| AgentRouter | `deepseek-v4.1-flash` | Sends the `claude-cli` user agent the gateway requires |
| OpenAI | `gpt-4o-mini` | ChatGPT API key |
| Claude | `claude-sonnet-4-5` | Anthropic API key |
| DeepSeek | `deepseek-chat` | DeepSeek API key |

Each provider has its own key/model pair, so switching providers keeps both.

1. Create a key with your provider and paste it into
   **Essentials → Settings → API key** (after selecting the provider).
2. In Launch, type your question and press Right `Shift`+`Enter`. This starts a new
   chat. (Without a key, WindRun opens Settings instead.)
3. Type a follow-up in the box at the bottom and press `Enter`. The conversation
   (up to the last 40 messages) is sent each time, so the model keeps context.
4. Copy answers with the **Copy** button, `Ctrl+C` (last answer) or `Ctrl+Shift+C`
   (whole chat). `Esc` goes back to the chat list if you opened the chat from it,
   otherwise to Launch.

If a request fails, your question is put back in the text box and the error is shown.

Saved chats (newest first, up to 200) are listed in **Essentials → AI chats** (or
`Alt+X`): search matches titles and message text; `Enter` opens one and `Delete`
removes it.

> **Privacy:** your messages are sent to the selected provider's API. Your API keys
> (`config.json`) and chats (`chats.json`) are stored as plain text in
> `%APPDATA%\WindRun`. Don't share those files.

### Themes

The look imitates Windows itself, but it is data, not code:

- Built-in themes: `windows10` (square, accent bar), `windows11` (rounded, pill
  indicator) and `nord`.
- Any `%APPDATA%\WindRun\themes\*.json` file adds a theme — the theme id is the
  file name without `.json`, and a file with the same id as a built-in overrides it.
  The list reloads on every hotkey show and when Settings opens, so adding or
  editing a file takes effect without restarting.
- Light and dark always follow your Windows setting; the accent colour comes from
  Windows unless the theme sets its own `accent`. `theme_style` in `config.json`
  stores the chosen theme id; omit it for the automatic choice (Windows 11 look on
  Windows 11, Windows 10 look on anything older).

Example `themes\nord.json` (the shipped starting point):

```json
{
  "name": "Nord",
  "rounded": true,
  "radii": { "row": 8.0, "tile": 6.0, "box": 8.0 },
  "accent": "#88C0D0",
  "dark": {
    "bg": "#2E3440", "alpha": 235, "panel": "#3B4252", "border": "#4C566A",
    "text": "#ECEFF4", "muted": "#9EACBB", "selected": "#434C5E"
  },
  "light": {
    "bg": "#ECEFF4", "alpha": 240, "panel": "#FFFFFF", "border": "#D8DEE9",
    "text": "#2E3440", "muted": "#5E6B7E", "selected": "#D8DEE9"
  }
}
```

`dark` is required; `light` reuses it when omitted. Colours accept `#RRGGBB`.

On a first run (a missing `config.json` is seeded from this repo) the published
themes are downloaded into `themes\` as well. WindRun never creates that folder on
its own during normal runs: delete it and it stays deleted until the next seeding.

## Configuration

`%APPDATA%\WindRun\config.json` is created on first run. When the file is completely
missing, WindRun seeds it from the default config in this repository
(`Roaming/WindRun/config.json` on GitHub, downloaded over HTTPS with a size cap) and
downloads the published themes into `themes\` if that folder is absent.
The downloaded seed is sanitized before use: no API key or recents are inherited,
the provider is forced to Gemini, invalid hotkeys fall back to defaults, and catalog
entries are kept only when their winget id / URL is valid — so a compromised default
file cannot pre-seed executable entries. If your existing `config.json` is present but
unparsable, it is backed up to `config.json.bak` and built-in defaults are used
instead; it is never silently reseeded.

You can edit the file by hand while WindRun is not running (or press `Alt+C`):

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
    { "name": "Some website", "url": "https://example.com" }
  ]
}
```

- `apps` is the Install catalog. Each entry needs either a `winget` id or a `url`;
  `note` is optional. Find winget ids with `winget search <name>`.
- `language` is `en`, `uk` or `pl`.
- `theme_style` is a theme id (`windows10`, `windows11`, `nord`, or a
  `themes\*.json` file stem); omit it for the automatic choice.
- `hotkeys` entries are `[Win+][Ctrl+][Alt+][Shift+]Key`; missing entries use the
  defaults and `""` turns one off.
- `provider` is one of `gemini`, `openrouter`, `agentrouter`, `openai`, `claude`,
  `deepseek`; each has its own `{api_key, model}` block (Gemini's is the legacy
  `gemini` block).
- `recent` is maintained automatically (newest first, at most 12).

### Data and logs

| Path | Contents |
| --- | --- |
| `%APPDATA%\WindRun\config.json` | Settings, API keys, install catalog, recents |
| `%APPDATA%\WindRun\config.json.bak` | Backup of an unparsable config (if any) |
| `%APPDATA%\WindRun\chats.json` | Saved AI chats |
| `%APPDATA%\WindRun\themes\*.json` | Your custom themes (optional) |
| `%LOCALAPPDATA%\WindRun\index.json` | App index cache (use `Alt+R` to refresh) |
| `%LOCALAPPDATA%\WindRun\startapps.json` | Temporary `shell:AppsFolder` query output |
| `%LOCALAPPDATA%\WindRun\windrun.log` | Diagnostic log (rotated at ~1 MB to `windrun.log.bak`) |

Autorun is stored in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` under the
value name `WindRun`, pointing at the current exe with `--autostart`.

## Troubleshooting

- **Nothing appears after starting:** that is normal, it starts hidden. Press
  `Win+Alt+Space`.
- **Hotkeys do nothing:** make sure only one `windrun.exe` is running, and that no
  other program owns the same hotkey (Settings → Hotkeys marks taken ones
  "(in use)"). Check `windrun.log` for the hotkey line.
- **A theme file doesn't show up:** it must parse as a theme (see [Themes](#themes)),
  be a plain `.json` file in `%APPDATA%\WindRun\themes\`, and WindRun reloads the
  list on the next hotkey show or Settings open. A `theme_style` naming a removed
  theme falls back to the Windows 11 look.
- **`cargo build` fails with "failed to remove file":** `windrun.exe` is still
  running. Stop it first (see [Run](#run)).
- **Build finishes instantly after you changed files:** the timestamps may be old.
  Refresh them and rebuild:
  `Get-ChildItem src\*.rs | ForEach-Object { $_.LastWriteTime = Get-Date }`
- **Blur does not follow a Windows setting change:** transparency is decided when
  the window is created; restart WindRun. Light/dark and accent colour are re-read
  every time a hotkey opens the window.
- **Install/uninstall does nothing or says "Invalid winget id":** these need
  `winget` (App Installer from the Microsoft Store) to be available in PowerShell,
  and the entry's id must be a plain winget id (letters/digits/`. _ - +`).
- **Window appears on the wrong monitor:** the window centers on the monitor under
  the mouse cursor by design.

## Known limitations

- Windows only.
- Window sizes are fixed pixel sizes; display scaling above 100% is not specially
  handled.
- The window hides whenever it loses focus, including when a winget PowerShell
  window takes focus.
- Icons are fetched in the background and cached for the session; if an app's icon
  changes, restart WindRun to see the new one.
- The uninstall list is loaded once per session and has no refresh action.
- `Alt+I`, `Alt+U`, `Alt+S`, `Alt+X`, `Alt+R`, `Alt+C` and `Alt+D` are global while
  WindRun runs; other programs will not receive those combinations (change them in
  Settings → Hotkeys). `Alt+Esc` in Essentials is caught by a low-level keyboard
  hook; security software may block hooks.
- Some messages are still English only: AI/network error texts and the text inside
  the winget PowerShell windows.
- Text width in input boxes is estimated, not measured; unusual text may leave
  extra space at the left of the box.

## Project layout

| File | Purpose |
| --- | --- |
| `src/main.rs` | Bootstrap, window creation, single instance |
| `src/ui.rs` | State, keyboard handling and rendering for all modes |
| `src/modes.rs` | `Mode` enum, window sizes and titles |
| `src/platform.rs` | Win32: hotkeys, show/hide, launching, split screen, winget, power, registry |
| `src/index.rs` | Start Menu and AppsFolder indexing with cache |
| `src/matcher.rs` | Fuzzy ranking |
| `src/math.rs` | Arithmetic evaluator |
| `src/ai.rs` | AI providers (Gemini, OpenRouter, AgentRouter, OpenAI, Claude, DeepSeek) |
| `src/gemini.rs` | Gemini REST request |
| `src/themes.rs` | Built-in and user (`themes\*.json`) theme definitions |
| `src/chats.rs` | Saved chats (`chats.json`) |
| `src/config.rs` | JSON config, first-run seeding, paths |
| `src/i18n.rs` | All user-visible strings (English, Ukrainian, Polish) |

## Contributing

Issues and pull requests are welcome. CI runs `cargo check` and `cargo test` on
Windows for every push to `main` and every pull request.

The repository also contains notes for editing it with an AI assistant:

- `CLAUDE.md`: project context, architecture and invariants.
- `SKILL.md`: a safe-editing playbook.
- `AI_WORKFLOW.md`: what to attach, how to apply edits, how to build and test.

## License

Dual-licensed under either of

- MIT license ([LICENSE-MIT](LICENSE-MIT))
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))

at your option.

# WindRun

A fast, keyboard-first launcher and "essentials" menu for Windows, written in Rust
with [GPUI](https://crates.io/crates/gpui). One borderless black-and-white window
(Windows 10 style, with optional acrylic blur) that appears on a hotkey, resizes for
each screen and hides as soon as you click away.

Windows only. Licensed under **MIT OR Apache-2.0**.

## Features

- Search-as-you-type over Start Menu apps, folders and `shell:AppsFolder` entries
  (apps are always listed before folders).
- Recent apps when the search is empty; if there is no history yet, the most
  recently installed apps.
- Instant math: type `5*12` and the first row shows `= 60`; `Enter` copies it.
- Split screen: type `calc+paint` and press `Enter` to launch both and tile them
  side by side.
- AI chats with Google Gemini (bring your own API key): multi-message conversations,
  saved locally, with copy buttons.
- Install and uninstall apps through `winget`, in a visible PowerShell window so you
  can watch the progress. The install catalog is a list you edit in `config.json`.
- Power menu (lock, sleep, sign out, restart, shut down) and a restart/shut down
  timer with a live countdown.
- Interface in English, Українська and Polski.
- Blurred background when Windows transparency is on, solid otherwise.

## How to install

Install WindRun via `winget`:

```powershell
winget install tyerbBased.WindRun
```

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
- To quit: **Essentials → Quit WindRun**, or stop the process as shown above.

## Using WindRun

### Hotkeys

| Hotkey | Action |
| --- | --- |
| `Win+Alt+Space` | Open / close the launcher |
| `Alt+Space` | Open / close the Essentials menu |

These two are fixed. The window hides by itself when it loses focus.

### Keys inside the window

| Key | Action |
| --- | --- |
| `↑` / `↓` | Move the selection (wraps around at both ends) |
| `Enter` | Open / run the selected row |
| `Tab` | Switch between Launch and Essentials |
| `Esc` | Go back one level, or close the window |
| `1`–`9` | Run that row in Essentials, Settings and Power (the row shows its number) |
| Right `Shift`+`Enter` | In Launch: ask the AI about the typed text |

The footer at the bottom of every screen shows the keys that work on that screen.

### Launch

The default screen. Start typing to search; up to 8 results are shown.

- **Launch an app:** select it and press `Enter`. The app is remembered in your
  recents (the last 8 are shown when the search box is empty).
- **Math:** supports `+ - * / ^`, parentheses, unary `+`/`-`, a postfix `%` and
  decimals with `.` or `,`. Example: `(12+8)*3` shows `= 60`. `Enter` copies the result and
  hides the window.
- **Split screen:** `name1+name2`, for example `code+firefox`. If both names match
  an app clearly, the first row becomes a split-screen row and `Enter` launches
  both and tiles them side by side.
- **Ask the AI:** type a question and press Right `Shift`+`Enter` (see
  [AI chats](#ai-chats)). If what you typed is already a strong app match, `Enter`
  launches the app instead.

### Essentials (`Alt+Space`)

A numbered menu:

| # | Item | What it does |
| --- | --- | --- |
| 1 | Launch app | Go to the launcher |
| 2 | AI chats | List your saved AI chats |
| 3 | Install apps | Search the winget / URL catalog |
| 4 | Uninstall | Search installed winget packages |
| 5 | Settings | Keys, language, startup, reindex, folders |
| 6 | Power | Lock, sleep, restart, shut down, timer |
| 7 | Quit WindRun | Exit the program |

### Install apps

Type to filter the catalog from `config.json` (the defaults are a few popular apps,
and you can add your own, see [Configuration](#configuration)). Matching looks at
the name first, then at the winget id or URL.

- Entries with a `winget` id run `winget install` in a **visible PowerShell window**.
  It stays open with *Press Enter to close* when it finishes.
- Entries with a `url` open that address in your browser.

Digits go into the search box here, so there are no number shortcuts.

### Uninstall

Type to filter the packages reported by `winget list` (loaded once per session).
`Enter` runs `winget uninstall` in a visible PowerShell window.

### Settings

| # | Row | Action |
| --- | --- | --- |
| 1 | Gemini API key | Edit (stored in `config.json`) |
| 2 | Gemini model | Edit (default `gemini-flash-latest`) |
| 3 | Language | Cycle English → Українська → Polski |
| 4 | Start with Windows | Toggle autorun |
| 5 | Reindex apps | Rebuild the app index now |
| 6 | Open config folder | Opens `%APPDATA%\WindRun` |
| 7 | Open data folder | Opens `%LOCALAPPDATA%\WindRun` |
| 8 | Back | Return to Essentials |

When editing a text row: type or paste with `Ctrl+V`, `Backspace` deletes, `Enter`
saves and `Esc` cancels.

### Power

| # | Row | Notes |
| --- | --- | --- |
| 1 | Lock | Runs immediately |
| 2 | Sleep | Runs immediately |
| 3 | Sign out | Press `Enter` twice to confirm |
| 4 | Restart | Press `Enter` twice to confirm |
| 5 | Shut down | Press `Enter` twice to confirm |
| 6 | Timer... | Opens the power timer |
| 7 | Back | Return to Essentials |

**Power timer:** `←` / `→` pick hours, minutes or seconds, `↑` / `↓` change the
value, `Tab` switches between *restart* and *shut down*, and `Enter` starts it. The
countdown stays visible in the window (the shortest effective delay is 10 seconds).
Press `Enter` again to cancel. The timer uses Windows `shutdown.exe`; if you need
to cancel it by hand, run `shutdown /a`.

### AI chats

AI answers are manual and use Google Gemini.

1. Create a key at <https://aistudio.google.com/apikey> and paste it into
   **Essentials → Settings → Gemini API key**.
2. In Launch, type your question and press Right `Shift`+`Enter`. This starts a new
   chat. (Without a key, WindRun opens Settings instead.)
3. Type a follow-up in the box at the bottom and press `Enter`. The conversation
   (up to the last 40 messages) is sent each time, so the model keeps context.
4. Copy answers with the **Copy** button, `Ctrl+C` (last answer) or `Ctrl+Shift+C`
   (whole chat). `Esc` goes back.

If a request fails, your question is put back in the text box and the error is shown.

Saved chats (newest first, up to 200) are listed in **Essentials → AI chats**: `Enter`
opens one and `Delete` removes it.

> **Privacy:** your messages are sent to Google's Gemini API. Your API key
> (`config.json`) and chats (`chats.json`) are stored as plain text in
> `%APPDATA%\WindRun`. Don't share those files.

## Configuration

`%APPDATA%\WindRun\config.json` is created on first run. You can edit it by hand
while WindRun is not running (or use **Settings → Open config folder**):

```json
{
  "gemini": { "api_key": "", "model": "gemini-flash-latest" },
  "language": "en",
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
- `provider` is `gemini`. Other values (`openrouter`, `deepseek`, `openai`) are
  reserved and not implemented yet.
- `recent` is maintained automatically (newest first, at most 12).

### Data and logs

| Path | Contents |
| --- | --- |
| `%APPDATA%\WindRun\config.json` | Settings, API key, install catalog, recents |
| `%APPDATA%\WindRun\chats.json` | Saved AI chats |
| `%LOCALAPPDATA%\WindRun\index.json` | App index cache (use **Reindex apps** to refresh) |
| `%LOCALAPPDATA%\WindRun\startapps.json` | Temporary `shell:AppsFolder` query output |
| `%LOCALAPPDATA%\WindRun\windrun.log` | Diagnostic log |

Autorun is stored in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` under the
value name `WindRun`.

## Troubleshooting

- **Nothing appears after starting:** that is normal, it starts hidden. Press
  `Win+Alt+Space`.
- **Hotkeys do nothing:** make sure only one `windrun.exe` is running, and that no
  other program owns the same hotkey. Check `windrun.log` for the hotkey line.
- **`cargo build` fails with "failed to remove file":** `windrun.exe` is still
  running. Stop it first (see [Run](#run)).
- **Build finishes instantly after you changed files:** the timestamps may be old.
  Refresh them and rebuild:
  `Get-ChildItem src\*.rs | ForEach-Object { $_.LastWriteTime = Get-Date }`
- **Blur does not follow a Windows setting change:** the theme is read once at
  startup; restart WindRun.
- **Install/uninstall does nothing:** these need `winget` (App Installer from the
  Microsoft Store) to be available in PowerShell.

## Known limitations

- Windows only.
- Window sizes are fixed pixel sizes; display scaling above 100% is not specially
  handled.
- The window hides whenever it loses focus, including when a winget PowerShell
  window takes focus.
- The uninstall list is loaded once per session and has no refresh action.
- Only Gemini is implemented as an AI provider.
- Some messages are still English only: AI/network error texts and the text inside
  the winget PowerShell windows.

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
| `src/ai.rs` | AI provider dispatch and chat message types |
| `src/gemini.rs` | Gemini REST request |
| `src/chats.rs` | Saved chats (`chats.json`) |
| `src/config.rs` | JSON config and paths |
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

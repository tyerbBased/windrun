# Using Claude to edit WindRun

This guide is for you, not for the model. It explains what to give Claude, how to
apply the answer, and how to build and test the result.

Claude.ai cannot access your disk, run `cargo`, or test the app. It can only read
what you attach or paste and return code. Treat its answer as a patch source, not
as a verified build.

## 1. What to attach

For every new chat, attach or paste:

1. `CLAUDE.md` — project context and rules. This is the most important file.
2. `SKILL.md` — editing playbook and output format.
3. Only the source files needed for the task.

Do not attach the whole repository unless the task truly spans everything. Free
Claude has a limited context window, and large unrelated files make it slower and
more likely to lose details.

### File bundles by task

| Task | Attach these files |
| --- | --- |
| Search, results, recents, math row, split row, footer | `src/ui.rs`, `src/matcher.rs`, `src/math.rs` |
| Arrow keys, number keys, Esc/Tab, keyboard behavior | `src/ui.rs`, `src/modes.rs` |
| New screen/mode, resize a mode | `src/modes.rs`, `src/ui.rs`, `src/platform.rs` |
| Hotkeys, show/hide, focus, frame, blur, centering | `src/platform.rs`, `src/main.rs`, `src/modes.rs` |
| App launching, split-screen tiling, winget, power, autorun | `src/platform.rs`, `src/ui.rs` |
| Install catalog, config schema, settings persistence | `src/config.rs`, `src/ui.rs` |
| Indexing, what appears in search, cache | `src/index.rs`, `src/matcher.rs` |
| Gemini request or AI card | `src/gemini.rs`, `src/ui.rs`, `src/config.rs` |
| Text/i18n | `src/i18n.rs`, `src/ui.rs` |
| README/docs | `README.md` plus the source file being documented |

`src/ui.rs` is the largest file. For UI-only changes, send it alone. For a change
that crosses UI and Win32, send `ui.rs` and `platform.rs` together, but expect a
long answer.

## 2. Starter prompt

Copy this into a new chat and fill in the task:

```text
You are editing WindRun, a Windows-only Rust + GPUI 0.3.0 launcher.

Read CLAUDE.md and SKILL.md first and follow them exactly.
- Do not build or test; I will do that locally.
- Do not add dependencies or upgrade GPUI.
- Return complete modified files, not diffs or snippets, unless I ask otherwise.
- Keep all existing behavior unless my task explicitly changes it.
- Do not claim the code was compiled or tested.

Task:
<describe the feature or bug in one or two paragraphs>

Files attached:
<list the files>

Constraints:
<any specific behavior, size, key binding, or wording>

Before writing code, list the files and functions you will change and ask for any
missing file.
```

For a bug, add:

```text
Observed behavior:
Expected behavior:
Steps to reproduce:
Exact cargo error (if any):
```

Paste the full compiler error, including the `--> src/file.rs:line:column` line.
Do not summarize it.

## 3. Keeping the answer usable

### Ask for full files

The default output should be the complete contents of each changed file. That is
what you can save directly.

### If Claude hits its output limit

Free Claude may truncate a 1,300-line file such as `ui.rs`. If that happens, do not
accept a half-file. Ask for one of these instead:

```text
The full file is too long for one answer. Give me exact search/replace blocks:
for each edit, show 5 lines of unchanged context before and after, the old block,
and the new block. Do not use line numbers.
```

Then apply each block manually with a text editor. Alternatively, ask Claude to
split the same file into two consecutive messages: "part 1 of 2, do not summarize,
continue exactly where you stopped in the next message."

### Verify before saving

- The answer starts at the first line of the file (imports), not mid-file.
- The answer ends with the last closing brace.
- There are no `...`, `// unchanged`, or "rest of the file" placeholders.
- No new crate appears in `Cargo.toml` unless you approved it.
- The answer includes a build command and manual test list.

## 4. Apply the edit safely

The project lives in a Git repository, so Git is your backup. Commit a working
baseline before applying an answer, then after each accepted change:

```powershell
cd C:\Users\PC\launchapp
git diff
```

To undo a bad answer for one file: `git restore src\ui.rs`.

If you prefer no Git, copy the file before overwriting:

```powershell
Copy-Item src\ui.rs src\ui.rs.bak
```

Keep backups out of the build: `.bak` files are ignored by Cargo, but delete them
when you are done.

## 5. Build and run

Always stop the running app first. Windows locks `target\release\windrun.exe`
while it is running, so the build will fail with "failed to remove file".

```powershell
Get-Process windrun -ErrorAction SilentlyContinue | Stop-Process -Force
cd C:\Users\PC\launchapp

cargo check
cargo build --release
Start-Process "C:\Users\PC\launchapp\target\release\windrun.exe"
```

- `cargo check` is the fast pass. Fix its errors before doing a release build.
- `cargo build --release` takes about 1 minute because of LTO.
- If `cargo` is not recognized, use:
  `& "$env:USERPROFILE\.cargo\bin\cargo.exe" check`

For quick iteration you can use a debug build instead:

```powershell
cargo build
Start-Process "C:\Users\PC\launchapp\target\debug\windrun.exe"
```

Use the release build for normal daily use and for autorun. Autorun points to
`target\release\windrun.exe`, so a release rebuild is enough; you do not need to
re-register it.

Optional formatting after a large edit:

```powershell
cargo fmt
```

## 6. When the build fails

1. Copy the **first** error block only, including the file, line, and column.
2. Send it back to the same chat with the relevant file attached.
3. Ask for a minimal fix, not a rewrite.
4. Re-run `cargo check`.

Useful opening line:

```text
cargo check failed. Fix only this error first, keep the rest of the file intact,
and return the complete file. Error:
<paste full error>
```

Common causes:

- A new enum variant was added but one `match` was not updated.
- A new struct field was added but not initialized in `new` or `Default`.
- A GPUI 0.3 API was replaced with a newer-version API.
- A `windows` 0.101 call uses the wrong argument type or `Option`.
- A blocking call was placed inside `on_key`, causing a borrow panic at runtime
  rather than a compile error.
- The release exe was still running, so Cargo could not replace it.

## 7. Manual test checklist

Run these after a build, especially after UI or window changes:

- `Win+Alt+Space` opens Launch, centered, at 720x480, with no white flash.
- `Alt+Space` opens Essentials at 420x414.
- `Esc` closes Launch/Essentials; `Esc` goes back one level elsewhere.
- Clicking another window hides WindRun.
- Typing filters apps; apps appear before folders.
- Empty query shows recents, or latest installed apps if there is no history.
- `5*12` shows `= 60`; Enter copies it.
- `calc+paint` shows a split row; Enter tiles both windows.
- Arrow Up/Down wraps at both ends in every menu.
- Number keys `1`–`9` activate the matching row in Essentials, Settings and Power
  (in Install and Uninstall, digits are typed into the search line).
- Settings: edit Gemini key/model, Ctrl+V paste works, Enter saves.
- Power timer: Left/Right selects a field, Up/Down changes it, Enter starts and
  does not hide the window, Enter again cancels.
- Winget install/uninstall opens a visible PowerShell window with progress and
  leaves it open with "Press Enter to close".
- Right Shift+Enter starts an AI chat only when the text is not a strong app
  match (it opens Settings if no API key is set).
- Blur appears only when Windows transparency is enabled.
- All four window edges are clean; no native caption or blurred frame remains.

## 8. Files and folders you may need

| Path | What it is |
| --- | --- |
| `C:\Users\PC\launchapp` | Project root |
| `target\release\windrun.exe` | Release executable used by autorun |
| `target\debug\windrun.exe` | Fast debug executable |
| `%APPDATA%\WindRun\config.json` | User config, Gemini key/model, catalog, recents |
| `%LOCALAPPDATA%\WindRun\index.json` | App index cache |
| `%LOCALAPPDATA%\WindRun\windrun.log` | Runtime log |
| `%LOCALAPPDATA%\WindRun\startapps.json` | Temporary `shell:AppsFolder` query output |

Reset behavior without losing code:

```powershell
# Reset config (key, catalog, recents, autorun flag)
Rename-Item "$env:APPDATA\WindRun\config.json" "config.json.bak"

# Force a fresh app index
Remove-Item "$env:LOCALAPPDATA\WindRun\index.json" -ErrorAction SilentlyContinue
```

Then start the app. Reindexing also runs from Essentials → Settings → Reindex apps.

## 9. Troubleshooting quick answers

**Build says the exe is locked**

```powershell
Get-Process windrun -ErrorAction SilentlyContinue | Stop-Process -Force
```

**Hotkeys do nothing**

- Check that only one `windrun.exe` is running.
- Look at `%LOCALAPPDATA%\WindRun\windrun.log` for the hotkey registration line.
- Another app may own `Win+Alt+Space` or `Alt+Space`; close it or change the binding.
- Global hotkeys are registered only at startup, so restart the app after a rebuild.

**App starts hidden and never appears**

That is expected: it starts hidden by design. Use `Win+Alt+Space` or `Alt+Space`.
If hotkeys fail, kill the process and restart it.

**Changes do not appear**

You are probably running the old release exe. Stop it, rebuild, and start the new
one. Starting a second copy while the first is running exits immediately because of
the single-instance mutex.

**Blur setting changed in Windows but the app did not**

The theme is read once at startup. Restart WindRun after changing Windows
transparency.

**A scheduled shutdown/restart is still pending**

The Power timer uses Windows `shutdown.exe`. Cancel it with:

```powershell
shutdown /a
```

## 10. What to ask Claude to avoid

- “Rewrite the project.”
- “Upgrade GPUI.”
- “Add a web UI.”
- “Refactor `ui.rs` into components.”
- “Use a newer GPUI example you know.”

These invite large, unbuildable changes. Ask for the specific behavior instead:
“Add a refresh action to the Uninstall list,” “make the timer remember the last
value,” “show the full path in the footer,” etc.

## 11. Recommended workflow

1. One task per chat.
2. Attach `CLAUDE.md`, `SKILL.md`, and the task files.
3. Ask for the plan first.
4. Ask for complete files.
5. Save, `cargo check`, fix the first error if needed.
6. `cargo build --release`.
7. Run the manual checklist.
8. Start a fresh chat when the current one gets long.

This keeps each answer small enough for the free plan and gives you a known-good
release to fall back to.

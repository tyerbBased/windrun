---
name: windrun-editor
description: Safely edit WindRun, a Rust + GPUI 0.3.0 Windows launcher, without building or testing. Use for feature additions, UI changes, keyboard behavior, Win32 integration, configuration, ranking, and bug fixes in this codebase.
---

# WindRun editor skill

Use this skill when the user asks you to change WindRun. The user is working
through claude.ai, cannot run builds or tests from the chat, and will copy your
output back into the local project.

Read `CLAUDE.md` first. It is the authoritative project context. This file is the
editing playbook.

## 1. Start-of-task protocol

Before writing code:

1. Identify which mode/feature the request touches.
2. List the files you need. If the user attached them, read them fully. If a needed
   file is missing, ask for it before editing.
3. Map the existing symbols you will touch: struct fields, `Mode` variants, `UiEvent`
   variants, helper functions, and call sites.
4. State a short plan: files, functions, and whether the change is local or
   cross-module.
5. Make the smallest coherent change. Do not refactor unrelated code.
6. Decide whether `CLAUDE.md` or `SKILL.md` will need an update (section 9). If a
   doc needs the new facts, plan to send it complete with the code.

If the request is ambiguous, ask one focused question. Do not guess at visual
requirements or keyboard bindings.

## 2. Files to request for each kind of task

Always request `CLAUDE.md`. Then:

| Task | Files to request |
| --- | --- |
| Launch search, results, recents, math row, split row, footer | `src/ui.rs`, `src/matcher.rs`, `src/math.rs` |
| Keyboard behavior, arrow wrap, number keys, Esc/Tab | `src/ui.rs`, `src/modes.rs` |
| Global shortcuts / Hotkeys screen | `src/platform.rs`, `src/ui.rs`, `src/config.rs`, `src/i18n.rs`, `src/modes.rs` |
| New screen/mode or resize | `src/modes.rs`, `src/ui.rs`, `src/platform.rs` |
| Window show/hide, hotkeys, focus, frame, blur, centering | `src/platform.rs`, `src/main.rs`, `src/modes.rs` |
| App launching, split-screen tiling, winget, power, autorun | `src/platform.rs`, `src/ui.rs` |
| Install catalog, config schema, settings persistence | `src/config.rs`, `src/ui.rs` |
| Install/Uninstall list, search or sizes | `src/ui.rs`, `src/modes.rs`, `src/matcher.rs` |
| Indexing rules, search contents, cache | `src/index.rs`, `src/matcher.rs` |
| AI request, AI chats, AI providers | `src/ai.rs`, `src/gemini.rs`, `src/chats.rs`, `src/ui.rs`, `src/config.rs` |
| Text only / i18n / new language | `src/i18n.rs`, `src/ui.rs`, `src/config.rs`, `src/modes.rs` |
| README or docs | `README.md`, relevant source file |

For a large change, request files in two passes rather than asking for the whole
repository. `src/ui.rs` is the biggest file; handle it alone when possible.

## 3. Editing rules

### Rust and GPUI 0.3.0

- Use the existing GPUI API style: `div()`, `.flex()`, `.child(...)`, `px(...)`,
  `rgb(...)`, `rgba(...)`, `Context<Self>`, `Window`, `AnyElement`.
- `cx.notify()` after any state change that affects rendering.
- `on_key_down(cx.listener(Self::on_key))` is attached once on the root element.
- `cx.spawn(async move |this, cx| { ... })` is used for the UI pump: 15 ms while
  visible, 50 ms while hidden and idle, with cheap atomic/channel pre-checks
  before `this.update(...)` — the closure only runs when something changed or
  the window is visible. Keep that structure; do not go back to unconditional
  per-tick UI work.
- Do not upgrade GPUI. Do not use APIs from newer GPUI versions.
- Prefer `Vec<usize>` indices into `entries` over cloning `AppEntry` values in state.
- `Row` and `Mode` are small enums. Keep match arms exhaustive when adding variants.

### Windows and Win32

- `windows` crate is version 0.101. Match its signatures and `PCWSTR`/`HWND` types.
- Use the existing `wide()` helper for UTF-16 strings.
- Never run `ShellExecuteW`, `Command::status/spawn/output`, PowerShell, or winget
  inside a GPUI key handler. Spawn a thread and send results through `UiEvent`.
- Keep `CREATE_NO_WINDOW` for background commands and `CREATE_NEW_CONSOLE` for
  visible winget PowerShell windows.
- Never interpolate names, ids or paths into a PowerShell `-Command` string.
  Validate winget ids with `platform::valid_winget_id` and pass values via
  environment variables (`WINDRUN_TITLE`, `WINDRUN_WINGET_ID`, `WINDRUN_OUT`)
  read by a fixed script literal. The remote config seed is sanitized in
  `config::sanitize_remote_seed` — keep new seed fields out of it unless they
  are validated there too.
- Always close registry handles. Handle missing values and `ERROR_NO_MORE_ITEMS`.
- Do not introduce `unwrap()` on user/system data. Prefer `Option`, `Result`, or a
  graceful skip.

### Config and cache compatibility

- New `Config` or `Gemini` fields need `#[serde(default)]` and a default value.
- New `AppEntry` fields need `#[serde(default)]`.
- If the index cache shape or indexing semantics change, bump `CACHE_VERSION`.
- Keep `config.json` human-editable and backward compatible.
- Save config with `Config::save()` after changing persisted settings.

### Window lifecycle

- Never call `ShowWindow`/`SetWindowPos(...SWP_SHOWWINDOW...)` directly from a key
  handler or from `switch_mode`.
- Use the existing flow: hide → apply size on a worker thread after 15 ms → wait
  ~45 ms → `show_centered(mode)`.
- Hotkey-opened modes go through `PENDING_MODE` / `PENDING_SHOW`; the UI switches
  mode and renders before `show_centered`.
- Keep the window a single `WindowKind::PopUp` with `titlebar: None` and the frame
  stripped. Do not reintroduce native decorations.
- Sizes live in `Mode::size()`.

## 4. Common recipes

### Add an item to an existing menu

Touch points:

- The item array in `WindRun::body` for that mode.
- The selection count in `WindRun::on_key` (`step(..., N)`).
- The number-key bounds (`if index < N`). Only Essentials, Settings, Hotkeys and
  Power have number keys; Install, Uninstall and Chats are search lists and do not.
- The activation function (`activate_essentials`, `activate_setting`,
  `activate_power_selection`, or the mode’s `*_selected` function).
- The footer hint in `WindRun::footer`.
- The mode size if the list no longer fits (usually `simple_list` scrolls, but
  check the window height).

Menu counts today: Essentials 6 (no Quit row; Alt+Esc quits), Settings 9
(all with number keys, no Back row), Hotkeys 7 (6 actions + Back), Power 7, PowerTimer 3
fields. The Chats list is a search list (`chats_view`, `recompute_chats`) with no
number keys.

Every visible string needs a `Key` row in `i18n.rs` with English, Ukrainian and
Polish text; use `self.tr(Key::…)` in `ui.rs`, never a literal.

### Add a new mode

Touch points:

1. `src/modes.rs`: add the variant, `index`, `from_index`, `size`, `title`.
2. `src/ui.rs`: `switch_mode` arm, `on_key` arm, `body` arm, `footer` hint,
   header shortcut text if needed.
3. `src/platform.rs`: only if the mode needs a special hotkey or OS action.
4. `src/main.rs`: only if the initial mode/size changes.
5. `README.md`: document the feature.

Keep `Mode::index` and `from_index` in sync. Do not reorder existing indices unless
you update both functions.

### Change Launch row icons

- Icons come from `platform::icon_png` (worker thread) → `UiEvent::Icon` → `WindRun::icons`;
  `rows_view` draws the image or the letter fallback. Keep tile size 32 so the 42 px row
  height (which `Mode::size()` depends on) does not change.

### Change a searchable list (Install / Uninstall / Chats)

- State: `install` / `packages` hold the data; `install_view` / `uninstall_view`
  hold filtered indices; `install_sel` / `uninstall_sel` index the *view*.
- After any change to the data or to `self.query`, call `recompute_install()` or
  `recompute_uninstall()`; they also reset the selection to 0.
- Key handling: up/down use `step(..., view.len())`, Enter activates, everything
  else goes through `edit_query(event, cx)`, which returns true when the query
  changed. Do not add number keys here: digits belong to the search text.
- Chats works the same way with `chats_view` / `recompute_chats`; its "target"
  is all message text joined, so a query also finds words inside a chat.
- Ranking lives in `rank_items` (name score first, then id/URL substring).
- Every text box must clip long input around its caret: use
  `fit_cursor(text, cursor, size_px, max_px)` and a `caret(...)`; never render raw
  `self.query` in a box. Caret movement/edits go through `handle_cursor_key`,
  `insert_at_cursor`, `backspace_at_cursor`, `delete_at_cursor`.
- Visible rows are the `visible` argument of `simple_list`; if the window height
  or header changes, recheck that the last row is not clipped.
- Header search line: `WindRun::header` matches on the mode and passes the
  placeholder from `i18n.rs` (`Key::Search…Placeholder`).

### Add a settings row

Touch points:

- `Config` / `Gemini` field with serde default.
- `WindRun::body` Settings rows vector.
- `WindRun::activate_setting` match index.
- `WindRun::on_key` Settings `step(..., N)` and `number_key` bound.
- If editable text: extend `SettingsField`, the edit buffer handling in `on_key`,
  and the value rendering in `body`.
- If persisted: call `self.config.save()`.

Settings edit fields already support Ctrl+V, Backspace, Enter to save, Esc to cancel.

### Change colours, radii or the Windows 10/11 look

- Everything visual comes from `palette(theme, def)` in `src/ui.rs` over a
  `themes::ThemeDef` (colours, accent, `r_row`/`r_tile`/`r_box`, `rounded`).
  Add a field there instead of a literal in a render function. Themes are
  data: built-ins in `src/themes.rs` plus user files in
  `%APPDATA%\WindRun\themes\*.json` (id = file stem, same id overrides).
  `themes\` is downloaded from the GitHub repo only when `config::load` seeds
  a missing `config.json` and `themes\` itself is absent
  (`themes::download_remote_themes`, failures logged); never create it
  locally, and a normal run (config present) never re-downloads.
- `selection_bar` draws the row indicator; row height 42 and `gap_1` must not
  change per theme, because `Mode::size()` is tuned to them.
- Light/dark is `Theme.dark` (Windows setting); do not add a dark/light setting.
- The theme choice is `Config.theme_style` (`Option<String>` id, `None` =
  automatic by Windows build). Do not make the HWND itself rounded.

### Change search ranking or ordering

- Scoring: `src/matcher.rs::score`.
- Result order: `src/matcher.rs::search`.
- Empty-query behavior: `src/ui.rs::recompute`.
- Split detection: `src/ui.rs::find_split`.
- There are no folder entries (`index.rs` never creates them; search also
  skips `folder` defensively) — folders shadowed equally named apps in
  split-screen. Keep the `limit` parameter.
- Do not change the meaning of scores without checking `find_split` (≥ 500) and the
  Gemini “strong app” threshold (≥ 850).

### Add a background operation

- Add a `UiEvent` variant.
- Spawn a thread, do the blocking work, send the result through `self.tx`.
- Handle the variant in `WindRun::handle_event`, set state, call `cx.notify()`.
- Set `status`/`busy` while running and clear them when done.

### Add a launch source

- `src/index.rs`: add entries with `name`, `target`, `kind`, `folder`.
- Extend `LaunchKind` only if the launch mechanism is new; update
  `platform::launch` match.
- Deduplicate by target/name and keep the cache version correct.
- Keep built-ins and alphabetical sorting.

### Add an AI provider (OpenRouter, DeepSeek, ChatGPT)

- Write `src/<provider>.rs` with `ask(api_key, model, &[ChatMessage]) -> Result<String, String>`
  (map `Role::Assistant` to that API's assistant role).
- Add its key/model fields to `Config` with `#[serde(default)]`.
- Replace the provider's "not available yet" arm in `ai::ask` and its `Err` arm
  in `WindRun::credentials`.
- Add Settings rows (see "Add a settings row") and a way to pick `Config.provider`.
  Do not change `Chat`, `chats.json` or the conversation view.

### Add a language

- Add a `Lang` variant and extend `Lang::next` / `native_name` in `src/i18n.rs`.
- Add a third text to **every** `strings!` row (the macro will not compile
  otherwise) and keep `{}` placeholders in the same places.

### Change the window frame or blur

- Frame: `src/platform.rs::remove_window_frame`.
- Blur decision: `src/main.rs` (`WindowBackgroundAppearance`) and
  `src/ui.rs::render` (background alpha).
- Theme values: `platform::Theme::read`.
- Do not remove the frame-stripping call; it is what eliminates the native blur
  border on all edges.
- Blur only when `EnableTransparency == 1`.

### Add or change a keyboard shortcut

- Global hotkeys: configurable, six of them (`config::Hotkeys`,
  `config::HOTKEY_DEFAULTS`). Registration lives on the hotkey thread in
  `platform::register_hotkeys`; change bindings only through
  `platform::set_hotkeys(&hotkeys, paused)`. To add a seventh shortcut extend
  `HOTKEY_COUNT`, `Hotkeys::get/set`, `hotkey_mode`, the Hotkeys rows in
  `WindRun::body` and the i18n labels.
- In-window keys: `src/ui.rs::on_key`.
- Preserve: Esc back/close, Alt+Esc quits from Essentials (via the keyboard hook in `platform.rs`, not `on_key`), Tab Launch↔Essentials,
  arrows wrap, 1–9 activate in Essentials/Settings/Hotkeys/Power only (Install/Uninstall type to search), right
  Shift+Enter for Gemini, Enter activate.
- Check `modifiers.control`, `modifiers.alt`, `modifiers.platform`, and
  `modifiers.shift` before treating a character as text.

## 5. Self-review before answering

Run through this list mentally; the user cannot compile for you in-chat:

- [ ] Every new enum variant has match arms everywhere.
- [ ] Every new struct field is initialized in all constructors and defaults.
- [ ] New config fields have `#[serde(default)]`.
- [ ] Imports are present and use the crate versions already in `Cargo.toml`.
- [ ] No new dependency, no GPUI upgrade, no cross-platform code.
- [ ] No blocking OS call inside `on_key` or `render`.
- [ ] `cx.notify()` is called after visible state changes.
- [ ] Window size changes use the existing hide/resize/show flow.
- [ ] Number-key bounds and `step` counts match the actual row count.
- [ ] AI code stays provider-neutral: only `ai.rs` and the provider module know API formats.
- [ ] The footer hint still describes the actual keys.
- [ ] New visible strings exist in `i18n.rs` in English, Ukrainian and Polish.
- [ ] The answer contains **complete files**, not fragments.
- [ ] The answer includes the build command and a short manual test list.
- [ ] `CLAUDE.md` / `SKILL.md`: checked whether this change makes either one
      inaccurate (sizes, keys, row counts, function names, behavior contracts,
      workflow). If yes, both needed files are updated and included in full.
- [ ] You did not claim to have built or tested the code.

## 6. Output format

Use this structure:

1. **Summary** — 3–6 bullets: what changed and why.
2. **Files changed** — paths only.
3. **Complete file contents** — every changed file in full, no `...`
   placeholders, no “rest unchanged”. Deliver them as attached files when the
   environment can present files, otherwise as one fenced code block per file.
4. **Build and test** — exact PowerShell commands and 3–6 manual checks.
5. **Risks / follow-ups** — only if real.

List `CLAUDE.md` and/or `SKILL.md` under *Files changed* when they changed, and
include them in full like any other file.

If the user asked for a diff, provide a unified diff *and* offer the full files,
because they may not have a patch tool.

Do not output only a diff by default.

## 7. Things not to do

- Do not rewrite the architecture or split `ui.rs` into many modules unless asked.
- Do not replace GPUI with another UI toolkit.
- Do not add async runtimes, Tokio, Tauri, Electron, or web views.
- Do not hardcode the user’s machine paths, API keys, or monitor resolution.
- Do not remove the single-instance mutex, focus watcher, or frame stripping.
- Do not make the window visible before content is ready.
- Do not run winget in a hidden window; install/uninstall must be visible.
- Do not silently change config keys or the catalog format.
- Do not claim a feature works if you could not compile it.

## 8. Handoff message

End every edit with a short handoff like:

```text
Save the files, then run:

Get-Process windrun -ErrorAction SilentlyContinue | Stop-Process -Force
cd C:\Users\PC\launchapp
cargo check
cargo build --release
Start-Process .\target\release\windrun.exe

Manual checks:
- Win+Alt+Space opens Launch centered.
- ...
```

If `cargo check` fails, ask the user to paste the full error and the file/line it
points to; fix only that error first, then re-check the surrounding logic.

If `cargo build --release` finishes in under a second right after the user saved
new files, the binary is probably stale. Tell them to refresh timestamps with
`Get-ChildItem src\*.rs | ForEach-Object { $_.LastWriteTime = Get-Date }` and
rebuild.

## 9. Keep CLAUDE.md and SKILL.md in sync (project rule)

These two files are part of WindRun. Treat them like code:

- After finishing a code change, ask: did this change something either file
  states? Typical triggers: a mode size or new mode, a key binding or number-key
  behavior, a menu row count, a new or renamed key function or state field, a new
  `UiEvent`, a config or cache field, a build/run step, a new accepted limitation,
  or a new rule the user gave you.
- If yes, edit the affected file(s) and send the **complete** updated file(s) in
  the same answer, alongside the code. Keep edits minimal and accurate; do not
  rewrite sections that did not change.
- If the user states a new standing rule for the project ("always...", "never..."),
  record it in `CLAUDE.md` (rules or contracts) and, if it changes how to edit,
  in `SKILL.md`.
- If neither file is affected, do not send them and do not mention them.
- Never describe behavior in these files that the code does not have.

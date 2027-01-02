<p align="center">
  <img src="assets/icons/png/icon-128.png" width="72" height="72" alt="Diptych" />
</p>

# Diptych

Fast, lossless, local-only clipboard manager for Windows 10/11 (x64). Native Win32 + Direct2D UI written in Rust.

**MIT License** · Zero telemetry · ~5 MB binary · Original media quality (text, HTML, RTF, images, videos, files)

## Quick Start

1. Download `diptych-<version>-x86_64-pc-windows-msvc.zip` from [Releases](https://github.com/Deanx270/diptych/releases), extract it, and run `diptych.exe` (or [build from source](#build--test)).
2. Press ``Ctrl+` `` to open the popup (or click the tray icon).
3. Press `Enter` to paste, `Shift+Enter` for plain text, or `Esc` to close.

**Portable mode:** Place an empty `config.toml` next to `diptych.exe` to store config alongside the binary and data in `.\data\diptych.db`. In **Settings → General**, enable **Show in Start Menu** for Windows Search, or **Start Diptych with Windows** (registers a zero-delay per-user Task Scheduler logon task so it launches immediately at sign-in).

Default paths otherwise:
- Config: `%APPDATA%\Diptych\config.toml`
- Database & blobs: `%LOCALAPPDATA%\Diptych\diptych.db` and `blobs\`

## What It Does

- **Lossless storage:** Deduplicates copies by BLAKE3 hash, drops redundant `CF_DIB` only after verifying pixel equivalence with `PNG`, encodes DIB-only images to lossless PNG, zstd-compresses large text/HTML/RTF, and stores large media outside SQLite.
- **Fast Storage Manager:** One row per clip sorted largest-first with lazy thumbnails, search, age/category filters, batch delete with 5 s undo, and async orphan blob cleanup.
- **Everyday workflow:** Compact popup with `F3` full-res preview, Groups, `Special Paste` (13 text transforms, HTML/image conversions, horizontal/vertical PNG stitching), Copy Buffers 1–3, `Last 10` global hotkeys, `Alt+D` diff view, clip editor, drag-and-drop in and out (`CF_HDROP` upload files), and WAL-safe backup/restore.
- **5-tab Settings window:** Configure **General** (theme, placement, live display font, retention caps, DB folder picker, accepted/excluded apps), **Shortcuts** (global open + action hotkeys, `Last 10` grid with `Win` toggles, **Per-App Paste** editor, and customizable **Popup Keys**), **Copy Buffers** (buffers 1–3), **Supported Types** (custom allowlist + live clipboard inspector), and **Stats & About** (DB totals + All-Time/Trip odometer).

## Shortcuts (Defaults — All Rebindable)

All global shortcuts and popup keys are configurable in **Settings → Shortcuts** (including **Per-App Paste...** and **Popup Keys...**) and **Settings → Copy Buffers**. Open tray **Global Hotkeys...** anytime to inspect your active bindings, registration status, and `config.toml` path.

The table below lists **factory defaults** (changing any binding in Settings overrides these immediately):

| Default Shortcut | Action | Scope |
|---|---|---|
| ``Ctrl+` `` | Toggle popup (plus optional Alt 2 & Alt 3 hotkeys) | Global |
| *(unbound)* | `Text Only Paste`, `Save Clipboard`, `Copy & Save` | Global |
| *(unbound)* | `Last 10 Items Copied` (`Pos 1`–`Pos 10`) | Global |
| *(unbound)* | `Copy Buffers 1–3` (`Copy` / `Paste` / `Cut`) | Global |
| `Ctrl+1..9`, `Ctrl+0` | Instant paste visible slot (`Shift` = plain; toggleable in **Popup Keys...**) | Popup |
| `Enter` / `Shift+Enter` | Paste / paste plain text (multi-select joins with separator) | Popup |
| `F3` | Toggle preview pane (`Auto`, `Text`, `HTML`, `RTF`, `Img`) | Popup |
| `Alt+P` / `Alt+F` | Special Paste bar / choose stored paste format | Popup |
| `Alt+D` | Compare 2 selected clips (unified line diff, up to 400 lines/side) | Popup |
| `Alt+Enter` | Properties, stored formats, and inline text editor | Popup |
| `Ctrl+G` / `Ctrl+M` | Toggle Groups strip / move clip to group | Popup |
| `F7` / `Ctrl+F7` | New group from selection / empty group | Popup |
| `Ctrl+P` / `Ctrl+S` | Pin or unpin / export clip to Downloads | Popup |
| `Ctrl+A` / `Ctrl+C` | Select all (when search is empty) / copy without pasting | Popup |
| `Delete` / `Ctrl+Z` | Delete clip(s) / undo last delete | Popup |
| `Ctrl+Space` | Keep popup always on top | Popup |
| *(unbound)* | Open Storage Manager | Popup |
| `Shift+Click` / `Ctrl+Click` | Range / multi-select (`Ctrl+Drag` = files only) | Mouse |

Arrow keys, `Home`/`End`, `Page Up`/`Page Down`, `Enter` (paste), `Esc` (clear/close), and `Backspace` (search edit / parent group) stay reserved for popup navigation.

## Search

| Syntax | Meaning |
|---|---|
| `foo bar` | Fuzzy match across clips |
| `img:` `vid:` `file:` `txt:` | Filter by clip kind (`image:`, `video:`, `files:`, `text:` also work) |
| `app:code` | Filter by source executable |
| `!temp` | Exclude term |
| `/f <query>` | Full-text search (SQLite FTS5 trigram, `<3`-char fallback) |
| `/r <pattern>` | Linear-time regex search |

## CLI & Ditto Migration

```powershell
diptych                        # Start resident tray app
diptych --open                 # Start and immediately open popup
diptych --stats                # Print clip, group, and storage totals
diptych --scan-ditto <path>    # Read-only dry-run scan of Ditto.db
diptych --import-ditto <path>  # Lossless read-only import from Ditto.db
diptych --bench-synthetic [N]  # Run synthetic storage/search/delete benchmark
```

`Ditto.db` is opened strictly read-only. For the Microsoft Store version of Ditto, it usually lives under `%LOCALAPPDATA%\Packages\60145ScottBrogden.ditto-*\LocalCache\Local\Ditto_WindowsApp\Ditto.db`.

## Configuration (`config.toml`)

Common settings, hotkeys (primary + 2 extra open, `Text Only Paste`, `Save Clipboard`, `Copy & Save`, `Last 10`, Copy Buffers 1–3), **Per-App Paste** overrides, customizable **Popup Keys** (including slot-number & `Ctrl+1..0` toggles), display font, DB folder, custom format allowlist, and accepted/excluded apps are editable in the 5-tab **Settings** window. All bindings live in `config.toml` (`[per_app_paste]`, `[quick_paste_keys]`, `[[copy_buffers]]`, `last_ten_hotkeys`). Extra options currently edited directly in `config.toml`:

```toml
hotkey = "Ctrl+`"
theme = "system"                  # system | dark | light
placement = "caret"               # caret | cursor | center | previous
lines_per_clip = 2                # 1..5
popup_opacity_pct = 100           # 60..100
sort_ascending = false
show_pasted_indicator = false
show_hover_tooltip = true
show_startup_notification = true
show_slot_numbers = true
enable_ctrl_num_paste = true
confirm_delete = false
ignore_debounce_ms = 0
multi_paste_separator = "[LF]"    # supports [LF] and [TAB]
# popup_font_family = "Segoe UI"
# popup_font_size = 13.0
# data_dir = "D:\\DiptychData"

[per_app_paste]
"WindowsTerminal.exe" = "Ctrl+Shift+V"

# Optional popup key overrides (defaults shown in Settings → Shortcuts → Popup Keys...):
# [quick_paste_keys]
# toggle_preview = "F3"
# open_storage = ""

# Copy Buffers 1..3 (optional, unbound by default — keep all 3 entries when set):
# [[copy_buffers]]
# copy_hotkey = "Ctrl+Shift+1"
# paste_hotkey = "Ctrl+Alt+1"
# # cut_hotkey = "Ctrl+Shift+X"
# [[copy_buffers]]
# [[copy_buffers]]
```

## Build & Test

Requires Windows 10/11 (x64) and Rust stable (`edition = 2024`, MSVC toolchain):

```powershell
cargo build --release -p diptych-app   # outputs target\release\diptych.exe
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Optional vulnerability check: `cargo audit` (run after `cargo install cargo-audit` or downloading from `rustsec/rustsec`).

## More Docs & License

- [DESIGN.md](DESIGN.md) — Color tokens, WCAG 2.2 AA contrast, layout, and shortcuts
- [ARCHITECTURE.md](ARCHITECTURE.md) — Crate layout, storage format, and invariants
- [LICENSE](LICENSE) — MIT License (dependencies use permissive licenses: MIT, Apache-2.0, BSD, Zlib, CC0-1.0, 0BSD, Unlicense, Unicode-3.0; release zips bundle a generated `THIRD_PARTY_LICENSES.txt`)

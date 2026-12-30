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

**Portable mode:** Place an empty `config.toml` next to `diptych.exe` to store config alongside the binary and data in `.\data\diptych.db`. Enable **Show in Start Menu** in **Settings → General** if you want Diptych to appear in Windows Search.

Default paths otherwise:
- Config: `%APPDATA%\Diptych\config.toml`
- Database & blobs: `%LOCALAPPDATA%\Diptych\diptych.db` and `blobs\`

## What It Does

- **Lossless storage:** Deduplicates copies by BLAKE3 hash, drops redundant `CF_DIB` only after verifying pixel equivalence with `PNG`, encodes DIB-only images to lossless PNG, zstd-compresses large text/HTML/RTF, and stores large media outside SQLite.
- **Fast Storage Manager:** One row per clip sorted largest-first with lazy thumbnails, search, age/category filters, batch delete with 5 s undo, and async orphan blob cleanup.
- **Everyday workflow:** Compact popup with `F3` full-res preview, Groups, `Special Paste` (13 text transforms, HTML/image conversions, horizontal/vertical PNG stitching), Copy Buffers 1–3, `Last 10` global hotkeys, `Alt+D` diff view, clip editor, drag-and-drop in and out (`CF_HDROP` upload files), and WAL-safe backup/restore.
- **5-tab Settings window:** Configure **General** (theme, placement, live display font, retention caps, DB folder picker, accepted/excluded apps), **Shortcuts** (global open + action hotkeys, `Last 10` grid with `Win` toggles, **Per-App Paste** editor, and customizable **Popup Keys**), **Copy Buffers** (buffers 1–3), **Supported Types** (custom allowlist + live clipboard inspector), and **Stats & About** (DB totals + All-Time/Trip odometer).

## Shortcuts

Open tray **Global Hotkeys...** anytime to see active bindings and `config.toml` location.

| Shortcut | Action |
|---|---|
| ``Ctrl+` `` | Toggle popup (rebindable in Settings) |
| `Ctrl+1..9`, `Ctrl+0` | Paste slot (`Shift` = plain text) |
| `Enter` / `Shift+Enter` | Paste / paste plain text (multi-select joins with separator) |
| `F3` | Toggle preview pane (`Auto`, `Text`, `HTML`, `RTF`, `Img`) |
| `Alt+P` / `Alt+F` | Special Paste bar / choose stored paste format |
| `Alt+D` | Compare 2 selected clips (unified line diff, up to 400 lines/side) |
| `Alt+Enter` | Properties, stored formats, and inline text editor |
| `Ctrl+G` / `Ctrl+M` | Toggle Groups strip / move clip to group |
| `F7` / `Ctrl+F7` | New group from selection / empty group |
| `Ctrl+P` / `Ctrl+S` | Pin or unpin / export clip to Downloads |
| `Ctrl+A` / `Ctrl+C` | Select all (when search is empty) / copy without pasting |
| `Shift+Click` / `Ctrl+Click` | Range / multi-select (`Ctrl+Drag` = files only) |
| `Delete` / `Ctrl+Z` | Delete clip(s) / undo last delete |
| `Ctrl+Space` | Keep popup always on top |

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

Common settings, hotkeys (primary + 2 extra open, `Text Only Paste`, `Save Clipboard`, `Copy & Save`, `Last 10`, Copy Buffers 1–3), **Per-App Paste** overrides, customizable **Popup Keys** (including slot-number & `Ctrl+1..0` toggles), display font, DB folder, custom format allowlist, and accepted/excluded apps are editable in the 5-tab **Settings** window. Extra options available directly in `config.toml`:

```toml
hotkey = "Ctrl+`"
theme = "system"                  # system | dark | light
placement = "caret"               # caret | cursor | center | previous
lines_per_clip = 2                # 1..5
popup_opacity_pct = 100           # 60..100
sort_ascending = false
show_pasted_indicator = false
confirm_delete = false
ignore_debounce_ms = 0
multi_paste_separator = "[LF]"    # supports [LF] and [TAB]
# data_dir = "D:\\DiptychData"

[per_app_paste]
"WindowsTerminal.exe" = "Ctrl+Shift+V"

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

# Diptych — Architecture

MIT-licensed, original Windows 10/11 x64 clipboard manager written in pure Rust.
Companion design spec: [DESIGN.md](DESIGN.md).

Date: 2026-12-29. Status: finalized stack & foundation phase (built in stages).

## 1. Problem, Goals & Priorities

Diptych solves the lag, UI freezes, and storage bloat caused by keeping uncompressed raw bitmaps (such as `CF_DIB` alongside `PNG`) inline in a single multi-GB database and manipulating them on the UI thread.

**Performance priority order:**
1. Hotkey → searchable popup on screen
2. Keystroke → updated search results
3. Copy → captured, without stalling the source app
4. Storage Manager open → multi-select delete of large images/videos (zero UI freeze)
5. Selection → pasted into the target app
6. Idle RAM/CPU while resident in the tray all day

**Hard requirements (non-negotiable):**
- **Performance first:** Benchmarks in §10 are the acceptance bar.
- **Full media support, 100% original quality:** Text, HTML, RTF, images, videos, files, and custom formats are all first-class clipboard citizens. No lossy transcoding or re-encoding anywhere—including the `Ditto.db` importer.
- **MIT & clean-room hygiene:** Original codebase written from behavioral/feature specs, docs, and file-format interop (`Ditto.db` read-only import). Never translate or copy GPL-3.0 source from `reference/Ditto` (which is strictly `.gitignored`).

**Reference workload:** Dean's real Ditto install (~1,668 clips, ~1.84–2.08 GB DB, top 15 largest rows all uncompressed `CF_DIB` up to 87.8 MB, including copied PNG files carrying 10 MB `CF_DIB` entries). Design must stay fast at 10× row count and multi-GB external blob storage.

### Performance Budgets (Targets — To Be Benchmarked, Not Promises)

| Metric | Target |
|---|---|
| Idle private RAM | ≤ 10 MB (aim ~3–7 MB) |
| Idle CPU | 0% (fully event-driven, no polling timers) |
| Hotkey → first popup frame (warm, 4K DPI) | ≤ 16 ms (aim ~2–6 ms with DComp) |
| Keystroke → search results (10k–17k clips) | ≤ 16 ms |
| Text capture (excl. source app rendering) | ≤ 5 ms, async store |
| Open Storage Manager (sorted by size) | ≤ 16 ms (metadata index scan only) |
| Cold startup → tray ready | ≤ 100 ms |
| Binary size | ≤ 15 MB single portable exe (aim ~4–7 MB) |

## 2. Stack Decisions

| Layer | Choice | Why |
|---|---|---|
| Win32 / COM | `windows-sys` (raw) + `windows` (COM / D2D / DWrite / DComp / WIC / Shell) | Complete Microsoft-maintained bindings. All `unsafe` confined to `platform-win32` (and thin D2D wrappers). |
| Clipboard | Own thin layer over Win32 (`AddClipboardFormatListener`, format enum, `GetClipboardData`/`SetClipboardData`, OLE `IDataObject` delayed rendering) | Raw format visibility for lossless dedupe & fidelity; `OleFlushClipboard()` on exit so delayed-render pastes survive quit. |
| UI | **Native Win32 + Direct2D + DirectWrite + DirectComposition** | Pure MIT/Apache-2.0 (zero extra attribution clauses), leanest RAM/binary, crisp ClearType text, native Windows 11 rounded corners/Mica/IME/UI Automation, direct `HWND` focus ownership. |
| Database | `rusqlite` with `bundled` SQLite | WAL, FTS5 (`unicode61` + `trigram` or substring fallback for code identifiers), incremental auto-vacuum. |
| Images | `png` (with **`fdeflate`** fast lossless encode), `zune-png` or WIC decode, optional idle **`oxipng`** lossless shrink | Fast capture-time encoding, zero lossy codecs; original `PNG` bytes preserved verbatim when already present. |
| Non-media compression | `zstd` (lossless) | Shrinks oversized text / HTML / RTF / XML blobs 80–90% in milliseconds while staying byte-for-byte lossless. |
| File & video thumbnails | Windows Shell **`IShellItemImageFactory`** first, Media Foundation single-frame fallback | Reuses Explorer's thumbnail cache without decoding full videos. |
| Search | **`frizbee`** (MIT, SIMD Smith-Waterman) over a compact UTF-8 string slab/arena | Pure MIT (avoiding MPL-2.0 `nucleo-matcher`), smart-case/unicode matching, multi-token/negated queries, minimal heap fragmentation. |
| Hashing | `BLAKE3` | Fast async content addressing & deduplication. |
| Config | TOML (`serde` + `toml`) | Human-editable, portable-mode friendly. No registry sprawl. |
| Logging | `tracing`, lazy formatting, off by default | Zero overhead during normal capture/UI paths. |
| Packaging | Single portable exe (static CRT where safe, bundled SQLite), `winresource` embedding `assets/icons/app.ico` + DPI manifest | Clean portable distribution; optional installer/winget/signing later. |

## 3. Workspace Layout

```
crates/
  core/             diptych-core: clip model, dedupe, retention, search ranking,
                    transforms, format policy (pure Rust, zero Win32, unit-testable)
  store/            diptych-store: SQLite schema, sharded external blob store,
                    queries, read-only Ditto.db importer (with dry-run), maintenance
  capture/          diptych-capture: async pipeline, format dedupe verification,
                    fast PNG/zstd encoding, thumbnails, temp-path detection
  platform-win32/   diptych-platform-win32: ALL unsafe Win32/COM: clipboard listener,
                    formats, tray, global hotkeys, WinEvent focus tracking, UIA caret
                    fallback, paste injection, autostart, shell thumbnails
  ui/               diptych-ui: theme tokens (DESIGN.md), Direct2D/DirectWrite/DComp
                    popup, inline preview pane, Storage Manager, settings, properties
  app/              diptych-app (bin: diptych): startup, single-instance mutex/IPC,
                    message loop wiring, worker pool, tray menu
```

Boundary rule: `core` and `store` never see an `HWND`. Platform code speaks in plain Rust types (`RawClip`, `FormatPayload`, `WindowInfo`).

## 4. Thread & Message-Loop Model

```
┌─ UI Thread (Win32 message loop) ────────────────────────────────┐
│  tray icon · RegisterHotKey · clipboard listener window         │
│  pre-created hidden popup · Storage Manager · settings window   │
│  NEVER blocks on disk I/O, SQLite writes, or media decode       │
└──────────────┬──────────────────────────────────▲───────────────┘
        capture / delete jobs               results (channel + PostMessage)
┌──────────────▼──────────────────────────────────┴───────────────┐
│  Worker Pool (2 threads)                                        │
│  BLAKE3 hash/dedupe · lossless fdeflate / zstd · thumbnails     │
│  idle oxipng pass · single SQLite writer · atomic blob store    │
│  batched async delete + grace-period orphan blob sweep          │
└─────────────────────────────────────────────────────────────────┘
        reads: separate WAL SQLite reader connections
```

- **Clipboard listener:** Message-only window + `AddClipboardFormatListener` (`WM_CLIPBOARDUPDATE`). Copy bytes out, close clipboard immediately, enqueue async job.
- **Resident popup:** Created once at startup and hidden (`SW_HIDE`); shown instantaneously at caret (`GetGUIThreadInfo` + UI Automation text-pattern fallback for Chromium/Electron/Terminal) or cursor/previous position, clamped to per-monitor DPI work area.
- **Zero polling:** Focus tracking via `SetWinEventHook` (foreground window changes), global shortcut via `RegisterHotKey` (`Ctrl + \`` default — no global keyboard hook overhead unless reserved OS shortcuts are requested later), theme changes via `WM_SETTINGCHANGE`.

## 5. Capture Pipeline & Lossless Format Policy

Eliminating duplicate uncompressed representations while keeping 100% original quality:

| Format | Policy |
|---|---|
| `CF_UNICODETEXT` | Always store; source of preview + FTS/trigram index. Large text compressed losslessly with `zstd`. |
| `CF_TEXT` / `CF_OEMTEXT` | Drop on store; synthesize from `CF_UNICODETEXT` on paste if requested. |
| `PNG` | Canonical lossless image format. Keep original bytes verbatim (never re-encode on capture). |
| `CF_DIB` / `CF_DIBV5` | Drop **only when** verified equivalent to the accompanying `PNG` (check alpha premultiply, ICC/color profile, DPI/DIBV5 headers). If DIB-only, encode losslessly with `png` + `fdeflate` async; synthesize DIB back on paste. Optional idle `oxipng` lossless pass only when smaller. |
| `HTML Format` | Keep (size-capped), strip duplicated CF_HTML header metadata on store, compress with `zstd`, rebuild header on paste. |
| `Rich Text Format` | Keep (size-capped, configurable), compress with `zstd`. |
| `CF_HDROP` | Store path list + metadata + cached shell thumbnail. Do not copy file contents by default. Detect ephemeral temp paths (e.g., `%TEMP%`, Snipping Tool temp recordings) and warn or offer opt-in snapshot. |
| Imported file contents (opt-in) | Explicitly snapshot a file/video byte-for-byte via streaming into external content-addressed blob storage with hard size cap and byte-budget accounting. |
| Virtual files (`FileGroupDescriptor`/`FileContents`) | Stream via OLE `IStream` straight to external blob storage; never materialize huge videos as one RAM allocation. |
| Custom / registered formats | Opt-in allowlist by name, opaque blob, size-capped. |
| Privacy markers | Honor `ExcludeClipboardContentFromMonitorProcessing` and `CanIncludeInClipboardHistory=0` before recording. Per-app exclusion + optional regex filters + timed **Pause Capture** tray toggle. |

Additional capture rules:
- Check format sizes before materializing oversized formats where APIs allow; skip oversized exotic formats rather than truncating.
- No fixed 100 ms / 500 ms sleeps—use short bounded backoff only for delayed-rendering formats.
- Suppress self-capture by tagging our own clipboard writes with the ignore format.
- Dedupe by BLAKE3 hash of the canonical format set; re-copying bumps `last_used_at`.

## 6. Storage Design

### Schema Sketch

```sql
CREATE TABLE clips (
  id            INTEGER PRIMARY KEY,
  created_at    INTEGER NOT NULL,
  last_used_at  INTEGER NOT NULL,
  preview       TEXT NOT NULL,              -- <= 500 chars for list + in-memory index
  source_app    TEXT,
  kind          INTEGER NOT NULL,           -- text / image / video / file / mixed
  total_size    INTEGER NOT NULL,           -- stored bytes across formats (indexed)
  raw_size      INTEGER NOT NULL,           -- uncompressed logical bytes (for display)
  hash          BLOB NOT NULL UNIQUE,       -- BLAKE3 dedupe key
  pinned        INTEGER NOT NULL DEFAULT 0,
  group_id      INTEGER REFERENCES groups(id),
  thumb_id      INTEGER REFERENCES blobs(id)
);
CREATE INDEX clips_recent ON clips(last_used_at DESC);
CREATE INDEX clips_size   ON clips(total_size DESC);

CREATE TABLE blobs (
  id        INTEGER PRIMARY KEY,
  hash      BLOB NOT NULL UNIQUE,           -- content-addressed, stored once
  size      INTEGER NOT NULL,               -- stored byte size
  codec     INTEGER NOT NULL DEFAULT 0,     -- 0 = raw, 1 = zstd
  data      BLOB,                           -- NULL when stored externally
  path      TEXT                            -- relative path: blobs/ab/cd/<blake3-hex>
);

CREATE TABLE clip_formats (
  clip_id   INTEGER NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
  format    TEXT NOT NULL,
  blob_id   INTEGER NOT NULL REFERENCES blobs(id),
  PRIMARY KEY (clip_id, format)
);

CREATE TABLE groups (
  id     INTEGER PRIMARY KEY,
  name   TEXT NOT NULL,
  parent INTEGER REFERENCES groups(id),
  sort   INTEGER NOT NULL DEFAULT 0
);

CREATE VIRTUAL TABLE clips_fts USING fts5(preview, content='clips', content_rowid='id');
-- plus full-text table over extracted plain text (unicode61 / trigram for /f & mid-token code search)
```

### Hybrid External Blob Storage & Crash Safety
- Small blobs (≤ 256 KB, threshold tunable by benchmark) stay inline in SQLite.
- Large blobs (> 256 KB — images, videos, big logs/snapshots) live in a **2-level hex-sharded folder** (`blobs/ab/cd/<blake3-hex>`).
- **Atomic write order:** Write temp file → flush → atomic rename into content-addressed path → insert SQLite row.
- **Fast, non-blocking bulk delete:** `DELETE FROM clips WHERE id IN (...)` runs in one background transaction. Metadata shrinks immediately; unreferenced external blob files wait for a brief Undo grace period, then are swept and unlinked asynchronously—no multi-GB `VACUUM` rewrite required.

### SQLite Configuration
```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
PRAGMA cache_size = -16000;
PRAGMA temp_store = MEMORY;
PRAGMA auto_vacuum = INCREMENTAL;
PRAGMA busy_timeout = 2000;
-- PRAGMA mmap_size = 268435456 ONLY when DB is confirmed on a local fixed drive (0 otherwise)
```

- Single writer connection (worker thread), WAL readers for queries.
- One transaction per clip capture; explicit checkpoint at idle/shutdown.
- Byte-budgeted retention (+ optional count/age caps); pinned & grouped clips exempt.

### Read-Only `Ditto.db` Importer
- Strictly read-only access to the user's `Ditto.db`.
- Supports **dry-run scan** reporting projected before/after size savings (duplicate `CF_DIB`, `CF_TEXT`, duplicate hashes, compressible text/HTML/RTF, vs external media).
- Applies lossless format policy, generates thumbnails, and preserves 100% original pixel/byte quality.

## 7. Search, Popup & Paste

- **In-memory summary index:** Compact UTF-8 string slab/arena storing `(offset, len)` slices + metadata (`id`, `kind`, `size`, `timestamps`, `pinned`, `group`) — minimal RAM and cache-friendly filtering.
- **Search:** Synchronous per-keystroke filtering via `frizbee` plus structured filter prefixes (`img:`, `vid:`, `file:`, `txt:`, `app:`). `/f` full-text hits FTS5 asynchronously with cancellation; `/r` regex runs off-thread.
- **Paste:** OLE `IDataObject` with delayed rendering for large formats (falling back or calling `OleFlushClipboard()` on quit so pasted data survives app exit), restore previous foreground window, `SendInput` Ctrl+V with layout-correct scan codes + per-app override map. Elevated targets require an optional elevated helper (UIPI cannot be bypassed).
- **Familiar Ditto shortcuts:** See [DESIGN.md §6](DESIGN.md#6-familiar-shortcuts-ditto-muscle-memory).

## 8. Privacy & Safety

- Honor clipboard privacy markers, per-app exclusion, optional regex exclusion, and timed **Pause Capture**.
- Zero network calls and zero telemetry in v1. Optional at-rest encryption is a future explicit feature (SQLCipher-class).
- Single instance via named mutex; secondary launches forward commands (`/open`, `/paste:<id>`) over local IPC.
- Autostart via `HKCU\...\Run` or Startup folder.

## 9. Phased Roadmap

Built **in series**, verifying benchmarks before advancing:

- **Stage 1 (Foundation):** Repo, MIT license, `.gitignore`, `DESIGN.md`, `ARCHITECTURE.md`, `assets/icons/`, Cargo workspace skeleton.
- **Stage 2 (`core`):** Clip model, format policy rules, BLAKE3 dedupe, retention planner, compact UTF-8 search arena + `frizbee`, unit tests.
- **Stage 3 (`store`):** SQLite WAL schema, sharded atomic blob store, batched async delete + orphan sweep, retention/maintenance, read-only `Ditto.db` dry-run + importer, store benchmarks.
- **Stage 4 (`platform-win32` + `capture`):** Message-only clipboard listener, privacy markers, DIB↔PNG verification + `fdeflate`/`zstd`, shell thumbnails (`IShellItemImageFactory`), temp-path detection, tray icon, `RegisterHotKey`, focus/UIA caret tracking, paste injection.
- **Stage 5 (`ui` + `app` — MVP):** Direct2D/DirectWrite/DirectComposition theme engine (`DESIGN.md` Dark/Light + `WM_SETTINGCHANGE`), resident popup + preview pane, **remastered Storage Manager (one-row-per-clip + Undo sweep)**, basic Settings, CLI single-instance, `winresource` icon embedding, MVP benchmark report.
- **Phase 2 (Ditto parity):** Groups + sticky ordering, per-clip hotkeys, `/f` full-text & `/r` regex search, multi-clip paste aggregation, special-paste transforms, clip editor/properties, drag-and-drop, copy buffers, idle `oxipng` optimization.
- **Phase 3 (Optional):** Encrypted TLS sync, capability-sandboxed scripting, offline OCR, elevated paste helper, installer/winget/signing.

## 10. Benchmark & Verification Plan

Synthetic harness at 1× (~1,700 clips) and 10× (~17,000 clips), image/video-heavy:
- Cold start → tray ready; warm hotkey → first frame on 4K DPI
- Keystroke → search results at 1.7k / 17k clips
- Capture latency: text, HTML, 4K PNG+DIB screenshot, DIB-only image
- Storage Manager open latency & multi-select delete of 100+ MB media (no UI stall)
- Idle private RAM & CPU (1 h and 24 h)
- Paste latency & fidelity app matrix (Notepad, Chrome, VS Code, Explorer, Discord, Windows Terminal)
- Real `Ditto.db` dry-run + import time and before/after size comparison (strictly lossless check)

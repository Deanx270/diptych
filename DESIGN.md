# Diptych Design System & Color Palette

Status: Approved 2026-12-29. Applies to all native Win32 + Direct2D / DirectWrite / DirectComposition windows.

---

## 1. Visual Direction & Brand DNA

Diptych's interface is derived directly from its original **Duplicate Frames** icon (`assets/icons/`):

| Source Swatch | Hex | Role in Icon | How It Feeds the UI |
|---|---|---|---|
| **Tile Bright** | `#F74C00` | Upper-left tile gradient | Brand mark only & small non-text accents on dark (avoid for text on light) |
| **Tile Deep** | `#B23412` | Lower-right tile gradient | Light-mode primary button/link/text accent & Dark-mode button hover |
| **Cream Frame** | `#FFF7ED` | Foreground frame | Warm light-mode canvas family, button text on burnt rust, warm dark-mode ink |
| **Charcoal Frame** | `#1C1E21` | Background frame | Dark-mode primary surface & light-mode primary text |

### Anti-Slop & Readability Principles
- **No void black or stark white:** Dark mode anchors on warm graphite/charcoal (`#16181B` / `#1C1E21`), never `#000000`. Light mode anchors on warm parchment/cream (`#F6F1EA` / `#FFFBF6`), never glaring `#FFFFFF`.
- **No neon-orange wash:** The **60-30-10** rule keeps orange unmistakable while calm enough to glance at all day.
- **Orange contrast rule:** Bright `#F74C00` only achieves **3.40:1** on light cream (`#FFFBF6`), which **fails WCAG 2.2 AA** for normal text. Never use `#F74C00` for small text on light surfaces—always step down to `#B23412` (**6.01:1**).
- **Functional state only:** Avoid decorative left-border stripes, fake pulsing live dots, nested card clutter, or unnecessary emojis/icons inside text buttons. Use subtle accent tint + clean focus outline strictly for active selection and keyboard focus.

---

## 2. The 60-30-10 Color Hierarchy

- **60% Dominant** — Window backdrop, clip list rows, calm reading plane.
- **30% Secondary** — Preview pane, search input well, toolbars, header/footer bars, borders.
- **10% Accent** — Primary CTA (`Paste`, `Delete Selected`), checked checkboxes, active filter chip, selected row wash & focus ring, active link labels.

### Dark Mode — Warm Graphite + Forge Rust

| Ratio | Token | Hex | Usage |
|---|---|---|---|
| **60%** | `bg.canvas` | `#16181B` | Outer window backdrop / frame base |
| **60%** | `bg.surface` | `#1C1E21` | List rows (exact icon charcoal) |
| **60%** | `text.primary` | `#F5EFE8` | Clip titles & primary copy (warm cream-white) |
| **60%** | `text.secondary` | `#A6A29C` | App names, format labels, secondary metadata |
| **60%** | `text.muted` | `#96928C` | Timestamps & shortcut footer hints |
| **30%** | `bg.elevated` | `#24272B` | Preview pane, search header, toolbar, footer |
| **30%** | `bg.sunken` | `#131518` | Search input field & code preview well |
| **30%** | `bg.hover` | `#2B2F35` | Row / button hover background |
| **30%** | `border.subtle` | `#2E3238` | Row dividers & split-pane hairlines |
| **30%** | `border.strong` | `#6B717A` | Input, checkbox, and control outlines |
| **10%** | `accent.solid` | `#C43B10` | Primary button fills & checked checkboxes |
| **10%** | `accent.hover` | `#B23412` | Primary button hover fill (exact icon deep stop) |
| **10%** | `accent.text` | `#FF7A3D` | Links, active tab/action text, shortcut accent |
| **10%** | `accent.tint` | `#34211A` | Selected clip row & active filter chip fill |
| **10%** | `accent.tint_text` | `#FF8B57` | Text/metadata inside `accent.tint` |
| **10%** | `accent.ring` | `#FF6B2B` | Keyboard focus ring (1.5 px outline) |
| **10%** | `on_accent` | `#FFF7ED` | Text & checkmarks inside `accent.solid` |
| Status | `success` / `tint` | `#4FBE82` / `#1C2F26` | Lossless badge, savings indicator, import success |
| Status | `warning` / `tint` | `#E5A93C` / `#312818` | Temp-path warning, oversized format skip notice |
| Status | `danger` / `tint` | `#F0645B` / `#351F1E` | Destructive confirm state, errors |

### Light Mode — Warm Parchment + Burnt Rust

| Ratio | Token | Hex | Usage |
|---|---|---|---|
| **60%** | `bg.canvas` | `#F6F1EA` | Outer window backdrop / frame base |
| **60%** | `bg.surface` | `#FFFBF6` | List rows (lifted warm cream) |
| **60%** | `text.primary` | `#1C1E21` | Clip titles & primary copy (exact icon charcoal) |
| **60%** | `text.secondary` | `#54514C` | App names, format labels, secondary metadata |
| **60%** | `text.muted` | `#645F57` | Timestamps & shortcut footer hints |
| **30%** | `bg.elevated` | `#EDE6DC` | Preview pane, search header, toolbar, footer |
| **30%** | `bg.sunken` | `#E7DFD3` | Search input field & code preview well |
| **30%** | `bg.hover` | `#E5DDD1` | Row / button hover background |
| **30%** | `border.subtle` | `#D8CFC3` | Row dividers & split-pane hairlines |
| **30%** | `border.strong` | `#8A8073` | Input, checkbox, and control outlines |
| **10%** | `accent.solid` | `#B23412` | Primary button fills (exact icon deep stop) |
| **10%** | `accent.hover` | `#992B0E` | Primary button hover fill |
| **10%** | `accent.text` | `#B23412` | Links, active tab/action text, shortcut accent |
| **10%** | `accent.tint` | `#F3E0D7` | Selected clip row & active filter chip fill |
| **10%** | `accent.tint_text` | `#A32D0D` | Text/metadata inside `accent.tint` |
| **10%** | `accent.ring` | `#C83E14` | Keyboard focus ring (1.5 px outline) |
| **10%** | `on_accent` | `#FFF7ED` | Text & checkmarks inside `accent.solid` |
| Status | `success` / `tint` | `#1B7A4A` / `#E1F1E7` | Lossless badge, savings indicator, import success |
| Status | `warning` / `tint` | `#8F5B00` / `#F7EBCE` | Temp-path warning, oversized format skip notice |
| Status | `danger` / `tint` | `#B4232C` / `#F7E1E3` | Destructive confirm state, errors |

### System Theme Integration
- Default mode follows Windows (`System`): listen to `WM_SETTINGCHANGE` (`ImmersiveColorSet`) and read `AppsUseLightTheme`, swapping one central `Palette` struct (`D2D1_COLOR_F` values) with zero hardcoded hex colors outside the theme module.
- Also support explicit `Dark` and `Light` overrides in settings.
- On Windows 11, enable DWM rounded corners (`DWMWCP_ROUND`) and subtle Mica/border framing (`DWMWA_USE_IMMERSIVE_DARK_MODE`) while keeping text surfaces opaque or high-opacity enough to guarantee full WCAG contrast over any wallpaper.

---

## 3. Verified WCAG 2.2 AA Contrast Audit

Normal text target: **>= 4.5:1**. Large text / UI boundaries / focus rings: **>= 3.0:1**.

| Mode | Pairing | Ratio | Result |
|---|---|---|---|
| Dark | `text.primary` `#F5EFE8` / `bg.canvas` `#16181B` | 15.58:1 | AAA |
| Dark | `text.primary` `#F5EFE8` / `bg.surface` `#1C1E21` | 14.63:1 | AAA |
| Dark | `text.secondary` `#A6A29C` / `bg.surface` `#1C1E21` | 6.58:1 | AA |
| Dark | `text.secondary` `#A6A29C` / `bg.elevated` `#24272B` | 5.91:1 | AA |
| Dark | `text.muted` `#96928C` / `bg.surface` `#1C1E21` | 5.40:1 | AA |
| Dark | `text.muted` `#96928C` / `bg.elevated` `#24272B` | 4.85:1 | AA |
| Dark | `accent.text` `#FF7A3D` / `bg.surface` `#1C1E21` | 6.45:1 | AA |
| Dark | `accent.text` `#FF7A3D` / `bg.elevated` `#24272B` | 5.79:1 | AA |
| Dark | `accent.tint_text` `#FF8B57` / `accent.tint` `#34211A` | 6.59:1 | AA |
| Dark | `on_accent` `#FFF7ED` / `accent.solid` `#C43B10` | 4.97:1 | AA |
| Dark | `on_accent` `#FFF7ED` / `accent.hover` `#B23412` | 5.83:1 | AA |
| Dark | `border.strong` `#6B717A` / `bg.surface` `#1C1E21` | 3.40:1 | AA UI |
| Dark | `border.strong` `#6B717A` / `bg.elevated` `#24272B` | 3.05:1 | AA UI |
| Dark | `accent.ring` `#FF6B2B` / `bg.surface` `#1C1E21` | 5.88:1 | AA UI |
| Dark | `success` `#4FBE82` / `bg.surface` `#1C1E21` | 7.18:1 | AAA |
| Dark | `warning` `#E5A93C` / `bg.surface` `#1C1E21` | 8.01:1 | AAA |
| Dark | `danger` `#F0645B` / `bg.surface` `#1C1E21` | 5.31:1 | AA |
| Light | `text.primary` `#1C1E21` / `bg.surface` `#FFFBF6` | 16.21:1 | AAA |
| Light | `text.primary` `#1C1E21` / `bg.canvas` `#F6F1EA` | 14.87:1 | AAA |
| Light | `text.secondary` `#54514C` / `bg.surface` `#FFFBF6` | 7.67:1 | AAA |
| Light | `text.secondary` `#54514C` / `bg.elevated` `#EDE6DC` | 6.38:1 | AA |
| Light | `text.muted` `#645F57` / `bg.elevated` `#EDE6DC` | 5.11:1 | AA |
| Light | `text.muted` `#645F57` / `bg.sunken` `#E7DFD3` | 4.79:1 | AA |
| Light | `accent.text` `#B23412` / `bg.surface` `#FFFBF6` | 6.01:1 | AA |
| Light | `accent.text` `#B23412` / `bg.elevated` `#EDE6DC` | 5.00:1 | AA |
| Light | `accent.tint_text` `#A32D0D` / `accent.tint` `#F3E0D7` | 5.60:1 | AA |
| Light | `on_accent` `#FFF7ED` / `accent.solid` `#B23412` | 5.83:1 | AA |
| Light | `on_accent` `#FFF7ED` / `accent.hover` `#992B0E` | 7.31:1 | AAA |
| Light | `border.strong` `#8A8073` / `bg.surface` `#FFFBF6` | 3.76:1 | AA UI |
| Light | `border.strong` `#8A8073` / `bg.elevated` `#EDE6DC` | 3.13:1 | AA UI |
| Light | `accent.ring` `#C83E14` / `bg.surface` `#FFFBF6` | 4.91:1 | AA UI |
| Light | `success` `#1B7A4A` / `bg.surface` `#FFFBF6` | 5.19:1 | AA |
| Light | `warning` `#8F5B00` / `bg.surface` `#FFFBF6` | 5.56:1 | AA |
| Light | `danger` `#B4232C` / `bg.surface` `#FFFBF6` | 6.33:1 | AA |
| Avoid | Raw `#F74C00` / `bg.surface` `#FFFBF6` | 3.40:1 | Fails AA text |

---

## 4. Typography, Spacing & Geometry

- **UI Font:** `Segoe UI Variable` (Windows 11), fallback `Segoe UI` (Windows 10), rendered with **DirectWrite ClearType** at per-monitor DPI.
- **Monospace Font:** `Cascadia Mono`, fallback `Consolas` (code previews, hex sizes, IDs, shortcuts).
- **Numeric alignment:** Tabular numerals (`DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES`) for byte sizes, counts, and timestamps.
- **Spacing Grid:** 4 px base unit (`4, 8, 12, 16, 20, 24 px`). Compact vs comfortable row density option.
- **Corner Radii:** Window `10 px` (DWM native round), preview/well `8 px`, rows/buttons `6 px`, thumbnails `6 px`, filter pills `full`.
- **Minimum readable font size:** `12 DIP` for footer/metadata hints, `13 DIP` for clip row primary text, `14 DIP` for search input & headings.

---

## 5. Key Window Layouts

### Quick-Paste Popup
- **Compact default (`300 × 300 DIP` = `272 DIP` core + `28 DIP` filter chip strip, matching Ditto's `300 × 300 px`; expands to `600 × 300 DIP` on `F3`):** Content-first floating pocket list. Hover tooltip stays capped at `300 DIP` wide (opens right when `F3` is closed, left when `F3` is open). Defaults to `placement = "caret"` (anchors at Win32 caret, falling back to UI Automation caret for Chromium/Electron/VS Code/Terminal, then cursor, with smart edge-flip so it never covers the anchor line or taskbar); tray clicks anchor near the cursor; `placement = "center"` (opt-in in `config.toml`) places it optically at 38% down the active monitor for keyboard-first muscle memory. Metadata (source app, timestamp, byte size, format breakdown) stays out of popup rows and lives in **Storage Manager** and the on-demand **`F3` Preview Pane**.
- **Header (`bg.elevated`):** Duplicate Frames mini icon, airy search box (`bg.surface` in Light, `bg.sunken` in Dark, `border.strong` outline), compact single-row filter pills (`All`, `Images`, `Videos`, `Files`, `Text`). Hiding or closing the popup resets the active chip to `All` and clears the search box.
- **List Body (`bg.surface`):**
  - Left gutter shows Ditto-style `1`–`9`, `0` quick-paste slot numbers (`Ctrl+1`–`Ctrl+0`) **only when** `All` is active with an empty search box.
  - **Images:** Full-width aspect-ratio-fitted thumbnail directly in the row (adaptive height `36–68 DIP`, zero `"PNG"` caption or box).
  - **Videos:** Compact thumbnail + filename.
  - **Text / Files:** Raw text directly (no `[TXT]`/`[FILE]` badge), up to 2 wrapped lines (`34` or `50 DIP`).
- **On-Demand Preview Pane (`F3`, off by default):** Shows full snippet or zoomed image, source app, age, stored size, lossless format list, and primary `Paste (Enter)` button.
- **Footer (`bg.elevated`):** Quiet by default (shows hotkey conflict warning only if needed) + `F3 Preview` / `F3 Hide` and `Storage` link in `accent.text`.

### Storage Manager (Remastered "Delete Clip Data")
- **Summary Strip:** Three concise counters — `SQLite Metadata + Thumbs` (stays tiny), `External Media Blobs`, and optional savings note vs raw `Ditto.db` import.
- **Filters:** `All`, `Images`, `Videos`, `Files`, `>= 3 MB` (plus date range & sort toggle; default `Largest first`).
- **One Row Per Clip:** Checkbox, thumbnail (never decoding full images on the UI thread), title + dimension badge, ID/app/date, expandable inline **Inspect formats** breakdown (plus optional "By Format" toggle), and right-aligned tabular size.
- **Non-Blocking Delete + Undo Grace Bar:** Live in-memory `Selected Count` and `Selected Size`. Clicking `Delete Selected` removes rows immediately via a single background batch transaction and shows a temporary **Undo** bar before unreferenced external blob files are unlinked at idle.

---

## 6. Familiar Shortcuts (Ditto Muscle Memory)

| Shortcut | Action |
|---|---|
| `Ctrl + \`` | Global hotkey: open / focus Diptych popup |
| `Enter` / Double-Click | Paste selected clip(s) into previous window |
| `Shift + Enter` | Paste plain text only (`CF_UNICODETEXT`) |
| `F3` | Open/toggle full description & image peek window |
| `Esc` | Close popup |
| `Ctrl + Space` | Toggle always-on-top / pinned popup mode |
| `Alt + Enter` | Open Clip Properties / Format Inspector |
| `Ctrl + G` | Toggle Groups tree view |
| `Backspace` | Navigate to parent Group |
| `F7` / `Ctrl + F7` | New Group with selection / empty Group |
| `Ctrl + C / X / V` | Internal copy/cut/paste between Groups |
| `Up / Down` (or `N / P` in peek) | Navigate clips |

---

## 7. DRY Implementation Rule

Define dark and light palettes once in the UI theme module (`crates/ui/src/theme.rs` when UI implementation begins). No feature view or renderer code may hardcode hex colors or magic spacing offsets outside the token module.

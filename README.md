<p align="center">
  <img src="assets/icons/png/icon-128.png" width="96" height="96" alt="Diptych Duplicate Frames icon" />
</p>

<h1 align="center">Diptych</h1>

<p align="center">
  A fast, low-footprint, original-quality Windows 10/11 clipboard manager built in pure Rust with native Win32, Direct2D, DirectWrite, and DirectComposition.
</p>

<p align="center">
  <strong>MIT Licensed</strong> · Local-first · Zero telemetry · Lossless media storage
</p>

---

## Why Diptych

Diptych is an original, clean-room Windows clipboard manager designed for heavy screenshot, image, video, file, and text workflows—inspired by the usability and muscle-memory shortcuts of classic clipboard managers while engineered from scratch for speed, tiny idle footprint, and instant storage management.

- **Instant feel:** Event-driven Win32 clipboard listener, pre-created resident popup, in-memory search index, and Direct2D/DirectComposition rendering.
- **Full media support at 100% original quality:** Text, HTML, RTF, images (`PNG`/`CF_DIB`), videos, and file lists (`CF_HDROP`). No lossy transcoding or re-encoding—storage savings come from eliminating redundant duplicate formats (like storing raw `CF_DIB` alongside an identical `PNG`), content-hash deduplication, and lossless `zstd` compression for oversized text/HTML/RTF.
- **Fast storage management:** Metadata and blobs are strictly separated, with large media stored as external content-addressed files so opening "Delete Clip Data" and bulk-deleting huge clips never freezes the UI or requires rewriting a multi-GB SQLite database.
- **Clean licensing:** MIT-licensed original Rust codebase, pure MIT/Apache-2.0 dependency story, and original **Duplicate Frames** artwork.

## Documentation

- [ARCHITECTURE.md](ARCHITECTURE.md) — System design, storage model, performance budgets, clean-room rules, and staged roadmap
- [DESIGN.md](DESIGN.md) — 60-30-10 icon-derived Dark & Light color palettes, WCAG 2.2 AA contrast audit, layout specs, and familiar shortcuts

## Status

Early foundation — setting up repository, architecture, and Cargo workspace before building Phase 1 MVP in stages.

## License

[MIT](LICENSE)

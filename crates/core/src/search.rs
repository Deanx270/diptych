//! Compact UTF-8 summary arena and SIMD fuzzy search powered by `frizbee` (MIT).

use frizbee::{Config, Matcher};

use crate::model::{ClipId, ClipKind, ClipSummary, GroupId};

/// Execution path requested by a parsed search query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    /// Instant in-memory search over clip previews and structured filters.
    InMemory,
    /// Full-text search across complete extracted plain text (`/f`), run asynchronously in SQLite FTS5.
    FullText,
    /// Regular-expression search (`/r`), run asynchronously off the UI thread.
    Regex,
}

/// Structured query parsed from the popup search bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    pub mode: SearchMode,
    pub kind_filter: Option<ClipKind>,
    pub app_filter: Option<String>,
    pub text: String,
}

impl SearchQuery {
    /// Parses quick filter prefixes (`img:`, `vid:`, `file:`, `txt:`, `app:`) and mode flags (`/f`, `/r`).
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        let (mode, body) = if let Some(rest) = trimmed.strip_prefix("/f ") {
            (SearchMode::FullText, rest)
        } else if trimmed == "/f" {
            (SearchMode::FullText, "")
        } else if let Some(rest) = trimmed.strip_prefix("/r ") {
            (SearchMode::Regex, rest)
        } else if trimmed == "/r" {
            (SearchMode::Regex, "")
        } else {
            (SearchMode::InMemory, trimmed)
        };

        let mut kind_filter = None;
        let mut app_filter = None;
        let mut text_parts = Vec::new();

        for token in body.split_whitespace() {
            let lower = token.to_ascii_lowercase();
            match lower.as_str() {
                "img:" | "image:" => kind_filter = Some(ClipKind::Image),
                "vid:" | "video:" => kind_filter = Some(ClipKind::Video),
                "file:" | "files:" => kind_filter = Some(ClipKind::Files),
                "txt:" | "text:" => kind_filter = Some(ClipKind::Text),
                _ => {
                    if let Some(app) = lower.strip_prefix("app:")
                        && !app.is_empty()
                    {
                        app_filter = Some(app.to_string());
                    } else {
                        text_parts.push(token);
                    }
                }
            }
        }

        Self {
            mode,
            kind_filter,
            app_filter,
            text: text_parts.join(" "),
        }
    }
}

/// Ranked clip match returned by [`SearchIndex::search`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchHit {
    pub id: ClipId,
    pub score: u16,
    pub last_used_at_ms: i64,
    pub kind: ClipKind,
    pub total_size_bytes: u64,
    pub pinned: bool,
}

/// Result returned by [`SearchIndex::search`], preserving async mode hints for callers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub query: SearchQuery,
    pub hits: Vec<SearchHit>,
}

#[derive(Debug, Clone, Copy)]
struct ArenaSlice {
    offset: u32,
    len: u32,
}

impl ArenaSlice {
    const EMPTY: Self = Self { offset: 0, len: 0 };

    fn get(self, arena: &str) -> &str {
        let start = self.offset as usize;
        let end = start + self.len as usize;
        &arena[start..end]
    }
}

#[derive(Debug, Clone, Copy)]
struct IndexEntry {
    id: ClipId,
    preview: ArenaSlice,
    app: ArenaSlice,
    kind: ClipKind,
    total_size_bytes: u64,
    last_used_at_ms: i64,
    pinned: bool,
    group_id: Option<GroupId>,
    alive: bool,
}

/// Compact in-memory summary index avoiding one heap `String` allocation per clip.
///
/// Deleted entries are tombstoned in O(1) and compacted lazily once dead slots accumulate.
#[derive(Debug, Default)]
pub struct SearchIndex {
    arena: String,
    entries: Vec<IndexEntry>,
    live_count: usize,
    dead_count: usize,
}

impl SearchIndex {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_capacity(clips: usize, avg_preview_bytes: usize) -> Self {
        Self {
            arena: String::with_capacity(clips.saturating_mul(avg_preview_bytes)),
            entries: Vec::with_capacity(clips),
            live_count: 0,
            dead_count: 0,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.live_count
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.live_count == 0
    }

    /// Bytes currently held in the contiguous UTF-8 preview/app slab.
    #[must_use]
    pub fn arena_bytes(&self) -> usize {
        self.arena.len()
    }

    /// Appends a clip summary into the arena.
    pub fn push(&mut self, summary: &ClipSummary) {
        let preview = push_slice(&mut self.arena, &summary.preview);
        let app = summary
            .source_app
            .as_deref()
            .map_or(ArenaSlice::EMPTY, |s| push_slice(&mut self.arena, s));

        self.entries.push(IndexEntry {
            id: summary.id,
            preview,
            app,
            kind: summary.kind,
            total_size_bytes: summary.total_size_bytes,
            last_used_at_ms: summary.last_used_at_ms,
            pinned: summary.pinned,
            group_id: summary.group_id,
            alive: true,
        });
        self.live_count += 1;
    }

    /// Rebuilds the entire index from a slice of summaries in one pass.
    pub fn rebuild(&mut self, summaries: &[ClipSummary]) {
        self.arena.clear();
        self.entries.clear();
        self.live_count = 0;
        self.dead_count = 0;
        let bytes: usize = summaries
            .iter()
            .map(|s| s.preview.len() + s.source_app.as_ref().map_or(0, String::len))
            .sum();
        self.arena.reserve(bytes);
        self.entries.reserve(summaries.len());
        for summary in summaries {
            self.push(summary);
        }
    }

    /// Marks matching clip IDs as deleted in O(n) without shifting memory; compacts if sparse.
    pub fn remove_ids(&mut self, ids: &[ClipId]) -> usize {
        if ids.is_empty() {
            return 0;
        }
        let mut removed = 0usize;
        for entry in &mut self.entries {
            if entry.alive && ids.contains(&entry.id) {
                entry.alive = false;
                self.live_count -= 1;
                self.dead_count += 1;
                removed += 1;
            }
        }
        if self.dead_count >= 128 && self.dead_count * 2 >= self.entries.len() {
            self.compact();
        }
        removed
    }

    /// Updates a clip's recency timestamp (e.g., after deduplicated re-copy or paste).
    pub fn touch_last_used(&mut self, id: ClipId, last_used_at_ms: i64) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.alive && e.id == id) {
            entry.last_used_at_ms = last_used_at_ms;
            return true;
        }
        false
    }

    /// Updates a clip's pinned state in memory.
    pub fn set_pinned(&mut self, id: ClipId, pinned: bool) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.alive && e.id == id) {
            entry.pinned = pinned;
            return true;
        }
        false
    }

    /// Updates a clip's group assignment in memory.
    pub fn set_group(&mut self, id: ClipId, group_id: Option<GroupId>) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.alive && e.id == id) {
            entry.group_id = group_id;
            return true;
        }
        false
    }

    /// Clears a deleted group from all in-memory clip entries without deleting clips.
    pub fn clear_group(&mut self, group_id: GroupId) {
        for entry in &mut self.entries {
            if entry.alive && entry.group_id == Some(group_id) {
                entry.group_id = None;
            }
        }
    }

    /// Returns the preview string for a live clip ID, if present.
    #[must_use]
    pub fn preview_of(&self, id: ClipId) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| e.alive && e.id == id)
            .map(|e| e.preview.get(&self.arena))
    }

    /// Rewrites live entries into a fresh contiguous UTF-8 slab, reclaiming tombstoned bytes.
    pub fn compact(&mut self) {
        if self.dead_count == 0 {
            return;
        }
        let mut new_arena = String::with_capacity(self.arena.len());
        let mut new_entries = Vec::with_capacity(self.live_count);

        for mut entry in self.entries.drain(..) {
            if !entry.alive {
                continue;
            }
            entry.preview = push_slice(&mut new_arena, entry.preview.get(&self.arena));
            entry.app = if entry.app.len > 0 {
                push_slice(&mut new_arena, entry.app.get(&self.arena))
            } else {
                ArenaSlice::EMPTY
            };
            new_entries.push(entry);
        }

        new_arena.shrink_to_fit();
        self.arena = new_arena;
        self.entries = new_entries;
        self.dead_count = 0;
    }

    /// Filters and ranks live entries synchronously using `frizbee`.
    #[must_use]
    pub fn search(&self, raw_query: &str, limit: usize) -> SearchResult {
        self.search_in_group(raw_query, None, limit)
    }

    /// Filters and ranks live entries within an optional group, keeping pinned clips on top when browsing.
    #[must_use]
    pub fn search_in_group(
        &self,
        raw_query: &str,
        group_filter: Option<GroupId>,
        limit: usize,
    ) -> SearchResult {
        let query = SearchQuery::parse(raw_query);
        if limit == 0 || query.mode != SearchMode::InMemory {
            return SearchResult {
                query,
                hits: Vec::new(),
            };
        }

        let mut candidates: Vec<&IndexEntry> = Vec::with_capacity(self.live_count);
        for entry in &self.entries {
            if !entry.alive {
                continue;
            }
            if let Some(gid) = group_filter
                && entry.group_id != Some(gid)
            {
                continue;
            }
            if let Some(kind) = query.kind_filter
                && entry.kind != kind
            {
                continue;
            }
            if let Some(app_filter) = query.app_filter.as_deref() {
                let app = entry.app.get(&self.arena);
                if !app.to_ascii_lowercase().contains(app_filter) {
                    continue;
                }
            }
            candidates.push(entry);
        }

        let mut hits = if query.text.is_empty() {
            candidates
                .into_iter()
                .map(|e| SearchHit {
                    id: e.id,
                    score: 0,
                    last_used_at_ms: e.last_used_at_ms,
                    kind: e.kind,
                    total_size_bytes: e.total_size_bytes,
                    pinned: e.pinned,
                })
                .collect::<Vec<_>>()
        } else {
            let haystacks: Vec<&str> = candidates
                .iter()
                .map(|e| e.preview.get(&self.arena))
                .collect();
            let config = Config {
                max_typos: Some(0),
                ..Config::default()
            };
            let mut matcher = Matcher::from_query(&query.text, &config);
            matcher
                .match_list(&haystacks)
                .into_iter()
                .map(|m| {
                    let e = candidates[m.index as usize];
                    SearchHit {
                        id: e.id,
                        score: m.score,
                        last_used_at_ms: e.last_used_at_ms,
                        kind: e.kind,
                        total_size_bytes: e.total_size_bytes,
                        pinned: e.pinned,
                    }
                })
                .collect()
        };

        let browse = query.text.is_empty();
        hits.sort_by(|a, b| {
            let pin_ord = if browse {
                b.pinned.cmp(&a.pinned)
            } else {
                std::cmp::Ordering::Equal
            };
            pin_ord
                .then_with(|| b.score.cmp(&a.score))
                .then_with(|| b.pinned.cmp(&a.pinned))
                .then_with(|| b.last_used_at_ms.cmp(&a.last_used_at_ms))
                .then_with(|| b.id.cmp(&a.id))
        });
        hits.truncate(limit);

        SearchResult { query, hits }
    }

    /// Returns the group ID for a live clip, if assigned.
    #[must_use]
    pub fn group_of(&self, id: ClipId) -> Option<GroupId> {
        self.entries
            .iter()
            .find(|e| e.alive && e.id == id)
            .and_then(|e| e.group_id)
    }
}

fn push_slice(arena: &mut String, text: &str) -> ArenaSlice {
    let offset = u32::try_from(arena.len()).expect("search arena exceeded 4 GiB");
    let len = u32::try_from(text.len()).expect("preview exceeded 4 GiB");
    arena.push_str(text);
    ArenaSlice { offset, len }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(id: i64, preview: &str, app: &str, kind: ClipKind, last_used: i64) -> ClipSummary {
        ClipSummary {
            id: ClipId(id),
            created_at_ms: last_used,
            last_used_at_ms: last_used,
            preview: preview.to_string(),
            source_app: Some(app.to_string()),
            kind,
            total_size_bytes: 1024,
            raw_size_bytes: 1024,
            pinned: false,
            group_id: None,
            thumb_id: None,
        }
    }

    #[test]
    fn parses_filters_and_search_modes() {
        let q = SearchQuery::parse("img: app:Code screenshot !temp");
        assert_eq!(q.mode, SearchMode::InMemory);
        assert_eq!(q.kind_filter, Some(ClipKind::Image));
        assert_eq!(q.app_filter.as_deref(), Some("code"));
        assert_eq!(q.text, "screenshot !temp");

        let ft = SearchQuery::parse("/f sqlite pragma");
        assert_eq!(ft.mode, SearchMode::FullText);
        assert_eq!(ft.text, "sqlite pragma");

        let rx = SearchQuery::parse("/r ^err_[0-9]+");
        assert_eq!(rx.mode, SearchMode::Regex);
        assert_eq!(rx.text, "^err_[0-9]+");
    }

    #[test]
    fn fuzzy_search_filters_by_kind_app_and_negation() {
        let mut idx = SearchIndex::new();
        idx.push(&summary(1, "Screenshot rooftops PNG", "SnippingTool.exe", ClipKind::Image, 100));
        idx.push(&summary(2, "Screenshot temp draft", "SnippingTool.exe", ClipKind::Image, 200));
        idx.push(&summary(3, "PRAGMA journal_mode = WAL;", "Code.exe", ClipKind::Text, 300));
        idx.push(&summary(4, "bug-repro-lag.mp4", "SnippingTool.exe", ClipKind::Video, 400));

        let res = idx.search("img: screen !draft", 10);
        assert_eq!(res.hits.len(), 1);
        assert_eq!(res.hits[0].id, ClipId(1));

        let app_res = idx.search("app:code wal", 10);
        assert_eq!(app_res.hits.len(), 1);
        assert_eq!(app_res.hits[0].id, ClipId(3));

        let browse = idx.search("", 2);
        assert_eq!(browse.hits[0].id, ClipId(4));
        assert_eq!(browse.hits[1].id, ClipId(3));
    }

    #[test]
    fn remove_and_compact_reclaim_arena_space() {
        let mut idx = SearchIndex::new();
        idx.push(&summary(1, &"a".repeat(200), "App", ClipKind::Text, 10));
        idx.push(&summary(2, "keep me", "App", ClipKind::Text, 20));
        let before = idx.arena_bytes();

        assert_eq!(idx.remove_ids(&[ClipId(1)]), 1);
        assert_eq!(idx.len(), 1);
        assert_eq!(idx.preview_of(ClipId(1)), None);
        assert_eq!(idx.preview_of(ClipId(2)), Some("keep me"));

        idx.compact();
        assert!(idx.arena_bytes() < before);
        assert_eq!(idx.preview_of(ClipId(2)), Some("keep me"));
    }

    #[test]
    fn pinned_clips_float_to_top_and_group_filter_scopes_results() {
        let mut idx = SearchIndex::new();
        idx.push(&summary(1, "old pinned", "App", ClipKind::Text, 10));
        idx.push(&summary(2, "new unpinned", "App", ClipKind::Text, 99));
        idx.push(&summary(3, "work note", "App", ClipKind::Text, 50));
        assert!(idx.set_pinned(ClipId(1), true));
        assert!(idx.set_group(ClipId(3), Some(GroupId(7))));

        let browse = idx.search("", 10);
        assert_eq!(browse.hits[0].id, ClipId(1));
        assert_eq!(browse.hits[1].id, ClipId(2));

        let grouped = idx.search_in_group("", Some(GroupId(7)), 10);
        assert_eq!(grouped.hits.len(), 1);
        assert_eq!(grouped.hits[0].id, ClipId(3));

        idx.clear_group(GroupId(7));
        assert!(idx.search_in_group("", Some(GroupId(7)), 10).hits.is_empty());
        assert_eq!(idx.group_of(ClipId(3)), None);
    }

    #[test]
    fn searches_thousands_of_clips_cleanly() {
        let mut idx = SearchIndex::with_capacity(2_000, 40);
        for i in 0..2_000i64 {
            let preview = if i == 1_337 {
                "stray-signal-rooftops.png"
            } else {
                "regular clipboard snippet entry"
            };
            idx.push(&summary(i, preview, "Explorer.exe", ClipKind::Image, i));
        }

        let res = idx.search("rooftops", 10);
        assert_eq!(res.hits.first().map(|h| h.id), Some(ClipId(1_337)));
    }
}

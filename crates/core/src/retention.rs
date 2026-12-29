//! Byte-budgeted retention planning and non-blocking deletion undo helpers.

use crate::model::ClipId;

/// Configurable retention caps. `None` disables the corresponding cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionPolicy {
    pub max_total_bytes: Option<u64>,
    pub max_clips: Option<usize>,
    pub max_age_ms: Option<i64>,
    pub exempt_pinned: bool,
    pub exempt_grouped: bool,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            // 1 GiB default budget; pinned and grouped clips stay protected.
            max_total_bytes: Some(1024 * 1024 * 1024),
            max_clips: Some(25_000),
            max_age_ms: None,
            exempt_pinned: true,
            exempt_grouped: true,
        }
    }
}

/// Minimal per-clip metadata required to plan eviction without touching blob storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionCandidate {
    pub id: ClipId,
    pub last_used_at_ms: i64,
    pub total_size_bytes: u64,
    pub pinned: bool,
    pub has_group: bool,
}

impl RetentionCandidate {
    fn is_exempt(&self, policy: &RetentionPolicy) -> bool {
        (policy.exempt_pinned && self.pinned) || (policy.exempt_grouped && self.has_group)
    }
}

/// Deterministic eviction plan summarizing which clips to drop and how many bytes are reclaimed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionPlan {
    pub evict_ids: Vec<ClipId>,
    pub reclaimed_bytes: u64,
    pub remaining_bytes: u64,
    pub remaining_clips: usize,
}

/// Computes which clips should be evicted at idle to satisfy age, count, and byte-budget caps.
///
/// Oldest clips (by `last_used_at_ms`, then smallest `ClipId`) are evicted first. Pinned and
/// grouped clips are never evicted when exempted, though their bytes still count toward totals.
#[must_use]
pub fn plan_retention(
    candidates: &[RetentionCandidate],
    policy: &RetentionPolicy,
    now_ms: i64,
) -> RetentionPlan {
    let mut ordered: Vec<&RetentionCandidate> = candidates.iter().collect();
    ordered.sort_by_key(|c| (c.last_used_at_ms, c.id));

    let mut remaining_bytes: u64 = ordered.iter().map(|c| c.total_size_bytes).sum();
    let mut remaining_clips: usize = ordered.len();
    let mut evict_ids = Vec::new();
    let mut reclaimed_bytes = 0u64;

    let age_cutoff = policy.max_age_ms.map(|age| now_ms.saturating_sub(age));

    for item in ordered {
        if item.is_exempt(policy) {
            continue;
        }

        let too_old = age_cutoff.is_some_and(|cutoff| item.last_used_at_ms < cutoff);
        let too_many = policy
            .max_clips
            .is_some_and(|cap| remaining_clips > cap);
        let too_big = policy
            .max_total_bytes
            .is_some_and(|cap| remaining_bytes > cap);

        if too_old || too_many || too_big {
            evict_ids.push(item.id);
            reclaimed_bytes = reclaimed_bytes.saturating_add(item.total_size_bytes);
            remaining_bytes = remaining_bytes.saturating_sub(item.total_size_bytes);
            remaining_clips = remaining_clips.saturating_sub(1);
        }
    }

    RetentionPlan {
        evict_ids,
        reclaimed_bytes,
        remaining_bytes,
        remaining_clips,
    }
}

/// Splits a bulk delete list into bounded SQLite `IN (...)` parameter chunks.
#[must_use]
pub fn chunk_ids(ids: &[ClipId], chunk_size: usize) -> Vec<&[ClipId]> {
    let size = chunk_size.max(1);
    ids.chunks(size).collect()
}

/// One pending user delete batch held briefly so Storage Manager can offer instant Undo
/// before unreferenced external blob files are unlinked asynchronously.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingDeleteBatch {
    pub clip_ids: Vec<ClipId>,
    pub reclaimed_bytes: u64,
    pub expires_at_ms: i64,
}

/// Tracks recent Storage Manager deletions awaiting final blob sweep after a grace window.
#[derive(Debug, Clone, Default)]
pub struct UndoQueue {
    batches: Vec<PendingDeleteBatch>,
    grace_ms: i64,
}

impl UndoQueue {
    #[must_use]
    pub fn new(grace_ms: i64) -> Self {
        Self {
            batches: Vec::new(),
            grace_ms: grace_ms.max(0),
        }
    }

    pub fn push(&mut self, clip_ids: Vec<ClipId>, reclaimed_bytes: u64, now_ms: i64) {
        if clip_ids.is_empty() {
            return;
        }
        self.batches.push(PendingDeleteBatch {
            clip_ids,
            reclaimed_bytes,
            expires_at_ms: now_ms.saturating_add(self.grace_ms),
        });
    }

    /// Restores the most recent pending batch before its grace deadline expires.
    pub fn pop_undo(&mut self, now_ms: i64) -> Option<PendingDeleteBatch> {
        let idx = self
            .batches
            .iter()
            .rposition(|b| now_ms < b.expires_at_ms)?;
        Some(self.batches.remove(idx))
    }

    /// Drains all batches whose grace period has elapsed and are ready for async blob sweep.
    pub fn drain_expired(&mut self, now_ms: i64) -> Vec<PendingDeleteBatch> {
        let mut expired = Vec::new();
        let mut keep = Vec::with_capacity(self.batches.len());
        for batch in self.batches.drain(..) {
            if now_ms >= batch.expires_at_ms {
                expired.push(batch);
            } else {
                keep.push(batch);
            }
        }
        self.batches = keep;
        expired
    }

    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.batches.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(id: i64, last_used_at_ms: i64, bytes: u64, pinned: bool, has_group: bool) -> RetentionCandidate {
        RetentionCandidate {
            id: ClipId(id),
            last_used_at_ms,
            total_size_bytes: bytes,
            pinned,
            has_group,
        }
    }

    #[test]
    fn evicts_oldest_unprotected_clips_for_byte_budget() {
        let items = vec![
            cand(1, 100, 50, true, false),  // pinned: exempt
            cand(2, 110, 40, false, true),  // grouped: exempt
            cand(3, 120, 60, false, false), // evicted first
            cand(4, 130, 50, false, false), // evicted second
            cand(5, 140, 30, false, false), // kept
        ];
        let policy = RetentionPolicy {
            max_total_bytes: Some(130),
            max_clips: None,
            max_age_ms: None,
            exempt_pinned: true,
            exempt_grouped: true,
        };
        let plan = plan_retention(&items, &policy, 500);
        assert_eq!(plan.evict_ids, vec![ClipId(3), ClipId(4)]);
        assert_eq!(plan.reclaimed_bytes, 110);
        assert_eq!(plan.remaining_bytes, 120);
        assert_eq!(plan.remaining_clips, 3);
    }

    #[test]
    fn enforces_age_and_count_caps_without_double_eviction() {
        let items = vec![
            cand(1, 10, 10, false, false),
            cand(2, 20, 10, false, false),
            cand(3, 95, 10, false, false),
            cand(4, 98, 10, false, false),
        ];
        let policy = RetentionPolicy {
            max_total_bytes: None,
            max_clips: Some(2),
            max_age_ms: Some(50),
            exempt_pinned: true,
            exempt_grouped: true,
        };
        let plan = plan_retention(&items, &policy, 100);
        assert_eq!(plan.evict_ids, vec![ClipId(1), ClipId(2)]);
        assert_eq!(plan.remaining_clips, 2);
    }

    #[test]
    fn chunk_ids_bounds_batch_sizes() {
        let ids: Vec<ClipId> = (1..=5).map(ClipId).collect();
        let chunks = chunk_ids(&ids, 2);
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[0], &[ClipId(1), ClipId(2)]);
        assert_eq!(chunks[2], &[ClipId(5)]);
    }

    #[test]
    fn undo_queue_restores_before_expiry_and_drains_after() {
        let mut queue = UndoQueue::new(5_000);
        queue.push(vec![ClipId(10)], 1_000, 100);
        queue.push(vec![ClipId(11)], 2_000, 2_000);

        let undone = queue.pop_undo(3_000).unwrap();
        assert_eq!(undone.clip_ids, vec![ClipId(11)]);
        assert_eq!(queue.pending_count(), 1);

        assert!(queue.drain_expired(5_099).is_empty());
        let expired = queue.drain_expired(5_100);
        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0].clip_ids, vec![ClipId(10)]);
        assert_eq!(queue.pending_count(), 0);
    }
}

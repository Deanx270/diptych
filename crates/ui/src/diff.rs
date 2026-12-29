const MAX_DIFF_LINES: usize = 400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffKind {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
}

/// Computes a bounded line-level LCS diff between `left` and `right`.
///
/// Caps each input at `MAX_DIFF_LINES` lines so comparing huge clips never stalls the UI.
#[must_use]
pub fn compute_line_diff(left: &str, right: &str) -> (Vec<DiffLine>, usize, usize) {
    let a: Vec<&str> = left.lines().take(MAX_DIFF_LINES).collect();
    let b: Vec<&str> = right.lines().take(MAX_DIFF_LINES).collect();
    let m = a.len();
    let n = b.len();
    let stride = n + 1;
    let mut dp = vec![0u16; (m + 1) * stride];

    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i * stride + j] = if a[i] == b[j] {
                dp[(i + 1) * stride + j + 1] + 1
            } else {
                dp[(i + 1) * stride + j].max(dp[i * stride + j + 1])
            };
        }
    }

    let mut out = Vec::with_capacity(m.max(n));
    let mut i = 0;
    let mut j = 0;
    let mut added = 0;
    let mut removed = 0;

    while i < m && j < n {
        if a[i] == b[j] {
            out.push(DiffLine {
                kind: DiffKind::Same,
                text: a[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if dp[(i + 1) * stride + j] >= dp[i * stride + j + 1] {
            out.push(DiffLine {
                kind: DiffKind::Removed,
                text: a[i].to_string(),
            });
            removed += 1;
            i += 1;
        } else {
            out.push(DiffLine {
                kind: DiffKind::Added,
                text: b[j].to_string(),
            });
            added += 1;
            j += 1;
        }
    }
    while i < m {
        out.push(DiffLine {
            kind: DiffKind::Removed,
            text: a[i].to_string(),
        });
        removed += 1;
        i += 1;
    }
    while j < n {
        out.push(DiffLine {
            kind: DiffKind::Added,
            text: b[j].to_string(),
        });
        added += 1;
        j += 1;
    }
    (out, added, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diffs_added_removed_and_unchanged_lines() {
        let (lines, added, removed) = compute_line_diff("a\nb\nc\n", "a\nx\nc\nd\n");
        assert_eq!(added, 2);
        assert_eq!(removed, 1);
        assert_eq!(
            lines,
            vec![
                DiffLine {
                    kind: DiffKind::Same,
                    text: "a".to_string()
                },
                DiffLine {
                    kind: DiffKind::Removed,
                    text: "b".to_string()
                },
                DiffLine {
                    kind: DiffKind::Added,
                    text: "x".to_string()
                },
                DiffLine {
                    kind: DiffKind::Same,
                    text: "c".to_string()
                },
                DiffLine {
                    kind: DiffKind::Added,
                    text: "d".to_string()
                },
            ]
        );
    }
}

use crate::types::{DiffOp, WordDiff};

/// Character-level normalized Levenshtein similarity in `[0.0, 1.0]`.
pub fn char_similarity(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.0;
    }
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let m = ac.len();
    let n = bc.len();
    if m == 0 || n == 0 {
        return 0.0;
    }
    let max_len = m.max(n);
    if (m.abs_diff(n) as f32) / (max_len as f32) > 0.65 {
        return 0.0;
    }

    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];

    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = usize::from(ac[i - 1] != bc[j - 1]);
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    1.0 - (prev[n] as f32) / (max_len as f32)
}

/// Computes word-level alignment & diff between `expected_words` (canonical) and
/// `actual_words` (quoted by LLM/user), allowing minor Uthmani/Imlai character differences
/// to be recognized as substitutions vs exact matches.
pub fn compute_word_diff(expected_words: &[&str], actual_words: &[&str]) -> (f32, Vec<WordDiff>) {
    let m = expected_words.len();
    let n = actual_words.len();
    if m == 0 || n == 0 {
        return (0.0, Vec::new());
    }

    // DP table of edit costs
    let mut dp = vec![vec![0.0f32; n + 1]; m + 1];
    for (i, row) in dp.iter_mut().enumerate().take(m + 1) {
        row[0] = i as f32;
    }
    for (j, cell) in dp[0].iter_mut().enumerate().take(n + 1) {
        *cell = j as f32;
    }

    for i in 1..=m {
        for j in 1..=n {
            let sub_cost = if expected_words[i - 1] == actual_words[j - 1] {
                0.0
            } else {
                // Partial word mutation costs slightly less than a completely unrelated word
                let sim = char_similarity(expected_words[i - 1], actual_words[j - 1]);
                if sim >= 0.72 { 0.5 } else { 1.0 }
            };
            let del = dp[i - 1][j] + 1.0;
            let ins = dp[i][j - 1] + 1.0;
            let sub = dp[i - 1][j - 1] + sub_cost;
            dp[i][j] = sub.min(del).min(ins);
        }
    }

    let max_len = m.max(n) as f32;
    let similarity = (1.0 - dp[m][n] / max_len).clamp(0.0, 1.0);

    // Backtrack for exact diff ops
    let mut diffs = Vec::new();
    let mut i = m;
    let mut j = n;
    while i > 0 || j > 0 {
        if i > 0 && j > 0 {
            let same = expected_words[i - 1] == actual_words[j - 1];
            let sub_cost = if same {
                0.0
            } else if char_similarity(expected_words[i - 1], actual_words[j - 1]) >= 0.72 {
                0.5
            } else {
                1.0
            };
            if (dp[i][j] - (dp[i - 1][j - 1] + sub_cost)).abs() < 1e-4 {
                diffs.push(WordDiff {
                    op: if same {
                        DiffOp::Equal
                    } else {
                        DiffOp::Substituted
                    },
                    expected: Some(expected_words[i - 1].to_string()),
                    actual: Some(actual_words[j - 1].to_string()),
                });
                i -= 1;
                j -= 1;
                continue;
            }
        }
        if i > 0 && (dp[i][j] - (dp[i - 1][j] + 1.0)).abs() < 1e-4 {
            diffs.push(WordDiff {
                op: DiffOp::Missing,
                expected: Some(expected_words[i - 1].to_string()),
                actual: None,
            });
            i -= 1;
        } else {
            diffs.push(WordDiff {
                op: DiffOp::Extra,
                expected: None,
                actual: Some(actual_words[j - 1].to_string()),
            });
            j -= 1;
        }
    }

    diffs.reverse();
    (similarity, diffs)
}

/// Finds the best contiguous word window inside `canonical_words` matching `query_words`.
/// Essential when someone quotes a famous segment of a long ayah (e.g., first sentence of
/// Ayat al-Kursi 2:255 or the Rabbana dua inside 2:201/2:286).
pub fn best_word_window_match(
    canonical_words: &[&str],
    query_words: &[&str],
) -> (f32, usize, usize, Vec<WordDiff>) {
    let qlen = query_words.len();
    let clen = canonical_words.len();
    if qlen == 0 || clen == 0 {
        return (0.0, 0, 0, Vec::new());
    }
    if clen <= qlen + 2 {
        let (sim, diffs) = compute_word_diff(canonical_words, query_words);
        return (sim, 0, clen, diffs);
    }

    // Precompute O(1) prefix-sum of query-word hits across `canonical_words`
    // so scanning 1,000-word lossless hadiths skips non-overlapping windows in nanoseconds.
    let mut prefix_hits = vec![0usize; clen + 1];
    for (idx, cw) in canonical_words.iter().enumerate() {
        let is_hit = usize::from(query_words.contains(cw));
        prefix_hits[idx + 1] = prefix_hits[idx] + is_hit;
    }
    if prefix_hits[clen] == 0 {
        return (0.0, 0, 0, Vec::new());
    }

    let mut best_sim = -1.0f32;
    let mut best_range = (0usize, clen);
    let mut best_diffs = Vec::new();

    // Candidate window lengths around qlen (handles 1–2 missing or extra words!)
    let min_w = qlen.saturating_sub(2).max(1);
    let max_w = (qlen + 2).min(clen);
    let min_hits = qlen.div_ceil(3);

    for wlen in min_w..=max_w {
        for start in 0..=(clen - wlen) {
            // O(1) hit bound before allocating or running DP
            if prefix_hits[start + wlen] - prefix_hits[start] < min_hits {
                continue;
            }
            let slice = &canonical_words[start..start + wlen];
            let shared = query_words.iter().filter(|w| slice.contains(w)).count();
            if shared * 3 < qlen {
                continue;
            }
            let (sim, diffs) = compute_word_diff(slice, query_words);
            if sim > best_sim {
                best_sim = sim;
                best_range = (start, start + wlen);
                best_diffs = diffs;
            }
        }
    }

    if best_sim < 0.0 {
        (0.0, 0, 0, Vec::new())
    } else {
        (best_sim, best_range.0, best_range.1, best_diffs)
    }
}

/// Extracts byte 3-grams from an ASCII phonetic skeleton for sub-millisecond indexing.
pub fn ascii_trigrams(s: &str) -> Vec<[u8; 3]> {
    let b = s.as_bytes();
    if b.len() < 3 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(b.len() - 2);
    for win in b.windows(3) {
        out.push([win[0], win[1], win[2]]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_diff_catches_missing_and_substituted_words() {
        let expected = ["بسم", "الله", "الرحمن", "الرحيم"];
        let actual = ["بسم", "الله", "الكريم"];
        let (sim, diffs) = compute_word_diff(&expected, &actual);
        assert!(sim > 0.4 && sim < 0.9);
        assert!(diffs.iter().any(|d| d.op != DiffOp::Equal));
    }
}

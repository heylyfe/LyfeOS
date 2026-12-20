//! Small, allocation-light fuzzy matcher.
//!
//! Written for this project (no third-party matcher code). The design goals
//! are predictable quality for launcher-style queries and enough speed to
//! rank tens of thousands of catalog entries per keystroke:
//!
//! 1. a per-token character mask rejects impossible candidates in O(1);
//! 2. exact/prefix/word/substring matches take the cheap path;
//! 3. subsequence matching (gaps) is the last resort and is length-capped.
//!
//! Only the title ranges are returned for highlighting; secondary text (a
//! path or keywords) contributes score but not ranges.

use std::ops::Range;

const EXACT: i64 = 1400;
const PREFIX: i64 = 1100;
const WORD: i64 = 900;
const SUBSTR: i64 = 700;
const SUBSEQ: i64 = 400;
const SECONDARY_PERCENT: i64 = 55;
const ALL_IN_TITLE_BONUS: i64 = 120;
const FIRST_PREFIX_BONUS: i64 = 80;
/// A hit whose visible title matches at all must outrank one that only
/// matched metadata/keywords.
const TITLE_MATCH_BONUS: i64 = 600;

/// Result of matching one item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub score: i64,
    /// Sorted, merged character ranges in the primary text.
    pub ranges: Vec<Range<u32>>,
}

#[derive(Clone, Debug)]
struct PreparedToken {
    chars: Vec<char>,
    mask: u64,
}

/// A query prepared once and scored against many candidates.
#[derive(Clone, Debug, Default)]
pub struct Matcher {
    tokens: Vec<PreparedToken>,
}

impl Matcher {
    pub fn new(tokens: &[String]) -> Self {
        Self {
            tokens: tokens
                .iter()
                .filter(|t| !t.is_empty())
                .map(|t| {
                    let chars: Vec<char> = t.chars().collect();
                    PreparedToken {
                        // Non-ASCII text may fold to different characters
                        // (ß/ss), so the cheap mask filter is only trusted
                        // for pure-ASCII tokens.
                        mask: if t.is_ascii() {
                            mask_of(chars.iter().copied())
                        } else {
                            0
                        },
                        chars,
                    }
                })
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    /// Score `primary`, falling back to `secondary` (path/keywords) for tokens
    /// that do not appear in the primary text.
    pub fn score(&self, primary: &str, secondary: Option<&str>) -> Option<Match> {
        match secondary {
            Some(secondary) => self.score_multi(primary, &[secondary]),
            None => self.score_multi(primary, &[]),
        }
    }

    /// Score `primary`, falling back to the best of several secondary texts.
    /// Only the primary text contributes highlight ranges.
    pub fn score_multi(&self, primary: &str, secondary: &[&str]) -> Option<Match> {
        if self.tokens.is_empty() {
            return None;
        }
        let primary_mask = mask_of(primary.chars());
        let secondary_masks: Vec<u64> = secondary
            .iter()
            .map(|text| mask_of(text.chars()))
            .collect();

        let mut total = 0i64;
        let mut ranges: Vec<Range<u32>> = Vec::new();
        let mut all_in_title = true;
        let mut any_in_title = false;

        for (index, token) in self.tokens.iter().enumerate() {
            if token.mask & !primary_mask == 0 {
                if let Some((score, range)) = score_one(token, primary) {
                    any_in_title = true;
                    let mut score = score;
                    if index == 0 && range.start == 0 {
                        score += FIRST_PREFIX_BONUS;
                    }
                    total += score;
                    ranges.push(range);
                    continue;
                }
            }
            all_in_title = false;
            let mut best: Option<i64> = None;
            for (secondary_index, text) in secondary.iter().enumerate() {
                if token.mask & !secondary_masks[secondary_index] != 0 {
                    continue;
                }
                if let Some((score, _)) = score_one(token, text) {
                    best = Some(best.map_or(score, |current| current.max(score)));
                }
            }
            let score = best?;
            total += score * SECONDARY_PERCENT / 100;
        }

        if any_in_title {
            total += TITLE_MATCH_BONUS;
        }
        if all_in_title {
            total += ALL_IN_TITLE_BONUS;
        }
        Some(Match {
            score: total,
            ranges: merge_ranges(ranges),
        })
    }
}

/// Convenience for small call sites (catalogs, tests).
pub fn score_text(tokens: &[String], text: &str) -> Option<Match> {
    Matcher::new(tokens).score(text, None)
}

fn mask_of(chars: impl Iterator<Item = char>) -> u64 {
    let mut mask = 0u64;
    for ch in chars {
        let c = ch.to_ascii_lowercase();
        let bit = match c {
            'a'..='z' => c as u32 - 'a' as u32,
            '0'..='9' => 26 + (c as u32 - '0' as u32),
            c if c.is_ascii() => continue,
            _ => 63,
        };
        mask |= 1 << bit;
    }
    mask
}

fn score_one(token: &PreparedToken, hay: &str) -> Option<(i64, Range<u32>)> {
    if hay.is_empty() {
        return None;
    }
    let hay_len = hay.chars().count() as i64;
    let length_bonus = (64 - hay_len.min(64)) * 2;

    let (lower, char_map) = lower_chars(hay);
    if token.chars.is_empty() {
        return None;
    }

    // Exact.
    if lower.as_slice() == token.chars.as_slice() {
        return Some((EXACT + length_bonus, 0..hay_len as u32));
    }

    // Prefix.
    if starts_with(&lower, &token.chars) {
        return Some((
            PREFIX + length_bonus,
            0..token.chars.len() as u32,
        ));
    }

    // Best substring occurrence: prefer a word start, then earliest.
    if let Some((start, end)) = best_substring(&lower, &token.chars) {
        let at_word = start == 0 || is_separator(lower[start - 1]);
        let base = if at_word { WORD } else { SUBSTR };
        let position_penalty = (start as i64).min(32) * 2;
        return Some((
            base + length_bonus - position_penalty,
            char_map_range(&char_map, start, end),
        ));
    }

    // Subsequence fallback, capped so worst-case work stays bounded.
    if token.chars.len() >= 2 && token.chars.len() <= 12 && lower.len() <= 192 {
        if let Some((start, end)) = subsequence_span(&lower, &token.chars) {
            let span = (end - start) as i64;
            let gaps = span - token.chars.len() as i64;
            return Some((
                SUBSEQ - gaps * 6 - (start as i64).min(32) * 2,
                char_map_range(&char_map, start, end),
            ));
        }
    }
    None
}

/// Lowercase the haystack and remember, for each lowercase char, its index in
/// the original char sequence. ASCII is the fast path (identity mapping).
fn lower_chars(hay: &str) -> (Vec<char>, Option<Vec<u32>>) {
    if hay.is_ascii() {
        return (hay.chars().map(|c| c.to_ascii_lowercase()).collect(), None);
    }
    let mut lower = Vec::with_capacity(hay.chars().count());
    let mut map = Vec::with_capacity(lower.capacity());
    for (index, ch) in hay.chars().enumerate() {
        for folded in ch.to_lowercase() {
            lower.push(folded);
            map.push(index as u32);
        }
    }
    (lower, Some(map))
}

fn char_map_range(map: &Option<Vec<u32>>, start: usize, end: usize) -> Range<u32> {
    match map {
        None => start as u32..end as u32,
        Some(map) => {
            let first = map.get(start).copied().unwrap_or(0);
            let last = map.get(end.saturating_sub(1)).copied().unwrap_or(first);
            first..last + 1
        }
    }
}

fn starts_with(hay: &[char], needle: &[char]) -> bool {
    hay.len() >= needle.len() && hay[..needle.len()] == *needle
}

fn best_substring(hay: &[char], needle: &[char]) -> Option<(usize, usize)> {
    if needle.len() > hay.len() || needle.is_empty() {
        return None;
    }
    let mut best: Option<(usize, usize)> = None;
    for start in 0..=hay.len() - needle.len() {
        if hay[start..start + needle.len()] == *needle {
            let at_word = start == 0 || is_separator(hay[start - 1]);
            match best {
                None => best = Some((start, start + needle.len())),
                Some((best_start, best_end)) => {
                    let best_word =
                        best_start == 0 || is_separator(hay[best_start - 1]);
                    if at_word && !best_word {
                        best = Some((start, start + needle.len()));
                    } else if !at_word && !best_word {
                        // Keep the earliest of equally weak matches.
                        debug_assert!(best_end > best_start);
                    }
                }
            }
        }
    }
    best
}

/// Smallest window containing `needle` as a subsequence (two-pointer).
fn subsequence_span(hay: &[char], needle: &[char]) -> Option<(usize, usize)> {
    debug_assert!(!needle.is_empty());
    let mut best: Option<(usize, usize)> = None;
    let mut from = 0usize;
    while from + needle.len() <= hay.len() {
        let mut ni = 0usize;
        let mut end = None;
        for (offset, ch) in hay[from..].iter().enumerate() {
            if *ch == needle[ni] {
                ni += 1;
                if ni == needle.len() {
                    end = Some(from + offset + 1);
                    break;
                }
            }
        }
        let end = match end {
            Some(end) => end,
            None => break,
        };
        // Backtrack to the tightest start.
        let mut start = end;
        let mut ni = needle.len();
        while ni > 0 {
            start -= 1;
            if hay[start] == needle[ni - 1] {
                ni -= 1;
            }
        }
        if best.map_or(true, |(bs, be)| end - start < be - bs) {
            best = Some((start, end));
        }
        from = start + 1;
    }
    best
}

fn is_separator(ch: char) -> bool {
    !ch.is_alphanumeric()
}

fn merge_ranges(mut ranges: Vec<Range<u32>>) -> Vec<Range<u32>> {
    if ranges.len() <= 1 {
        return ranges;
    }
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<u32>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(text: &str) -> Vec<String> {
        text.split_whitespace().map(|t| t.to_lowercase()).collect()
    }

    #[test]
    fn exact_beats_prefix_beats_substring() {
        let t = tokens("chrome");
        let exact = score_text(&t, "chrome").unwrap();
        let prefix = score_text(&t, "chrome settings").unwrap();
        let substring = score_text(&t, "google chrome helper").unwrap();
        assert!(exact.score > prefix.score, "{exact:?} vs {prefix:?}");
        assert!(prefix.score > substring.score, "{prefix:?} vs {substring:?}");
    }

    #[test]
    fn word_start_beats_middle_of_word() {
        let t = tokens("edit");
        let word = score_text(&t, "Text Editor").unwrap();
        let middle = score_text(&t, "Unedited").unwrap();
        assert!(word.score > middle.score);
    }

    #[test]
    fn subsequence_matches_abbreviations() {
        let t = tokens("vsc");
        let m = score_text(&t, "Visual Studio Code").unwrap();
        assert!(m.score > 0);
        assert!(!m.ranges.is_empty());
    }

    #[test]
    fn no_match_returns_none() {
        assert!(score_text(&tokens("zzz"), "chrome").is_none());
        assert!(score_text(&tokens("chrome xyz"), "chrome").is_none());
    }

    #[test]
    fn multi_token_requires_all_tokens() {
        let t = tokens("chrome set");
        assert!(score_text(&t, "Chrome Settings").is_some());
        assert!(score_text(&t, "Chrome").is_none());
    }

    #[test]
    fn secondary_text_contributes_but_title_wins() {
        let t = tokens("display");
        let title = Matcher::new(&t).score("Display settings", None).unwrap();
        let secondary = Matcher::new(&t)
            .score("Monitor", Some(r"C:\display-driver"))
            .unwrap();
        assert!(title.score > secondary.score);
    }

    #[test]
    fn ranges_are_sorted_and_merged() {
        let m = score_text(&tokens("ab"), "ab ab").unwrap();
        assert!(m.ranges.windows(2).all(|w| w[0].end <= w[1].start));
    }

    #[test]
    fn unicode_is_case_insensitive_without_panic() {
        let t = vec!["straße".to_string()];
        // Simple per-character folding: ß folds to ß, so the haystack must use
        // the same simple lowercase form (full case folding is out of scope).
        let m = score_text(&t, "STRAßE").unwrap();
        assert!(m.score > 0);
        let t = vec!["設定".to_string()];
        assert!(score_text(&t, "システム設定").is_some());
        assert!(score_text(&t, "表示").is_none());
    }

    #[test]
    fn empty_tokens_never_match() {
        assert!(score_text(&[], "anything").is_none());
        assert!(score_text(&tokens(""), "anything").is_none());
    }

    #[test]
    fn score_is_deterministic() {
        let t = tokens("search");
        let a = score_text(&t, "Windows Search Settings").unwrap();
        let b = score_text(&t, "Windows Search Settings").unwrap();
        assert_eq!(a, b);
    }
}

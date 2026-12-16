// SPDX-License-Identifier: MIT OR Apache-2.0

//! Fuzzy matching: how well a few typed letters match a note's path, so the
//! quick switcher finds "projects/Roadmap" from "prjrd" and ranks the
//! likeliest note first (D36).

/// Every matched letter scores this much.
const MATCH: i32 = 16;
/// A letter matched right after the previous one: typed runs are words the
/// user remembers.
const CONSECUTIVE: i32 = 16;
/// A letter matched at the start of a path part (the path's start or after
/// `/`).
const PART_START: i32 = 24;
/// A letter matched at the start of a word (after a space, `-`, `_`, `.` or
/// other punctuation) or at a lowercase-to-uppercase turn.
const WORD_START: i32 = 12;
/// A letter matched in the note's name, the last part of its path.
const IN_NAME: i32 = 8;
/// The query's words found together as typed, one blank between them: a
/// phrase the user remembers word for word, such as "z to a" among the
/// commands that sort.
const PHRASE: i32 = 32;
/// Each letter skipped between two matched ones costs this much.
const GAP: i32 = 1;
/// Below any real score, with room to subtract gaps without overflowing.
const NONE: i32 = i32::MIN / 4;

/// How well `query` matches `text`, higher being better; `None` when it
/// doesn't. Every whitespace-separated word of the query must appear in
/// `text` in order, letter case aside, and the words may come in any
/// order, though a text that holds them together as typed scores higher;
/// an empty query matches everything with score 0. Scores compare only
/// between texts matched against one query.
pub(crate) fn score(query: &str, text: &str) -> Option<i32> {
    let letters: Vec<char> = text.chars().map(fold_case).collect();
    let bonuses = bonuses(text);
    let words = query.split_whitespace().try_fold(0, |total, word| {
        let word: Vec<char> = word.chars().map(fold_case).collect();
        Some(total + word_score(&word, &letters, &bonuses)?)
    })?;
    Some(words + phrase_bonus(query, &letters))
}

/// What `letters` earn for holding the words of `query` together as
/// typed; nothing for a query of one word, whose run of letters scores
/// already.
fn phrase_bonus(query: &str, letters: &[char]) -> i32 {
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.len() < 2 {
        return 0;
    }
    let phrase: Vec<char> = words.join(" ").chars().map(fold_case).collect();
    if letters.windows(phrase.len()).any(|run| run == phrase) {
        PHRASE
    } else {
        0
    }
}

/// The best score of `word` as a subsequence of `letters`, each matched
/// letter earning its position's bonus. A dynamic programme over (word
/// letter, text position): `best[j]` is the best score with the current word
/// letter matched at `j`.
fn word_score(word: &[char], letters: &[char], bonuses: &[i32]) -> Option<i32> {
    if word.len() > letters.len() {
        return None;
    }
    let mut previous = vec![NONE; letters.len()];
    for (index, &wanted) in word.iter().enumerate() {
        let mut best = vec![NONE; letters.len()];
        // The best score of the previous word letter matched at least two
        // positions back, less the gap up to the current position.
        let mut after_gap = NONE;
        for (position, &letter) in letters.iter().enumerate() {
            if position >= 2 {
                after_gap = (after_gap - GAP).max(previous[position - 2] - GAP);
            }
            if letter != wanted {
                continue;
            }
            let before = if index == 0 {
                0
            } else {
                let adjacent = position
                    .checked_sub(1)
                    .map_or(NONE, |left| previous[left] + CONSECUTIVE);
                adjacent.max(after_gap)
            };
            if before > NONE / 2 {
                best[position] = before + MATCH + bonuses[position];
            }
        }
        previous = best;
    }
    previous.into_iter().max().filter(|&best| best > NONE / 2)
}

/// The bonus each position of `text` earns when a letter matches there.
fn bonuses(text: &str) -> Vec<i32> {
    let name_start = text
        .rfind('/')
        .map_or(0, |slash| text[..slash].chars().count() + 1);
    let mut before: Option<char> = None;
    text.chars()
        .enumerate()
        .map(|(position, letter)| {
            let start = match before {
                None | Some('/') => PART_START,
                Some(left) if !left.is_alphanumeric() => WORD_START,
                Some(left) if left.is_lowercase() && letter.is_uppercase() => WORD_START,
                Some(_) => 0,
            };
            before = Some(letter);
            start + if position >= name_start { IN_NAME } else { 0 }
        })
        .collect()
}

/// `letter` with case folded the simple way: its first lowercase form.
fn fold_case(letter: char) -> char {
    letter.to_lowercase().next().unwrap_or(letter)
}

#[cfg(test)]
mod tests;

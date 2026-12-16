// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `fuzzy_match.rs`. As its child module they reach its
//! private items.

use super::*;

/// The texts that match `query`, best first.
fn ranked<'a>(query: &str, texts: &[&'a str]) -> Vec<&'a str> {
    let mut scored: Vec<(i32, &str)> = texts
        .iter()
        .filter_map(|text| Some((score(query, text)?, *text)))
        .collect();
    scored.sort_by(|one, other| other.0.cmp(&one.0).then(one.1.cmp(other.1)));
    scored.into_iter().map(|(_, text)| text).collect()
}

#[test]
fn letters_must_appear_in_order_in_any_case() {
    assert!(score("prjrd", "Projects/Pothi/Roadmap").is_some());
    assert!(score("ROAD", "projects/roadmap").is_some());
    assert_eq!(score("dr", "road"), None);
    assert_eq!(score("roadmaps", "roadmap"), None);
    assert_eq!(score("x", ""), None);
}

#[test]
fn an_empty_query_matches_everything_equally() {
    assert_eq!(score("", "anything"), Some(0));
    assert_eq!(score("   ", ""), Some(0));
}

#[test]
fn every_word_must_match_in_any_order() {
    assert!(score("road pothi", "projects/pothi/roadmap").is_some());
    assert!(score("pothi road", "projects/pothi/roadmap").is_some());
    assert_eq!(score("road ideas", "projects/pothi/roadmap"), None);
}

#[test]
fn a_match_at_a_parts_start_beats_one_inside_a_word() {
    assert_eq!(
        ranked("road", &["daily/broad", "plans/roadmap"]),
        ["plans/roadmap", "daily/broad"]
    );
}

#[test]
fn typed_runs_beat_scattered_letters() {
    assert_eq!(
        ranked("plan", &["pxlxaxn", "my plan"]),
        ["my plan", "pxlxaxn"]
    );
}

#[test]
fn the_notes_name_beats_its_folder() {
    assert_eq!(
        ranked("pothi", &["pothi/roadmap", "notes/pothi"]),
        ["notes/pothi", "pothi/roadmap"]
    );
}

#[test]
fn word_starts_and_case_turns_earn_a_bonus() {
    assert!(score("md", "my-day").unwrap() > score("md", "mxday").unwrap());
    assert!(score("md", "myDay").unwrap() > score("md", "myday").unwrap());
}

#[test]
fn the_best_alignment_wins_over_the_first() {
    // The first "r" sits inside a word; the best alignment uses the "r" of
    // "roadmap".
    let first = score("rm", "barn/roadmap").unwrap();
    assert_eq!(first, score("rm", "xxxx/roadmap").unwrap());
}

#[test]
fn scripts_without_case_match_as_typed() {
    assert!(score("खाना", "रसोई/खाना पकाना").is_some());
    assert_eq!(score("पका", "रसोई/खाना"), None);
}

#[test]
fn words_found_together_as_typed_win_over_the_same_words_apart() {
    let wanted = score("z to a", "Sort files by name, Z to A").unwrap();
    let other = score("z to a", "Sort files by name, A to Z").unwrap();
    assert!(wanted > other, "{wanted} > {other}");
    // Blanks around the words change nothing.
    assert_eq!(
        score("  z  to a ", "x, Z to A"),
        score("z to a", "x, Z to A")
    );
}

// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `report.rs`. As its child module they reach its
//! private items.

use super::*;

const LCOV: &str = "\
SF:/repo/src/core.rs
DA:1,3
DA:2,0
DA:3,1
end_of_record
SF:/repo/src/shell.rs
DA:1,0
DA:2,0
end_of_record
SF:/home/someone/.cargo/registry/dep.rs
DA:1,9
end_of_record
";

fn report() -> CoverageReport {
    CoverageReport::from_lcov(LCOV, "/repo/")
}

#[test]
fn reads_repository_files_by_relative_path_and_drops_the_rest() {
    let report = report();
    assert_eq!(
        report.tally(|_| true),
        Tally {
            covered: 2,
            coverable: 5
        }
    );
    assert_eq!(
        report.tally(|path| path == "src/core.rs"),
        Tally {
            covered: 2,
            coverable: 3
        }
    );
}

#[test]
fn a_line_covered_by_any_test_binary_counts_as_covered() {
    let lcov = "SF:/repo/a.rs\nDA:1,0\nend_of_record\nSF:/repo/a.rs\nDA:1,2\nend_of_record\n";
    let report = CoverageReport::from_lcov(lcov, "/repo");
    assert_eq!(
        report.tally(|_| true),
        Tally {
            covered: 1,
            coverable: 1
        }
    );
}

#[test]
fn malformed_records_and_records_outside_a_file_are_skipped() {
    let lcov = "DA:1,1\nSF:/repo/a.rs\nDA:x,1\nDA:2\nDA:3,1,abc\nend_of_record\nDA:4,1\n";
    let report = CoverageReport::from_lcov(lcov, "/repo");
    assert_eq!(
        report.tally(|_| true),
        Tally {
            covered: 1,
            coverable: 1
        }
    );
}

#[test]
fn percent_is_none_when_nothing_is_coverable() {
    assert_eq!(Tally::default().percent(), None);
    assert_eq!(
        Tally {
            covered: 1,
            coverable: 4
        }
        .percent(),
        Some(25.0)
    );
}

#[test]
fn added_lines_count_only_where_they_hold_code() {
    let mut added = AddedLines::default();
    added.add_new_file("src/core.rs", 4);
    added.add_new_file("docs/notes.rs", 2);
    assert_eq!(
        report().tally_added(&added, |_| true),
        Tally {
            covered: 2,
            coverable: 3
        }
    );
    assert_eq!(
        report().tally_added(&added, |path| path != "src/core.rs"),
        Tally::default()
    );
}

#[test]
fn shortfalls_name_files_below_target_with_their_uncovered_lines() {
    let shortfalls = report().shortfalls(98.0, |path| path != "src/shell.rs");
    assert_eq!(
        shortfalls,
        vec![Shortfall {
            path: "src/core.rs".into(),
            tally: Tally {
                covered: 2,
                coverable: 3
            },
            uncovered: vec![2],
        }]
    );
    assert_eq!(
        shortfalls[0].to_string(),
        "src/core.rs: 66.67% (2/3), uncovered lines 2"
    );
    assert_eq!(report().shortfalls(50.0, |_| true).len(), 1);
}

#[test]
fn test_files_leave_the_tally_and_inline_test_modules_are_named() {
    let lcov = "SF:/r/a.rs\nDA:1,1\nDA:2,0\nend_of_record\n\
                SF:/r/a/tests.rs\nDA:1,1\nDA:2,1\nend_of_record\n\
                SF:/r/tests.rs\nDA:1,1\nend_of_record\n\
                SF:/r/b.rs\nDA:1,1\nend_of_record\n\
                SF:/r/c.rs\nDA:1,1\nend_of_record\n";
    let sources = |path: &str| match path {
        "a.rs" => Some("fn a() {}\n\n#[cfg(test)]\nmod tests;\n".to_owned()),
        "b.rs" => Some("fn b() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n".to_owned()),
        _ => None,
    };
    let report = CoverageReport::from_lcov(lcov, "/r").without_tests(sources);
    assert_eq!(
        report.tally(|_| true),
        Tally {
            covered: 3,
            coverable: 4
        }
    );
    assert_eq!(report.inline_tests(), ["b.rs"]);
}

#[test]
fn an_inline_test_module_is_told_from_a_declared_one() {
    assert!(has_inline_tests("#[cfg(test)]\nmod tests {\n}\n"));
    assert!(has_inline_tests(
        "    #[cfg(test)]\n    pub(crate) mod checks {\n"
    ));
    assert!(!has_inline_tests("#[cfg(test)]\nmod tests;\n"));
    assert!(!has_inline_tests("#[cfg(test)]\nfn helper() {}\n"));
    assert!(!has_inline_tests("mod tests {\n}\n"));
}

#[test]
fn line_ranges_join_consecutive_lines() {
    assert_eq!(line_ranges(&[3, 4, 5, 9, 11, 12]), "3-5, 9, 11-12");
    assert_eq!(line_ranges(&[]), "");
}

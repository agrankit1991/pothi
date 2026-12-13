// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `gate.rs`. As its child module they reach its
//! private items.

use super::*;

fn policy(total_floor: f64, core_floor: f64) -> CoveragePolicy {
    CoveragePolicy {
        total_floor,
        core_floor,
        core_target: 98.0,
        new_code_floor: 80.0,
        new_code_exempt_below: 3,
        shell_paths: vec!["src/".into()],
        untested_paths: vec!["src/main.rs".into()],
    }
}

/// Core file `core.rs`: lines 1-4 covered, line 5 not (80%).
/// Shell file `src/app.rs`: lines 1-5 uncovered.
fn report() -> CoverageReport {
    let lcov = "SF:/r/core.rs\nDA:1,1\nDA:2,1\nDA:3,1\nDA:4,1\nDA:5,0\nend_of_record\n\
                    SF:/r/src/app.rs\nDA:1,0\nDA:2,0\nDA:3,0\nDA:4,0\nDA:5,0\nend_of_record\n";
    CoverageReport::from_lcov(lcov, "/r")
}

fn added(path: &str, lines: u32) -> AddedLines {
    let mut added = AddedLines::default();
    added.add_new_file(path, lines);
    added
}

#[test]
fn passing_run_raises_floors_to_the_measured_coverage() {
    let outcome = evaluate(&policy(30.0, 70.0), &report(), &AddedLines::default(), None);
    assert_eq!(
        outcome.total,
        Tally {
            covered: 4,
            coverable: 10
        }
    );
    assert_eq!(
        outcome.core,
        Tally {
            covered: 4,
            coverable: 5
        }
    );
    assert_eq!(outcome.failures, []);
    assert_eq!(
        outcome.raised_floors,
        Some(Floors {
            total: 40.0,
            core: 80.0
        })
    );
}

#[test]
fn floors_already_at_the_measurement_stay_put() {
    let outcome = evaluate(&policy(40.0, 80.0), &report(), &AddedLines::default(), None);
    assert_eq!(outcome.failures, []);
    assert_eq!(outcome.raised_floors, None);
}

#[test]
fn the_core_floor_rises_no_higher_than_the_target() {
    let lcov = "SF:/r/core.rs\nDA:1,1\nend_of_record\n";
    let outcome = evaluate(
        &policy(0.0, 90.0),
        &CoverageReport::from_lcov(lcov, "/r"),
        &AddedLines::default(),
        None,
    );
    assert_eq!(
        outcome.raised_floors,
        Some(Floors {
            total: 100.0,
            core: 98.0
        })
    );
}

#[test]
fn coverage_below_a_floor_fails_and_raises_nothing() {
    let outcome = evaluate(&policy(50.0, 90.0), &report(), &AddedLines::default(), None);
    assert_eq!(
        outcome.failures,
        vec![
            Failure::Total {
                measured: 40.0,
                floor: 50.0
            },
            Failure::Core {
                measured: 80.0,
                floor: 90.0
            },
        ]
    );
    assert_eq!(outcome.raised_floors, None);
}

#[test]
fn new_code_below_its_floor_fails_once_past_the_minimum() {
    let outcome = evaluate(&policy(0.0, 0.0), &report(), &added("src/app.rs", 5), None);
    assert_eq!(
        outcome.failures,
        vec![Failure::NewCode {
            measured: 0.0,
            floor: 80.0,
            lines: 5
        }]
    );

    let small = evaluate(&policy(0.0, 0.0), &report(), &added("src/app.rs", 2), None);
    assert_eq!(small.failures, [], "two lines are under the minimum");

    let covered = evaluate(&policy(0.0, 0.0), &report(), &added("core.rs", 5), None);
    assert_eq!(covered.failures, [], "80% meets the 80% floor");
}

#[test]
fn new_code_in_untested_paths_is_skipped() {
    let report = CoverageReport::from_lcov(
        "SF:/r/src/main.rs\nDA:1,0\nDA:2,0\nDA:3,0\nDA:4,0\nend_of_record\n",
        "/r",
    );
    let outcome = evaluate(&policy(0.0, 0.0), &report, &added("src/main.rs", 4), None);
    assert_eq!(outcome.failures, []);
    assert_eq!(outcome.new_code, Tally::default());
}

#[test]
fn an_empty_report_fails_rather_than_passing_unmeasured() {
    let outcome = evaluate(
        &policy(40.0, 80.0),
        &CoverageReport::default(),
        &AddedLines::default(),
        None,
    );
    assert_eq!(outcome.failures, [Failure::NothingMeasured]);
    assert_eq!(outcome.raised_floors, None);
    assert_eq!(
        summary(&outcome, &policy(40.0, 80.0)),
        "Line coverage:\n  workspace  no coverable lines (floor 40.0%)\n  \
             core       no coverable lines (floor 80.0%, target 98.0%)\n  \
             new code   0 coverable lines, under the 3-line minimum: not gated"
    );
    assert!(
        Failure::NothingMeasured
            .to_string()
            .contains("no line of this workspace")
    );
}

#[test]
fn unit_tests_written_inside_a_file_fail_the_gate() {
    let report = CoverageReport::from_lcov("SF:/r/core.rs\nDA:1,1\nend_of_record\n", "/r")
        .without_tests(|_| Some("#[cfg(test)]\nmod tests {\n}\n".to_owned()));
    let outcome = evaluate(&policy(0.0, 0.0), &report, &AddedLines::default(), None);
    assert_eq!(
        outcome.failures,
        [Failure::InlineTests(vec!["core.rs".into()])]
    );
    assert_eq!(outcome.raised_floors, None);
    assert!(outcome.failures[0].to_string().contains("inside core.rs"));
}

#[test]
fn a_looser_policy_fails_unless_the_decision_log_changes() {
    let mut base = policy(40.0, 80.0);
    base.total_floor = 45.0;
    let unrecorded = Baseline {
        policy: base.clone(),
        decisions_changed: false,
    };
    let outcome = evaluate(
        &policy(40.0, 80.0),
        &report(),
        &AddedLines::default(),
        Some(&unrecorded),
    );
    assert!(
        matches!(outcome.failures.as_slice(), [Failure::Loosened(found)] if found.len() == 1),
        "{:?}",
        outcome.failures
    );
    assert!(
        outcome.failures[0]
            .to_string()
            .contains("`total-floor` fell from 45 to 40")
    );
    let recorded = Baseline {
        policy: base,
        decisions_changed: true,
    };
    let outcome = evaluate(
        &policy(40.0, 80.0),
        &report(),
        &AddedLines::default(),
        Some(&recorded),
    );
    assert_eq!(outcome.failures, []);
}

#[test]
fn summary_shows_each_measurement_against_its_rule() {
    let policy = policy(30.0, 70.0);
    let outcome = evaluate(&policy, &report(), &added("core.rs", 5), None);
    assert_eq!(
        summary(&outcome, &policy),
        "Line coverage:\n  workspace  40.00% (4/10) (floor 30.0%)\n  \
             core       80.00% (4/5) (floor 70.0%, target 98.0%)\n  \
             new code   80.00% (4/5) (floor 80.0%)"
    );
}

#[test]
fn failures_explain_the_shortfall_and_the_remedy() {
    let messages: Vec<String> = [
        Failure::Total {
            measured: 39.954,
            floor: 40.0,
        },
        Failure::Core {
            measured: 97.5,
            floor: 98.0,
        },
        Failure::NewCode {
            measured: 50.0,
            floor: 80.0,
            lines: 24,
        },
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    assert_eq!(
        messages,
        [
            "workspace line coverage 39.95% is below its floor of 40.0%. Add tests; lowering the floor needs a decision-log entry.",
            "core line coverage 97.50% is below its floor of 98.0%. Test the core lines listed above.",
            "the change's 24 new coverable lines are 50.00% covered, below the new-code floor of 80.0%. Add tests for them.",
        ]
    );
}

#[test]
fn floors_round_down_and_tolerate_float_noise() {
    assert!((truncated(44.759) - 44.7).abs() < 1e-9);
    assert!(!below(39.9 - 1e-12, 39.9));
    assert!(below(39.89, 39.9));
}

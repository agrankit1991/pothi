// SPDX-License-Identifier: MIT OR Apache-2.0

//! The coverage gate: applies a [`CoveragePolicy`] to a test run's coverage
//! and to the lines a change adds, and works out which ratchet floors can rise.

use crate::diff::AddedLines;
use crate::policy::CoveragePolicy;
use crate::report::{CoverageReport, Tally};
use std::fmt;

/// The policy as the change found it, so the gate can hold the change to
/// the rule that loosening the policy needs a recorded decision.
#[derive(Debug, Clone)]
pub(crate) struct Baseline {
    /// The policy at the base commit.
    pub(crate) policy: CoveragePolicy,
    /// Whether the change edits `docs/decisions.md`.
    pub(crate) decisions_changed: bool,
}

/// What the gate measured and decided.
#[derive(Debug, PartialEq)]
pub(crate) struct Outcome {
    /// Every file in the workspace.
    pub(crate) total: Tally,
    /// Core files: everything outside the policy's shell paths.
    pub(crate) core: Tally,
    /// The coverable lines the change adds.
    pub(crate) new_code: Tally,
    /// The rules that failed; empty when the gate passes.
    pub(crate) failures: Vec<Failure>,
    /// The ratchet floors to store: set only when the gate passed and at least
    /// one floor can rise, so a failing run never rewrites the manifest.
    pub(crate) raised_floors: Option<Floors>,
}

/// The two ratchet floors, in percent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Floors {
    /// The whole-workspace floor.
    pub(crate) total: f64,
    /// The core floor.
    pub(crate) core: f64,
}

/// A coverage rule that a run broke, with the numbers behind it.
#[derive(Debug, PartialEq)]
pub(crate) enum Failure {
    /// Whole-workspace coverage fell below its floor.
    Total {
        /// Measured coverage in percent.
        measured: f64,
        /// The floor in percent.
        floor: f64,
    },
    /// Core coverage fell below its floor.
    Core {
        /// Measured coverage in percent.
        measured: f64,
        /// The floor in percent.
        floor: f64,
    },
    /// The report holds no line of the workspace's code, so nothing was
    /// measured; passing would hide a broken run.
    NothingMeasured,
    /// The policy is looser than at the base commit, and the decision log
    /// is unchanged.
    Loosened(Vec<String>),
    /// The change's added lines are covered less than the new-code floor.
    NewCode {
        /// Measured coverage of the added lines in percent.
        measured: f64,
        /// The floor in percent.
        floor: f64,
        /// How many coverable lines the change adds.
        lines: usize,
    },
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Total { measured, floor } => write!(
                formatter,
                "workspace line coverage {measured:.2}% is below its floor of {floor:.1}%. \
                 Add tests; lowering the floor needs a decision-log entry."
            ),
            Self::Core { measured, floor } => write!(
                formatter,
                "core line coverage {measured:.2}% is below its floor of {floor:.1}%. \
                 Test the core lines listed above."
            ),
            Self::NothingMeasured => write!(
                formatter,
                "the coverage report holds no line of this workspace's code, so nothing was \
                 measured. Its source paths must start with the workspace path; a remapped \
                 or symlinked path drops every file."
            ),
            Self::Loosened(loosenings) => write!(
                formatter,
                "the coverage policy is looser than at the base commit ({}), and \
                 docs/decisions.md is unchanged. Record the decision there in the same change.",
                loosenings.join("; ")
            ),
            Self::NewCode {
                measured,
                floor,
                lines,
            } => write!(
                formatter,
                "the change's {lines} new coverable lines are {measured:.2}% covered, \
                 below the new-code floor of {floor:.1}%. Add tests for them."
            ),
        }
    }
}

/// Applies `policy` to the run's `report` and to the `added` lines, and
/// checks the policy against the `baseline` when there is one.
pub(crate) fn evaluate(
    policy: &CoveragePolicy,
    report: &CoverageReport,
    added: &AddedLines,
    baseline: Option<&Baseline>,
) -> Outcome {
    let total = report.tally(|_| true);
    let core = report.tally(|path| !policy.is_shell(path));
    let new_code = report.tally_added(added, |path| !policy.is_untested(path));

    let mut failures = Vec::new();
    if total.coverable == 0 {
        failures.push(Failure::NothingMeasured);
    }
    if let Some(baseline) = baseline
        && !baseline.decisions_changed
    {
        let loosenings = policy.loosenings(&baseline.policy);
        if !loosenings.is_empty() {
            failures.push(Failure::Loosened(loosenings));
        }
    }
    if let Some(measured) = total.percent()
        && below(measured, policy.total_floor)
    {
        failures.push(Failure::Total {
            measured,
            floor: policy.total_floor,
        });
    }
    if let Some(measured) = core.percent()
        && below(measured, policy.core_floor)
    {
        failures.push(Failure::Core {
            measured,
            floor: policy.core_floor,
        });
    }
    if new_code.coverable >= policy.new_code_exempt_below
        && let Some(measured) = new_code.percent()
        && below(measured, policy.new_code_floor)
    {
        failures.push(Failure::NewCode {
            measured,
            floor: policy.new_code_floor,
            lines: new_code.coverable,
        });
    }

    let raised_floors = if failures.is_empty() {
        let floors = Floors {
            total: total.percent().map_or(policy.total_floor, |measured| {
                truncated(measured).max(policy.total_floor)
            }),
            core: core.percent().map_or(policy.core_floor, |measured| {
                truncated(measured)
                    .min(policy.core_target)
                    .max(policy.core_floor)
            }),
        };
        (floors.total > policy.total_floor || floors.core > policy.core_floor).then_some(floors)
    } else {
        None
    };

    Outcome {
        total,
        core,
        new_code,
        failures,
        raised_floors,
    }
}

/// Describes the measurements next to the rules they were held to.
pub(crate) fn summary(outcome: &Outcome, policy: &CoveragePolicy) -> String {
    let new_code = if outcome.new_code.coverable < policy.new_code_exempt_below {
        format!(
            "{} coverable lines, under the {}-line minimum: not gated",
            outcome.new_code.coverable, policy.new_code_exempt_below
        )
    } else {
        format!(
            "{} (floor {:.1}%)",
            measurement(outcome.new_code),
            policy.new_code_floor
        )
    };
    format!(
        "Line coverage:\n  workspace  {} (floor {:.1}%)\n  core       {} (floor {:.1}%, target {:.1}%)\n  new code   {new_code}",
        measurement(outcome.total),
        policy.total_floor,
        measurement(outcome.core),
        policy.core_floor,
        policy.core_target,
    )
}

/// Writes a tally as `42.86% (3/7)`, or `no coverable lines`.
fn measurement(tally: Tally) -> String {
    tally.percent().map_or_else(
        || "no coverable lines".to_owned(),
        |percent| format!("{percent:.2}% ({}/{})", tally.covered, tally.coverable),
    )
}

/// Whether `measured` falls short of `floor`, allowing for floating-point
/// rounding in the percentage.
fn below(measured: f64, floor: f64) -> bool {
    measured + 1e-9 < floor
}

/// Rounds a percentage down to one decimal, so a stored floor never exceeds
/// the coverage it was taken from.
fn truncated(percent: f64) -> f64 {
    (percent * 10.0).floor() / 10.0
}

#[cfg(test)]
mod tests {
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
}

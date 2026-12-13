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
    /// These files hold their unit tests inside them, so the measure counts
    /// those tests as code.
    InlineTests(Vec<String>),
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
            Self::InlineTests(files) => write!(
                formatter,
                "unit tests are written inside {}, so coverage counts them as code. Declare \
                 `#[cfg(test)] mod tests;` and move the tests to the module's sibling tests.rs.",
                files.join(", ")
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
    if !report.inline_tests().is_empty() {
        failures.push(Failure::InlineTests(report.inline_tests().to_vec()));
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
mod tests;

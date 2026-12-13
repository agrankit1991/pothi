// SPDX-License-Identifier: MIT OR Apache-2.0

//! The change the coverage gate judges: the commit it starts from, the lines
//! it adds since then, and the coverage policy in force at that commit. Each
//! answer comes from git, asked about one repository.

use crate::diff::{self, AddedLines};
use crate::gate::Baseline;
use crate::output;
use crate::policy::CoveragePolicy;
use std::env;
use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

/// The work between a base commit and the working tree of the repository at
/// `root`: what the new-code rule measures and what the policy is compared
/// against.
#[derive(Debug)]
pub(crate) struct Change<'a> {
    root: &'a Path,
    base: String,
}

impl<'a> Change<'a> {
    /// Finds the change in the repository at `root`. It starts at `given`
    /// when that names a commit (CI passes the head before the push), else
    /// where the branch left its upstream, else at `HEAD`. A base the clone
    /// doesn't hold, such as the head before a force-push, gives way to
    /// `HEAD^`, so the newest commit still meets the new-code rule; with no
    /// parent either, the change starts at `HEAD`.
    pub(crate) fn find(root: &'a Path, given: Option<&str>) -> Self {
        let quiet = |args: &[&str]| output(git(root).args(args).stderr(Stdio::null()));
        let base = diff::given_base(given).map_or_else(
            || {
                quiet(&["merge-base", "HEAD", "@{upstream}"])
                    .map_or_else(|_| "HEAD".to_owned(), |base| base.trim().to_owned())
            },
            str::to_owned,
        );
        if quiet(&["cat-file", "-e", &format!("{base}^{{commit}}")]).is_ok() {
            return Self { root, base };
        }
        let fallback = if quiet(&["rev-parse", "--verify", "--quiet", "HEAD^"]).is_ok() {
            "HEAD^"
        } else {
            "HEAD"
        };
        eprintln!("note: the base {base} is not in this clone; measuring from {fallback} instead");
        Self {
            root,
            base: fallback.to_owned(),
        }
    }

    /// The `.rs` lines this change adds: every line changed since the base,
    /// committed or not, and every line of an untracked file.
    ///
    /// # Errors
    ///
    /// When git fails, or an untracked file can't be read.
    pub(crate) fn added_lines(&self) -> Result<AddedLines, Box<dyn Error>> {
        let diff = output(git(self.root).args([
            "diff",
            "--unified=0",
            "--no-color",
            "--no-ext-diff",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            &self.base,
            "--",
            "*.rs",
        ]))?;
        let mut added = AddedLines::from_unified_diff(&diff);
        let untracked = output(git(self.root).args([
            "ls-files",
            "--others",
            "--exclude-standard",
            "--",
            "*.rs",
        ]))?;
        for path in untracked.lines() {
            let line_count = fs::read_to_string(self.root.join(path))?.lines().count();
            added.add_new_file(path, u32::try_from(line_count)?);
        }
        Ok(added)
    }

    /// The coverage policy at the base, and whether the change edits the
    /// decision log; `None` when the base holds no readable policy, as in a
    /// commit from before the policy existed.
    pub(crate) fn baseline(&self) -> Option<Baseline> {
        let manifest = output(
            git(self.root)
                .args(["show", &format!("{}:Cargo.toml", self.base)])
                .stderr(Stdio::null()),
        )
        .ok()?;
        let policy = CoveragePolicy::from_manifest(&manifest).ok()?;
        // `git diff --quiet` exits 1 when the file differs (uncommitted edits
        // included) and above 1 when it fails; a failure counts as unchanged,
        // so it can never excuse a loosened policy.
        let decisions_changed = git(self.root)
            .args(["diff", "--quiet", &self.base, "--", "docs/decisions.md"])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.code() == Some(1));
        Some(Baseline {
            policy,
            decisions_changed,
        })
    }
}

/// A git command for the repository at `root`, whatever the environment
/// says. Git hooks export variables such as `GIT_DIR` that would point every
/// command at the repository running the hook, so the command gets the
/// environment without git's own variables and git finds the repository
/// from `root`. The same lines run whichever variables are set, so coverage
/// reads the same on every machine.
fn git(root: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(root)
        .env_clear()
        .envs(env::vars_os().filter(|(name, _)| !is_git_variable(name)));
    command
}

/// Whether `name` is one of git's own variables (`GIT_DIR`,
/// `GIT_INDEX_FILE` and the like), which can steer git to another repository.
fn is_git_variable(name: &OsStr) -> bool {
    name.to_str().is_some_and(|name| name.starts_with("GIT_"))
}

#[cfg(test)]
mod tests;

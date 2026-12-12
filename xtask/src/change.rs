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
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// Runs git in `dir` with a fixed identity, ignoring the user's and the
    /// system's git configuration, and returns its standard output.
    fn run_git(dir: &Path, args: &[&str]) -> String {
        output(
            git(dir)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .args([
                    "-c",
                    "user.name=Pothi Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=/dev/null",
                ])
                .args(args),
        )
        .unwrap()
    }

    /// A new repository on branch `main`, outside any other repository.
    fn repository() -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        run_git(dir.path(), &["init", "-q", "-b", "main"]);
        dir
    }

    /// Writes `text` to `path` in `dir`, creating its folders.
    fn put(dir: &Path, path: &str, text: &str) {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, text).unwrap();
    }

    /// Commits everything in `dir` and returns the new commit's id.
    fn commit(dir: &Path, message: &str) -> String {
        run_git(dir, &["add", "-A"]);
        run_git(dir, &["commit", "-q", "-m", message]);
        run_git(dir, &["rev-parse", "HEAD"]).trim().to_owned()
    }

    const POLICY: &str = "[workspace.metadata.coverage]\n\
                          total-floor = 50.0\n\
                          core-floor = 90.0\n\
                          core-target = 98.0\n\
                          new-code-floor = 80.0\n\
                          new-code-exempt-below-lines = 20\n\
                          shell-paths = [\"src/app.rs\"]\n\
                          untested-paths = []\n";

    const ABSENT: &str = "1234567890abcdef1234567890abcdef12345678";

    #[test]
    fn only_gits_own_variables_are_left_out() {
        assert!(is_git_variable(OsStr::new("GIT_DIR")));
        assert!(is_git_variable(OsStr::new("GIT_EDITOR")));
        assert!(!is_git_variable(OsStr::new("PATH")));
        assert!(!is_git_variable(OsStr::new("MY_GIT_DIR")));
    }

    #[test]
    fn a_given_base_the_clone_holds_is_the_start() {
        let repo = repository();
        put(repo.path(), "a.rs", "fn a() {}\n");
        let first = commit(repo.path(), "first");
        put(repo.path(), "a.rs", "fn a() {}\nfn b() {}\n");
        commit(repo.path(), "second");
        assert_eq!(Change::find(repo.path(), Some(&first)).base, first);
    }

    #[test]
    fn an_absent_base_gives_way_to_the_previous_commit_or_head() {
        let repo = repository();
        put(repo.path(), "a.rs", "fn a() {}\n");
        commit(repo.path(), "first");
        assert_eq!(Change::find(repo.path(), Some(ABSENT)).base, "HEAD");
        put(repo.path(), "a.rs", "fn a() {}\nfn b() {}\n");
        commit(repo.path(), "second");
        assert_eq!(Change::find(repo.path(), Some(ABSENT)).base, "HEAD^");
    }

    #[test]
    fn without_a_given_base_the_change_starts_where_the_branch_left_upstream() {
        let upstream = repository();
        put(upstream.path(), "a.rs", "fn a() {}\n");
        let shared = commit(upstream.path(), "shared");
        assert_eq!(
            Change::find(upstream.path(), None).base,
            "HEAD",
            "no upstream"
        );
        // An all-zero base, as CI gives for a new branch, names no commit.
        assert_eq!(Change::find(upstream.path(), Some("0000000")).base, "HEAD");

        let clone = tempfile::tempdir().unwrap();
        let clone_path = clone.path().join("clone");
        run_git(
            clone.path(),
            &["clone", "-q", upstream.path().to_str().unwrap(), "clone"],
        );
        put(&clone_path, "a.rs", "fn a() {}\nfn b() {}\n");
        commit(&clone_path, "local");
        assert_eq!(Change::find(&clone_path, None).base, shared);
    }

    #[test]
    fn added_lines_cover_commits_edits_and_untracked_files() {
        let repo = repository();
        put(repo.path(), "a.rs", "fn a() {}\n");
        put(repo.path(), "notes.md", "text\n");
        let base = commit(repo.path(), "first");
        put(repo.path(), "a.rs", "fn a() {}\nfn b() {}\n");
        commit(repo.path(), "second");
        put(repo.path(), "a.rs", "fn a() {}\nfn b() {}\nfn c() {}\n");
        put(repo.path(), "notes.md", "text\nmore\n");
        put(repo.path(), "src/new.rs", "fn n() {}\nfn m() {}\n");

        let added = Change::find(repo.path(), Some(&base))
            .added_lines()
            .unwrap();
        let files: Vec<(&str, Vec<u32>)> = added
            .files()
            .map(|(path, lines)| (path, lines.iter().copied().collect()))
            .collect();
        assert_eq!(files, [("a.rs", vec![2, 3]), ("src/new.rs", vec![1, 2])]);
    }

    #[test]
    fn the_baseline_holds_the_base_policy_and_sees_a_decision_log_edit() {
        let repo = repository();
        put(repo.path(), "Cargo.toml", POLICY);
        put(repo.path(), "docs/decisions.md", "# Decisions\n");
        let base = commit(repo.path(), "policy");

        let baseline = Change::find(repo.path(), Some(&base)).baseline().unwrap();
        assert!(!baseline.decisions_changed);
        assert_eq!(baseline.policy.shell_paths, ["src/app.rs"]);
        assert_eq!(
            baseline.policy.loosenings(&baseline.policy),
            Vec::<String>::new()
        );

        put(repo.path(), "docs/decisions.md", "# Decisions\n\nD2.\n");
        let edited = Change::find(repo.path(), Some(&base)).baseline().unwrap();
        assert!(edited.decisions_changed, "an uncommitted edit counts");
        commit(repo.path(), "record");
        let committed = Change::find(repo.path(), Some(&base)).baseline().unwrap();
        assert!(committed.decisions_changed, "a committed edit counts");
    }

    #[test]
    fn a_base_without_a_policy_has_no_baseline() {
        let repo = repository();
        put(repo.path(), "Cargo.toml", "[package]\nname = \"early\"\n");
        let without_policy = commit(repo.path(), "early");
        assert!(
            Change::find(repo.path(), Some(&without_policy))
                .baseline()
                .is_none()
        );
        put(repo.path(), "README.md", "no manifest here\n");
        run_git(repo.path(), &["rm", "-q", "Cargo.toml"]);
        let without_manifest = commit(repo.path(), "no manifest");
        assert!(
            Change::find(repo.path(), Some(&without_manifest))
                .baseline()
                .is_none()
        );
    }

    #[test]
    fn a_failed_diff_never_counts_as_a_decision_log_edit() {
        let repo = repository();
        put(repo.path(), "Cargo.toml", POLICY);
        let base = commit(repo.path(), "policy");
        // A corrupt index fails `git diff` against the working tree, while
        // `git show` reads only objects and still finds the base's policy.
        fs::write(repo.path().join(".git").join("index"), "not an index").unwrap();
        let diff = git(repo.path())
            .args(["diff", "--quiet", &base, "--", "docs/decisions.md"])
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(diff.code().unwrap_or(128) > 1, "{diff}");
        let baseline = Change::find(repo.path(), Some(&base)).baseline().unwrap();
        assert!(!baseline.decisions_changed);
    }

    #[test]
    fn untracked_files_that_cannot_be_read_fail_the_count() {
        let repo = repository();
        put(repo.path(), "a.rs", "fn a() {}\n");
        let base = commit(repo.path(), "first");
        fs::write(repo.path().join("bad.rs"), [0xff, 0xfe]).unwrap();
        assert!(
            Change::find(repo.path(), Some(&base))
                .added_lines()
                .is_err()
        );
    }
}

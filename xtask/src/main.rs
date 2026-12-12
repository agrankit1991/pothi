// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's project automation, in the `cargo xtask` pattern: project chores
//! written in Rust, so their logic is tested like the rest of the code.
//!
//! `cargo run -p xtask -- coverage` runs the tests under coverage and applies
//! the coverage policy in the root `Cargo.toml` (D14). This file is the
//! imperative shell around the tested modules: it runs processes, reads and
//! writes files, and prints.

mod diff;
mod gate;
mod policy;
mod report;

use diff::AddedLines;
use gate::Baseline;
use policy::CoveragePolicy;
use report::CoverageReport;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::{env, fs};

fn main() -> ExitCode {
    if env::args().nth(1).as_deref() != Some("coverage") {
        eprintln!("usage: cargo run -p xtask -- coverage");
        return ExitCode::from(2);
    }
    match coverage() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the coverage gate and stores any raised floors; returns whether every
/// rule passed.
fn coverage() -> Result<bool, Box<dyn Error>> {
    let root = workspace_root()?;
    let manifest_path = root.join("Cargo.toml");
    let manifest = fs::read_to_string(&manifest_path)?;
    let policy = CoveragePolicy::from_manifest(&manifest)?;

    let report_dir = root.join("target").join("coverage");
    fs::create_dir_all(&report_dir)?;
    let lcov_path = report_dir.join("lcov.info");
    run(cargo_llvm_cov(&lcov_path)?)?;
    let root_text = root.to_str().ok_or("the workspace path is not UTF-8")?;
    let report = CoverageReport::from_lcov(&fs::read_to_string(&lcov_path)?, root_text)
        .without_test_modules(|path| fs::read_to_string(root.join(path)).ok());
    let base = base(&root);
    let added = added_lines(&root, &base)?;
    let baseline = baseline(&root, &base);

    let outcome = gate::evaluate(&policy, &report, &added, baseline.as_ref());
    println!("{}", gate::summary(&outcome, &policy));
    let shortfalls = report.shortfalls(policy.core_target, |path| !policy.is_shell(path));
    if !shortfalls.is_empty() {
        println!("Core files below the {:.1}% target:", policy.core_target);
        for shortfall in shortfalls {
            println!("  {shortfall}");
        }
    }
    for failure in &outcome.failures {
        eprintln!("error: {failure}");
    }
    if let Some(floors) = outcome.raised_floors {
        fs::write(
            &manifest_path,
            policy::with_floors(&manifest, floors.total, floors.core)?,
        )?;
        println!(
            "Raised the coverage floors to {:.1}% (workspace) and {:.1}% (core): commit Cargo.toml with this change.",
            floors.total, floors.core
        );
    }
    Ok(outcome.failures.is_empty())
}

/// The workspace root: the parent of this crate's directory.
fn workspace_root() -> Result<PathBuf, &'static str> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .ok_or("the xtask crate has no parent directory")
}

/// Builds the `cargo llvm-cov` run that writes the LCOV report.
fn cargo_llvm_cov(lcov_path: &Path) -> Result<Command, Box<dyn Error>> {
    let mut command = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command
        .args([
            "llvm-cov",
            "--workspace",
            "--locked",
            "--lcov",
            "--output-path",
        ])
        .arg(lcov_path);
    // Arch's rust package ships no llvm-tools; its rustc uses the system
    // LLVM, whose tools then match.
    if env::var_os("LLVM_COV").is_none() && !rustup_llvm_tools_installed()? {
        command
            .env("LLVM_COV", find_on_path("llvm-cov")?)
            .env("LLVM_PROFDATA", find_on_path("llvm-profdata")?);
    }
    Ok(command)
}

/// Whether rustup's `llvm-tools-preview` component sits in the sysroot.
fn rustup_llvm_tools_installed() -> Result<bool, Box<dyn Error>> {
    let sysroot = output(Command::new("rustc").args(["--print", "sysroot"]))?;
    let rustlib = Path::new(sysroot.trim()).join("lib").join("rustlib");
    Ok(fs::read_dir(rustlib)
        .into_iter()
        .flatten()
        .flatten()
        .any(|target| target.path().join("bin").join("llvm-cov").is_file()))
}

/// Finds a program in `PATH`.
fn find_on_path(program: &str) -> Result<PathBuf, String> {
    env::var_os("PATH")
        .iter()
        .flat_map(env::split_paths)
        .map(|directory| directory.join(program))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| format!("{program} not found: install LLVM, or rustup's llvm-tools-preview"))
}

/// The commit the change is measured from: `COVERAGE_BASE` when set (CI
/// passes the commit before the push), else where the branch left its
/// upstream, else `HEAD`. A base this clone doesn't have (the commit before
/// a force-push) falls back to `HEAD^`, so the newest commit is still held
/// to the new-code rule.
fn base(root: &Path) -> String {
    let git = |args: &[&str]| {
        output(
            Command::new("git")
                .current_dir(root)
                .args(args)
                .stderr(Stdio::null()),
        )
    };
    let given = env::var("COVERAGE_BASE").ok();
    let base = diff::given_base(given.as_deref()).map_or_else(
        || {
            git(&["merge-base", "HEAD", "@{upstream}"])
                .map_or_else(|_| "HEAD".to_owned(), |base| base.trim().to_owned())
        },
        str::to_owned,
    );
    if git(&["cat-file", "-e", &format!("{base}^{{commit}}")]).is_ok() {
        return base;
    }
    let fallback = if git(&["rev-parse", "--verify", "--quiet", "HEAD^"]).is_ok() {
        "HEAD^"
    } else {
        "HEAD"
    };
    eprintln!("note: the base {base} is not in this clone; measuring from {fallback} instead");
    fallback.to_owned()
}

/// The lines this change adds: everything since `base`, including
/// uncommitted and untracked work.
fn added_lines(root: &Path, base: &str) -> Result<AddedLines, Box<dyn Error>> {
    let git = |args: &[&str]| output(Command::new("git").current_dir(root).args(args));
    let diff = git(&[
        "diff",
        "--unified=0",
        "--no-color",
        "--no-ext-diff",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        base,
        "--",
        "*.rs",
    ])?;
    let mut added = AddedLines::from_unified_diff(&diff);
    for path in git(&["ls-files", "--others", "--exclude-standard", "--", "*.rs"])?.lines() {
        let line_count = fs::read_to_string(root.join(path))?.lines().count();
        added.add_new_file(path, u32::try_from(line_count)?);
    }
    Ok(added)
}

/// The policy at `base` and whether the change edits the decision log, or
/// `None` when the base has no readable policy (a commit before the policy
/// existed).
fn baseline(root: &Path, base: &str) -> Option<Baseline> {
    let manifest = output(
        Command::new("git")
            .current_dir(root)
            .args(["show", &format!("{base}:Cargo.toml")])
            .stderr(Stdio::null()),
    )
    .ok()?;
    let policy = CoveragePolicy::from_manifest(&manifest).ok()?;
    // `git diff --quiet` exits 1 when the file differs, uncommitted edits
    // included.
    let decisions_changed = !Command::new("git")
        .current_dir(root)
        .args(["diff", "--quiet", base, "--", "docs/decisions.md"])
        .status()
        .is_ok_and(|status| status.success());
    Some(Baseline {
        policy,
        decisions_changed,
    })
}

/// Runs a command with its output shown, failing unless it succeeds.
fn run(mut command: Command) -> Result<(), Box<dyn Error>> {
    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command:?} failed ({status})").into())
    }
}

/// Runs a command and returns its standard output, failing unless it succeeds.
fn output(command: &mut Command) -> Result<String, Box<dyn Error>> {
    let output = command.output()?;
    if output.status.success() {
        Ok(String::from_utf8(output.stdout)?)
    } else {
        Err(format!("{command:?} failed ({})", output.status).into())
    }
}

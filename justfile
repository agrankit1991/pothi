# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Pothi's task runner: one command for every quality gate (`just check`), plus
# running and installing. `just` alone lists the recipes.

name := 'pothi'
appid := 'io.github.agrankit1991.Pothi'

# Install locations: `rootdir` stages a package build, `prefix` is the usual
# FHS prefix.
rootdir := ''
prefix := '/usr'
target-dir := env('CARGO_TARGET_DIR', 'target')
base-dir := absolute_path(clean(rootdir / prefix))
bin-dst := base-dir / 'bin' / name
desktop-dst := base-dir / 'share' / 'applications' / (appid + '.desktop')
metainfo-dst := base-dir / 'share' / 'metainfo' / (appid + '.metainfo.xml')
icon-dst := base-dir / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / (appid + '.svg')

# Lists the recipes.
default:
    @just --list

# Runs every quality gate, fastest first. A change is done when this passes.
check: fmt-check lint doc deny coverage

# Formats all code in place.
fmt:
    cargo fmt --all

# Fails when any file is not rustfmt-formatted.
fmt-check:
    cargo fmt --all -- --check

# Static analysis at the workspace lint bar (D11), warnings as errors.
lint:
    cargo clippy --workspace --all-targets --locked -- -D warnings

# Builds the API docs with warnings as errors, so broken doc links fail.
doc:
    RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked

# Supply-chain policy (deny.toml, D12): advisories, licenses, bans, sources.
deny:
    cargo deny check

# Runs the tests.
test:
    cargo test --workspace --locked

# The floor lives in Cargo.toml's [workspace.metadata.coverage]. When coverage
# improves, the floor is raised to match; commit the raised floor with the change.
#
# Runs the tests with coverage and holds the line-coverage floor (a ratchet).
coverage:
    #!/usr/bin/env bash
    set -euo pipefail
    # Arch's rust package ships no llvm-tools; its rustc uses the system LLVM.
    if [[ -z "${LLVM_COV:-}" ]] && ! compgen -G "$(rustc --print sysroot)/lib/rustlib/*/bin/llvm-cov" >/dev/null; then
        export LLVM_COV="$(command -v llvm-cov)" LLVM_PROFDATA="$(command -v llvm-profdata)"
    fi
    config=$(cargo metadata --format-version 1 --no-deps --locked | jq -c '.metadata.coverage')
    floor=$(jq -r '."min-line-percent"' <<<"$config")
    ignore=$(jq -r '."ignore-filename-regex" // ""' <<<"$config")
    filter=()
    if [[ -n "$ignore" ]]; then filter=(--ignore-filename-regex "$ignore"); fi
    cargo llvm-cov --workspace --locked "${filter[@]}" --summary-only
    measured=$(cargo llvm-cov report --workspace "${filter[@]}" --json --summary-only | jq '.data[0].totals.lines.percent * 100 | floor / 100')
    if awk -v m="$measured" -v f="$floor" 'BEGIN { exit !(m + 0.0001 < f) }'; then
        echo "error: line coverage ${measured}% is below the floor of ${floor}%. Add tests; lowering the floor needs a decision-log entry." >&2
        exit 1
    fi
    raised=$(awk -v m="$measured" 'BEGIN { printf "%.1f", int(m * 10) / 10 }')
    if awk -v r="$raised" -v f="$floor" 'BEGIN { exit !(r > f) }'; then
        sed -i "s/^min-line-percent = .*/min-line-percent = ${raised}/" Cargo.toml
        echo "Coverage floor raised from ${floor}% to ${raised}%: commit Cargo.toml with this change."
    else
        echo "Line coverage ${measured}% holds the floor of ${floor}%."
    fi

# Runs Pothi; arguments go to the app, e.g. `just run notes/today.md`.
run *args:
    cargo run --locked -- {{ args }}

# Builds an optimised binary for installing.
build-release:
    cargo build --release --locked

# Installs the release build and its desktop files under rootdir/prefix.
install:
    install -Dm0755 {{ target-dir / 'release' / name }} {{ bin-dst }}
    install -Dm0644 resources/app.desktop {{ desktop-dst }}
    install -Dm0644 resources/app.metainfo.xml {{ metainfo-dst }}
    install -Dm0644 resources/icons/hicolor/scalable/apps/icon.svg {{ icon-dst }}

# Removes what `install` put in place.
uninstall:
    rm -f {{ bin-dst }} {{ desktop-dst }} {{ metainfo-dst }} {{ icon-dst }}

# Removes build artifacts.
clean:
    cargo clean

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

# The plugin the plugin host's tests load: where it is built and where its
# built files are kept.
fixture-built := target-dir / 'plugin-fixtures'
fixture-build := '--manifest-path crates/pothi-plugins/fixture-plugin/Cargo.toml --release --locked --target-dir ' + fixture-built
fixtures := 'crates/pothi-plugins/tests/fixtures'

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

# Runs the tests with coverage and applies the coverage policy (D14): ratchet
# floors for the workspace and the core, and a floor for new code. Raised
# floors are written to Cargo.toml; commit them with the change.
coverage:
    cargo run --package xtask --locked --quiet -- coverage

# Rebuilds the plugins the plugin host's tests load, from
# crates/pothi-plugins/fixture-plugin into crates/pothi-plugins/tests/fixtures.
# Run it after changing that crate or wit/plugin.wit, and commit what it
# writes. Needs Rust's wasm32 targets and wasm-tools.
plugin-fixtures:
    cargo build {{ fixture-build }} --target wasm32-unknown-unknown --features edits
    wasm-tools component new {{ fixture-built / 'wasm32-unknown-unknown/release/fixture_plugin.wasm' }} -o {{ fixtures / 'changes-notes.wasm' }}
    cargo build {{ fixture-build }} --target wasm32-unknown-unknown
    wasm-tools component new {{ fixture-built / 'wasm32-unknown-unknown/release/fixture_plugin.wasm' }} -o {{ fixtures / 'reads-notes.wasm' }}
    cargo build {{ fixture-build }} --target wasm32-wasip2
    cp {{ fixture-built / 'wasm32-wasip2/release/fixture_plugin.wasm' }} {{ fixtures / 'built-for-wasi.wasm' }}

# Turns on the pre-push hook that runs `just check` (D15), once per clone.
install-hooks:
    git config core.hooksPath .githooks

# Runs Pothi; arguments go to the app, e.g. `just run notes/today.md`.
run *args:
    cargo run --locked -- {{ args }}

# Builds an optimised binary for installing.
build-release:
    cargo build --release --locked

# Installs the release build and its desktop files under rootdir/prefix.
install:
    install -Dm0755 {{ target-dir / 'release' / name }} {{ bin-dst }}
    install -Dm0644 resources/pothi.desktop {{ desktop-dst }}
    install -Dm0644 resources/pothi.metainfo.xml {{ metainfo-dst }}
    install -Dm0644 resources/pothi.svg {{ icon-dst }}

# Removes what `install` put in place.
uninstall:
    rm -f {{ bin-dst }} {{ desktop-dst }} {{ metainfo-dst }} {{ icon-dst }}

# Removes build artifacts.
clean:
    cargo clean

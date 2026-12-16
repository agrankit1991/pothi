// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pothi's plugins: code from others, run as WebAssembly components in a
//! sandbox that gives each one only what the user granted it (D7, D92,
//! D99).
//!
//! A plugin is one component of the world in `wit/plugin.wit`, the
//! contract. A [`Sandbox`] loads it into a [`Plugin`], which tells what it
//! asks for ([`Permission`]) without running any of its code. Started with
//! the permissions the user granted and the vault's [`Notes`], it is a
//! [`RunningPlugin`]: its commands, its panel and the gestures on that
//! panel are calls into it, each within the sandbox's [`Limits`], and
//! everything it answers is checked and bounded before the app sees it.
//!
//! The crate reads and writes no file: the app gives it a plugin's bytes
//! and stands behind [`Notes`].

mod bindings;
mod bounds;
mod host_state;
mod line_edit;
mod notes;
mod panel;
mod permission;
mod plugin;
mod running_plugin;
mod sandbox;

pub use bounds::{COMMANDS_SHOWN, ID_BYTES, ROWS_SHOWN, TEXT_BYTES};
pub use line_edit::LineEdit;
pub use notes::{Notes, Task};
pub use panel::{Command, Heading, Item, Panel, Place, Row};
pub use permission::Permission;
pub use plugin::{Plugin, StartError};
pub use running_plugin::{Failure, RunningPlugin};
pub use sandbox::{Limits, LoadError, Sandbox, SandboxError};

// SPDX-License-Identifier: MIT OR Apache-2.0

//! Settings that persist between runs, stored through COSMIC's config system.

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};

#[derive(Debug, Default, Clone, CosmicConfigEntry, Eq, PartialEq)]
#[version = 1]
pub(crate) struct Config {
    demo: String,
}

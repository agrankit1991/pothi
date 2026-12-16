// SPDX-License-Identifier: MIT OR Apache-2.0
//! The `[file_tree]` section of the config file: the order the file tree
//! shows a folder's files in (D107).

use pothi_vault::TreeOrder;
use serde::Deserialize;

/// The `[file_tree]` section of the config file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(crate) struct FileTreeSettings {
    /// The order, as [`spelled`] writes it; from A to Z when left out.
    pub(crate) order: Option<String>,
}

impl FileTreeSettings {
    /// The order the settings describe, with what to tell the user when
    /// the setting names no order and the default stands in.
    pub(crate) fn order(&self) -> (TreeOrder, Option<String>) {
        let Some(asked) = &self.order else {
            return (TreeOrder::default(), None);
        };
        let named = TreeOrder::ALL
            .into_iter()
            .find(|order| spelled(*order) == asked);
        if let Some(order) = named {
            return (order, None);
        }
        let known: Vec<&str> = TreeOrder::ALL.into_iter().map(spelled).collect();
        let problem = format!(
            "file_tree.order is \"{asked}\": use one of {}",
            known.join(", ")
        );
        (TreeOrder::default(), Some(problem))
    }
}

/// How the config file spells `order`. The spellings stay once shipped:
/// config files name them.
pub(crate) fn spelled(order: TreeOrder) -> &'static str {
    match order {
        TreeOrder::AToZ => "a-to-z",
        TreeOrder::ZToA => "z-to-a",
        TreeOrder::NewestFirst => "newest-first",
        TreeOrder::OldestFirst => "oldest-first",
    }
}

#[cfg(test)]
mod tests;

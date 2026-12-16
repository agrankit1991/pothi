// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

fn settings(order: &str) -> FileTreeSettings {
    FileTreeSettings {
        order: Some(order.to_owned()),
    }
}

#[test]
fn no_setting_means_from_a_to_z() {
    assert_eq!(FileTreeSettings::default().order(), (TreeOrder::AToZ, None));
}

#[test]
fn every_order_reads_back_from_its_spelling_and_no_spelling_is_shared() {
    for order in TreeOrder::ALL {
        assert_eq!(settings(spelled(order)).order(), (order, None));
    }
    let mut spellings: Vec<&str> = TreeOrder::ALL.into_iter().map(spelled).collect();
    spellings.sort_unstable();
    spellings.dedup();
    assert_eq!(spellings.len(), TreeOrder::ALL.len());
}

#[test]
fn a_spelling_that_names_no_order_leaves_the_default_and_says_so() {
    let (order, problem) = settings("by-size").order();
    assert_eq!(order, TreeOrder::AToZ);
    assert_eq!(
        problem.as_deref(),
        Some(
            "file_tree.order is \"by-size\": use one of a-to-z, z-to-a, newest-first, oldest-first"
        )
    );
    // Spellings are exact: letter case counts.
    assert!(settings("Newest-First").order().1.is_some());
}

#[test]
fn the_section_reads_from_the_config_file() {
    let read: FileTreeSettings = toml::from_str("order = \"oldest-first\"").unwrap();
    assert_eq!(read.order(), (TreeOrder::OldestFirst, None));
    let read: FileTreeSettings = toml::from_str("").unwrap();
    assert_eq!(read, FileTreeSettings::default());
}

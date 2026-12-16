// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `private_memory.rs`. The switch is the whole test
//! process's, and other tests close the memory too (none opens it), so
//! the assertions hold whichever test runs first. The switch they read
//! exists on Linux alone.

#![cfg(target_os = "linux")]

use super::*;
use rustix::process::{DumpableBehavior, dumpable_behavior};

fn is_readable() -> bool {
    dumpable_behavior().unwrap() == DumpableBehavior::Dumpable
}

#[test]
fn closed_memory_opens_only_while_the_portal_is_called() {
    close();
    assert!(!is_readable());
    {
        let _first = open_for_portal();
        let second = open_for_portal();
        assert!(is_readable());
        drop(second);
        assert!(is_readable(), "one call is still under way");
    }
    assert!(!is_readable());
    close();
    assert!(!is_readable());
}

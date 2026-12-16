// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

#[test]
fn every_permission_is_found_by_its_interface() {
    for permission in Permission::ALL {
        assert_eq!(
            Permission::of_interface(permission.interface()),
            Some(permission)
        );
    }
}

#[test]
fn an_interface_of_another_name_or_version_is_no_permission() {
    assert_eq!(
        Permission::of_interface("wasi:cli/environment@0.2.12"),
        None
    );
    assert_eq!(Permission::of_interface("pothi:plugin/notes@0.2.0"), None);
    assert_eq!(Permission::of_interface(""), None);
}

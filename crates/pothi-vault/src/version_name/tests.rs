// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `version_name.rs`. As its child module they reach its
//! private items.

use super::*;

fn at(millis: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(millis)
}

#[test]
fn names_spell_the_utc_moment_to_the_millisecond() {
    assert_eq!(file_name(UNIX_EPOCH), "1970-01-01T00-00-00.000Z.md");
    // 2000-03-01 is 11,017 days after 1970 began; 2024-02-29 is 19,782.
    assert_eq!(
        file_name(at(11_017 * MILLIS_PER_DAY + 3_723_004)),
        "2000-03-01T01-02-03.004Z.md"
    );
    assert_eq!(
        file_name(at(19_782 * MILLIS_PER_DAY + MILLIS_PER_DAY - 1)),
        "2024-02-29T23-59-59.999Z.md"
    );
}

#[test]
fn moments_outside_the_years_named_are_named_by_the_nearest_end() {
    assert_eq!(
        file_name(UNIX_EPOCH - Duration::from_secs(60)),
        "1970-01-01T00-00-00.000Z.md"
    );
    assert_eq!(
        file_name(UNIX_EPOCH + Duration::from_secs(400_000_000_000)),
        "9999-12-31T23-59-59.999Z.md"
    );
}

#[test]
fn a_name_reads_back_as_its_moment() {
    for millis in [0, 1, 951_872_523_004, 1_709_251_199_999, 1_797_282_245_123] {
        let name = file_name(at(millis));
        assert_eq!(time_of(&name), Some(at(millis)), "{name}");
    }
}

#[test]
fn other_names_read_as_no_moment() {
    for name in [
        "2026-02-30T00-00-00.000Z.md",
        "2026-13-01T00-00-00.000Z.md",
        "2026-12-13T24-00-00.000Z.md",
        "2026-12-13T21-04-05.123Z.txt",
        "2026-12-13T21:04:05.123Z.md",
        "+026-12-13T21-04-05.123Z.md",
        "1969-12-31T23-59-59.999Z.md",
        "0000-01-01T00-00-00.000Z.md",
        "2026-12-13T21-04-05.12Z.md",
        "2026-12-1३T21-04-05.123Z.md",
        "notes.md",
        "",
    ] {
        assert_eq!(time_of(name), None, "{name}");
    }
}

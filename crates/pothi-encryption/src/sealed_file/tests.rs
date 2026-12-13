// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `sealed_file.rs`. As its child module they reach its
//! private items.

use super::*;

#[test]
fn a_file_is_laid_out_as_readable_text_and_read_back() {
    let plaintext = SealedFile::plaintext("projects/Plan.md", b"# Plan\ntext");
    assert_eq!(
        plaintext,
        b"pothi-file 1 16\nprojects/Plan.md\n# Plan\ntext"
    );
    assert_eq!(
        SealedFile::read(&plaintext),
        Ok(SealedFile {
            name: "projects/Plan.md".to_owned(),
            contents: b"# Plan\ntext".to_vec(),
        })
    );
}

#[test]
fn any_name_and_any_bytes_survive() {
    for (name, contents) in [
        ("", &b""[..]),
        ("a\nb/नोट.md", &b"\n\n"[..]),
        ("image.png", &[0, 255, 10, 13, 0][..]),
        ("12\n34", &b"pothi-file 1 3\nabc\n"[..]),
    ] {
        let read = SealedFile::read(&SealedFile::plaintext(name, contents)).unwrap();
        assert_eq!(
            (read.name.as_str(), read.contents.as_slice()),
            (name, contents)
        );
    }
}

#[test]
fn anything_laid_out_another_way_is_damaged() {
    for plaintext in [
        &b""[..],
        b"# Just a note",
        b"pothi-file 2 1\na\nx",
        b"pothi-file 1 ",
        b"pothi-file 1 4",
        b"pothi-file 1 x\na\n",
        b"pothi-file 1 +1\na\n",
        b"pothi-file 1 -1\na\n",
        b"pothi-file 1 99999999999999999999999999\na\n",
        b"pothi-file 1 9\nshort\n",
        b"pothi-file 1 4\nPlan",
        b"pothi-file 1 4\nPlanX",
        b"pothi-file 1 2\n\xff\xfe\n",
    ] {
        assert_eq!(
            SealedFile::read(plaintext),
            Err(EncryptionError::Damaged),
            "{:?}",
            String::from_utf8_lossy(plaintext)
        );
    }
}

#[test]
fn a_sealed_file_prints_its_size_only() {
    let file = SealedFile {
        name: "secret/name.md".to_owned(),
        contents: b"secret text".to_vec(),
    };
    assert_eq!(format!("{file:?}"), "SealedFile(11 bytes)");
}

#[test]
fn a_name_is_read_from_the_start_when_all_of_it_is_there() {
    let plaintext = SealedFile::plaintext("projects/Plan.md", b"# Plan\ntext");
    let name_end = "pothi-file 1 16\nprojects/Plan.md\n".len();
    for length in name_end..=plaintext.len() {
        assert_eq!(
            SealedFile::name_at_start(&plaintext[..length]).as_deref(),
            Ok("projects/Plan.md"),
            "{length}"
        );
    }
    for length in 0..name_end {
        assert_eq!(
            SealedFile::name_at_start(&plaintext[..length]),
            Err(EncryptionError::Damaged),
            "{length}"
        );
    }
}

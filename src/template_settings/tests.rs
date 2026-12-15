// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `template_settings.rs`.

use super::*;

fn path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

#[test]
fn a_days_note_is_named_by_its_date_in_the_daily_folder() {
    let settings = DailyNoteSettings::default();
    assert_eq!(settings.folder(), ("daily", None));
    assert_eq!(
        settings.note_of("2026-12-16"),
        Some(path("daily/2026-12-16.md"))
    );
    assert_eq!(settings.template(), (None, None));
    // A date that is no name gives no note.
    assert_eq!(settings.note_of("../2026-12-16"), None);

    let settings = DailyNoteSettings {
        folder: Some("journal/days".to_owned()),
        template: Some("templates/daily.md".to_owned()),
    };
    assert_eq!(
        settings.note_of("2026-12-16"),
        Some(path("journal/days/2026-12-16.md"))
    );
    assert_eq!(
        settings.template(),
        (Some(path("templates/daily.md")), None)
    );
}

#[test]
fn settings_that_are_no_paths_in_a_vault_fall_back_and_say_so() {
    let settings = DailyNoteSettings {
        folder: Some("../outside".to_owned()),
        template: Some("/etc/passwd/..".to_owned()),
    };
    let (folder, problem) = settings.folder();
    assert_eq!(folder, "daily");
    assert_eq!(
        problem.as_deref(),
        Some("daily_notes.folder is \"../outside\": use a folder's path in the vault")
    );
    assert_eq!(
        settings.note_of("2026-12-16"),
        Some(path("daily/2026-12-16.md"))
    );
    let (template, problem) = settings.template();
    assert_eq!(template, None);
    assert!(problem.is_some_and(|problem| problem.starts_with("daily_notes.template is")));

    let settings = TemplateSettings {
        folder: Some(String::new()),
    };
    let (folder, problem) = settings.folder();
    assert_eq!(folder, "templates");
    assert!(problem.is_some_and(|problem| problem.starts_with("templates.folder is")));
}

#[test]
fn templates_are_the_notes_under_their_folder() {
    let settings = TemplateSettings::default();
    assert_eq!(settings.folder(), ("templates", None));
    assert!(settings.holds(&path("templates/daily.md")));
    assert!(settings.holds(&path("templates/work/meeting.md")));
    assert!(!settings.holds(&path("daily/templates.md")));
    assert!(!settings.holds(&path("plan.md")));
    let elsewhere = TemplateSettings {
        folder: Some("meta/snippets".to_owned()),
    };
    assert!(elsewhere.holds(&path("meta/snippets/a.md")));
    assert!(!elsewhere.holds(&path("templates/daily.md")));
}

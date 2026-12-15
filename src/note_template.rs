// SPDX-License-Identifier: MIT OR Apache-2.0

//! Templates (D94): the text a new note starts with, or that is put
//! into a note, taken from another note with its placeholders filled
//! in. `{{date}}`, `{{time}}` and `{{title}}` stand for the day, the
//! time of day and the name of the note the text goes into.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use std::time::SystemTime;

/// What a template's placeholders stand for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TemplateValues {
    /// The day, as `2026-12-16`.
    pub(crate) date: String,
    /// The time of day, as `21:04`.
    pub(crate) time: String,
    /// The name of the note the text goes into, without `.md`.
    pub(crate) title: String,
}

impl TemplateValues {
    /// The values for a note named `title` at the moment `now` in `zone`,
    /// with the day given first for a caller that names the note by it;
    /// `None` for a moment past what the calendar holds (the year 9999).
    pub(crate) fn at(now: SystemTime, zone: &TimeZone, title: &str) -> Option<Self> {
        let at = Timestamp::try_from(now)
            .ok()?
            .to_zoned_datetime(zone.clone());
        Some(Self {
            date: at.date().to_string(),
            time: format!("{:02}:{:02}", at.hour(), at.minute()),
            title: title.to_owned(),
        })
    }

    /// The same values for a note of another name.
    pub(crate) fn titled(self, title: &str) -> Self {
        Self {
            title: title.to_owned(),
            ..self
        }
    }

    /// `template` with each placeholder replaced by what it stands for.
    /// A placeholder is a name between `{{` and `}}`, blanks around the
    /// name allowed, letter case ignored; any other name, and braces
    /// that close nothing, stay as written. What is put in is never read
    /// again, so a title holding `{{date}}` stays as it is.
    pub(crate) fn fill(&self, template: &str) -> String {
        let mut filled = String::with_capacity(template.len());
        let mut rest = template;
        while let Some(opens) = rest.find("{{") {
            let (before, from_braces) = rest.split_at(opens);
            filled.push_str(before);
            let inside = &from_braces[2..];
            let value = inside.find("}}").and_then(|closes| {
                let value = match inside[..closes].trim().to_ascii_lowercase().as_str() {
                    "date" => &self.date,
                    "time" => &self.time,
                    "title" => &self.title,
                    _ => return None,
                };
                Some((value, closes))
            });
            if let Some((value, closes)) = value {
                filled.push_str(value);
                rest = &inside[closes + 2..];
            } else {
                filled.push_str("{{");
                rest = inside;
            }
        }
        filled.push_str(rest);
        filled
    }
}

#[cfg(test)]
mod tests;

// SPDX-License-Identifier: MIT OR Apache-2.0

//! Chords: the key combinations shortcuts are made of, read from key
//! presses and written in config files as `Ctrl+Shift+Z`.

use iced_core::keyboard::{self, key};
use std::fmt;
use std::str::FromStr;

/// A key combination a shortcut is bound to, such as Ctrl+Shift+Z.
///
/// A chord names a character key by its Latin letter where the keyboard
/// layout has one, so a shortcut stays on its key under other layouts
/// (Ctrl+S on a Russian layout). Letters are case-blind: `Ctrl+Z` and
/// `Ctrl+z` are the same chord, and Shift is held only when written.
///
/// As text a chord is its modifiers then its key, joined by `+`:
/// `Ctrl+Alt+Shift+Super+Key`. Modifiers may come in any order and case.
/// A Mac's names read too, on every system: `Cmd` (or `Command`) is Super
/// and `Option` (or `Opt`) is Alt, and on macOS Super is written `Cmd`;
/// keys are a single character, a function key (`F1` to `F24`) or one of
/// `Left`, `Right`, `Up`, `Down`, `Home`, `End`, `PageUp`, `PageDown`,
/// `Backspace`, `Delete`, `Insert`, `Enter`, `Tab`, `Escape` (or `Esc`)
/// and `Space`. The plus key is written `Ctrl++`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chord {
    modifiers: Modifiers,
    key: Key,
}

/// The modifier keys a chord holds, as a set of [`Modifiers::CTRL`],
/// [`Modifiers::ALT`], [`Modifiers::SHIFT`] and [`Modifiers::SUPER`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Modifiers(u8);

impl Modifiers {
    const CTRL: Self = Self(1);
    const ALT: Self = Self(2);
    const SHIFT: Self = Self(4);
    const SUPER: Self = Self(8);

    /// The name of the key between Ctrl and Alt on the system Pothi is
    /// built for: a Mac's keyboard calls it Cmd.
    const SUPER_NAME: &'static str = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Super"
    };
    /// Each modifier in the order chords are written, with its name.
    const NAMED: [(Self, &'static str); 4] = [
        (Self::CTRL, "Ctrl"),
        (Self::ALT, "Alt"),
        (Self::SHIFT, "Shift"),
        (Self::SUPER, Self::SUPER_NAME),
    ];

    fn holds(self, modifier: Self) -> bool {
        self.0 & modifier.0 != 0
    }

    fn with(self, modifier: Self, held: bool) -> Self {
        if held {
            Self(self.0 | modifier.0)
        } else {
            self
        }
    }
}

/// The key of a chord, apart from its modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Key {
    /// A character key, by its lower-case character; the space bar is
    /// `' '`, as iced reports it.
    Character(char),
    /// A function key, F1 to F24.
    Function(u8),
    /// Another key with a name.
    Named(Named),
}

/// The named keys a chord can hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Named {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    Insert,
    Enter,
    Tab,
    Escape,
}

/// Each named key with the name chords are written with.
const NAMES: [(Named, &str); 14] = [
    (Named::Left, "Left"),
    (Named::Right, "Right"),
    (Named::Up, "Up"),
    (Named::Down, "Down"),
    (Named::Home, "Home"),
    (Named::End, "End"),
    (Named::PageUp, "PageUp"),
    (Named::PageDown, "PageDown"),
    (Named::Backspace, "Backspace"),
    (Named::Delete, "Delete"),
    (Named::Insert, "Insert"),
    (Named::Enter, "Enter"),
    (Named::Tab, "Tab"),
    (Named::Escape, "Escape"),
];

/// Why text doesn't read as a chord.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChordError {
    /// The text names no key after its modifiers.
    #[error("no key is named")]
    NoKey,
    /// The key's name is not one a chord can hold.
    #[error("{0:?} is not a key name")]
    UnknownKey(String),
    /// A part before the key is not a modifier.
    #[error("{0:?} is not a modifier (Ctrl, Alt, Shift, Super or Cmd)")]
    UnknownModifier(String),
}

impl Chord {
    /// The chord a key press makes; `None` for keys no chord holds, such
    /// as a modifier pressed alone or a media key. `key` is the key without
    /// modifiers applied, as iced reports it.
    #[must_use]
    pub fn of_press(
        key: &keyboard::Key,
        physical_key: key::Physical,
        modifiers: keyboard::Modifiers,
    ) -> Option<Self> {
        let key = match key.as_ref() {
            keyboard::Key::Character(text) => {
                let character = key.to_latin(physical_key).or_else(|| text.chars().next())?;
                Key::Character(lower_case(character))
            }
            keyboard::Key::Named(named) => named_key(named)?,
            keyboard::Key::Unidentified => return None,
        };
        let held = Modifiers::default()
            .with(Modifiers::CTRL, modifiers.control())
            .with(Modifiers::ALT, modifiers.alt())
            .with(Modifiers::SHIFT, modifiers.shift())
            .with(Modifiers::SUPER, modifiers.logo());
        Some(Self {
            modifiers: held,
            key,
        })
    }

    /// The chord's key as the toolkit names it, for showing the chord
    /// where the toolkit draws shortcuts, such as beside a menu's entry.
    /// A letter is in lower case, as in a key press.
    #[must_use]
    pub fn key(&self) -> keyboard::Key {
        match self.key {
            Key::Character(character) => keyboard::Key::Character(character.to_string().into()),
            Key::Function(number) => FUNCTION_KEYS
                .get(usize::from(number).wrapping_sub(1))
                .map_or(keyboard::Key::Unidentified, |named| {
                    keyboard::Key::Named(*named)
                }),
            Key::Named(named) => keyboard::Key::Named(toolkit_key(named)),
        }
    }

    /// The modifier keys the chord holds, as the toolkit names them.
    #[must_use]
    pub fn modifiers(&self) -> keyboard::Modifiers {
        let mut held = keyboard::Modifiers::empty();
        held.set(
            keyboard::Modifiers::CTRL,
            self.modifiers.holds(Modifiers::CTRL),
        );
        held.set(
            keyboard::Modifiers::ALT,
            self.modifiers.holds(Modifiers::ALT),
        );
        held.set(
            keyboard::Modifiers::SHIFT,
            self.modifiers.holds(Modifiers::SHIFT),
        );
        held.set(
            keyboard::Modifiers::LOGO,
            self.modifiers.holds(Modifiers::SUPER),
        );
        held
    }

    /// Whether the chord can be a shortcut: a key pressed with Ctrl, Alt
    /// or Super, a function key, or Tab with or without Shift, which types
    /// nothing and indents lists (D51). Other presses type text or move the
    /// caret, and stay fixed.
    #[must_use]
    pub fn is_shortcut(&self) -> bool {
        self.modifiers.holds(Modifiers::CTRL)
            || self.modifiers.holds(Modifiers::ALT)
            || self.modifiers.holds(Modifiers::SUPER)
            || matches!(self.key, Key::Function(_) | Key::Named(Named::Tab))
    }
}

impl FromStr for Chord {
    type Err = ChordError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        let (modifiers, key) = if let Some(modifiers) = text.strip_suffix("++") {
            (modifiers, "+")
        } else if text == "+" {
            ("", "+")
        } else {
            text.rsplit_once('+').unwrap_or(("", text))
        };
        let key = key_named(key.trim())?;
        let mut held = Modifiers::default();
        for modifier in modifiers.split('+').map(str::trim) {
            let named = match modifier.to_ascii_lowercase().as_str() {
                "" if modifiers.is_empty() => continue,
                "ctrl" | "control" => Modifiers::CTRL,
                "alt" | "option" | "opt" => Modifiers::ALT,
                "shift" => Modifiers::SHIFT,
                "super" | "cmd" | "command" => Modifiers::SUPER,
                _ => return Err(ChordError::UnknownModifier(modifier.to_owned())),
            };
            held = held.with(named, true);
        }
        Ok(Self {
            modifiers: held,
            key,
        })
    }
}

impl fmt::Display for Chord {
    /// Writes the chord as config files do, modifiers in a fixed order and
    /// letters in upper case: `Ctrl+Shift+Z`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (modifier, name) in Modifiers::NAMED {
            if self.modifiers.holds(modifier) {
                write!(formatter, "{name}+")?;
            }
        }
        match self.key {
            Key::Character(' ') => formatter.write_str("Space"),
            Key::Character(character) => {
                write!(formatter, "{}", character.to_uppercase())
            }
            Key::Function(number) => write!(formatter, "F{number}"),
            Key::Named(named) => {
                let name = NAMES
                    .iter()
                    .find_map(|(each, name)| (*each == named).then_some(*name))
                    .unwrap_or_default();
                formatter.write_str(name)
            }
        }
    }
}

/// The key `name` names: a named key in any case, a function key, or a
/// single character.
fn key_named(name: &str) -> Result<Key, ChordError> {
    if name.is_empty() {
        return Err(ChordError::NoKey);
    }
    if name.eq_ignore_ascii_case("esc") {
        return Ok(Key::Named(Named::Escape));
    }
    if name.eq_ignore_ascii_case("space") {
        return Ok(Key::Character(' '));
    }
    if let Some((named, _)) = NAMES
        .iter()
        .find(|(_, each)| each.eq_ignore_ascii_case(name))
    {
        return Ok(Key::Named(*named));
    }
    if let Some(number) = name
        .strip_prefix(['F', 'f'])
        .and_then(|digits| digits.parse::<u8>().ok())
        .filter(|number| (1..=24).contains(number))
    {
        return Ok(Key::Function(number));
    }
    let mut characters = name.chars();
    match (characters.next(), characters.next()) {
        (Some(character), None) => Ok(Key::Character(lower_case(character))),
        _ => Err(ChordError::UnknownKey(name.to_owned())),
    }
}

/// Each named key a chord can hold with the toolkit's key for it.
const TOOLKIT_KEYS: [(Named, key::Named); 14] = [
    (Named::Left, key::Named::ArrowLeft),
    (Named::Right, key::Named::ArrowRight),
    (Named::Up, key::Named::ArrowUp),
    (Named::Down, key::Named::ArrowDown),
    (Named::Home, key::Named::Home),
    (Named::End, key::Named::End),
    (Named::PageUp, key::Named::PageUp),
    (Named::PageDown, key::Named::PageDown),
    (Named::Backspace, key::Named::Backspace),
    (Named::Delete, key::Named::Delete),
    (Named::Insert, key::Named::Insert),
    (Named::Enter, key::Named::Enter),
    (Named::Tab, key::Named::Tab),
    (Named::Escape, key::Named::Escape),
];

/// The toolkit's function keys, F1 to F24 in order.
const FUNCTION_KEYS: [key::Named; 24] = {
    use key::Named as K;
    [
        K::F1,
        K::F2,
        K::F3,
        K::F4,
        K::F5,
        K::F6,
        K::F7,
        K::F8,
        K::F9,
        K::F10,
        K::F11,
        K::F12,
        K::F13,
        K::F14,
        K::F15,
        K::F16,
        K::F17,
        K::F18,
        K::F19,
        K::F20,
        K::F21,
        K::F22,
        K::F23,
        K::F24,
    ]
};

/// The chord key for the toolkit's named key, if a chord can hold it.
fn named_key(named: key::Named) -> Option<Key> {
    if let Some((ours, _)) = TOOLKIT_KEYS.iter().find(|(_, theirs)| *theirs == named) {
        return Some(Key::Named(*ours));
    }
    let index = FUNCTION_KEYS.iter().position(|each| *each == named)?;
    u8::try_from(index + 1).ok().map(Key::Function)
}

/// The toolkit's key for a named key of a chord.
fn toolkit_key(named: Named) -> key::Named {
    TOOLKIT_KEYS
        .iter()
        .find_map(|(ours, theirs)| (*ours == named).then_some(*theirs))
        .unwrap_or(key::Named::Escape)
}

/// `character` in lower case, where that is one character.
fn lower_case(character: char) -> char {
    let mut lower = character.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(lower), None) => lower,
        _ => character,
    }
}

#[cfg(test)]
mod tests;

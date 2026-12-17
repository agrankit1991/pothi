// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unit tests for `chord.rs`. As its child module they reach its private
//! items.

use super::*;

fn chord(text: &str) -> Chord {
    text.parse().unwrap()
}

/// `written` as this system writes it: a Mac's keyboard calls Super Cmd.
fn on_this_system(written: &str) -> String {
    written.replace("Super", Modifiers::SUPER_NAME)
}

#[test]
fn a_macs_names_for_the_modifiers_read_on_every_system() {
    for (macs, ours) in [
        ("Cmd+S", "Super+S"),
        ("command+shift+z", "Shift+Super+Z"),
        ("Option+Left", "Alt+Left"),
        ("opt+cmd+f", "Alt+Super+F"),
    ] {
        assert_eq!(chord(macs), chord(ours), "{macs}");
    }
    assert!(["Super+S", "Cmd+S"].contains(&chord("Cmd+S").to_string().as_str()));
}

#[test]
fn chords_read_in_any_order_and_case_and_write_one_way() {
    for (text, written) in [
        ("Ctrl+Shift+Z", "Ctrl+Shift+Z"),
        ("shift + ctrl + z", "Ctrl+Shift+Z"),
        ("control+alt+super+a", "Ctrl+Alt+Super+A"),
        ("Alt+left", "Alt+Left"),
        ("Ctrl++", "Ctrl++"),
        ("+", "+"),
        ("F5", "F5"),
        ("ctrl+f24", "Ctrl+F24"),
        ("Esc", "Escape"),
        ("Super+Space", "Super+Space"),
        ("Ctrl+[", "Ctrl+["),
        ("Ctrl+pagedown", "Ctrl+PageDown"),
    ] {
        let written = on_this_system(written);
        assert_eq!(chord(text).to_string(), written, "{text}");
        assert_eq!(chord(&written), chord(text), "{written} reads back");
    }
}

#[test]
fn text_that_is_no_chord_says_why() {
    for (text, error) in [
        ("", ChordError::NoKey),
        ("Ctrl+", ChordError::NoKey),
        ("Ctrl+Foo", ChordError::UnknownKey("Foo".to_owned())),
        ("F0", ChordError::UnknownKey("F0".to_owned())),
        ("F25", ChordError::UnknownKey("F25".to_owned())),
        ("Hyper+A", ChordError::UnknownModifier("Hyper".to_owned())),
        ("Ctrl++Z", ChordError::UnknownModifier(String::new())),
    ] {
        assert_eq!(text.parse::<Chord>(), Err(error), "{text}");
    }
    assert_eq!(
        "Hyper+A".parse::<Chord>().unwrap_err().to_string(),
        "\"Hyper\" is not a modifier (Ctrl, Alt, Shift, Super or Cmd)"
    );
    assert_eq!(
        "".parse::<Chord>().unwrap_err().to_string(),
        "no key is named"
    );
    assert_eq!(
        "Foo".parse::<Chord>().unwrap_err().to_string(),
        "\"Foo\" is not a key name"
    );
}

#[test]
fn shortcuts_hold_ctrl_alt_or_super_or_are_function_keys_or_tab() {
    for text in [
        "Ctrl+S",
        "Alt+Left",
        "Super+A",
        "F5",
        "Shift+F2",
        "Tab",
        "Shift+Tab",
    ] {
        assert!(chord(text).is_shortcut(), "{text}");
    }
    for text in ["A", "Shift+A", "Left", "Shift+Enter"] {
        assert!(!chord(text).is_shortcut(), "{text}");
    }
}

/// The iced modifiers named by `held`, any of `c`, `a`, `s` and `l` (logo).
fn modifiers(held: &str) -> keyboard::Modifiers {
    let mut modifiers = keyboard::Modifiers::empty();
    for (letter, flag) in [
        ('c', keyboard::Modifiers::CTRL),
        ('a', keyboard::Modifiers::ALT),
        ('s', keyboard::Modifiers::SHIFT),
        ('l', keyboard::Modifiers::LOGO),
    ] {
        modifiers.set(flag, held.contains(letter));
    }
    modifiers
}

fn code(code: key::Code) -> key::Physical {
    key::Physical::Code(code)
}

#[test]
fn key_presses_read_as_the_chords_config_files_write() {
    let character = |text: &str| keyboard::Key::Character(text.into());
    let named = keyboard::Key::Named;
    for (key, physical, held, written) in [
        (
            character("s"),
            code(key::Code::KeyS),
            modifiers("c"),
            "Ctrl+S",
        ),
        (
            character("S"),
            code(key::Code::KeyS),
            modifiers("cs"),
            "Ctrl+Shift+S",
        ),
        // A Russian layout's letter on the S key is still Ctrl+S.
        (
            character("ы"),
            code(key::Code::KeyS),
            modifiers("c"),
            "Ctrl+S",
        ),
        (
            named(key::Named::ArrowLeft),
            code(key::Code::ArrowLeft),
            modifiers("a"),
            "Alt+Left",
        ),
        (
            named(key::Named::F5),
            code(key::Code::F5),
            modifiers(""),
            "F5",
        ),
        (
            character(" "),
            code(key::Code::Space),
            modifiers("l"),
            "Super+Space",
        ),
    ] {
        let chord = Chord::of_press(&key, physical, held).unwrap();
        assert_eq!(chord.to_string(), on_this_system(written));
    }
    // A key with no Latin letter on a key with none either keeps its own.
    let unknown = key::Physical::Unidentified(key::NativeCode::Unidentified);
    let own = Chord::of_press(&character("ß"), unknown, modifiers("c"));
    assert_eq!(
        own.map(|chord| chord.to_string()).as_deref(),
        Some("Ctrl+SS")
    );
    for key in [
        named(key::Named::Shift),
        named(key::Named::AudioVolumeUp),
        keyboard::Key::Unidentified,
    ] {
        assert_eq!(
            Chord::of_press(&key, unknown, modifiers("c")),
            None,
            "{key:?}"
        );
    }
    let empty = Chord::of_press(&character(""), unknown, modifiers("c"));
    assert_eq!(empty, None);
}

#[test]
fn every_named_key_and_function_key_reads_from_a_press() {
    let unknown = key::Physical::Unidentified(key::NativeCode::Unidentified);
    let keys = [
        (key::Named::ArrowLeft, "Left"),
        (key::Named::ArrowRight, "Right"),
        (key::Named::ArrowUp, "Up"),
        (key::Named::ArrowDown, "Down"),
        (key::Named::Home, "Home"),
        (key::Named::End, "End"),
        (key::Named::PageUp, "PageUp"),
        (key::Named::PageDown, "PageDown"),
        (key::Named::Backspace, "Backspace"),
        (key::Named::Delete, "Delete"),
        (key::Named::Insert, "Insert"),
        (key::Named::Enter, "Enter"),
        (key::Named::Tab, "Tab"),
        (key::Named::Escape, "Escape"),
        (key::Named::F1, "F1"),
        (key::Named::F12, "F12"),
        (key::Named::F24, "F24"),
    ];
    for (named, written) in keys {
        let chord = Chord::of_press(
            &keyboard::Key::Named(named),
            unknown,
            keyboard::Modifiers::empty(),
        );
        assert_eq!(
            chord.map(|chord| chord.to_string()).as_deref(),
            Some(written)
        );
    }
}

#[test]
fn a_chord_names_its_key_and_modifiers_as_the_toolkit_does() {
    let undo = chord("Ctrl+Shift+Z");
    assert_eq!(undo.key(), keyboard::Key::Character("z".into()));
    assert_eq!(
        undo.modifiers(),
        keyboard::Modifiers::CTRL | keyboard::Modifiers::SHIFT
    );
    let back = chord("Alt+Left");
    assert_eq!(back.key(), keyboard::Key::Named(key::Named::ArrowLeft));
    assert_eq!(back.modifiers(), keyboard::Modifiers::ALT);
    assert_eq!(
        chord("Super+F12").key(),
        keyboard::Key::Named(key::Named::F12)
    );
    assert_eq!(chord("Super+F12").modifiers(), keyboard::Modifiers::LOGO);
    assert_eq!(chord("Tab").modifiers(), keyboard::Modifiers::empty());
}

#[test]
fn every_chord_reads_back_from_the_key_and_modifiers_it_names() {
    let mut texts: Vec<String> = NAMES
        .iter()
        .map(|(_, name)| format!("Ctrl+{name}"))
        .collect();
    texts.extend((1..=24).map(|number| format!("Alt+F{number}")));
    texts.extend(["Ctrl+A", "Ctrl+Alt+Shift+Super+/", "Ctrl+Space"].map(String::from));
    for text in texts {
        let chord = chord(&text);
        let press = Chord::of_press(
            &chord.key(),
            key::Physical::Unidentified(key::NativeCode::Unidentified),
            chord.modifiers(),
        );
        assert_eq!(press, Some(chord), "{text}");
    }
}

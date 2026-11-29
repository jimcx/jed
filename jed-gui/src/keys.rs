//! gpui keystrokes as the crossterm key events jed's keymap and `handle_event` take, so the
//! keymap (data, shared with the terminal UI) does every lookup and no gpui `actions!` exist.
//! Plain typing is not converted here: a keystroke that types text (`types_text`) is left to
//! gpui, which hands it to the input handler (`input.rs`) so an input method sees it first.

use gpui::{Keystroke, Modifiers};
use jed::gui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Whether `k` types text: it has a printable `key_char` and no modifier but Shift. Such a
/// keystroke arrives at the input handler as text when the key listener leaves it alone; the rest
/// are keys for the keymap. On macOS (`mac`) Option makes characters, so an Option keystroke
/// types too unless `bound` says the keymap has a binding for its key (Shift+Alt+F, a user's
/// alt+letter): then it is a key.
pub fn types_text(k: &Keystroke, mac: bool, bound: impl FnOnce(&KeyEvent) -> bool) -> bool {
    let m = &k.modifiers;
    if m.control || m.platform {
        return false;
    }
    if m.alt && (!mac || key_event(k).is_none_or(|ev| bound(&ev))) {
        return false;
    }
    k.key_char
        .as_ref()
        .is_some_and(|c| !c.is_empty() && !c.chars().any(char::is_control))
}

/// gpui's held modifiers as crossterm's (the platform key is Super: Cmd on macOS).
pub fn modifiers(m: &Modifiers) -> KeyModifiers {
    let mut mods = KeyModifiers::NONE;
    if m.control {
        mods |= KeyModifiers::CONTROL;
    }
    if m.alt {
        mods |= KeyModifiers::ALT;
    }
    if m.shift {
        mods |= KeyModifiers::SHIFT;
    }
    if m.platform {
        mods |= KeyModifiers::SUPER;
    }
    mods
}

/// The key event for `k`, `None` for a key jed has no code for (a bare modifier, a media key).
/// Without a chord (Ctrl, Alt or the platform key) the character typed comes through (Shift+a is
/// `A`, Shift+1 is `!`, with SHIFT kept); with a chord the key itself (Ctrl+Shift+a is `a`), which
/// the keymap folds the case of.
pub fn key_event(k: &Keystroke) -> Option<KeyEvent> {
    let m = &k.modifiers;
    let mods = modifiers(m);
    let chord = m.control || m.alt || m.platform;
    let code = match k.key.as_str() {
        "enter" => KeyCode::Enter,
        "escape" => KeyCode::Esc,
        "tab" if m.shift => KeyCode::BackTab,
        "tab" => KeyCode::Tab,
        "backspace" => KeyCode::Backspace,
        "delete" => KeyCode::Delete,
        "insert" => KeyCode::Insert,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        "space" => KeyCode::Char(' '),
        key => {
            if let Some(n) = key
                .strip_prefix('f')
                .and_then(|n| n.parse::<u8>().ok())
                .filter(|n| (1..=24).contains(n))
            {
                KeyCode::F(n)
            } else {
                let mut chars = key.chars();
                let (Some(c), None) = (chars.next(), chars.next()) else {
                    return None;
                };
                // Without a chord the typed character (Shift+1 is `!`), with one the key.
                let typed = k.key_char.as_deref().and_then(single_char);
                KeyCode::Char(if chord { c } else { typed.unwrap_or(c) })
            }
        }
    };
    Some(KeyEvent::new(code, mods))
}

fn single_char(s: &str) -> Option<char> {
    let mut chars = s.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Some(c),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(spec: &'static str) -> Keystroke {
        Keystroke::parse(spec).unwrap()
    }

    fn typed(key: &str, char: &str, modifiers: Modifiers) -> Keystroke {
        Keystroke {
            modifiers,
            key: key.into(),
            key_char: Some(char.into()),
        }
    }

    #[test]
    fn named_keys_map_to_their_codes() {
        for (spec, code) in [
            ("enter", KeyCode::Enter),
            ("escape", KeyCode::Esc),
            ("tab", KeyCode::Tab),
            ("backspace", KeyCode::Backspace),
            ("delete", KeyCode::Delete),
            ("insert", KeyCode::Insert),
            ("up", KeyCode::Up),
            ("down", KeyCode::Down),
            ("left", KeyCode::Left),
            ("right", KeyCode::Right),
            ("home", KeyCode::Home),
            ("end", KeyCode::End),
            ("pageup", KeyCode::PageUp),
            ("pagedown", KeyCode::PageDown),
            ("f1", KeyCode::F(1)),
            ("f12", KeyCode::F(12)),
            ("space", KeyCode::Char(' ')),
        ] {
            let ev = key_event(&key(spec)).unwrap_or_else(|| panic!("{spec}"));
            assert_eq!((ev.code, ev.modifiers), (code, KeyModifiers::NONE), "{spec}");
        }
    }

    #[test]
    fn modifiers_map_to_crossterm_modifiers() {
        let ev = key_event(&key("ctrl-shift-p")).unwrap();
        assert_eq!(ev.code, KeyCode::Char('p'));
        assert_eq!(ev.modifiers, KeyModifiers::CONTROL | KeyModifiers::SHIFT);
        let ev = key_event(&key("alt-left")).unwrap();
        assert_eq!((ev.code, ev.modifiers), (KeyCode::Left, KeyModifiers::ALT));
        let ev = key_event(&key("cmd-s")).unwrap();
        assert_eq!((ev.code, ev.modifiers), (KeyCode::Char('s'), KeyModifiers::SUPER));
        let ev = key_event(&key("ctrl-space")).unwrap();
        assert_eq!((ev.code, ev.modifiers), (KeyCode::Char(' '), KeyModifiers::CONTROL));
    }

    #[test]
    fn shift_tab_is_back_tab() {
        let ev = key_event(&key("shift-tab")).unwrap();
        assert_eq!((ev.code, ev.modifiers), (KeyCode::BackTab, KeyModifiers::SHIFT));
    }

    #[test]
    fn a_shifted_character_is_the_one_it_types() {
        let shift = Modifiers::shift();
        let ev = key_event(&typed("1", "!", shift)).unwrap();
        assert_eq!((ev.code, ev.modifiers), (KeyCode::Char('!'), KeyModifiers::SHIFT));
        let ev = key_event(&typed("a", "A", shift)).unwrap();
        assert_eq!((ev.code, ev.modifiers), (KeyCode::Char('A'), KeyModifiers::SHIFT));
        // With a chord the key itself, so the keymap sees ctrl+shift+a.
        let both = Modifiers {
            control: true,
            shift: true,
            ..Default::default()
        };
        let ev = key_event(&typed("a", "A", both)).unwrap();
        assert_eq!(ev.code, KeyCode::Char('a'));
    }

    #[test]
    fn unknown_keys_have_no_event() {
        assert!(key_event(&key("shift")).is_none());
        assert!(
            key_event(&Keystroke {
                key: "volumeup".into(),
                ..Default::default()
            })
            .is_none()
        );
        assert!(
            key_event(&Keystroke {
                key: "f99".into(),
                ..Default::default()
            })
            .is_none()
        );
    }

    fn text(k: &Keystroke, mac: bool, bound: bool) -> bool {
        types_text(k, mac, |_| bound)
    }

    #[test]
    fn plain_and_shifted_characters_type_text_but_chords_and_control_keys_do_not() {
        assert!(text(&typed("a", "a", Modifiers::default()), false, false));
        assert!(text(&typed("a", "A", Modifiers::shift()), false, false));
        assert!(text(&typed("space", " ", Modifiers::default()), false, false));
        let ctrl = Modifiers {
            control: true,
            ..Default::default()
        };
        assert!(!text(&typed("a", "a", ctrl), false, false));
        assert!(!text(&typed("enter", "\n", Modifiers::default()), false, false));
        assert!(!text(&typed("tab", "\t", Modifiers::default()), false, false));
        assert!(!text(&key("left"), false, false));
        assert!(!text(&key("cmd-s"), true, false));
    }

    /// Alt is a chord off macOS; on macOS Option types unless the keymap binds the key.
    #[test]
    fn option_keystrokes_type_on_macos_unless_bound() {
        let option_s = typed("s", "ß", Modifiers::alt());
        assert!(!text(&option_s, false, false), "Alt+S is a key on Linux");
        assert!(text(&option_s, true, false), "an unbound Option+S types its character");
        assert!(!text(&option_s, true, true), "a bound one is a key");
        let both = Modifiers {
            alt: true,
            shift: true,
            ..Default::default()
        };
        let mut asked = None;
        let k = typed("f", "Ï", both);
        assert!(!types_text(&k, true, |ev| {
            asked = Some((ev.code, ev.modifiers));
            true
        }));
        assert_eq!(
            asked,
            Some((KeyCode::Char('f'), KeyModifiers::ALT | KeyModifiers::SHIFT)),
            "the keymap is asked about the key, not the character"
        );
    }
}

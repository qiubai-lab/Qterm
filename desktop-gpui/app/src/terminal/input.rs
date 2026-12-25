//! Printable characters arrive through the platform IME. Only translate keys
//! that have terminal protocol semantics here, to avoid double commits.
use gpui::{KeyDownEvent, Modifiers, MouseButton};
use qterm_terminal::{Modes, MouseMode, Position};

pub fn key(event: &KeyDownEvent, modes: Modes) -> Option<Vec<u8>> {
    let stroke = &event.keystroke;
    let key = stroke.key.as_str();
    let m = stroke.modifiers;
    if m.platform || event.prefer_character_input {
        return None;
    }
    let modifier = 1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.control);
    let mut out = match key {
        "backspace" => vec![if m.control { 8 } else { 127 }],
        "enter" | "return" => vec![13],
        "escape" => vec![27],
        "tab" if m.shift => return Some(b"\x1b[Z".to_vec()),
        "tab" => vec![9],
        "left" | "right" | "down" | "up" | "home" | "end" | "f1" | "f2" | "f3" | "f4" => {
            let code = match key {
                "up" => 'A',
                "down" => 'B',
                "right" => 'C',
                "left" => 'D',
                "home" => 'H',
                "end" => 'F',
                "f1" => 'P',
                "f2" => 'Q',
                "f3" => 'R',
                _ => 'S',
            };
            let s = if modifier > 1 {
                format!("\x1b[1;{modifier}{code}")
            } else if modes.app_cursor || key.starts_with('f') {
                format!("\x1bO{code}")
            } else {
                format!("\x1b[{code}")
            };
            return Some(s.into_bytes());
        }
        "insert" | "delete" | "pageup" | "pagedown" | "f5" | "f6" | "f7" | "f8" | "f9" | "f10"
        | "f11" | "f12" => {
            let code = match key {
                "insert" => 2,
                "delete" => 3,
                "pageup" => 5,
                "pagedown" => 6,
                "f5" => 15,
                "f6" => 17,
                "f7" => 18,
                "f8" => 19,
                "f9" => 20,
                "f10" => 21,
                "f11" => 23,
                _ => 24,
            };
            let s = if modifier > 1 {
                format!("\x1b[{code};{modifier}~")
            } else {
                format!("\x1b[{code}~")
            };
            return Some(s.into_bytes());
        }
        _ if m.control => vec![match key {
            "space" | "@" | "2" => 0,
            "[" | "3" => 27,
            "\\" | "4" => 28,
            "]" | "5" => 29,
            "^" | "6" => 30,
            "_" | "7" | "/" | "-" => 31,
            "?" | "8" => 127,
            k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphabetic() => k.as_bytes()[0] & 31,
            _ => return None,
        }],
        _ if m.alt && !cfg!(target_os = "macos") && key.len() == 1 => {
            if m.shift {
                key.to_uppercase().into_bytes()
            } else {
                key.as_bytes().to_vec()
            }
        }
        _ => return None,
    };
    if m.alt {
        out.insert(0, 27);
    }
    Some(out)
}

pub fn confirm_paste(text: &str) -> bool {
    text.encode_utf16().take(1001).count() > 1000 || text.contains(['\r', '\n', '\x1b'])
}
pub fn paste(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        // A pasted escape must not be able to end the bracketed region.
        format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "\u{241b}")).into_bytes()
    } else {
        text.into_bytes()
    }
}

#[derive(Clone, Copy)]
pub enum Mouse {
    Press(MouseButton),
    Release(MouseButton),
    Motion(Option<MouseButton>),
    Scroll(bool),
}

pub fn mouse(
    modes: Modes,
    action: Mouse,
    modifiers: Modifiers,
    pos: Position,
    pixels: (usize, usize),
) -> Option<Vec<u8>> {
    if modifiers.shift || modes.mouse == MouseMode::None {
        return None;
    }
    let release = matches!(action, Mouse::Release(_));
    let button = |b| match b {
        MouseButton::Left => Some(0),
        MouseButton::Middle => Some(1),
        MouseButton::Right => Some(2),
        _ => None,
    };
    let mut code: u8 = match action {
        Mouse::Scroll(up) => {
            if up {
                64
            } else {
                65
            }
        }
        Mouse::Press(b) => button(b)?,
        Mouse::Release(b) => {
            if modes.sgr_mouse || modes.pixel_mouse {
                button(b)?
            } else {
                3
            }
        }
        Mouse::Motion(b)
            if modes.mouse == MouseMode::Motion
                || modes.mouse == MouseMode::Drag && b.is_some() =>
        {
            32 + b.and_then(button).unwrap_or(3)
        }
        _ => return None,
    };
    code += u8::from(modifiers.alt) * 8 + u8::from(modifiers.control) * 16;
    let (x, y) = if modes.pixel_mouse {
        pixels
    } else {
        (pos.col, pos.row)
    };
    if modes.sgr_mouse || modes.pixel_mouse {
        let suffix = if release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{code};{};{}{suffix}", x + 1, y + 1).into_bytes());
    }
    let mut out = vec![27, b'[', b'M', code + 32];
    for p in [x, y] {
        if modes.utf8_mouse {
            let c = char::from_u32((p.min(2014) + 33) as u32)?;
            out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
        } else {
            out.push(u8::try_from(p + 33).ok()?);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normal_text_uses_ime_and_shortcuts_stay_binary() {
        let mut e = KeyDownEvent {
            keystroke: gpui::Keystroke::parse("c").unwrap(),
            is_held: false,
            prefer_character_input: false,
        };
        e.keystroke.key = "c".into();
        assert!(key(&e, Modes::default()).is_none());
        e.keystroke.modifiers.control = true;
        assert_eq!(key(&e, Modes::default()).unwrap(), vec![3]);
        e.keystroke.key = "left".into();
        assert_eq!(key(&e, Modes::default()).unwrap(), b"\x1b[1;5D");
        e.prefer_character_input = true;
        assert!(key(&e, Modes::default()).is_none());
    }
    #[test]
    fn sgr_release_and_large_x10_bytes_are_not_utf8_text() {
        let mut m = Modes {
            mouse: MouseMode::Click,
            ..Modes::default()
        };
        let report = |mode| {
            mouse(
                mode,
                Mouse::Release(MouseButton::Left),
                Modifiers::default(),
                Position { col: 150, row: 3 },
                (1, 1),
            )
            .unwrap()
        };
        assert_eq!(report(m), vec![27, 91, 77, 35, 183, 36]);
        m.sgr_mouse = true;
        assert_eq!(report(m), b"\x1b[<0;151;4m");
        m.pixel_mouse = true;
        assert_eq!(report(m), b"\x1b[<0;2;2m");
    }
    #[test]
    fn multiline_and_escaped_paste_require_confirmation() {
        assert!(!confirm_paste(&"字".repeat(1000)));
        assert!(confirm_paste(&"😀".repeat(501)));
        assert!(confirm_paste("one\ntwo"));
        assert_eq!(
            paste("a\r\nb\x1b[201~", true),
            "\u{1b}[200~a\rb␛[201~\u{1b}[201~".as_bytes()
        );
    }
}

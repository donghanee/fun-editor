// Modified for Fun Editor. Original Fulgur license and notices apply.
//! Translate GPUI keystrokes into the bytes an `xterm-256color` PTY expects.
use gpui_kit::Keystroke;

const ESC: u8 = 0x1b;

/// What the shell does with a keystroke before the application sees it.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum KeyInput {
    /// Send these bytes to the remote PTY and consume the keystroke.
    Bytes(Vec<u8>),
    /// Copy selected terminal text to the local clipboard.
    Copy,
    /// Include scrollback when selecting terminal output.
    SelectAll,
    /// Paste the clipboard into the shell and consume the keystroke.
    Paste,
    /// Leave the keystroke to text input or to the application shortcuts.
    Pass,
}

/// Map one keystroke to terminal input.
///
/// Printable characters without Control pass through so the platform text
/// input, including IME composition, delivers them. Platform-modifier
/// shortcuts and tab-switching chords stay with the application.
///
/// ### Arguments
/// - `keystroke`: The pressed keystroke
/// - `app_cursor`: Whether the remote program enabled application cursor keys
/// - `macos`: Whether Option composes characters instead of acting as Meta
///
/// ### Returns
/// - `KeyInput`: The bytes to send, a paste request, or `Pass`
pub(super) fn key_input(keystroke: &Keystroke, app_cursor: bool, macos: bool) -> KeyInput {
    let m = &keystroke.modifiers;
    let key = keystroke.key.as_str();
    if clipboard_modifiers(keystroke, macos) {
        match key {
            "a" if !macos || !m.shift => return KeyInput::SelectAll,
            "c" if !macos || !m.shift => return KeyInput::Copy,
            "v" => return KeyInput::Paste,
            _ => {}
        }
    }
    if m.platform || is_tab_switch(keystroke) {
        return KeyInput::Pass;
    }
    if let Some(bytes) = named_key(keystroke, app_cursor) {
        return KeyInput::Bytes(bytes);
    }
    if m.control && !m.shift {
        if let Some(byte) = control_byte(key) {
            return KeyInput::Bytes(meta(m.alt, vec![byte]));
        }
        return KeyInput::Pass;
    }
    if m.alt && !m.control && !macos {
        let text = keystroke.key_char.as_deref().unwrap_or(key);
        if text.chars().count() == 1 {
            return KeyInput::Bytes(meta(true, text.as_bytes().to_vec()));
        }
    }
    KeyInput::Pass
}

fn clipboard_modifiers(keystroke: &Keystroke, macos: bool) -> bool {
    let m = &keystroke.modifiers;
    !m.alt
        && if macos {
            m.platform && !m.control
        } else {
            m.control && m.shift && !m.platform
        }
}

/// Control-Tab and Control-Page Up/Down keep switching editor tabs.
fn is_tab_switch(keystroke: &Keystroke) -> bool {
    keystroke.modifiers.control && matches!(keystroke.key.as_str(), "tab" | "pageup" | "pagedown")
}

fn meta(alt: bool, mut bytes: Vec<u8>) -> Vec<u8> {
    if alt {
        bytes.insert(0, ESC);
    }
    bytes
}

/// xterm modifier parameter: 1 + Shift(1) + Alt(2) + Control(4).
fn modifier_code(keystroke: &Keystroke) -> u8 {
    let m = &keystroke.modifiers;
    1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.control)
}

fn named_key(keystroke: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    let m = &keystroke.modifiers;
    let code = modifier_code(keystroke);
    let cursor = |final_byte: u8| {
        if code > 1 {
            format!("\x1b[1;{code}{}", final_byte as char).into_bytes()
        } else if app_cursor {
            vec![ESC, b'O', final_byte]
        } else {
            vec![ESC, b'[', final_byte]
        }
    };
    let tilde = |number: u8| {
        if code > 1 {
            format!("\x1b[{number};{code}~").into_bytes()
        } else {
            format!("\x1b[{number}~").into_bytes()
        }
    };
    let function = |final_byte: u8| {
        if code > 1 {
            format!("\x1b[1;{code}{}", final_byte as char).into_bytes()
        } else {
            vec![ESC, b'O', final_byte]
        }
    };
    let bytes = match keystroke.key.as_str() {
        "enter" => meta(m.alt, vec![b'\r']),
        "backspace" => meta(m.alt, vec![if m.control { 0x08 } else { 0x7f }]),
        "tab" if m.shift => b"\x1b[Z".to_vec(),
        "tab" => meta(m.alt, vec![b'\t']),
        "escape" => meta(m.alt, vec![ESC]),
        "space" if m.control => meta(m.alt, vec![0]),
        "space" if m.alt => vec![ESC, b' '],
        "up" => cursor(b'A'),
        "down" => cursor(b'B'),
        "right" => cursor(b'C'),
        "left" => cursor(b'D'),
        "home" => cursor(b'H'),
        "end" => cursor(b'F'),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "f1" => function(b'P'),
        "f2" => function(b'Q'),
        "f3" => function(b'R'),
        "f4" => function(b'S'),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        _ => return None,
    };
    Some(bytes)
}

fn control_byte(key: &str) -> Option<u8> {
    let mut chars = key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return None;
    };
    match c {
        'a'..='z' => Some(c as u8 & 0x1f),
        '@' | '2' => Some(0),
        '[' | '3' => Some(ESC),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '-' | '/' | '7' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    }
}

/// Text from the platform input. A Return typed through text input is CR.
pub(super) fn text_bytes(text: &str) -> Vec<u8> {
    text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
}

/// Wrap a paste so shells with bracketed paste do not run it line by line.
pub(super) fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let body = text_bytes(text);
    if !bracketed {
        return body;
    }
    // A pasted end marker would end the bracket early and run the rest.
    let body = String::from_utf8_lossy(&body).replace("\x1b[201~", "");
    [b"\x1b[200~".as_slice(), body.as_bytes(), b"\x1b[201~"].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(keys: &'static str, app_cursor: bool, macos: bool) -> KeyInput {
        let keystroke = Keystroke::parse(keys).unwrap().with_simulated_ime();
        key_input(&keystroke, app_cursor, macos)
    }

    fn bytes(keys: &'static str) -> Vec<u8> {
        match input(keys, false, true) {
            KeyInput::Bytes(bytes) => bytes,
            other => panic!("{keys}: {other:?}"),
        }
    }

    #[test]
    fn control_keys_and_editing_keys_reach_the_pty() {
        assert_eq!(bytes("enter"), b"\r");
        assert_eq!(bytes("ctrl-c"), [0x03]);
        assert_eq!(bytes("ctrl-d"), [0x04]);
        assert_eq!(bytes("ctrl-["), [0x1b]);
        assert_eq!(bytes("ctrl-space"), [0]);
        assert_eq!(bytes("backspace"), [0x7f]);
        assert_eq!(bytes("tab"), b"\t");
        assert_eq!(bytes("shift-tab"), b"\x1b[Z");
        assert_eq!(bytes("escape"), [0x1b]);
        assert_eq!(bytes("delete"), b"\x1b[3~");
        assert_eq!(bytes("f1"), b"\x1bOP");
        assert_eq!(bytes("f12"), b"\x1b[24~");
    }

    #[test]
    fn arrows_follow_cursor_mode_and_modifiers() {
        assert_eq!(bytes("up"), b"\x1b[A");
        assert_eq!(bytes("left"), b"\x1b[D");
        assert_eq!(
            input("down", true, true),
            KeyInput::Bytes(b"\x1bOB".to_vec())
        );
        assert_eq!(bytes("ctrl-right"), b"\x1b[1;5C");
        assert_eq!(bytes("alt-left"), b"\x1b[1;3D");
        assert_eq!(bytes("shift-pageup"), b"\x1b[5;2~");
    }

    #[test]
    fn text_and_application_shortcuts_pass_through() {
        for keys in [
            "a",
            "shift-a",
            "1",
            "space",
            "cmd-w",
            "cmd-shift-c",
            "ctrl-tab",
            "ctrl-pagedown",
        ] {
            assert_eq!(input(keys, false, true), KeyInput::Pass, "{keys}");
        }
        // Option composes characters on macOS but is Meta elsewhere.
        assert_eq!(input("alt-b", false, true), KeyInput::Pass);
        assert_eq!(
            input("alt-b", false, false),
            KeyInput::Bytes(b"\x1bb".to_vec())
        );
    }

    #[test]
    fn clipboard_actions_use_the_platform_chords() {
        assert_eq!(input("cmd-a", false, true), KeyInput::SelectAll);
        assert_eq!(input("ctrl-shift-a", false, false), KeyInput::SelectAll);
        assert_eq!(input("cmd-shift-a", false, true), KeyInput::Pass);
        assert_eq!(input("ctrl-a", false, false), KeyInput::Bytes(vec![1]));
        assert_eq!(input("ctrl-a", false, true), KeyInput::Bytes(vec![1]));
        assert_eq!(input("cmd-c", false, true), KeyInput::Copy);
        assert_eq!(input("ctrl-shift-c", false, false), KeyInput::Copy);
        assert_eq!(input("ctrl-c", false, false), KeyInput::Bytes(vec![3]));
        assert_eq!(input("cmd-v", false, true), KeyInput::Paste);
        assert_eq!(input("ctrl-shift-v", false, false), KeyInput::Paste);
        assert_eq!(input("ctrl-v", false, false), KeyInput::Bytes(vec![0x16]));
        assert_eq!(input("ctrl-v", false, true), KeyInput::Bytes(vec![0x16]));
    }

    #[test]
    fn pasted_text_uses_carriage_returns_and_safe_brackets() {
        assert_eq!(paste_bytes("ls\r\npwd\n", false), b"ls\rpwd\r");
        assert_eq!(
            paste_bytes("a\x1b[201~b", true),
            b"\x1b[200~ab\x1b[201~".to_vec()
        );
    }
}

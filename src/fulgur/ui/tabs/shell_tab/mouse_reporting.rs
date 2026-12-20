//! Encode button events using the mouse mode requested by the remote program.
use super::{ShellState, ShellView};
use gpui_kit::{Modifiers, MouseButton};
use vt100::{MouseProtocolEncoding, MouseProtocolMode};

fn button_code(button: MouseButton) -> Option<u8> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Middle => Some(1),
        MouseButton::Right => Some(2),
        MouseButton::Navigate(_) => None,
    }
}

pub(super) fn reports_release(mode: MouseProtocolMode) -> bool {
    matches!(
        mode,
        MouseProtocolMode::PressRelease
            | MouseProtocolMode::ButtonMotion
            | MouseProtocolMode::AnyMotion
    )
}

fn button_report(
    encoding: MouseProtocolEncoding,
    button: u8,
    (row, col): (u16, u16),
    modifiers: Modifiers,
    released: bool,
) -> Option<Vec<u8>> {
    let x = u32::from(col) + 1;
    let y = u32::from(row) + 1;
    let modifier_bits = (u8::from(modifiers.shift) << 2)
        | (u8::from(modifiers.alt) << 3)
        | (u8::from(modifiers.control) << 4);
    // The older encodings use button code 3 for any release and add 32 to
    // each field. Single-byte coordinates stop at 223. UTF-8 permits 2015.
    let legacy_code = ((if released { 3 } else { button }) | modifier_bits) + 32;
    match encoding {
        MouseProtocolEncoding::Default => Some(vec![
            b'\x1b',
            b'[',
            b'M',
            legacy_code,
            u8::try_from(x + 32).ok()?,
            u8::try_from(y + 32).ok()?,
        ]),
        MouseProtocolEncoding::Utf8 if x <= 2015 && y <= 2015 => {
            let mut bytes = vec![b'\x1b', b'[', b'M', legacy_code];
            let mut buffer = [0; 4];
            bytes.extend_from_slice(char::from_u32(x + 32)?.encode_utf8(&mut buffer).as_bytes());
            bytes.extend_from_slice(char::from_u32(y + 32)?.encode_utf8(&mut buffer).as_bytes());
            Some(bytes)
        }
        MouseProtocolEncoding::Utf8 => None,
        MouseProtocolEncoding::Sgr => {
            let code = button | modifier_bits;
            let suffix = if released { 'm' } else { 'M' };
            Some(format!("\x1b[<{code};{x};{y}{suffix}").into_bytes())
        }
    }
}

impl ShellView {
    /// Shift leaves the click with the local shell, as does visible history.
    pub(super) fn report_mouse_press(
        &mut self,
        button: MouseButton,
        cell: (u16, u16),
        modifiers: Modifiers,
    ) -> bool {
        let Some(button) = button_code(button) else {
            return false;
        };
        let press = &mut self.mouse_presses[usize::from(button)];
        *press = None;
        let screen = self.parser.screen();
        let mode = screen.mouse_protocol_mode();
        if self.state != ShellState::Running
            || modifiers.shift
            || screen.scrollback() != 0
            || mode == MouseProtocolMode::None
        {
            return false;
        }
        let modifiers = if mode == MouseProtocolMode::Press {
            Modifiers::none()
        } else {
            modifiers
        };
        let Some(bytes) = button_report(
            screen.mouse_protocol_encoding(),
            button,
            cell,
            modifiers,
            false,
        ) else {
            return false;
        };
        if reports_release(mode) {
            *press = Some(cell);
        }
        self.selection = None;
        self.write_pty(bytes);
        true
    }

    /// Pair a release with its remote press even if Shift or the pointer moved.
    pub(super) fn report_mouse_release(
        &mut self,
        button: MouseButton,
        cell: Option<(u16, u16)>,
        modifiers: Modifiers,
    ) {
        let Some(button) = button_code(button) else {
            return;
        };
        let Some((row, col)) = self.mouse_presses[usize::from(button)].take() else {
            return;
        };
        let screen = self.parser.screen();
        if self.state != ShellState::Running || !reports_release(screen.mouse_protocol_mode()) {
            return;
        }
        let encoding = screen.mouse_protocol_encoding();
        let (rows, cols) = screen.size();
        let press_cell = (row.min(rows - 1), col.min(cols - 1));
        let release_cell = cell
            .filter(|_| screen.scrollback() == 0)
            .unwrap_or(press_cell);
        if let Some(bytes) = button_report(encoding, button, release_cell, modifiers, true)
            .or_else(|| button_report(encoding, button, press_cell, modifiers, true))
        {
            self.write_pty(bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_extended_coordinates_and_modifiers() {
        let modifiers = Modifiers {
            alt: true,
            control: true,
            ..Modifiers::none()
        };
        assert_eq!(
            button_report(
                MouseProtocolEncoding::Default,
                2,
                (0, 222),
                modifiers,
                false
            ),
            Some(b"\x1b[M:\xff!".to_vec())
        );
        assert_eq!(
            button_report(
                MouseProtocolEncoding::Default,
                0,
                (0, 223),
                modifiers,
                false
            ),
            None
        );
        assert_eq!(
            button_report(MouseProtocolEncoding::Utf8, 2, (0, 2014), modifiers, true),
            Some(b"\x1b[M;\xdf\xbf!".to_vec())
        );
        assert_eq!(
            button_report(MouseProtocolEncoding::Utf8, 2, (0, 2015), modifiers, true),
            None
        );
    }
}

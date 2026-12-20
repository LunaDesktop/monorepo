//! Shared clipboard handling in text fields.
//!
//! Widgets do not know `libluna-platform`, so they cannot access the
//! system clipboard themselves. Instead they recognize the shortcut and return an intent:
//! the application sends text via `Frame::copy_to_clipboard`, and on `Paste`
//! requests a read and inserts the result into the right field after `Event::Paste`.
//!
//! This makes key logic identical across all fields
//! (`Entry`, `SearchEntry`, `PasswordEntry`, `SpinButton`) and testable without a window.

use libluna_core::event::{ButtonState, KeyEvent};

use crate::entry::TextInput;

/// What the application should do with the clipboard after pressing Ctrl+C/X/V.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextClipboardCommand {
    /// Copy the selection; `None` when nothing is selected.
    Copy(Option<String>),
    /// Cut the selection; `None` when nothing is selected.
    Cut(Option<String>),
    /// Request clipboard contents and paste them into the active field.
    Paste,
}

/// Recognizes Ctrl+C / Ctrl+X / Ctrl+V for a text field.
///
/// Returns `Some` even when there is no selection (`Copy(None)`/`Cut(None)`),
/// so the shortcut does not "leak" into application actions (e.g. copying files in
/// a file manager). Returns `None` for other keys.
pub fn clipboard_command<T: TextInput>(
    entry: &mut T,
    event: &KeyEvent,
) -> Option<TextClipboardCommand> {
    if event.state != ButtonState::Pressed || !event.modifiers.ctrl {
        return None;
    }
    match event.keysym {
        0x43 | 0x63 => {
            let text = entry.copy();
            Some(TextClipboardCommand::Copy(text))
        }
        0x58 | 0x78 => {
            let text = entry.cut();
            Some(TextClipboardCommand::Cut(text))
        }
        0x56 | 0x76 => Some(TextClipboardCommand::Paste),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_core::event::{ButtonState, Modifiers};

    use crate::Entry;

    fn key(keysym: u32, ctrl: bool) -> KeyEvent {
        KeyEvent {
            keysym,
            keycode: 0,
            text: None,
            state: ButtonState::Pressed,
            modifiers: Modifiers {
                ctrl,
                ..Modifiers::NONE
            },
            repeat: false,
        }
    }

    #[test]
    fn recognizes_shortcuts_and_returns_selected_text() {
        let mut entry = Entry::new("Name");
        entry.set_text("hello");
        entry.select_all();

        assert_eq!(
            clipboard_command(&mut entry, &key(0x63, true)),
            Some(TextClipboardCommand::Copy(Some("hello".to_owned())))
        );

        assert_eq!(
            clipboard_command(&mut entry, &key(0x78, true)),
            Some(TextClipboardCommand::Cut(Some("hello".to_owned())))
        );
        assert_eq!(entry.text(), "");

        assert_eq!(
            clipboard_command(&mut entry, &key(0x76, true)),
            Some(TextClipboardCommand::Paste)
        );
    }

    #[test]
    fn consumes_shortcut_even_without_selection() {
        let mut entry = Entry::new("Name");
        assert_eq!(
            clipboard_command(&mut entry, &key(0x43, true)),
            Some(TextClipboardCommand::Copy(None))
        );
        assert_eq!(
            clipboard_command(&mut entry, &key(0x58, true)),
            Some(TextClipboardCommand::Cut(None))
        );
    }

    #[test]
    fn plain_letters_are_not_clipboard_commands() {
        let mut entry = Entry::new("Name");
        assert_eq!(clipboard_command(&mut entry, &key(0x63, false)), None);
        assert_eq!(clipboard_command(&mut entry, &key(0x61, true)), None);
    }
}

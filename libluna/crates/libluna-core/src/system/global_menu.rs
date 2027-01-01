//! Global Menu data model and wire protocol shared by `libluna`, `selene`, and `luna-shell`.
//!
//! Applications build a [`GlobalMenu`] tree (top-level menus such as *File*, *Edit*, *View*)
//! and publish it via `Frame::set_global_menu` over `$XDG_RUNTIME_DIR/luna-menu`.
//! The compositor (`selene`) binds each menu to the active window's PID and forwards it to
//! `luna-shell`, which renders the menu bar and routes clicks back as [`crate::Event::MenuAction`].
//!
//! Zero external dependencies: the wire format is a single escaped UTF-8 line per message.

use std::path::PathBuf;

/// Default filename inside `$XDG_RUNTIME_DIR`.
pub const GLOBAL_MENU_SOCKET_NAME: &str = "luna-menu";

/// Socket path for the Selene Global Menu broker.
///
/// Honors `SELENE_MENU_SOCKET` when set (used by tests and nested sessions),
/// otherwise resolves to `$XDG_RUNTIME_DIR/luna-menu`.
pub fn socket_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("SELENE_MENU_SOCKET") {
        if !path.is_empty() {
            return Some(PathBuf::from(path));
        }
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(runtime).join(GLOBAL_MENU_SOCKET_NAME))
}

/// Complete application menu bar published to the desktop shell.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GlobalMenu {
    /// Human-readable application name shown bold at the left of the Global Menu bar.
    pub app_name: String,
    /// Top-level menus (e.g. *File*, *Edit*, *View*, *Help*).
    pub menus: Vec<GlobalMenuTop>,
}

/// Single top-level menu in the Global Menu bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalMenuTop {
    pub label: String,
    pub items: Vec<GlobalMenuItem>,
}

/// Item inside a Global Menu dropdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlobalMenuItem {
    /// Clickable action; clicking delivers [`crate::Event::MenuAction`] with `id`.
    Action {
        id: String,
        label: String,
        shortcut: Option<String>,
        enabled: bool,
        checked: Option<bool>,
    },
    /// Non-clickable section header.
    Section(String),
    /// Horizontal divider.
    Separator,
}

impl GlobalMenu {
    pub fn new(app_name: impl Into<String>) -> Self {
        Self {
            app_name: app_name.into(),
            menus: Vec::new(),
        }
    }

    pub fn menu(mut self, label: impl Into<String>, items: Vec<GlobalMenuItem>) -> Self {
        self.menus.push(GlobalMenuTop {
            label: label.into(),
            items,
        });
        self
    }

    pub fn is_empty(&self) -> bool {
        self.menus.is_empty()
    }

    /// Encodes the menu into a single newline-free, tab-free wire string.
    ///
    /// Format (v1):
    /// `v1;<app_name>;<menu_count>;<menu_label>|<item_count>|<item>|<item>...`
    /// where each item is:
    /// - `A,<id>,<label>,<shortcut>,<0|1>,<n|0|1>` (Action)
    /// - `H,<title>` (Section header)
    /// - `S` (Separator)
    ///
    /// Every string field is percent-escaped for `%`, `;`, `|`, `,`, `\t`, `\n`, `\r`.
    pub fn encode_wire(&self) -> String {
        let mut out = String::with_capacity(256);
        out.push_str("v1;");
        escape_into(&self.app_name, &mut out);
        out.push(';');
        out.push_str(&self.menus.len().to_string());
        for top in &self.menus {
            out.push(';');
            escape_into(&top.label, &mut out);
            out.push('|');
            out.push_str(&top.items.len().to_string());
            for item in &top.items {
                out.push('|');
                match item {
                    GlobalMenuItem::Action {
                        id,
                        label,
                        shortcut,
                        enabled,
                        checked,
                    } => {
                        out.push_str("A,");
                        escape_into(id, &mut out);
                        out.push(',');
                        escape_into(label, &mut out);
                        out.push(',');
                        if let Some(sc) = shortcut {
                            escape_into(sc, &mut out);
                        }
                        out.push(',');
                        out.push(if *enabled { '1' } else { '0' });
                        out.push(',');
                        out.push(match checked {
                            None => 'n',
                            Some(false) => '0',
                            Some(true) => '1',
                        });
                    }
                    GlobalMenuItem::Section(title) => {
                        out.push_str("H,");
                        escape_into(title, &mut out);
                    }
                    GlobalMenuItem::Separator => {
                        out.push('S');
                    }
                }
            }
        }
        out
    }

    /// Decodes a wire string produced by [`GlobalMenu::encode_wire`].
    pub fn decode_wire(wire: &str) -> Option<Self> {
        let mut parts = wire.trim().split(';');
        if parts.next()? != "v1" {
            return None;
        }
        let app_name = unescape(parts.next()?)?;
        let menu_count: usize = parts.next()?.parse().ok()?;
        let mut menus = Vec::with_capacity(menu_count.min(32));
        for _ in 0..menu_count {
            let chunk = parts.next()?;
            let mut fields = chunk.split('|');
            let label = unescape(fields.next()?)?;
            let item_count: usize = fields.next()?.parse().ok()?;
            let mut items = Vec::with_capacity(item_count.min(64));
            for _ in 0..item_count {
                let raw = fields.next()?;
                if raw == "S" {
                    items.push(GlobalMenuItem::Separator);
                } else if let Some(rest) = raw.strip_prefix("H,") {
                    items.push(GlobalMenuItem::Section(unescape(rest)?));
                } else if let Some(rest) = raw.strip_prefix("A,") {
                    let mut cols = rest.split(',');
                    let id = unescape(cols.next()?)?;
                    let item_label = unescape(cols.next()?)?;
                    let sc = unescape(cols.next()?)?;
                    let shortcut = (!sc.is_empty()).then_some(sc);
                    let enabled = cols.next()? != "0";
                    let checked = match cols.next()? {
                        "1" => Some(true),
                        "0" => Some(false),
                        _ => None,
                    };
                    items.push(GlobalMenuItem::Action {
                        id,
                        label: item_label,
                        shortcut,
                        enabled,
                        checked,
                    });
                } else {
                    return None;
                }
            }
            menus.push(GlobalMenuTop { label, items });
        }
        Some(Self { app_name, menus })
    }
}

impl GlobalMenuItem {
    pub fn action(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self::Action {
            id: id.into(),
            label: label.into(),
            shortcut: None,
            enabled: true,
            checked: None,
        }
    }

    pub fn shortcut(mut self, text: impl Into<String>) -> Self {
        if let Self::Action { shortcut, .. } = &mut self {
            *shortcut = Some(text.into());
        }
        self
    }

    pub fn enabled(mut self, is_enabled: bool) -> Self {
        if let Self::Action { enabled, .. } = &mut self {
            *enabled = is_enabled;
        }
        self
    }

    pub fn checked(mut self, is_checked: bool) -> Self {
        if let Self::Action { checked, .. } = &mut self {
            *checked = Some(is_checked);
        }
        self
    }

    pub fn section(title: impl Into<String>) -> Self {
        Self::Section(title.into())
    }

    pub fn separator() -> Self {
        Self::Separator
    }
}

fn escape_into(input: &str, out: &mut String) {
    for ch in input.chars() {
        match ch {
            '%' | ';' | '|' | ',' | '\t' | '\n' | '\r' => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                let b = ch as u8;
                out.push('%');
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0x0f) as usize] as char);
            }
            _ => out.push(ch),
        }
    }
}

fn unescape(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = from_hex(bytes[i + 1])?;
            let lo = from_hex(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_round_trip_preserves_unicode_escapes_and_states() {
        let menu = GlobalMenu::new("Pliki; Luna | 100%, v2")
            .menu(
                "Plik",
                vec![
                    GlobalMenuItem::action("file.new_tab", "Nowa karta").shortcut("Ctrl+T"),
                    GlobalMenuItem::separator(),
                    GlobalMenuItem::action("file.close", "Zamknij okno")
                        .shortcut("Ctrl+W")
                        .enabled(false),
                ],
            )
            .menu(
                "Widok",
                vec![
                    GlobalMenuItem::section("Układ; lista|siatka"),
                    GlobalMenuItem::action("view.hidden", "Pokaż ukryte pliki")
                        .shortcut("Ctrl+H")
                        .checked(true),
                    GlobalMenuItem::action("view.split", "Podzielony widok").checked(false),
                ],
            );

        let encoded = menu.encode_wire();
        assert!(!encoded.contains('\n'));
        assert!(!encoded.contains('\t'));

        let decoded = GlobalMenu::decode_wire(&encoded).expect("valid wire menu");
        assert_eq!(decoded, menu);
    }

    #[test]
    fn empty_menu_round_trips() {
        let menu = GlobalMenu::new("Luna");
        let decoded = GlobalMenu::decode_wire(&menu.encode_wire()).unwrap();
        assert_eq!(decoded, menu);
        assert!(decoded.is_empty());
    }
}

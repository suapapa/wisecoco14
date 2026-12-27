use std::fmt;

use serde::{Deserialize, Serialize};

/// Virtual key codes from macOS Carbon HIToolbox (`Events.h`, US ANSI layout).
pub mod keycode {
    pub const ANSI_A: u16 = 0x00;
    pub const ANSI_S: u16 = 0x01;
    pub const ANSI_D: u16 = 0x02;
    pub const ANSI_F: u16 = 0x03;
    pub const ANSI_H: u16 = 0x04;
    pub const ANSI_G: u16 = 0x05;
    pub const ANSI_Z: u16 = 0x06;
    pub const ANSI_X: u16 = 0x07;
    pub const ANSI_C: u16 = 0x08;
    pub const ANSI_V: u16 = 0x09;
    pub const ANSI_B: u16 = 0x0B;
    pub const ANSI_Q: u16 = 0x0C;
    pub const ANSI_W: u16 = 0x0D;
    pub const ANSI_E: u16 = 0x0E;
    pub const ANSI_R: u16 = 0x0F;
    pub const ANSI_Y: u16 = 0x10;
    pub const ANSI_T: u16 = 0x11;
    pub const ANSI_1: u16 = 0x12;
    pub const ANSI_2: u16 = 0x13;
    pub const ANSI_3: u16 = 0x14;
    pub const ANSI_4: u16 = 0x15;
    pub const ANSI_6: u16 = 0x16;
    pub const ANSI_5: u16 = 0x17;
    pub const ANSI_EQUAL: u16 = 0x18;
    pub const ANSI_9: u16 = 0x19;
    pub const ANSI_7: u16 = 0x1A;
    pub const ANSI_MINUS: u16 = 0x1B;
    pub const ANSI_8: u16 = 0x1C;
    pub const ANSI_0: u16 = 0x1D;
    pub const ANSI_RIGHT_BRACKET: u16 = 0x1E;
    pub const ANSI_O: u16 = 0x1F;
    pub const ANSI_U: u16 = 0x20;
    pub const ANSI_LEFT_BRACKET: u16 = 0x21;
    pub const ANSI_I: u16 = 0x22;
    pub const ANSI_P: u16 = 0x23;
    pub const RETURN: u16 = 0x24;
    pub const ANSI_L: u16 = 0x25;
    pub const ANSI_J: u16 = 0x26;
    pub const ANSI_QUOTE: u16 = 0x27;
    pub const ANSI_K: u16 = 0x28;
    pub const ANSI_SEMICOLON: u16 = 0x29;
    pub const ANSI_BACKSLASH: u16 = 0x2A;
    pub const ANSI_COMMA: u16 = 0x2B;
    pub const ANSI_SLASH: u16 = 0x2C;
    pub const ANSI_N: u16 = 0x2D;
    pub const ANSI_M: u16 = 0x2E;
    pub const ANSI_PERIOD: u16 = 0x2F;
    pub const TAB: u16 = 0x30;
    pub const SPACE: u16 = 0x31;
    pub const ANSI_GRAVE: u16 = 0x32;
    pub const DELETE: u16 = 0x33;
    pub const ESCAPE: u16 = 0x35;
    pub const COMMAND: u16 = 0x37;
    pub const SHIFT: u16 = 0x38;
    pub const OPTION: u16 = 0x3A;
    pub const CONTROL: u16 = 0x3B;
    pub const FUNCTION: u16 = 0x3F;
    pub const F5: u16 = 0x60;
    pub const F6: u16 = 0x61;
    pub const F7: u16 = 0x62;
    pub const F3: u16 = 0x63;
    pub const F8: u16 = 0x64;
    pub const F9: u16 = 0x65;
    pub const F11: u16 = 0x67;
    pub const F10: u16 = 0x6D;
    pub const F12: u16 = 0x6F;
    pub const FORWARD_DELETE: u16 = 0x75;
    pub const F4: u16 = 0x76;
    pub const F2: u16 = 0x78;
    pub const F1: u16 = 0x7A;
    pub const LEFT_ARROW: u16 = 0x7B;
    pub const RIGHT_ARROW: u16 = 0x7C;
    pub const DOWN_ARROW: u16 = 0x7D;
    pub const UP_ARROW: u16 = 0x7E;
}

/// macOS `CGEventFlags` bitmasks.
pub mod flag {
    pub const SHIFT: u64 = 0x0002_0000;
    pub const CONTROL: u64 = 0x0004_0000;
    pub const ALTERNATE: u64 = 0x0008_0000;
    pub const COMMAND: u64 = 0x0010_0000;
    pub const SECONDARY_FN: u64 = 0x0080_0000;
}

/// Common key names supported by `lookup_keycode` for UI quick-pickers.
pub const COMMON_KEYS: &[&str] = &[
    "esc", "tab", "return", "space", "backspace", "forwarddelete", "fn", "up", "down", "left",
    "right", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q",
    "r", "s", "t", "u", "v", "w", "x", "y", "z", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9",
    "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12",
];

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Modifier {
    Shift,
    Ctrl,
    Option,
    Cmd,
    Fn,
}

impl Modifier {
    pub const ALL: [Modifier; 5] = [
        Modifier::Shift,
        Modifier::Ctrl,
        Modifier::Option,
        Modifier::Cmd,
        Modifier::Fn,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Modifier::Shift => "Shift",
            Modifier::Ctrl => "Ctrl",
            Modifier::Option => "Option",
            Modifier::Cmd => "Cmd",
            Modifier::Fn => "Fn",
        }
    }

    pub fn flag_mask(self) -> u64 {
        match self {
            Modifier::Shift => flag::SHIFT,
            Modifier::Ctrl => flag::CONTROL,
            Modifier::Option => flag::ALTERNATE,
            Modifier::Cmd => flag::COMMAND,
            Modifier::Fn => flag::SECONDARY_FN,
        }
    }

    pub fn virtual_key(self) -> u16 {
        match self {
            Modifier::Shift => keycode::SHIFT,
            Modifier::Ctrl => keycode::CONTROL,
            Modifier::Option => keycode::OPTION,
            Modifier::Cmd => keycode::COMMAND,
            Modifier::Fn => keycode::FUNCTION,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KeyAction {
    Key {
        #[serde(default)]
        modifiers: Vec<Modifier>,
        key: String,
    },
    Text {
        value: String,
        #[serde(default)]
        enter: bool,
    },
}

impl fmt::Display for KeyAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyAction::Key { modifiers, key } => {
                for m in modifiers {
                    let s = match m {
                        Modifier::Shift => "SHIFT",
                        Modifier::Ctrl => "CTRL",
                        Modifier::Option => "OPT",
                        Modifier::Cmd => "CMD",
                        Modifier::Fn => "FN",
                    };
                    write!(f, "{s}+")?;
                }
                write!(f, "{}", key.to_ascii_uppercase())
            }
            KeyAction::Text { value, enter } => {
                if *enter {
                    write!(f, "{value} + ENTER")
                } else {
                    write!(f, "{value}")
                }
            }
        }
    }
}

pub fn lookup_keycode(name: &str) -> Option<u16> {
    match name.trim().to_ascii_lowercase().as_str() {
        "a" => Some(keycode::ANSI_A),
        "b" => Some(keycode::ANSI_B),
        "c" => Some(keycode::ANSI_C),
        "d" => Some(keycode::ANSI_D),
        "e" => Some(keycode::ANSI_E),
        "f" => Some(keycode::ANSI_F),
        "g" => Some(keycode::ANSI_G),
        "h" => Some(keycode::ANSI_H),
        "i" => Some(keycode::ANSI_I),
        "j" => Some(keycode::ANSI_J),
        "k" => Some(keycode::ANSI_K),
        "l" => Some(keycode::ANSI_L),
        "m" => Some(keycode::ANSI_M),
        "n" => Some(keycode::ANSI_N),
        "o" => Some(keycode::ANSI_O),
        "p" => Some(keycode::ANSI_P),
        "q" => Some(keycode::ANSI_Q),
        "r" => Some(keycode::ANSI_R),
        "s" => Some(keycode::ANSI_S),
        "t" => Some(keycode::ANSI_T),
        "u" => Some(keycode::ANSI_U),
        "v" => Some(keycode::ANSI_V),
        "w" => Some(keycode::ANSI_W),
        "x" => Some(keycode::ANSI_X),
        "y" => Some(keycode::ANSI_Y),
        "z" => Some(keycode::ANSI_Z),
        "0" => Some(keycode::ANSI_0),
        "1" => Some(keycode::ANSI_1),
        "2" => Some(keycode::ANSI_2),
        "3" => Some(keycode::ANSI_3),
        "4" => Some(keycode::ANSI_4),
        "5" => Some(keycode::ANSI_5),
        "6" => Some(keycode::ANSI_6),
        "7" => Some(keycode::ANSI_7),
        "8" => Some(keycode::ANSI_8),
        "9" => Some(keycode::ANSI_9),
        "-" | "minus" => Some(keycode::ANSI_MINUS),
        "=" | "equal" => Some(keycode::ANSI_EQUAL),
        "[" | "leftbracket" => Some(keycode::ANSI_LEFT_BRACKET),
        "]" | "rightbracket" => Some(keycode::ANSI_RIGHT_BRACKET),
        ";" | "semicolon" => Some(keycode::ANSI_SEMICOLON),
        "'" | "quote" => Some(keycode::ANSI_QUOTE),
        "\\" | "backslash" => Some(keycode::ANSI_BACKSLASH),
        "," | "comma" => Some(keycode::ANSI_COMMA),
        "." | "period" => Some(keycode::ANSI_PERIOD),
        "/" | "slash" => Some(keycode::ANSI_SLASH),
        "`" | "grave" => Some(keycode::ANSI_GRAVE),
        "return" | "enter" => Some(keycode::RETURN),
        "tab" => Some(keycode::TAB),
        "space" | " " => Some(keycode::SPACE),
        "backspace" | "delete" => Some(keycode::DELETE),
        "forwarddelete" | "fwd_delete" => Some(keycode::FORWARD_DELETE),
        "esc" | "escape" => Some(keycode::ESCAPE),
        "fn" | "function" | "globe" => Some(keycode::FUNCTION),
        "left" => Some(keycode::LEFT_ARROW),
        "right" => Some(keycode::RIGHT_ARROW),
        "down" => Some(keycode::DOWN_ARROW),
        "up" => Some(keycode::UP_ARROW),
        "f1" => Some(keycode::F1),
        "f2" => Some(keycode::F2),
        "f3" => Some(keycode::F3),
        "f4" => Some(keycode::F4),
        "f5" => Some(keycode::F5),
        "f6" => Some(keycode::F6),
        "f7" => Some(keycode::F7),
        "f8" => Some(keycode::F8),
        "f9" => Some(keycode::F9),
        "f10" => Some(keycode::F10),
        "f11" => Some(keycode::F11),
        "f12" => Some(keycode::F12),
        _ => None,
    }
}

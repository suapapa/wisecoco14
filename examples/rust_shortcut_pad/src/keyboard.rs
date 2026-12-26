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

#[derive(Debug, Copy, Clone, PartialEq, Eq, Default)]
pub enum FnMode {
    /// Post `kCGEventFlagsChanged` with `kVK_Function` (0x3F) and `kCGEventFlagMaskSecondaryFn`.
    #[default]
    Flags,
    /// Post `keyDown` / `keyUp` with `kVK_Function` (0x3F) and `kCGEventFlagMaskSecondaryFn`.
    Key,
    /// Post two rapid `FlagsChanged` pulses (useful for double-Fn triggers such as Dictation).
    Double,
}

impl FnMode {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.to_ascii_lowercase().as_str() {
            "flags" => Ok(Self::Flags),
            "key" => Ok(Self::Key),
            "double" | "double-flags" => Ok(Self::Double),
            other => Err(format!(
                "invalid --fn-mode '{other}' (expected flags, key, or double)"
            )),
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Default)]
pub enum TextMode {
    /// Inject UTF-16 characters with `CGEventKeyboardSetUnicodeString` (Korean/English IME-safe).
    #[default]
    Unicode,
    /// Inject US ANSI virtual keycodes (follows active IME state, useful if an app ignores unicode events).
    Keycode,
}

impl TextMode {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.to_ascii_lowercase().as_str() {
            "unicode" => Ok(Self::Unicode),
            "keycode" => Ok(Self::Keycode),
            other => Err(format!(
                "invalid --text-mode '{other}' (expected unicode or keycode)"
            )),
        }
    }
}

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
    /// Single key or modifier+key combination (e.g., `esc`, `fn`, `shift+tab`).
    Key {
        #[serde(default)]
        modifiers: Vec<Modifier>,
        key: String,
    },
    /// Text string followed optionally by a hardware Return key event (e.g., `"/new"`, `enter: true`).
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

/// Maps an ASCII character to `(virtual_key, shift_needed)` for `--text-mode=keycode`.
pub fn ascii_to_keycode(ch: char) -> Option<(u16, bool)> {
    match ch {
        'a'..='z' => lookup_keycode(&ch.to_string()).map(|kc| (kc, false)),
        'A'..='Z' => lookup_keycode(&ch.to_ascii_lowercase().to_string()).map(|kc| (kc, true)),
        '0'..='9' => lookup_keycode(&ch.to_string()).map(|kc| (kc, false)),
        ' ' => Some((keycode::SPACE, false)),
        '\t' => Some((keycode::TAB, false)),
        '\n' | '\r' => Some((keycode::RETURN, false)),
        '-' => Some((keycode::ANSI_MINUS, false)),
        '_' => Some((keycode::ANSI_MINUS, true)),
        '=' => Some((keycode::ANSI_EQUAL, false)),
        '+' => Some((keycode::ANSI_EQUAL, true)),
        '/' => Some((keycode::ANSI_SLASH, false)),
        '?' => Some((keycode::ANSI_SLASH, true)),
        '.' => Some((keycode::ANSI_PERIOD, false)),
        '>' => Some((keycode::ANSI_PERIOD, true)),
        ',' => Some((keycode::ANSI_COMMA, false)),
        '<' => Some((keycode::ANSI_COMMA, true)),
        ';' => Some((keycode::ANSI_SEMICOLON, false)),
        ':' => Some((keycode::ANSI_SEMICOLON, true)),
        '\'' => Some((keycode::ANSI_QUOTE, false)),
        '"' => Some((keycode::ANSI_QUOTE, true)),
        '[' => Some((keycode::ANSI_LEFT_BRACKET, false)),
        '{' => Some((keycode::ANSI_LEFT_BRACKET, true)),
        ']' => Some((keycode::ANSI_RIGHT_BRACKET, false)),
        '}' => Some((keycode::ANSI_RIGHT_BRACKET, true)),
        '\\' => Some((keycode::ANSI_BACKSLASH, false)),
        '|' => Some((keycode::ANSI_BACKSLASH, true)),
        '`' => Some((keycode::ANSI_GRAVE, false)),
        '~' => Some((keycode::ANSI_GRAVE, true)),
        '!' => Some((keycode::ANSI_1, true)),
        '@' => Some((keycode::ANSI_2, true)),
        '#' => Some((keycode::ANSI_3, true)),
        '$' => Some((keycode::ANSI_4, true)),
        '%' => Some((keycode::ANSI_5, true)),
        '^' => Some((keycode::ANSI_6, true)),
        '&' => Some((keycode::ANSI_7, true)),
        '*' => Some((keycode::ANSI_8, true)),
        '(' => Some((keycode::ANSI_9, true)),
        ')' => Some((keycode::ANSI_0, true)),
        _ => None,
    }
}

/// Logical step emitted by the injector (also returned for `--dry-run` logging and tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventStep {
    FlagsChanged { key_code: u16, flags: u64 },
    KeyDown { key_code: u16, flags: u64 },
    KeyUp { key_code: u16, flags: u64 },
    UnicodeChar { ch: char },
    SleepMs(u64),
}

pub fn plan_action(
    action: &KeyAction,
    fn_mode: FnMode,
    text_mode: TextMode,
    key_delay_ms: u64,
) -> Result<Vec<EventStep>, String> {
    let mut steps = Vec::new();
    match action {
        KeyAction::Key { modifiers, key } => {
            let kc = lookup_keycode(key)
                .ok_or_else(|| format!("unknown key name: '{key}'"))?;

            if kc == keycode::FUNCTION && modifiers.is_empty() {
                match fn_mode {
                    FnMode::Flags => {
                        steps.push(EventStep::FlagsChanged {
                            key_code: keycode::FUNCTION,
                            flags: flag::SECONDARY_FN,
                        });
                        steps.push(EventStep::SleepMs(40));
                        steps.push(EventStep::FlagsChanged {
                            key_code: keycode::FUNCTION,
                            flags: 0,
                        });
                    }
                    FnMode::Key => {
                        steps.push(EventStep::KeyDown {
                            key_code: keycode::FUNCTION,
                            flags: flag::SECONDARY_FN,
                        });
                        steps.push(EventStep::SleepMs(40));
                        steps.push(EventStep::KeyUp {
                            key_code: keycode::FUNCTION,
                            flags: 0,
                        });
                    }
                    FnMode::Double => {
                        for i in 0..2 {
                            steps.push(EventStep::FlagsChanged {
                                key_code: keycode::FUNCTION,
                                flags: flag::SECONDARY_FN,
                            });
                            steps.push(EventStep::SleepMs(30));
                            steps.push(EventStep::FlagsChanged {
                                key_code: keycode::FUNCTION,
                                flags: 0,
                            });
                            if i == 0 {
                                steps.push(EventStep::SleepMs(60));
                            }
                        }
                    }
                }
                return Ok(steps);
            }

            let mut active_flags = 0u64;
            for m in modifiers {
                active_flags |= m.flag_mask();
                steps.push(EventStep::FlagsChanged {
                    key_code: m.virtual_key(),
                    flags: active_flags,
                });
                steps.push(EventStep::SleepMs(8));
            }

            steps.push(EventStep::KeyDown {
                key_code: kc,
                flags: active_flags,
            });
            steps.push(EventStep::SleepMs(12));
            steps.push(EventStep::KeyUp {
                key_code: kc,
                flags: active_flags,
            });

            for m in modifiers.iter().rev() {
                steps.push(EventStep::SleepMs(8));
                active_flags &= !m.flag_mask();
                steps.push(EventStep::FlagsChanged {
                    key_code: m.virtual_key(),
                    flags: active_flags,
                });
            }
        }
        KeyAction::Text { value, enter } => {
            match text_mode {
                TextMode::Unicode => {
                    for ch in value.chars() {
                        steps.push(EventStep::UnicodeChar { ch });
                        if key_delay_ms > 0 {
                            steps.push(EventStep::SleepMs(key_delay_ms));
                        }
                    }
                }
                TextMode::Keycode => {
                    for ch in value.chars() {
                        let (kc, shift) = ascii_to_keycode(ch).ok_or_else(|| {
                            format!("character '{ch}' cannot be mapped in keycode mode (use --text-mode=unicode)")
                        })?;
                        if shift {
                            steps.push(EventStep::FlagsChanged {
                                key_code: keycode::SHIFT,
                                flags: flag::SHIFT,
                            });
                            steps.push(EventStep::SleepMs(6));
                        }
                        let f = if shift { flag::SHIFT } else { 0 };
                        steps.push(EventStep::KeyDown {
                            key_code: kc,
                            flags: f,
                        });
                        steps.push(EventStep::KeyUp {
                            key_code: kc,
                            flags: f,
                        });
                        if shift {
                            steps.push(EventStep::SleepMs(6));
                            steps.push(EventStep::FlagsChanged {
                                key_code: keycode::SHIFT,
                                flags: 0,
                            });
                        }
                        if key_delay_ms > 0 {
                            steps.push(EventStep::SleepMs(key_delay_ms));
                        }
                    }
                }
            }

            if *enter {
                if !value.is_empty() {
                    steps.push(EventStep::SleepMs(key_delay_ms.max(20)));
                }
                steps.push(EventStep::KeyDown {
                    key_code: keycode::RETURN,
                    flags: 0,
                });
                steps.push(EventStep::SleepMs(12));
                steps.push(EventStep::KeyUp {
                    key_code: keycode::RETURN,
                    flags: 0,
                });
            }
        }
    }
    Ok(steps)
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::c_void;
    use std::ptr;
    use std::thread;
    use std::time::Duration;

    use super::EventStep;

    const K_CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE: i32 = 1;
    const K_CG_HID_EVENT_TAP: u32 = 0;
    const K_CG_EVENT_KEY_DOWN: u32 = 10;
    const K_CG_EVENT_KEY_UP: u32 = 11;
    const K_CG_EVENT_FLAGS_CHANGED: u32 = 12;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceCreate(state_id: i32) -> *mut c_void;
        fn CGEventCreateKeyboardEvent(
            source: *mut c_void,
            virtual_key: u16,
            key_down: bool,
        ) -> *mut c_void;
        fn CGEventSetType(event: *mut c_void, event_type: u32);
        fn CGEventSetFlags(event: *mut c_void, flags: u64);
        fn CGEventKeyboardSetUnicodeString(
            event: *mut c_void,
            string_length: usize,
            unicode_string: *const u16,
        );
        fn CGEventPost(tap: u32, event: *mut c_void);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
        fn CFDictionaryCreate(
            allocator: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> *const c_void;
        static kCFBooleanTrue: *const c_void;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
        static kAXTrustedCheckOptionPrompt: *const c_void;
    }

    pub fn is_accessibility_trusted(prompt: bool) -> bool {
        if !prompt {
            // SAFETY: Simple read-only TCC trust check.
            return unsafe { AXIsProcessTrusted() };
        }
        // SAFETY: Builds a single-entry CFDictionary {kAXTrustedCheckOptionPrompt: kCFBooleanTrue}
        // using standard CoreFoundation callbacks and releases it immediately after the call.
        unsafe {
            let keys = [kAXTrustedCheckOptionPrompt];
            let vals = [kCFBooleanTrue];
            let dict = CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                vals.as_ptr(),
                1,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            );
            let trusted = if dict.is_null() {
                AXIsProcessTrusted()
            } else {
                let res = AXIsProcessTrustedWithOptions(dict);
                CFRelease(dict);
                res
            };
            trusted
        }
    }

    pub struct NativeInjector {
        source: *mut c_void,
    }

    impl NativeInjector {
        pub fn new() -> Result<Self, String> {
            // SAFETY: Creates a CGEventSource tied to the HID system state.
            let source = unsafe { CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE) };
            if source.is_null() {
                return Err("CGEventSourceCreate returned null".to_string());
            }
            Ok(Self { source })
        }

        pub fn execute(&self, steps: &[EventStep]) -> Result<(), String> {
            for step in steps {
                match *step {
                    EventStep::FlagsChanged { key_code, flags } => {
                        self.post_key(K_CG_EVENT_FLAGS_CHANGED, key_code, flags != 0, flags)?;
                    }
                    EventStep::KeyDown { key_code, flags } => {
                        self.post_key(K_CG_EVENT_KEY_DOWN, key_code, true, flags)?;
                    }
                    EventStep::KeyUp { key_code, flags } => {
                        self.post_key(K_CG_EVENT_KEY_UP, key_code, false, flags)?;
                    }
                    EventStep::UnicodeChar { ch } => {
                        self.post_unicode_char(ch)?;
                    }
                    EventStep::SleepMs(ms) => {
                        thread::sleep(Duration::from_millis(ms));
                    }
                }
            }
            Ok(())
        }

        fn post_key(
            &self,
            event_type: u32,
            key_code: u16,
            key_down: bool,
            flags: u64,
        ) -> Result<(), String> {
            // SAFETY: `self.source` is valid for the lifetime of `self`; created event is
            // explicitly released after `CGEventPost`.
            unsafe {
                let ev = CGEventCreateKeyboardEvent(self.source, key_code, key_down);
                if ev.is_null() {
                    return Err(format!("CGEventCreateKeyboardEvent failed for 0x{key_code:02x}"));
                }
                CGEventSetType(ev, event_type);
                CGEventSetFlags(ev, flags);
                CGEventPost(K_CG_HID_EVENT_TAP, ev);
                CFRelease(ev);
            }
            Ok(())
        }

        fn post_unicode_char(&self, ch: char) -> Result<(), String> {
            let mut utf16 = [0u16; 2];
            let encoded = ch.encode_utf16(&mut utf16);
            for is_down in [true, false] {
                // SAFETY: `self.source` and `encoded` buffer are valid for the duration of the call;
                // created event is explicitly released after `CGEventPost`.
                unsafe {
                    let ev = CGEventCreateKeyboardEvent(self.source, 0, is_down);
                    if ev.is_null() {
                        return Err(format!(
                            "CGEventCreateKeyboardEvent failed for unicode char '{ch}'"
                        ));
                    }
                    CGEventSetFlags(ev, 0);
                    CGEventKeyboardSetUnicodeString(ev, encoded.len(), encoded.as_ptr());
                    CGEventPost(K_CG_HID_EVENT_TAP, ev);
                    CFRelease(ev);
                }
            }
            Ok(())
        }
    }

    impl Drop for NativeInjector {
        fn drop(&mut self) {
            if !self.source.is_null() {
                // SAFETY: `self.source` came from `CGEventSourceCreate`.
                unsafe { CFRelease(self.source) };
                self.source = ptr::null_mut();
            }
        }
    }
}

pub struct KeyboardInjector {
    dry_run: bool,
    fn_mode: FnMode,
    text_mode: TextMode,
    key_delay_ms: u64,
    #[cfg(target_os = "macos")]
    native: Option<macos::NativeInjector>,
}

impl KeyboardInjector {
    pub fn new(
        dry_run: bool,
        fn_mode: FnMode,
        text_mode: TextMode,
        key_delay_ms: u64,
    ) -> Result<Self, String> {
        #[cfg(target_os = "macos")]
        let native = if dry_run {
            None
        } else {
            Some(macos::NativeInjector::new()?)
        };
        Ok(Self {
            dry_run,
            fn_mode,
            text_mode,
            key_delay_ms,
            #[cfg(target_os = "macos")]
            native,
        })
    }

    pub fn is_accessibility_trusted(prompt: bool) -> bool {
        #[cfg(target_os = "macos")]
        {
            macos::is_accessibility_trusted(prompt)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = prompt;
            false
        }
    }

    pub fn send(&self, action: &KeyAction) -> Result<Vec<EventStep>, String> {
        let steps = plan_action(action, self.fn_mode, self.text_mode, self.key_delay_ms)?;
        if self.dry_run {
            return Ok(steps);
        }
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            native.execute(&steps)?;
            return Ok(steps);
        }
        Err("keyboard injection is only supported on macOS".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fn_flags_mode_emits_flags_changed_pair() {
        let act = KeyAction::Key {
            modifiers: vec![],
            key: "fn".to_string(),
        };
        let steps = plan_action(&act, FnMode::Flags, TextMode::Unicode, 12).unwrap();
        assert_eq!(
            steps,
            vec![
                EventStep::FlagsChanged {
                    key_code: keycode::FUNCTION,
                    flags: flag::SECONDARY_FN,
                },
                EventStep::SleepMs(40),
                EventStep::FlagsChanged {
                    key_code: keycode::FUNCTION,
                    flags: 0,
                },
            ]
        );
    }

    #[test]
    fn fn_double_mode_emits_two_pulses() {
        let act = KeyAction::Key {
            modifiers: vec![],
            key: "fn".to_string(),
        };
        let steps = plan_action(&act, FnMode::Double, TextMode::Unicode, 12).unwrap();
        let presses = steps
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    EventStep::FlagsChanged {
                        key_code: keycode::FUNCTION,
                        flags: flag::SECONDARY_FN
                    }
                )
            })
            .count();
        assert_eq!(presses, 2);
    }

    #[test]
    fn esc_key_clears_modifiers() {
        let act = KeyAction::Key {
            modifiers: vec![],
            key: "esc".to_string(),
        };
        let steps = plan_action(&act, FnMode::Flags, TextMode::Unicode, 12).unwrap();
        assert_eq!(
            steps,
            vec![
                EventStep::KeyDown {
                    key_code: keycode::ESCAPE,
                    flags: 0,
                },
                EventStep::SleepMs(12),
                EventStep::KeyUp {
                    key_code: keycode::ESCAPE,
                    flags: 0,
                },
            ]
        );
    }

    #[test]
    fn shift_tab_wraps_tab_with_shift_flags_changed() {
        let act = KeyAction::Key {
            modifiers: vec![Modifier::Shift],
            key: "tab".to_string(),
        };
        let steps = plan_action(&act, FnMode::Flags, TextMode::Unicode, 12).unwrap();
        assert_eq!(
            steps[0],
            EventStep::FlagsChanged {
                key_code: keycode::SHIFT,
                flags: flag::SHIFT,
            }
        );
        assert!(steps.contains(&EventStep::KeyDown {
            key_code: keycode::TAB,
            flags: flag::SHIFT,
        }));
        assert!(steps.contains(&EventStep::KeyUp {
            key_code: keycode::TAB,
            flags: flag::SHIFT,
        }));
        assert_eq!(
            steps.last(),
            Some(&EventStep::FlagsChanged {
                key_code: keycode::SHIFT,
                flags: 0,
            })
        );
    }

    #[test]
    fn text_unicode_with_enter_appends_return_keycode() {
        let act = KeyAction::Text {
            value: "/new".to_string(),
            enter: true,
        };
        let steps = plan_action(&act, FnMode::Flags, TextMode::Unicode, 10).unwrap();
        let chars: String = steps
            .iter()
            .filter_map(|s| match s {
                EventStep::UnicodeChar { ch } => Some(*ch),
                _ => None,
            })
            .collect();
        assert_eq!(chars, "/new");
        assert!(steps.contains(&EventStep::KeyDown {
            key_code: keycode::RETURN,
            flags: 0,
        }));
        assert_eq!(
            steps.last(),
            Some(&EventStep::KeyUp {
                key_code: keycode::RETURN,
                flags: 0,
            })
        );
    }

    #[test]
    fn text_keycode_mode_maps_slash_command() {
        let act = KeyAction::Text {
            value: "/usage".to_string(),
            enter: true,
        };
        let steps = plan_action(&act, FnMode::Flags, TextMode::Keycode, 0).unwrap();
        assert_eq!(
            steps[0],
            EventStep::KeyDown {
                key_code: keycode::ANSI_SLASH,
                flags: 0,
            }
        );
        assert_eq!(
            steps.last(),
            Some(&EventStep::KeyUp {
                key_code: keycode::RETURN,
                flags: 0,
            })
        );
    }
}

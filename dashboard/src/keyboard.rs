pub use wisecoco_config::key_action::{KeyAction, flag, keycode, lookup_keycode};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Default)]
pub enum FnMode {
    #[default]
    Flags,
    Key,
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
    #[default]
    Unicode,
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
            let kc = lookup_keycode(key).ok_or_else(|| format!("unknown key name: '{key}'"))?;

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
                            format!(
                                "character '{ch}' cannot be mapped in keycode mode (use --text-mode=unicode)"
                            )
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
    unsafe extern "C" {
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
    unsafe extern "C" {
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
    unsafe extern "C" {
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
            if dict.is_null() {
                AXIsProcessTrusted()
            } else {
                let res = AXIsProcessTrustedWithOptions(dict);
                CFRelease(dict);
                res
            }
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
                    return Err(format!(
                        "CGEventCreateKeyboardEvent failed for 0x{key_code:02x}"
                    ));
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
    use wisecoco_config::key_action::Modifier;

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
        assert_eq!(
            steps.last(),
            Some(&EventStep::FlagsChanged {
                key_code: keycode::SHIFT,
                flags: 0,
            })
        );
    }

    #[test]
    fn ctrl_c_wraps_c_with_ctrl_flags() {
        let act = KeyAction::Key {
            modifiers: vec![Modifier::Ctrl],
            key: "c".to_string(),
        };
        let steps = plan_action(&act, FnMode::Flags, TextMode::Unicode, 12).unwrap();
        assert_eq!(
            steps[0],
            EventStep::FlagsChanged {
                key_code: keycode::CONTROL,
                flags: flag::CONTROL,
            }
        );
        assert!(steps.contains(&EventStep::KeyDown {
            key_code: keycode::ANSI_C,
            flags: flag::CONTROL,
        }));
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
        assert_eq!(
            steps.last(),
            Some(&EventStep::KeyUp {
                key_code: keycode::RETURN,
                flags: 0,
            })
        );
    }

    #[test]
    fn do_it_unicode_with_enter_preserves_punctuation() {
        let act = KeyAction::Text {
            value: "do it!".to_string(),
            enter: true,
        };
        let steps = plan_action(&act, FnMode::Flags, TextMode::Unicode, 8).unwrap();
        let chars: String = steps
            .iter()
            .filter_map(|s| match s {
                EventStep::UnicodeChar { ch } => Some(*ch),
                _ => None,
            })
            .collect();
        assert_eq!(chars, "do it!");
    }
}

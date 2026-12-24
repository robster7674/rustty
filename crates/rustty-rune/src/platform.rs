//! Narrow platform shims kept outside the portable Rune UI.
//!
//! macOS: secure keyboard input is the Carbon secure-event-input API. The
//! Rune host delivers URL/file/reopen/focus/clipboard hooks on every desktop
//! target; `rustty-rune` maps them to terminal actions (the AppleScript,
//! App Intents, Shortcuts and Services equivalents).

/// Enable or disable OS secure keyboard input (macOS Carbon API). Returns
/// whether the requested state was applied; on other platforms it is a no-op
/// that succeeds so state machines stay identical.
pub fn set_secure_input(enabled: bool) -> bool {
    imp::set_secure_input(enabled)
}

#[cfg(target_os = "macos")]
mod imp {
    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn EnableSecureEventInput() -> i32;
        fn DisableSecureEventInput() -> i32;
    }

    pub fn set_secure_input(enabled: bool) -> bool {
        // OSStatus noErr == 0.
        let err = unsafe {
            if enabled {
                EnableSecureEventInput()
            } else {
                DisableSecureEventInput()
            }
        };
        err == 0
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub fn set_secure_input(_enabled: bool) -> bool {
        true
    }
}

/// Percent-decode a URL query component (UTF-8, `+` as space).
pub fn url_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hi = (bytes[i + 1] as char).to_digit(16);
                let lo = (bytes[i + 2] as char).to_digit(16);
                if let (Some(hi), Some(lo)) = (hi, lo) {
                    out.push((hi * 16 + lo) as u8);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_decode_handles_escapes_and_plus() {
        assert_eq!(url_decode("hello%20world+%21"), "hello world !");
        assert_eq!(url_decode("a%2Fb"), "a/b");
        assert_eq!(url_decode("bad%ZZ"), "bad%ZZ");
        assert!(set_secure_input(false));
    }
}

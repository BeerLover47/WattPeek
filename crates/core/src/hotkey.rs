use std::fmt;

/// Key component of a global hotkey combination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyKey {
    /// ASCII uppercase letter `'A'..='Z'`.
    Letter(char),
    /// Digit `0..=9`.
    Digit(u8),
    /// Function key `F1..=F24` (`1..=24`).
    F(u8),
}

impl HotkeyKey {
    /// Returns the Windows virtual-key code (`VK_*`) for this key.
    pub fn windows_vk(&self) -> u32 {
        match *self {
            Self::Letter(c) => c.to_ascii_uppercase() as u32,
            Self::Digit(d) => 0x30 + u32::from(d),
            Self::F(n) => 0x70 + u32::from(n.saturating_sub(1)),
        }
    }
}

impl fmt::Display for HotkeyKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Letter(c) => write!(f, "{}", c.to_ascii_uppercase()),
            Self::Digit(d) => write!(f, "{d}"),
            Self::F(n) => write!(f, "F{n}"),
        }
    }
}

/// Platform-independent parsed global hotkey specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeySpec {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
    pub key: HotkeyKey,
}

impl HotkeySpec {
    /// Parses a `+`-separated hotkey string such as `"Ctrl+Shift+B"`.
    pub fn parse(input: &str) -> Result<Self, String> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err("hotkey cannot be empty".to_string());
        }

        let mut ctrl = false;
        let mut shift = false;
        let mut alt = false;
        let mut win = false;
        let mut key: Option<HotkeyKey> = None;

        for raw_token in trimmed.split('+') {
            let token = raw_token.trim();
            if token.is_empty() {
                return Err("hotkey contains an empty token".to_string());
            }

            let lower = token.to_ascii_lowercase();
            match lower.as_str() {
                "ctrl" | "control" => {
                    if ctrl {
                        return Err("duplicate modifier: Ctrl".to_string());
                    }
                    ctrl = true;
                }
                "shift" => {
                    if shift {
                        return Err("duplicate modifier: Shift".to_string());
                    }
                    shift = true;
                }
                "alt" => {
                    if alt {
                        return Err("duplicate modifier: Alt".to_string());
                    }
                    alt = true;
                }
                "win" | "super" | "meta" => {
                    if win {
                        return Err("duplicate modifier: Win".to_string());
                    }
                    win = true;
                }
                _ => {
                    let parsed_key = parse_key_token(token)?;
                    if key.is_some() {
                        return Err(format!("multiple keys specified: '{token}'"));
                    }
                    key = Some(parsed_key);
                }
            }
        }

        if !(ctrl || shift || alt || win) {
            return Err(
                "hotkey must include at least one modifier (Ctrl, Shift, Alt, Win)".to_string(),
            );
        }

        let Some(key) = key else {
            return Err("hotkey must include a key (A-Z, 0-9, or F1-F24)".to_string());
        };

        Ok(Self {
            ctrl,
            shift,
            alt,
            win,
            key,
        })
    }

    /// Returns the Windows virtual-key code (`VK_*`) for this hotkey's key.
    pub fn windows_vk(&self) -> u32 {
        self.key.windows_vk()
    }

    /// Formats this hotkey as a GNOME/GTK accelerator string (e.g. `"<Control><Shift>b"`).
    pub fn to_gnome_accelerator(&self) -> String {
        let mut out = String::new();
        if self.ctrl {
            out.push_str("<Control>");
        }
        if self.shift {
            out.push_str("<Shift>");
        }
        if self.alt {
            out.push_str("<Alt>");
        }
        if self.win {
            out.push_str("<Super>");
        }
        match self.key {
            HotkeyKey::Letter(c) => out.push(c.to_ascii_lowercase()),
            HotkeyKey::Digit(d) => out.push((b'0' + d) as char),
            HotkeyKey::F(n) => {
                out.push('F');
                out.push_str(&n.to_string());
            }
        }
        out
    }
}

fn parse_key_token(token: &str) -> Result<HotkeyKey, String> {
    let bytes = token.as_bytes();
    if bytes.len() == 1 {
        let ch = bytes[0] as char;
        if ch.is_ascii_alphabetic() {
            return Ok(HotkeyKey::Letter(ch.to_ascii_uppercase()));
        }
        if ch.is_ascii_digit() {
            return Ok(HotkeyKey::Digit(bytes[0] - b'0'));
        }
    }

    if bytes.len() >= 2 && (bytes[0] == b'f' || bytes[0] == b'F') {
        let num_str = &token[1..];
        if !num_str.starts_with('0') && num_str.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(n) = num_str.parse::<u8>() {
                if (1..=24).contains(&n) {
                    return Ok(HotkeyKey::F(n));
                }
            }
        }
    }

    Err(format!("unknown hotkey token: '{token}'"))
}

impl fmt::Display for HotkeySpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<&'static str> = Vec::with_capacity(4);
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.win {
            parts.push("Win");
        }
        for part in parts {
            write!(f, "{part}+")?;
        }
        write!(f, "{}", self.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_combinations_and_normalizes_display() {
        let spec = HotkeySpec::parse("ctrl+shift+b").expect("should parse");
        assert_eq!(
            spec,
            HotkeySpec {
                ctrl: true,
                shift: true,
                alt: false,
                win: false,
                key: HotkeyKey::Letter('B'),
            }
        );
        assert_eq!(spec.to_string(), "Ctrl+Shift+B");
        assert_eq!(spec.windows_vk(), b'B' as u32);

        let reordered =
            HotkeySpec::parse("  meta + alt + shift + control + f12 ").expect("should parse");
        assert_eq!(
            reordered,
            HotkeySpec {
                ctrl: true,
                shift: true,
                alt: true,
                win: true,
                key: HotkeyKey::F(12),
            }
        );
        assert_eq!(reordered.to_string(), "Ctrl+Shift+Alt+Win+F12");
        assert_eq!(reordered.windows_vk(), 0x70 + 11);

        let digit = HotkeySpec::parse("Super + 0").expect("should parse");
        assert_eq!(digit.key, HotkeyKey::Digit(0));
        assert_eq!(digit.to_string(), "Win+0");
        assert_eq!(digit.windows_vk(), 0x30);

        let f1 = HotkeySpec::parse("Alt+F1").expect("should parse");
        assert_eq!(f1.windows_vk(), 0x70);

        let f24 = HotkeySpec::parse("Shift+F24").expect("should parse");
        assert_eq!(f24.windows_vk(), 0x70 + 23);

        let nine = HotkeySpec::parse("Ctrl+9").expect("should parse");
        assert_eq!(nine.windows_vk(), 0x39);
    }

    #[test]
    fn parses_all_modifier_aliases_mixed_case_whitespace_and_canonical_order() {
        let cases = [
            (
                "Control + a",
                "Ctrl+A",
                true,
                false,
                false,
                false,
                HotkeyKey::Letter('A'),
                0x41,
            ),
            (
                "cTrL + z",
                "Ctrl+Z",
                true,
                false,
                false,
                false,
                HotkeyKey::Letter('Z'),
                0x5A,
            ),
            (
                "  sHiFt + 0  ",
                "Shift+0",
                false,
                true,
                false,
                false,
                HotkeyKey::Digit(0),
                0x30,
            ),
            (
                "aLt+9",
                "Alt+9",
                false,
                false,
                true,
                false,
                HotkeyKey::Digit(9),
                0x39,
            ),
            (
                "wIn + f1",
                "Win+F1",
                false,
                false,
                false,
                true,
                HotkeyKey::F(1),
                0x70,
            ),
            (
                "sUpEr + F12",
                "Win+F12",
                false,
                false,
                false,
                true,
                HotkeyKey::F(12),
                0x7B,
            ),
            (
                "mEtA + f24",
                "Win+F24",
                false,
                false,
                false,
                true,
                HotkeyKey::F(24),
                0x87,
            ),
            (
                "  win + alt + shift + ctrl + b  ",
                "Ctrl+Shift+Alt+Win+B",
                true,
                true,
                true,
                true,
                HotkeyKey::Letter('B'),
                0x42,
            ),
            (
                "f12 + super + alt + shift + control",
                "Ctrl+Shift+Alt+Win+F12",
                true,
                true,
                true,
                true,
                HotkeyKey::F(12),
                0x7B,
            ),
            (
                "b + alt + control",
                "Ctrl+Alt+B",
                true,
                false,
                true,
                false,
                HotkeyKey::Letter('B'),
                0x42,
            ),
        ];

        for (input, expected_display, ctrl, shift, alt, win, expected_key, expected_vk) in cases {
            let spec = HotkeySpec::parse(input)
                .unwrap_or_else(|e| panic!("expected '{input}' to parse, got error: {e}"));
            assert_eq!(spec.ctrl, ctrl, "ctrl mismatch for '{input}'");
            assert_eq!(spec.shift, shift, "shift mismatch for '{input}'");
            assert_eq!(spec.alt, alt, "alt mismatch for '{input}'");
            assert_eq!(spec.win, win, "win mismatch for '{input}'");
            assert_eq!(spec.key, expected_key, "key mismatch for '{input}'");
            assert_eq!(
                spec.to_string(),
                expected_display,
                "display mismatch for '{input}'"
            );
            assert_eq!(spec.windows_vk(), expected_vk, "vk mismatch for '{input}'");
            assert_eq!(
                spec.key.windows_vk(),
                expected_vk,
                "key vk mismatch for '{input}'"
            );

            // Canonical display form must round-trip cleanly.
            let reparsed =
                HotkeySpec::parse(&spec.to_string()).expect("canonical display should round-trip");
            assert_eq!(reparsed, spec);
        }
    }

    #[test]
    fn key_display_and_vk_boundaries() {
        assert_eq!(HotkeyKey::Letter('a').to_string(), "A");
        assert_eq!(HotkeyKey::Letter('a').windows_vk(), 0x41);
        assert_eq!(HotkeyKey::Letter('Z').to_string(), "Z");
        assert_eq!(HotkeyKey::Letter('Z').windows_vk(), 0x5A);
        assert_eq!(HotkeyKey::Digit(0).to_string(), "0");
        assert_eq!(HotkeyKey::Digit(0).windows_vk(), 0x30);
        assert_eq!(HotkeyKey::Digit(9).to_string(), "9");
        assert_eq!(HotkeyKey::Digit(9).windows_vk(), 0x39);
        assert_eq!(HotkeyKey::F(1).to_string(), "F1");
        assert_eq!(HotkeyKey::F(1).windows_vk(), 0x70);
        assert_eq!(HotkeyKey::F(12).to_string(), "F12");
        assert_eq!(HotkeyKey::F(12).windows_vk(), 0x7B);
        assert_eq!(HotkeyKey::F(24).to_string(), "F24");
        assert_eq!(HotkeyKey::F(24).windows_vk(), 0x87);
    }

    #[test]
    fn rejects_invalid_hotkeys() {
        for invalid in [
            "",
            "   ",
            "+",
            "B",
            "F5",
            "9",
            "Ctrl",
            "Ctrl+Shift",
            "Ctrl+Shift+Alt+Win",
            "Ctrl+",
            "Ctrl+B+",
            "+Ctrl+B",
            "Ctrl++B",
            "Ctrl+Ctrl+B",
            "Ctrl+Control+B",
            "Control+ctrl+B",
            "Win+Super+B",
            "Win+Meta+B",
            "Super+Meta+B",
            "Alt+Alt+B",
            "Shift+Shift+B",
            "Ctrl+A+B",
            "Ctrl+1+2",
            "Ctrl+F1+F2",
            "Ctrl+F0",
            "Ctrl+F01",
            "Ctrl+F25",
            "Ctrl+F99",
            "Ctrl+F999",
            "Ctrl+Space",
            "Ctrl+!",
            "Ctrl+10",
        ] {
            assert!(
                HotkeySpec::parse(invalid).is_err(),
                "expected '{invalid}' to be rejected"
            );
        }
    }

    #[test]
    fn formats_gnome_accelerators() {
        assert_eq!(
            HotkeySpec::parse("Ctrl+Shift+B")
                .unwrap()
                .to_gnome_accelerator(),
            "<Control><Shift>b"
        );
        assert_eq!(
            HotkeySpec::parse("Alt+Super+F12")
                .unwrap()
                .to_gnome_accelerator(),
            "<Alt><Super>F12"
        );
        assert_eq!(
            HotkeySpec::parse("Ctrl+Alt+5")
                .unwrap()
                .to_gnome_accelerator(),
            "<Control><Alt>5"
        );
    }
}

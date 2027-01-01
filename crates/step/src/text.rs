// SPDX-License-Identifier: MIT OR Apache-2.0
//! Strings of an exchange file: the escapes of ISO 10303-21 and raw bytes beyond ASCII.
//!
//! | written | meaning |
//! |---|---|
//! | `''` | an apostrophe |
//! | `\\` | a backslash |
//! | `\S\c` | the character `c + 128` of the current ISO 8859 part |
//! | `\PA\` … `\PI\` | choose ISO 8859 part 1 to 9 |
//! | `\X\hh` | the character with this code in ISO 8859-1 |
//! | `\X2\hhhh…\X0\` | UTF-16 |
//! | `\X4\hhhhhhhh…\X0\` | UTF-32 |
//! | `\N\`, `\F\` | a line break, a page break |
//!
//! Bytes beyond ASCII are read as UTF-8 (edition 3) when the whole string is UTF-8, and as ISO 8859-1 otherwise. An escape
//! that is none of these stays as it is written: a name is never a reason to refuse a file. Of the parts of ISO 8859 only
//! 1 (Western) and 5 (Cyrillic) are translated; the high characters of the others become U+FFFD.

fn hex(bytes: &[u8]) -> Option<u32> {
    let mut v: u32 = 0;
    for &b in bytes {
        v = v.checked_mul(16)?.checked_add((b as char).to_digit(16)?)?;
    }
    Some(v)
}

/// The character `code` (128 to 255) of a part of ISO 8859.
fn latin(part: u8, code: u8) -> char {
    match (part, code) {
        (_, 0x80..=0xA0) | (1, _) | (5, 0xAD) => code as char,
        (5, 0xF0) => '\u{2116}',
        (5, 0xFD) => '\u{A7}',
        (5, _) => char::from_u32(0x0400 + u32::from(code) - 0xA0).unwrap_or(char::REPLACEMENT_CHARACTER),
        _ => char::REPLACEMENT_CHARACTER,
    }
}

/// The hexadecimal digits before `\X0\`, and how many bytes they and the end mark take.
fn coded(rest: &[u8]) -> (&[u8], usize) {
    match rest.windows(4).position(|w| w == b"\\X0\\") {
        Some(end) => (&rest[..end], end + 4),
        None => {
            let n = rest.iter().take_while(|b| b.is_ascii_hexdigit()).count();
            (&rest[..n], n)
        }
    }
}

/// The text between the apostrophes of a string, as written in the file.
pub fn decode(raw: &[u8]) -> String {
    let utf8 = std::str::from_utf8(raw).is_ok();
    let (mut out, mut part) = (String::with_capacity(raw.len()), 1u8);
    // Runs of plain bytes are kept together so that UTF-8 survives.
    let mut bytes: Vec<u8> = Vec::new();
    let flush = |bytes: &mut Vec<u8>, out: &mut String| {
        if utf8 {
            out.push_str(&String::from_utf8_lossy(bytes));
        } else {
            out.extend(bytes.iter().map(|&b| b as char));
        }
        bytes.clear();
    };
    let mut i = 0;
    while let Some(&b) = raw.get(i) {
        let rest = raw.get(i..).unwrap_or_default();
        if rest.starts_with(b"''") {
            bytes.push(b'\'');
            i += 2;
            continue;
        }
        // Line ends inside a string are the writer's wrapping, not text.
        if b == b'\r' || b == b'\n' {
            i += 1;
            continue;
        }
        if b != b'\\' {
            bytes.push(b);
            i += 1;
            continue;
        }
        let (text, used): (Option<String>, usize) = match rest {
            [_, b'\\', ..] => (Some("\\".into()), 2),
            [_, b'S', b'\\', c, ..] if c.is_ascii() => (Some(latin(part, c | 0x80).to_string()), 4),
            [_, b'P', p @ b'A'..=b'I', b'\\', ..] => {
                part = p - b'A' + 1;
                (Some(String::new()), 4)
            }
            [_, b'N', b'\\', ..] => (Some("\n".into()), 3),
            [_, b'F', b'\\', ..] => (Some("\u{c}".into()), 3),
            [_, b'X', b'\\', a, c, ..] => (hex(&[*a, *c]).and_then(char::from_u32).map(String::from), 5),
            [_, b'X', b'2', b'\\', tail @ ..] => {
                let (digits, n) = coded(tail);
                let units: Option<Vec<u16>> = digits.chunks(4).map(|c| hex(c).filter(|_| c.len() == 4).and_then(|v| u16::try_from(v).ok())).collect();
                (units.map(|u| String::from_utf16_lossy(&u)), 4 + n)
            }
            [_, b'X', b'4', b'\\', tail @ ..] => {
                let (digits, n) = coded(tail);
                let chars: Option<String> = digits.chunks(8).map(|c| hex(c).filter(|_| c.len() == 8).and_then(char::from_u32)).collect();
                (chars, 4 + n)
            }
            _ => (None, 1),
        };
        match text {
            Some(t) => {
                flush(&mut bytes, &mut out);
                out.push_str(&t);
                i += used;
            }
            None => {
                bytes.push(b);
                i += 1;
            }
        }
    }
    flush(&mut bytes, &mut out);
    out
}

/// The characters of a string as they are written between the apostrophes: printable ASCII as it is (`'` and `\\` doubled),
/// everything else as `\X2\…\X0\` (the basic multilingual plane) or `\X4\…\X0\`. [`decode`] gives the string back.
pub fn encode(text: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(text.len());
    // The width of the code run that is open: 2, 4, or none.
    let mut run = 0;
    for c in text.chars() {
        let code = u32::from(c);
        let width = match code {
            0x20..=0x7E => 0,
            0..=0xFFFF => 2,
            _ => 4,
        };
        if width != run {
            if run != 0 {
                out.push_str("\\X0\\");
            }
            if width != 0 {
                let _ = write!(out, "\\X{width}\\");
            }
            run = width;
        }
        // Writing to a string cannot fail.
        match width {
            0 if c == '\'' => out.push_str("''"),
            0 if c == '\\' => out.push_str("\\\\"),
            0 => out.push(c),
            2 => _ = write!(out, "{code:04X}"),
            _ => _ = write!(out, "{code:08X}"),
        }
    }
    if run != 0 {
        out.push_str("\\X0\\");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_of_the_standard() {
        let read = |s: &str| decode(s.as_bytes());
        assert_eq!(read("plain"), "plain");
        assert_eq!(read("it''s"), "it's");
        assert_eq!(read(r"a\\b"), r"a\b");
        assert_eq!(read(r"\X\E9t\X\E9"), "été");
        assert_eq!(read(r"\S\i"), "é");
        assert_eq!(read(r"\PE\\S\P"), "а");
        assert_eq!(read(r"\X2\65E5672C\X0\!"), "日本!");
        assert_eq!(read(r"\X2\D83DDE00\X0\"), "😀");
        assert_eq!(read(r"\X4\0001F600\X0\"), "😀");
        assert_eq!(read(r"a\N\b"), "a\nb");
        assert_eq!(read("wrap\r\nped"), "wrapped");
    }

    #[test]
    fn bytes_beyond_ascii() {
        assert_eq!(decode("tapón".as_bytes()), "tapón");
        assert_eq!(decode(b"tap\xF3n"), "tapón");
        // An escape beside UTF-8 bytes.
        assert_eq!(decode(r"ñ\X\F1".as_bytes()), "ññ");
    }

    #[test]
    fn what_is_encoded_comes_back() {
        for s in ["plain", "it's", r"a\b", r"\X2\", "two\r\nlines\ttab", "tapón 日本 😀", "\u{0}\u{7f}\u{80}", "''\\"] {
            let written = encode(s);
            assert!(written.bytes().all(|b| (0x20..0x7f).contains(&b)), "{written}");
            assert_eq!(decode(written.as_bytes()), s, "{written}");
        }
        assert_eq!(encode("é😀'"), r"\X2\00E9\X0\\X4\0001F600\X0\''");
    }

    #[test]
    fn broken_escapes_stay_as_written() {
        for s in [r"\", r"\X", r"\X\", r"\X\G1", r"\X2\", r"\X2\12", r"\X2\ZZZZ\X0\", r"\X4\FFFFFFFF\X0\", r"\Q\", r"\S\", r"C:\temp"] {
            let _ = decode(s.as_bytes());
        }
        assert_eq!(decode(br"C:\temp"), r"C:\temp");
        assert_eq!(decode(br"\X4\FFFFFFFF\X0\"), r"\X4\FFFFFFFF\X0\");
    }
}

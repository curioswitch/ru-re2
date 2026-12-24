// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! RE2's `ParseEscape` (`re2/parse.cc`): the escapes that stand for one
//! code point, outside a class and in one.

use crate::Error;
use crate::set::MAX;

/// Parses the escape at `at`, a backslash, as RE2's `ParseEscape` does:
/// the code point and the offset after the escape.
pub(crate) fn parse(pattern: &str, at: usize) -> Result<(u32, usize), Error> {
    let bytes = pattern.as_bytes();
    let bad = || Error::new("invalid escape sequence", at);
    let Some(c) = pattern[at + 1..].chars().next() else {
        return Err(Error::new("trailing \\", at));
    };
    let mut end = at + 1 + c.len_utf8();
    let code = match c {
        '1'..='7' if !bytes.get(end).is_some_and(|b| (b'0'..=b'7').contains(b)) => {
            return Err(bad());
        }
        '0'..='7' => {
            let mut code = u32::from(c) - u32::from('0');
            for _ in 0..2 {
                match bytes.get(end) {
                    Some(&digit @ b'0'..=b'7') => {
                        code = code * 8 + u32::from(digit - b'0');
                        end += 1;
                    }
                    _ => break,
                }
            }
            code
        }
        'x' => return hex(pattern, at, end),
        'n' => 0x0A,
        'r' => 0x0D,
        't' => 0x09,
        'a' => 0x07,
        'f' => 0x0C,
        'v' => 0x0B,
        _ if c.is_ascii() && !c.is_ascii_alphanumeric() => u32::from(c),
        _ => return Err(bad()),
    };
    Ok((code, end))
}

/// `\xHH` or `\x{H...}`, from `start`, just after the `x`.
fn hex(pattern: &str, at: usize, start: usize) -> Result<(u32, usize), Error> {
    let bad = || Error::new("invalid escape sequence", at);
    let mut chars = pattern[start..].char_indices();
    let Some((_, first)) = chars.next() else {
        return Err(bad());
    };
    if first != '{' {
        let second = chars.next().map(|(_, c)| c);
        return match (first.to_digit(16), second.and_then(|c| c.to_digit(16))) {
            (Some(high), Some(low)) => Ok((high * 16 + low, start + 2)),
            _ => Err(bad()),
        };
    }
    let mut code = 0u32;
    for (digits, (offset, c)) in chars.enumerate() {
        if c == '}' && digits > 0 {
            return Ok((code, start + offset + 1));
        }
        let digit = c.to_digit(16).ok_or_else(bad)?;
        code = code * 16 + digit;
        if code > MAX {
            return Err(bad());
        }
    }
    Err(bad())
}

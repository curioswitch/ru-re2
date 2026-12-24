// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2006 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

//! Translation of character classes, and of escapes that name a single code
//! point, such as `\n` and `\x41`.

use alloc::format;
use alloc::string::String;
use core::fmt::Write as _;

use regex_syntax::hir::{Class, HirKind};

use super::super::unicode_groups::UNICODE_GROUPS;
use super::{Error, ErrorCode, Translator, error};

const POSIX_CLASSES: [&str; 14] = [
    "alnum", "alpha", "ascii", "blank", "cntrl", "digit", "graph", "lower", "print", "punct",
    "space", "upper", "word", "xdigit",
];

/// A class that matches nothing. It stands in for surrogate code points,
/// which RE2 accepts in a pattern but which never occur in a string, and for
/// a newline under `never_nl`. It is also valid as an item inside a class.
///
/// It is not written as `\P{Any}`. Under case folding, `regex` folds
/// `\p{Any}` code point by code point before negating it, which takes
/// milliseconds per occurrence. Folding `0` and `1` does nothing, and their
/// intersection is the same empty class.
pub(super) const NOTHING: &str = "[0&&1]";

/// A class that matches every character. It stands in for `\p{Any}` and for
/// `\P{Cs}`, because a string has no surrogates. It is not written as
/// `\p{Any}`, for the reason given for [`NOTHING`]: `regex` folds the empty
/// class cheaply, and marks its negation as already folded.
pub(super) const ANY: &str = "[^0&&1]";

/// The characters that a Unicode group such as `\pL` matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UnicodeGroup<'p> {
    /// Every character: `\p{Any}` and `\P{Cs}`, because a string has no
    /// surrogates.
    Everything,
    /// No character: `\P{Any}` and `\p{Cs}`.
    Nothing,
    /// The characters of one of RE2's groups, or all other characters if
    /// `negated`.
    Named { name: &'p str, negated: bool },
}

impl<'p> Translator<'p> {
    /// Parses an escape that names a single code point, such as `\n`, `\x41`
    /// or `\.`, and returns the code point.
    pub(super) fn escape(&mut self) -> Result<u32, Error> {
        let begin = self.pos;
        self.pos += 1;
        let Some(c) = self.next_char() else {
            return Err(error(ErrorCode::ErrorTrailingBackslash, ""));
        };
        let code = match c {
            // `\1` to `\7` without a second octal digit would be a
            // backreference. RE2 does not support those.
            '1'..='7' if !matches!(self.peek(0), Some(b'0'..=b'7')) => {
                return Err(self.bad_escape(begin));
            }
            '0'..='7' => {
                let mut code = u32::from(c) - u32::from('0');
                for _ in 0..2 {
                    let Some(digit @ b'0'..=b'7') = self.peek(0) else {
                        break;
                    };
                    code = code * 8 + u32::from(digit - b'0');
                    self.pos += 1;
                }
                if code > self.rune_max() {
                    return Err(self.bad_escape(begin));
                }
                code
            }
            'x' => {
                let Some(first) = self.next_char() else {
                    return Err(self.bad_escape(begin));
                };
                if first == '{' {
                    let mut c = self
                        .next_char()
                        .ok_or_else(|| error(ErrorCode::ErrorBadUTF8, ""))?;
                    let mut digits = 0;
                    let mut code = 0;
                    while let Some(digit) = c.to_digit(16) {
                        digits += 1;
                        code = code * 16 + digit;
                        if code > self.rune_max() {
                            return Err(self.bad_escape(begin));
                        }
                        c = self.next_char().ok_or_else(|| self.bad_escape(begin))?;
                    }
                    if c != '}' || digits == 0 {
                        return Err(self.bad_escape(begin));
                    }
                    code
                } else {
                    let second = self.next_char().ok_or_else(|| self.bad_escape(begin))?;
                    match (first.to_digit(16), second.to_digit(16)) {
                        (Some(high), Some(low)) => high * 16 + low,
                        _ => return Err(self.bad_escape(begin)),
                    }
                }
            }
            'n' => 0x0a,
            'r' => 0x0d,
            't' => 0x09,
            'a' => 0x07,
            'f' => 0x0c,
            'v' => 0x0b,
            _ if c.is_ascii() && !c.is_ascii_alphanumeric() => u32::from(c),
            _ => return Err(self.bad_escape(begin)),
        };
        Ok(code)
    }

    /// The largest code point an escape may name. It is U+00FF in Latin-1.
    fn rune_max(&self) -> u32 {
        if self.options.latin1 {
            0xFF
        } else {
            u32::from(char::MAX)
        }
    }

    fn bad_escape(&self, begin: usize) -> Error {
        error(ErrorCode::ErrorBadEscape, self.since(begin))
    }

    /// Parses `\pN`, `\p{Name}` or a negated form of either.
    pub(super) fn unicode_group(&mut self) -> Result<UnicodeGroup<'p>, Error> {
        let pattern = self.pattern;
        let begin = self.pos;
        let mut negated = self.peek(1) == Some(b'P');
        self.pos += 2;
        let name_start = self.pos;
        let mut name = match self.next_char() {
            Some('{') => {
                let Some(len) = self.rest().find('}') else {
                    return Err(error(ErrorCode::ErrorBadCharRange, &pattern[begin..]));
                };
                self.pos += len + 1;
                &pattern[name_start + 1..self.pos - 1]
            }
            _ => &pattern[name_start..self.pos],
        };
        if let Some(stripped) = name.strip_prefix('^') {
            negated = !negated;
            name = stripped;
        }
        Ok(match name {
            // The `regex` crate does not support `Cs` (the surrogates).
            "Cs" if negated => UnicodeGroup::Everything,
            "Any" if !negated => UnicodeGroup::Everything,
            "Cs" | "Any" => UnicodeGroup::Nothing,
            _ if UNICODE_GROUPS.binary_search(&name).is_ok() => {
                UnicodeGroup::Named { name, negated }
            }
            _ => return Err(error(ErrorCode::ErrorBadCharRange, self.since(begin))),
        })
    }

    /// Writes a Unicode group, either as an item of a class or on its own.
    pub(super) fn push_unicode_group(&mut self, group: UnicodeGroup<'_>) {
        match group {
            UnicodeGroup::Everything => self.out.push_str(ANY),
            UnicodeGroup::Nothing => self.out.push_str(NOTHING),
            UnicodeGroup::Named { name, negated } if self.options.latin1 => {
                self.out.push_str(if negated { "[^" } else { "[" });
                push_latin1_group(&mut self.out, name);
                self.out.push(']');
            }
            UnicodeGroup::Named { name, negated } => {
                self.out.push_str(if negated { r"\P{" } else { r"\p{" });
                self.out.push_str(name);
                self.out.push('}');
            }
        }
    }

    /// Search each suffix at most once, even across bracket expressions.
    fn posix_name_len(&mut self) -> Option<usize> {
        if self.no_posix_end {
            return None;
        }
        let name = self.rest().strip_prefix("[:")?;
        let len = name.find(":]");
        self.no_posix_end = len.is_none();
        len
    }

    /// Parses a bracketed class such as `[a-z]`. RE2 has no nested classes,
    /// so a `[` inside a class is a literal unless it starts a POSIX class
    /// like `[:alpha:]`.
    ///
    /// Under `never_nl`, RE2 removes the newline from every class, negated
    /// or not. Under `posix_syntax`, a `-` that is not part of a range must
    /// be the first or last item.
    ///
    /// The literals and ranges are written last, and in brackets of their own
    /// if another item is a negated one, such as `\D` or `\P{Greek}`.
    /// Otherwise `regex` would fold them together with that item, code point
    /// by code point, which takes milliseconds. It folds a nested class on
    /// its own, and does not fold a union of folded classes again.
    ///
    /// A negated class `[^X]` may have one range that ends at U+D7FF and
    /// another that starts at U+E000. `regex-syntax` 0.8 negates such a set
    /// into one that still contains both. Its `IntervalSet::negate` builds
    /// the gap between the two as the range from U+E000 to U+D7FF, and
    /// `create` swaps the bounds. To avoid that, the class gets the extra
    /// item `\x{D7FF}-\x{E000}`. The item contains only those two characters,
    /// which `X` already contains, and it joins the two ranges into one,
    /// which negates correctly.
    pub(super) fn class(&mut self) -> Result<(), Error> {
        let pattern = self.pattern;
        let whole = self.pos;
        let start = self.flush_flags();
        self.pos += 1;
        self.out.push('[');
        let negated = self.eat(b'^');
        if negated {
            self.out.push('^');
        }
        // A `]` right after `[` or `[^` is a literal.
        let mut first = true;
        // The literals and ranges.
        let mut raw = String::new();
        let mut negated_item = false;
        // Whether an item contains U+D7FF but not U+E000, and the reverse. An
        // item with both has them in one range.
        let mut ends_before = false;
        let mut starts_after = false;
        loop {
            let rest = self.rest();
            let bytes = rest.as_bytes();
            match bytes.first() {
                None => return Err(error(ErrorCode::ErrorMissingBracket, &pattern[whole..])),
                Some(b']') if !first => break,
                Some(b'-')
                    if !first && self.options.posix_syntax && bytes.get(1) != Some(&b']') =>
                {
                    return Err(self.stray_hyphen());
                }
                _ => first = false,
            }
            if let Some(len) = self.posix_name_len() {
                let class = &rest[..len + 4];
                let name = &class[2..len + 2];
                let positive = name.strip_prefix('^');
                if !POSIX_CLASSES.contains(&positive.unwrap_or(name)) {
                    return Err(error(ErrorCode::ErrorBadCharRange, class));
                }
                negated_item |= positive.is_some();
                self.out.push_str(class);
                self.pos += class.len();
                continue;
            }
            if let [b'\\', b'p' | b'P', _, ..] = bytes
                && !self.options.posix_syntax
            {
                let group = self.unicode_group()?;
                match group {
                    // It is written as a negated class, [`ANY`].
                    UnicodeGroup::Everything => negated_item = true,
                    UnicodeGroup::Nothing => {}
                    UnicodeGroup::Named { name, negated } => {
                        negated_item |= negated;
                        // `Co` starts at U+E000. Every other group has both
                        // characters or neither.
                        if name == "Co" {
                            ends_before |= negated;
                            starts_after |= !negated;
                        }
                    }
                }
                self.push_unicode_group(group);
                continue;
            }
            if let [b'\\', escaped, ..] = bytes
                && self.options.allows_perl_escape(*escaped)
                && let Some(class) = perl_class(*escaped, self.options.never_nl)
            {
                negated_item |= escaped.is_ascii_uppercase();
                self.out.push_str(class);
                self.pos += 2;
                continue;
            }
            let (low, high) = self.class_range()?;
            let before = (low..=high).contains(&BEFORE_SURROGATES);
            let after = (low..=high).contains(&AFTER_SURROGATES);
            ends_before |= before && !after;
            starts_after |= after && !before;
            push_range(&mut raw, low, high);
        }
        self.pos += 1;
        if negated && self.options.never_nl {
            raw.push_str(r"\n");
        }
        // In Latin-1 the class is over bytes, and it negates correctly.
        if negated && ends_before && starts_after && !self.options.latin1 {
            push_range(&mut raw, BEFORE_SURROGATES, AFTER_SURROGATES);
        }
        if negated_item && !raw.is_empty() {
            // `[\W:digit:]` must not get the POSIX class `[:digit:]`.
            if raw.starts_with(':') {
                raw.insert(0, '\\');
            }
            raw = format!("[{raw}]");
        }
        self.out.push_str(&raw);
        if !negated && self.options.never_nl {
            // `&&` cannot clash with the items before it, because their `&`,
            // `-` and `~` are escaped.
            self.out.push_str(r"&&[^\n]");
        }
        self.out.push(']');
        self.set_atom(start, 1);
        Ok(())
    }

    /// The error for a `-` that POSIX syntax does not allow in a class. It
    /// blames the `-` and the next character. RE2 decodes that character
    /// first, so at the end of the pattern it reports invalid UTF-8.
    fn stray_hyphen(&mut self) -> Error {
        let begin = self.pos;
        self.pos += 1;
        match self.next_char() {
            Some(_) => error(ErrorCode::ErrorBadCharRange, self.since(begin)),
            None => error(ErrorCode::ErrorBadUTF8, ""),
        }
    }

    /// A literal or a range. A final hyphen belongs to the next item.
    fn class_range(&mut self) -> Result<(u32, u32), Error> {
        let begin = self.pos;
        let low = self.class_char()?;
        if self.peek(0) != Some(b'-') || self.peek(1).is_none_or(|b| b == b']') {
            return Ok((low, low));
        }
        self.pos += 1;
        let high = self.class_char()?;
        if high < low {
            return Err(error(ErrorCode::ErrorBadCharRange, self.since(begin)));
        }
        Ok((low, high))
    }

    fn class_char(&mut self) -> Result<u32, Error> {
        if self.peek(0) == Some(b'\\') {
            self.escape()
        } else {
            let c = self.next_char().expect("a character at a non-empty rest");
            Ok(u32::from(c))
        }
    }
}

/// Returns a class equivalent to RE2's `\d`, `\w`, `\s`, `\D`, `\W` or
/// `\S`. RE2's classes are ASCII-only, and its `\s` excludes vertical tab.
/// The `regex` crate's do not. Under `never_nl`, none of them matches a
/// newline.
pub(super) fn perl_class(escaped: u8, never_nl: bool) -> Option<&'static str> {
    Some(match (escaped, never_nl) {
        (b'd', _) => "[0-9]",
        (b'D', false) => "[^0-9]",
        (b'D', true) => r"[^0-9\n]",
        (b'w', _) => "[0-9A-Za-z_]",
        (b'W', false) => "[^0-9A-Za-z_]",
        (b'W', true) => r"[^0-9A-Za-z_\n]",
        (b's', false) => r"[\t\n\f\r ]",
        (b's', true) => r"[\t\f\r ]",
        (b'S', _) => r"[^\t\n\f\r ]",
        _ => return None,
    })
}

/// Writes the character `code`. From U+0080 to U+00FF it is written as
/// `\xHH`, which `(?-u)` in Latin-1 reads as a byte.
pub(super) fn push_literal(out: &mut String, code: u32) {
    match char::from_u32(code) {
        Some(_) if (0x80..=0xFF).contains(&code) => {
            write!(out, r"\x{code:X}").expect("writing to a String");
        }
        Some(c) => regex_syntax::escape_into(c.encode_utf8(&mut [0; 4]), out),
        None => out.push_str(NOTHING),
    }
}

/// Writes the items of a class for the code points of the Unicode group
/// `name` up to U+00FF. RE2 cuts a group there in Latin-1 (`RemoveAbove`,
/// `re2/parse.cc`). RE2's tables and `regex`'s agree in that range.
fn push_latin1_group(out: &mut String, name: &str) {
    let hir = regex_syntax::parse(&format!(r"\p{{{name}}}")).expect("one of RE2's groups");
    let start = out.len();
    // A group of one code point above U+00FF, such as `Zl`, is a literal
    // in the HIR and not a class.
    if let HirKind::Class(Class::Unicode(class)) = hir.kind() {
        for range in class.ranges() {
            let (low, high) = (u32::from(range.start()), u32::from(range.end()));
            if low <= 0xFF {
                push_range(out, low, high.min(0xFF));
            }
        }
    }
    if out.len() == start {
        out.push_str(NOTHING);
    }
}

/// The last code point before the surrogates, and the first one after them.
const BEFORE_SURROGATES: u32 = 0xd7ff;
const AFTER_SURROGATES: u32 = 0xe000;

/// Writes the class range `low-high` without its surrogates. A range that
/// spans the surrogates stays one range, which `regex` reads as the
/// characters in it. Two ranges, one ending at U+D7FF and one starting at
/// U+E000, would be negated wrongly (see [`Translator::class`]).
fn push_range(out: &mut String, low: u32, high: u32) {
    let surrogate = |code| BEFORE_SURROGATES < code && code < AFTER_SURROGATES;
    let low = if surrogate(low) {
        AFTER_SURROGATES
    } else {
        low
    };
    let high = if surrogate(high) {
        BEFORE_SURROGATES
    } else {
        high
    };
    if low > high {
        out.push_str(NOTHING);
        return;
    }
    push_literal(out, low);
    if high > low {
        out.push('-');
        push_literal(out, high);
    }
}

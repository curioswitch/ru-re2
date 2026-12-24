// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! The scanner of RE2 syntax outside bracket expressions, after RE2's
//! `Regexp::Parse` and `ParsePerlFlags` (`re2/parse.cc`), and the writing
//! of sets.

use std::fmt::Write as _;

use crate::set::{self, Ranges};
use crate::{Error, Rules, escape};

/// Rewrites a pattern for the `literal` option: each code point whose
/// folding changed becomes its folding closure under `fold`, and the rest
/// is escaped.
pub(crate) fn literal(pattern: &str, fold: bool) -> (String, Rules) {
    let mut out = String::with_capacity(pattern.len() * 2);
    let mut rules = Rules::default();
    for c in pattern.chars() {
        let code = u32::from(c);
        if fold && is_fold_changed(code) {
            push_bracket(&mut out, &set::orbit(code));
            rules.unicode_version = true;
        } else if c.is_ascii_alphanumeric() || !c.is_ascii() {
            out.push(c);
        } else if c.is_ascii_graphic() {
            out.push('\\');
            out.push(c);
        } else {
            push_char(&mut out, code);
        }
    }
    (out, rules)
}

/// Rewrites a pattern in RE2 syntax, with case folding on at the start
/// when `fold`.
pub(crate) fn pattern(pattern: &str, fold: bool) -> Result<(String, Rules), Error> {
    let mut scanner = Scanner {
        pattern,
        at: 0,
        out: String::with_capacity(pattern.len()),
        fold,
        saved_folds: Vec::new(),
        rules: Rules::default(),
    };
    scanner.run()?;
    Ok((scanner.out, scanner.rules))
}

/// Whether `c`'s Unicode 16.0.0 folding orbit differs from its 15.1.0 one.
pub(crate) fn is_fold_changed(c: u32) -> bool {
    set::intersects(set::fold_changed(), c, c)
}

pub(crate) struct Scanner<'p> {
    pub(crate) pattern: &'p str,
    /// The byte offset of the next token.
    pub(crate) at: usize,
    pub(crate) out: String,
    /// Whether case folding is on (RE2's `FoldCase` flag).
    pub(crate) fold: bool,
    /// The folding in effect at each open parenthesis, which its `)`
    /// restores, as RE2's `DoRightParen` does.
    saved_folds: Vec<bool>,
    pub(crate) rules: Rules,
}

impl Scanner<'_> {
    fn run(&mut self) -> Result<(), Error> {
        while let Some(c) = self.peek() {
            match c {
                '(' => self.left_paren()?,
                ')' => {
                    self.fold = self
                        .saved_folds
                        .pop()
                        .ok_or_else(|| Error::new("unexpected )", self.at))?;
                    self.copy(1);
                }
                '[' => self.class()?,
                '\\' => self.escape()?,
                _ => {
                    // A literal, or a metacharacter, whose folding never
                    // changes.
                    let start = self.at;
                    self.at += c.len_utf8();
                    self.literal(u32::from(c), start);
                }
            }
        }
        if self.saved_folds.is_empty() {
            Ok(())
        } else {
            Err(Error::new("missing )", self.pattern.len()))
        }
    }

    pub(crate) fn peek(&self) -> Option<char> {
        self.pattern[self.at..].chars().next()
    }

    pub(crate) fn rest(&self) -> &[u8] {
        &self.pattern.as_bytes()[self.at..]
    }

    /// Copies the next `len` bytes.
    pub(crate) fn copy(&mut self, len: usize) {
        self.out.push_str(&self.pattern[self.at..self.at + len]);
        self.at += len;
    }

    /// Writes the literal `c`, written `pattern[start..self.at]`.
    fn literal(&mut self, c: u32, start: usize) {
        if self.fold && is_fold_changed(c) {
            push_bracket(&mut self.out, &set::orbit(c));
            self.rules.unicode_version = true;
        } else {
            self.out.push_str(&self.pattern[start..self.at]);
        }
    }

    /// `(`, `(?flags)`, `(?flags:`, `(?P<name>` or `(?<name>`.
    fn left_paren(&mut self) -> Result<(), Error> {
        let rest = self.rest();
        if rest.get(1) != Some(&b'?') {
            self.saved_folds.push(self.fold);
            self.copy(1);
            return Ok(());
        }
        let bad = Error::new("invalid or unsupported Perl syntax", self.at);
        let lookaround = (rest.len() > 3 && matches!(rest[2], b'=' | b'!'))
            || (rest.len() > 4 && rest[2] == b'<' && matches!(rest[3], b'=' | b'!'));
        if lookaround {
            return Err(bad);
        }
        if (rest.len() > 4 && rest[2] == b'P' && rest[3] == b'<')
            || (rest.len() > 3 && rest[2] == b'<')
        {
            // RE2 checks the name; a bad one fails in RE2 on the rewrite.
            // ru-re2 accepts only `[A-Za-z0-9_]` in a name, as Go does, so
            // no name depends on the Unicode tables.
            let end = rest
                .iter()
                .position(|&b| b == b'>')
                .ok_or_else(|| Error::new("invalid named capture group", self.at))?;
            self.saved_folds.push(self.fold);
            self.copy(end + 1);
            return Ok(());
        }
        self.flags(bad)
    }

    /// The flags of `(?flags)` or `(?flags:`, as RE2's `ParsePerlFlags`.
    fn flags(&mut self, bad: Error) -> Result<(), Error> {
        let mut fold = self.fold;
        let (mut negated, mut saw_flags) = (false, false);
        let rest = &self.pattern.as_bytes()[self.at..];
        for (offset, &b) in rest.iter().enumerate().skip(2) {
            match b {
                b'i' => fold = !negated,
                b'm' | b's' | b'U' => {}
                b'-' if !negated => {
                    negated = true;
                    saw_flags = false;
                    continue;
                }
                b':' | b')' => {
                    if negated && !saw_flags {
                        return Err(bad);
                    }
                    if b == b':' {
                        self.saved_folds.push(self.fold);
                    }
                    self.fold = fold;
                    self.copy(offset + 1);
                    return Ok(());
                }
                _ => return Err(bad),
            }
            saw_flags = true;
        }
        Err(bad)
    }

    /// An escape outside a bracket expression.
    fn escape(&mut self) -> Result<(), Error> {
        let start = self.at;
        match self.rest().get(1) {
            Some(b'b' | b'B' | b'A' | b'z' | b'C') => self.copy(2),
            Some(b'Q') => self.quote(),
            Some(b'p' | b'P') => {
                let set = self.unicode_group()?;
                push_bracket(&mut self.out, &set);
            }
            Some(letter) if crate::groups::PERL_CLASSES.contains(letter) => self.copy(2),
            _ => {
                let (c, end) = escape::parse(self.pattern, start)?;
                self.at = end;
                self.literal(c, start);
            }
        }
        Ok(())
    }

    /// Rewrites `\Q...\E`, or `\Q...` running to the end of the pattern. Its
    /// content is literals.
    ///
    /// A substituted literal closes the quote and the quote opens again after
    /// it. An empty quote is kept, because RE2 treats it as a token. A
    /// repetition operator after it is not stacked on the operator before it:
    /// `a*\Q\E?` is `(?:a*)?`, not `a*?`.
    fn quote(&mut self) {
        let mut open = false;
        let written = self.out.len();
        self.at += 2;
        while let Some(c) = self.peek() {
            if self.rest().starts_with(b"\\E") {
                self.at += 2;
                break;
            }
            self.at += c.len_utf8();
            if self.fold && is_fold_changed(u32::from(c)) {
                if open {
                    self.out.push_str("\\E");
                    open = false;
                }
                push_bracket(&mut self.out, &set::orbit(u32::from(c)));
                self.rules.unicode_version = true;
            } else {
                if !open {
                    self.out.push_str("\\Q");
                    open = true;
                }
                self.out.push(c);
            }
        }
        if open {
            self.out.push_str("\\E");
        } else if self.out.len() == written {
            self.out.push_str("\\Q\\E");
        }
    }

    /// Parses `\pX`, `\p{X}` and their negations at `self.at`, as RE2's
    /// `ParseUnicodeGroup`, and returns ru-re2's set for it, folded as
    /// RE2's `AddUGroup` folds: a negated group under folding is the
    /// complement of the folded group.
    pub(crate) fn unicode_group(&mut self) -> Result<Ranges, Error> {
        let start = self.at;
        let negated = self.rest()[1] == b'P';
        self.at += 2;
        let Some(c) = self.peek() else {
            return Err(Error::new("invalid character class range", start));
        };
        let name = if c == '{' {
            let close = self.pattern[self.at..]
                .find('}')
                .ok_or_else(|| Error::new("invalid character class range", start))?;
            let name = &self.pattern[self.at + 1..self.at + close];
            self.at += close + 1;
            name
        } else {
            self.at += c.len_utf8();
            &self.pattern[self.at - c.len_utf8()..self.at]
        };
        let (negated, name) = match name.strip_prefix('^') {
            Some(name) => (!negated, name),
            None => (negated, name),
        };
        let mut ranges = set::group(name).map_err(|message| Error::new(message, start))?;
        if self.fold {
            ranges = set::fold_closure(&ranges);
        }
        if negated {
            ranges = set::complement(&ranges);
        }
        // An empty set is `\P{Any}` (or `\p{^Any}`), which is written as
        // `\P{Any}`, the same set to RE2: it is not substituted.
        if name == "C" {
            self.rules.unassigned_c = true;
        } else if !ranges.is_empty() {
            self.rules.unicode_version = true;
        }
        Ok(ranges)
    }
}

/// How an empty set is written, in a bracket expression or out of one:
/// RE2 reads it as the empty set whatever the flags.
pub(crate) const EMPTY: &str = "\\P{Any}";

/// Writes `set` as a bracket expression; an empty set as [`EMPTY`].
pub(crate) fn push_bracket(out: &mut String, set: &[(u32, u32)]) {
    if set.is_empty() {
        out.push_str(EMPTY);
        return;
    }
    out.push('[');
    push_ranges(out, set, false);
    out.push(']');
}

/// Writes the ranges of `set` for the inside of a bracket expression.
///
/// If `range_last` is set, the last range is written `lo-hi` even when
/// `lo == hi`, so that a `-` after it starts a new item.
///
/// If the output ends in an octal escape of fewer than 3 digits and the first
/// code point is an octal digit, it is written `\x{...}`. RE2 would otherwise
/// read it as part of the escape: `[\0\p{Nd}]` must not become `[\00-9...]`.
pub(crate) fn push_ranges(out: &mut String, set: &[(u32, u32)], range_last: bool) {
    let after_octal = ends_with_open_octal(out);
    for (index, &(lo, hi)) in set.iter().enumerate() {
        if index == 0 && after_octal && (u32::from('0')..=u32::from('7')).contains(&lo) {
            push_hex(out, lo);
        } else {
            push_char(out, lo);
        }
        if lo != hi || (range_last && index + 1 == set.len()) {
            out.push('-');
            push_char(out, hi);
        }
    }
}

/// Writes `c` as itself if it is an ASCII letter or digit, else as
/// `\x{...}`.
fn push_char(out: &mut String, c: u32) {
    match char::from_u32(c) {
        Some(letter) if letter.is_ascii_alphanumeric() => out.push(letter),
        _ => push_hex(out, c),
    }
}

/// Writes `c` as `\x{...}`.
fn push_hex(out: &mut String, c: u32) {
    write!(out, "\\x{{{c:X}}}").unwrap_or_default();
}

/// Whether `out` ends with an octal escape of 1 or 2 digits, which RE2's
/// `ParseEscape` would extend if an octal digit followed.
///
/// That is a run of 1 or 2 octal digits after an odd number of backslashes. An
/// even number of backslashes is escaped backslashes, not an escape.
fn ends_with_open_octal(out: &str) -> bool {
    let bytes = out.as_bytes();
    let digits = bytes
        .iter()
        .rev()
        .take_while(|b| matches!(b, b'0'..=b'7'))
        .count();
    if !(1..=2).contains(&digits) {
        return false;
    }
    let before = &bytes[..bytes.len() - digits];
    let slashes = before.iter().rev().take_while(|&&b| b == b'\\').count();
    slashes % 2 == 1
}

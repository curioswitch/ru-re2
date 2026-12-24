// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2006 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

//! Rewrites a pattern from RE2 syntax into `regex` crate syntax. The parser
//! follows RE2's `parse.cc`.

mod class;
mod error;
mod repeat;
#[cfg(test)]
mod tests;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem;

use class::{NOTHING, UnicodeGroup, perl_class, push_literal};
pub(crate) use error::Error;
pub use error::ErrorCode;
use error::error;
use repeat::Edit;

use super::group_name;

/// The RE2 options that change how a pattern is translated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is an independent RE2 option"
)]
pub(crate) struct Options {
    /// Every group becomes non-capturing, and capture names are dropped.
    /// RE2's `never_capture` keeps named groups capturing. This option does
    /// not.
    pub(crate) never_capture: bool,
    /// Excludes newlines except for Latin-1 `\C`.
    pub(crate) never_nl: bool,
    /// Matches the whole pattern literally.
    pub(crate) literal: bool,
    /// `regex`'s `swap_greed`, which starts the pattern as if it began with
    /// `(?U)`.
    ///
    /// The translator tracks the `U` flag because RE2 and `regex` read it at
    /// different places. In `a(?U)*`, RE2 takes a repetition's greediness
    /// from the flags where the operator is. `regex` takes it from where the
    /// operator ends up, which is after `a`.
    pub(crate) swap_greed: bool,
    /// RE2's Latin-1 encoding. The pattern's characters are Latin-1 code
    /// points. The output matches bytes, as under `(?-u)`. As in RE2's
    /// parser, classes are cut at U+00FF and case folding is ASCII only.
    pub(crate) latin1: bool,
    /// Restricts the syntax to POSIX egrep's. RE2's Perl extensions are
    /// errors, except for those the next two options turn on.
    pub(crate) posix_syntax: bool,
    /// Allows `\d`, `\s`, `\w` and their negations under `posix_syntax`.
    pub(crate) perl_classes: bool,
    /// Allows `\b` and `\B` under `posix_syntax`.
    pub(crate) word_boundary: bool,
    /// Keeps `^` and `$` from matching at line boundaries under
    /// `posix_syntax`. [`multi_line`](Self::multi_line) applies it.
    pub(crate) one_line: bool,
}

impl Options {
    /// Whether the syntax starts with `regex`'s `multi_line` on.
    pub(crate) fn multi_line(self) -> bool {
        self.posix_syntax && !self.one_line
    }

    /// Whether `\` before `escaped` may be a Perl or Unicode escape, such as
    /// `\b` or `\pL`. Otherwise it can only name a single code point.
    fn allows_perl_escape(self, escaped: u8) -> bool {
        !self.posix_syntax
            || match escaped {
                b'b' | b'B' => self.word_boundary,
                b'd' | b'D' | b's' | b'S' | b'w' | b'W' => self.perl_classes,
                _ => false,
            }
    }
}

/// Rewrites `pattern` into `regex` crate syntax. Returns RE2's error if RE2
/// would reject the pattern.
pub(crate) fn translate(pattern: &str, options: Options) -> Result<String, Error> {
    let mut translator = Translator::new(pattern, options);
    translator.translate()?;
    Ok(translator.finish())
}

/// The part of the output that the next repetition operator applies to.
struct Atom {
    /// Its start offset in `out`. It extends to the end of `out`.
    start: usize,
    /// True if a repetition operator was already applied to it.
    repeated: bool,
    /// The largest product of nested repeat counts inside it. For example,
    /// 12 for `(a{2}|b{3}){4}`.
    repeats: u32,
    /// Whether the `U` flag is on at the end of `out`, where `regex` reads the
    /// repetition operator.
    ungreedy: bool,
}

/// A group that is open. The whole pattern counts as one.
struct Group {
    /// The group's start offset in the output.
    start: usize,
    /// The most recent atom. `None` at the start of the group and after
    /// `|`.
    atom: Option<Atom>,
    /// The largest [`Atom::repeats`] of its atoms.
    repeats: u32,
    /// Whether the `U` flag is on. A flag group such as `(?U)` sets it for
    /// the rest of the group, including across `|`. RE2 and `regex` do the
    /// same.
    ungreedy: bool,
}

impl Group {
    fn new(start: usize, ungreedy: bool) -> Self {
        Self {
            start,
            atom: None,
            repeats: 1,
            ungreedy,
        }
    }
}

struct Translator<'p> {
    pattern: &'p str,
    options: Options,
    /// The byte offset of the next token in `pattern`.
    pos: usize,
    /// The output so far, without `flags` and `edits`.
    out: String,
    /// The flag groups since the last atom. A repetition operator after them
    /// applies to the atom, as in `a(?i)*`, so it goes ahead of them.
    flags: String,
    /// Changes to make to the atoms that start at these offsets of `out`.
    edits: BTreeMap<usize, Edit>,
    /// The offsets of the capturing groups in `out`, in order.
    captures: Vec<usize>,
    /// The innermost open group, or the whole pattern.
    current: Group,
    /// The groups enclosing `current`, innermost last.
    parents: Vec<Group>,
    /// After a failed search for `:]`, no suffix can contain a POSIX class.
    no_posix_end: bool,
    /// The capture names emitted so far and the number of groups with each.
    names: BTreeMap<&'p str, usize>,
}

impl<'p> Translator<'p> {
    fn new(pattern: &'p str, options: Options) -> Self {
        Self {
            pattern,
            options,
            pos: 0,
            out: String::with_capacity(pattern.len() + 16),
            flags: String::new(),
            edits: BTreeMap::new(),
            captures: Vec::new(),
            current: Group::new(0, options.swap_greed),
            parents: Vec::new(),
            no_posix_end: false,
            names: BTreeMap::new(),
        }
    }

    fn translate(&mut self) -> Result<(), Error> {
        if self.options.latin1 {
            // RE2 reads a Latin-1 pattern byte by byte, so it cannot contain
            // other characters (`re2/parse.cc`, `ConvertLatin1ToUTF8`).
            if self.pattern.chars().any(|c| c > '\u{FF}') {
                return Err(error(ErrorCode::ErrorBadUTF8, ""));
            }
            self.out.push_str("(?-u)");
        }
        if self.options.literal {
            while let Some(c) = self.next_char() {
                self.literal(u32::from(c));
            }
            return Ok(());
        }
        self.run()
    }

    /// Writes the pending flag groups. Returns the offset of the text that
    /// follows them.
    fn flush_flags(&mut self) -> usize {
        self.out.push_str(&self.flags);
        self.flags.clear();
        self.out.len()
    }

    fn rest(&self) -> &'p str {
        &self.pattern[self.pos..]
    }

    /// Returns the pattern from `begin` to the current position.
    fn since(&self, begin: usize) -> &'p str {
        &self.pattern[begin..self.pos]
    }

    fn peek(&self, offset: usize) -> Option<u8> {
        self.rest().as_bytes().get(offset).copied()
    }

    fn peek_char(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn next_char(&mut self) -> Option<char> {
        let c = self.peek_char()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek(0) == Some(byte);
        if found {
            self.pos += 1;
        }
        found
    }

    fn run(&mut self) -> Result<(), Error> {
        // The start of the previous token, if it was a repetition operator.
        // RE2 rejects two in a row, as in `a**`, except in POSIX syntax.
        let mut last_repeat = None;
        while let Some(c) = self.peek_char() {
            let begin = self.pos;
            let previous_repeat = last_repeat.take();
            match c {
                '(' if self.peek(1) == Some(b'?') && !self.options.posix_syntax => {
                    self.perl_group()?;
                }
                '(' => {
                    self.pos += 1;
                    if self.options.never_capture {
                        self.open("(?:");
                    } else {
                        self.open("(");
                        self.captures.push(self.current.start);
                    }
                }
                '|' => {
                    self.pos += 1;
                    self.flush_flags();
                    self.out.push('|');
                    self.current.atom = None;
                }
                ')' => {
                    self.pos += 1;
                    self.close()?;
                }
                '^' | '$' => {
                    self.pos += 1;
                    self.atom(self.since(begin));
                }
                '.' => {
                    self.pos += 1;
                    // Under never_nl, RE2 never lets `.` match a newline,
                    // even with `(?s)` or dot_nl.
                    self.atom(if self.options.never_nl {
                        "(?-s:.)"
                    } else {
                        "."
                    });
                }
                '[' => self.class()?,
                '*' | '+' | '?' => {
                    self.pos += 1;
                    self.repeat(begin, None, previous_repeat)?;
                    last_repeat = Some(begin);
                }
                '{' => {
                    if let Some(counts) = self.counts() {
                        self.repeat(begin, Some(counts?), previous_repeat)?;
                        last_repeat = Some(begin);
                    } else {
                        self.pos += 1;
                        self.literal(u32::from('{'));
                    }
                }
                '\\' => self.backslash()?,
                _ => {
                    self.next_char();
                    self.literal(u32::from(c));
                }
            }
        }
        if !self.parents.is_empty() {
            return Err(error(ErrorCode::ErrorMissingParen, self.pattern));
        }
        Ok(())
    }

    /// Makes the output from `start` onward the current atom.
    fn set_atom(&mut self, start: usize, repeats: u32) {
        self.current.repeats = self.current.repeats.max(repeats);
        self.current.atom = Some(Atom {
            start,
            repeated: false,
            repeats,
            ungreedy: self.current.ungreedy,
        });
    }

    fn atom(&mut self, text: &str) {
        let start = self.flush_flags();
        self.out.push_str(text);
        self.set_atom(start, 1);
    }

    fn literal(&mut self, code: u32) {
        let start = self.flush_flags();
        if self.options.never_nl && code == u32::from('\n') {
            // Under never_nl, RE2 turns a newline into a regexp that matches
            // nothing.
            self.out.push_str(NOTHING);
        } else {
            push_literal(&mut self.out, code);
        }
        self.set_atom(start, 1);
    }

    fn open(&mut self, prefix: &str) {
        let group = Group::new(self.flush_flags(), self.current.ungreedy);
        self.parents.push(mem::replace(&mut self.current, group));
        self.out.push_str(prefix);
    }

    fn close(&mut self) -> Result<(), Error> {
        let Some(parent) = self.parents.pop() else {
            return Err(error(ErrorCode::ErrorUnexpectedParen, self.pattern));
        };
        self.flush_flags();
        let group = mem::replace(&mut self.current, parent);
        self.out.push(')');
        self.set_atom(group.start, group.repeats);
        Ok(())
    }

    /// Parses `(?flags)`, `(?flags:`, `(?P<name>` or `(?<name>`.
    ///
    /// A lookahead (`(?=` or `(?!`) is a bad flag group. Its error blames
    /// those three characters. A lookbehind (`(?<=` or `(?<!`) would parse
    /// as a name, so it is rejected first.
    fn perl_group(&mut self) -> Result<(), Error> {
        let rest = self.rest();
        match rest.as_bytes() {
            [_, _, b'<', b'=' | b'!', _, ..] => Err(error(ErrorCode::ErrorBadPerlOp, &rest[..4])),
            [_, _, b'P', b'<', _, ..] => self.named_group(4),
            [_, _, b'<', _, ..] => self.named_group(3),
            _ => self.flag_group(),
        }
    }

    /// Parses `(?P<name>` or `(?<name>`, whose name starts at `start`.
    ///
    /// RE2 accepts a name that starts with a digit. It also accepts a name
    /// that was used before, which then refers to the leftmost group with that
    /// name. `regex` rejects both, so [`group_name`] spells them differently.
    fn named_group(&mut self, start: usize) -> Result<(), Error> {
        let rest = self.rest();
        let Some(len) = rest[start..].find('>') else {
            return Err(error(ErrorCode::ErrorBadNamedCapture, rest));
        };
        let end = start + len;
        let name = &rest[start..end];
        // As in Go, names are non-empty and limited to ASCII word characters.
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(error(ErrorCode::ErrorBadNamedCapture, &rest[..=end]));
        }
        self.pos += end + 1;
        if self.options.never_capture {
            self.open("(?:");
        } else {
            let groups = self.names.entry(name).or_default();
            let encoded = group_name::encode_nth(name, *groups);
            *groups += 1;
            self.open("(?P<");
            self.captures.push(self.current.start);
            self.out.push_str(&encoded);
            self.out.push('>');
        }
        Ok(())
    }

    /// Parses `(?flags)` or `(?flags:`.
    fn flag_group(&mut self) -> Result<(), Error> {
        const FLAGS: &str = "imsU";
        let begin = self.pos;
        self.pos += 2;
        // Whether each of the flags `imsU` was turned on or off, or `None`
        // if it was not set. A later setting replaces an earlier one.
        let mut flags = [None; 4];
        let mut negated = false;
        let mut saw_flag = false;
        let opens = loop {
            let Some(c) = self.next_char() else {
                return Err(self.bad_perl_op(begin));
            };
            match c {
                ':' => break true,
                ')' => break false,
                '-' if !negated => {
                    negated = true;
                    saw_flag = false;
                }
                _ => {
                    let Some(index) = FLAGS.find(c) else {
                        return Err(self.bad_perl_op(begin));
                    };
                    flags[index] = Some(!negated);
                    saw_flag = true;
                }
            }
        };
        if negated && !saw_flag {
            return Err(self.bad_perl_op(begin));
        }
        if !opens && !saw_flag {
            // An empty flag change `(?)` has no effect.
            return Ok(());
        }
        let letters = |on| {
            FLAGS
                .chars()
                .zip(flags)
                .filter_map(move |(flag, setting)| (setting == Some(on)).then_some(flag))
        };
        let mut text = String::from("(?");
        text.extend(letters(true));
        if negated {
            text.push('-');
            text.extend(letters(false));
        }
        if opens {
            text.push(':');
            self.open(&text);
        } else {
            text.push(')');
            self.flags.push_str(&text);
        }
        if let Some(ungreedy) = flags[3] {
            self.current.ungreedy = ungreedy;
        }
        Ok(())
    }

    fn bad_perl_op(&self, begin: usize) -> Error {
        error(ErrorCode::ErrorBadPerlOp, self.since(begin))
    }

    fn backslash(&mut self) -> Result<(), Error> {
        let escaped = self
            .peek(1)
            .filter(|&escaped| self.options.allows_perl_escape(escaped));
        let text = match escaped {
            Some(b'b') => r"(?-u:\b)",
            Some(b'B') => r"(?-u:\B)",
            Some(b'A') => r"\A",
            Some(b'z') => r"\z",
            // RE2's any byte is a whole character in Latin-1.
            Some(b'C') if self.options.latin1 => "(?s:.)",
            Some(b'Q') => {
                self.pos += 2;
                let rest = self.rest();
                let end = rest.find(r"\E");
                for c in rest[..end.unwrap_or(rest.len())].chars() {
                    self.literal(u32::from(c));
                }
                self.pos += end.map_or(rest.len(), |end| end + 2);
                return Ok(());
            }
            Some(b'p' | b'P') => {
                let start = self.flush_flags();
                match self.unicode_group()? {
                    UnicodeGroup::Everything if self.options.never_nl => {
                        self.out.push_str(r"[^\n]");
                    }
                    group if self.options.never_nl => {
                        self.out.push('[');
                        self.push_unicode_group(group);
                        self.out.push_str(r"&&[^\n]]");
                    }
                    group => self.push_unicode_group(group),
                }
                self.set_atom(start, 1);
                return Ok(());
            }
            _ => {
                let never_nl = self.options.never_nl;
                if let Some(class) = escaped.and_then(|escaped| perl_class(escaped, never_nl)) {
                    class
                } else {
                    let code = self.escape()?;
                    self.literal(code);
                    return Ok(());
                }
            }
        };
        self.pos += 2;
        self.atom(text);
        Ok(())
    }
}

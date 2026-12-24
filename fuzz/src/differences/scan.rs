// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Scans a pattern the way RE2's parser reads it (`re2/parse.cc`). The
//! filters use it to find tokens outside classes and `\Q...\E`, and to find
//! capture names ([`name_ranges`]). It parses only what decides where a
//! class or quoted text ends.

use std::ops::Range;

/// A piece of a pattern outside classes and `\Q...\E`, for [`Outside`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Token {
    /// A backslash and the byte after it. The value is that byte.
    Escape(u8),
    /// Any other byte.
    Byte(u8),
}

/// The tokens of a pattern outside classes and `\Q...\E`, each with its
/// byte offset.
pub(crate) struct Outside<'p> {
    bytes: &'p [u8],
    at: usize,
}

impl<'p> Outside<'p> {
    pub(crate) fn new(pattern: &'p str) -> Self {
        Self {
            bytes: pattern.as_bytes(),
            at: 0,
        }
    }

    /// Resumes the scan at byte `at`, which must be outside a class.
    pub(crate) fn skip_to(&mut self, at: usize) {
        self.at = at;
    }
}

impl Iterator for Outside<'_> {
    type Item = (usize, Token);

    fn next(&mut self) -> Option<(usize, Token)> {
        let bytes = self.bytes;
        while let Some(&byte) = bytes.get(self.at) {
            let start = self.at;
            self.at += 1;
            match byte {
                b'\\' => {
                    let &escaped = bytes.get(self.at)?;
                    self.at += 1;
                    if escaped != b'Q' {
                        return Some((start, Token::Escape(escaped)));
                    }
                    // Skip the literal text up to `\E`, or to the end.
                    self.at = find(bytes, self.at, b"\\E").map_or(bytes.len(), |end| end + 2);
                }
                b'[' => self.at = class_end(bytes, start),
                byte => return Some((start, Token::Byte(byte))),
            }
        }
        None
    }
}

/// The end of the class that opens at `bytes[open]`, which is a `[`. Returns
/// the position after its `]`, or the end of `bytes` if the class has no
/// `]`. This follows RE2's `ParseCharClass` (`re2/parse.cc:1947-2050`).
/// A `]` right after the `[` or `[^` is a literal. Each item is one of:
///
/// - A `[:name:]`. `ParseCCName` reads it only where an item starts and
///   only if a `:]` follows.
/// - An escape for a set (`\p`, `\P`, `\d` and the like).
/// - A character, with an optional `-` and range end (`ParseCCRange`). Any
///   character can end a range, including `[`.
fn class_end(bytes: &[u8], open: usize) -> usize {
    let mut at = open + 1;
    at += usize::from(bytes.get(at) == Some(&b'^'));
    let mut first = true;
    while let Some(&byte) = bytes.get(at) {
        if byte == b']' && !first {
            return at + 1;
        }
        first = false;
        let rest = &bytes[at..];
        if rest.len() > 2
            && rest.starts_with(b"[:")
            && let Some(end) = find(bytes, at + 2, b":]")
        {
            at = end + 2;
            continue;
        }
        if byte == b'\\'
            && matches!(
                rest.get(1),
                Some(b'p' | b'P' | b'd' | b'D' | b's' | b'S' | b'w' | b'W')
            )
        {
            at = escape_end(bytes, at);
            continue;
        }
        at = escape_end(bytes, at);
        if bytes.get(at) == Some(&b'-') && bytes.get(at + 1).is_some_and(|&next| next != b']') {
            at = escape_end(bytes, at + 1);
        }
    }
    bytes.len()
}

/// The end of the character or escape at `bytes[at]` (`ParseCCCharacter`
/// and `ParseEscape`, `re2/parse.cc:1430-1600`):
///
/// - `\x{...}`, `\p{...}` and `\P{...}` end at their `}`.
/// - Without braces, `\x` takes two more bytes, and `\p` and `\P` take one
///   more character.
/// - An octal escape takes up to three digits.
/// - Any other escape is the next character.
fn escape_end(bytes: &[u8], at: usize) -> usize {
    if bytes.get(at) != Some(&b'\\') {
        return at + bytes.get(at).map_or(1, |&lead| char_len(lead));
    }
    let Some(&escaped) = bytes.get(at + 1) else {
        return bytes.len();
    };
    let after = at + 2;
    match escaped {
        b'x' | b'p' | b'P' if bytes.get(after) == Some(&b'{') => {
            find(bytes, after, b"}").map_or(bytes.len(), |end| end + 1)
        }
        b'x' => (after + 2).min(bytes.len()),
        b'p' | b'P' => after + bytes.get(after).map_or(0, |&lead| char_len(lead)),
        b'0'..=b'7' => {
            let digits = bytes[after..]
                .iter()
                .take(2)
                .take_while(|byte| (b'0'..=b'7').contains(byte))
                .count();
            after + digits
        }
        _ => at + 1 + char_len(escaped),
    }
}

/// The length of the UTF-8 character that starts with `lead`.
fn char_len(lead: u8) -> usize {
    match lead {
        0xF0.. => 4,
        0xE0.. => 3,
        0xC0.. => 2,
        _ => 1,
    }
}

/// The position of the first `needle` in `bytes` from `from` on.
fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    let position = bytes
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle);
    position.map(|position| from + position)
}

/// The byte ranges of the names RE2 reads in `(?P<name>` and `(?<name>`
/// groups of `pattern` (`re2/parse.cc:2128-2158`). Only groups outside
/// classes and `\Q...\E` count, and each name ends at the first `>`. If a
/// group has no `>`, RE2 stops there and reads no later names.
pub(crate) fn name_ranges(pattern: &str) -> Vec<Range<usize>> {
    scan(pattern).1
}

/// Returns the tokens of `pattern` outside classes, `\Q...\E` and capture
/// names, each with its byte offset, and the names ([`name_ranges`]). The
/// scan stops at a name with no `>`, as RE2 does.
fn scan(pattern: &str) -> (Vec<(usize, Token)>, Vec<Range<usize>>) {
    let bytes = pattern.as_bytes();
    let (mut found, mut names) = (Vec::new(), Vec::new());
    let mut tokens = Outside::new(pattern);
    while let Some((at, token)) = tokens.next() {
        found.push((at, token));
        if token != Token::Byte(b'(') {
            continue;
        }
        let rest = &bytes[at..];
        let begin = if rest.len() > 4 && rest.starts_with(b"(?P<") {
            4
        } else if rest.len() > 3 && rest.starts_with(b"(?<") {
            3
        } else {
            continue;
        };
        let Some(len) = rest[begin..].iter().position(|&byte| byte == b'>') else {
            break;
        };
        let name = at + begin..at + begin + len;
        tokens.skip_to(name.end + 1);
        names.push(name);
    }
    (found, names)
}

/// The offset of the first `\C` in `pattern` that RE2 reads as its escape
/// for any byte. A `\C` inside a class, `\Q...\E` or capture name is not
/// one.
pub(crate) fn first_any_byte(pattern: &str) -> Option<usize> {
    any_bytes(pattern).next()
}

/// The offsets of every `\C` that [`first_any_byte`] would accept.
pub(crate) fn any_bytes(pattern: &str) -> impl Iterator<Item = usize> {
    let (tokens, _) = scan(pattern);
    tokens
        .into_iter()
        .filter_map(|(at, token)| (token == Token::Escape(b'C')).then_some(at))
}

/// Whether `name` is a capture name Go accepts, which is one or more of
/// `[A-Za-z0-9_]` (`isValidCaptureName` in Go's `regexp/syntax/parse.go`).
pub(crate) fn go_accepts_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// The offsets of the `{` of each `{n}`, `{n,}` and `{n,m}` in `pattern`,
/// outside classes, `\Q...\E` and capture names, that has a count of
/// 1,000,000,000 or more. Such a count has ten digits or more and does not
/// start with `0`. RE2 and Go both fail to read it as a count: RE2
/// reads the `{` as a literal and Go rejects it. A count with a leading zero,
/// or braces that do not close, makes the `{` a literal in both.
pub(crate) fn overflowing_repeats(pattern: &str) -> Vec<usize> {
    let bytes = pattern.as_bytes();
    let (tokens, _) = scan(pattern);
    tokens
        .into_iter()
        .filter(|&(at, token)| token == Token::Byte(b'{') && overflows(&bytes[at + 1..]))
        .map(|(at, _)| at)
        .collect()
}

/// Whether `rest`, the bytes after a `{`, are `n}`, `n,}` or `n,m}` with a
/// count of ten digits or more (see [`overflowing_repeats`]).
fn overflows(rest: &[u8]) -> bool {
    // The number of digits of the count at `rest[at]`, if there is one.
    let count = |at: usize| {
        let digits = rest.get(at..)?;
        let len = digits
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        let leading_zero = len > 1 && digits[0] == b'0';
        (len > 0 && !leading_zero).then_some(len)
    };
    let Some(low) = count(0) else {
        return false;
    };
    let (high, end) = match rest.get(low) {
        Some(b'}') => (0, low),
        Some(b',') if rest.get(low + 1) == Some(&b'}') => (0, low + 1),
        Some(b',') => match count(low + 1) {
            Some(high) => (high, low + 1 + high),
            None => return false,
        },
        _ => return false,
    };
    rest.get(end) == Some(&b'}') && low.max(high) >= 10
}

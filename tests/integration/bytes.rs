// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Byte searches, including invalid UTF-8 and Latin-1.

use std::ops::Range;

use ru_re2::bytes::{Captures, Regex, RegexBuilder, longest, regex};
use ru_re2::{__re2::Anchor, Error};

#[test]
fn keeps_re2_pattern() {
    let re = Regex::new("[[a]]").unwrap();
    assert_eq!(re.as_str(), "[[a]]");
    assert_eq!(re.to_string(), "[[a]]");
    assert_eq!(format!("{re:?}"), r#"Regex("[[a]]")"#);
    assert_eq!(re.find(b"x[a]").map(|m| m.range()), Some(2..4));
    let owned: regex::bytes::Regex = re.into();
    assert!(owned.is_match(b"a]"));
}

#[test]
fn regex_macro() {
    let re: &Regex = regex!(r"\d+");
    assert_eq!(re.find(b"\xFF12\xFE").map(|m| m.range()), Some(1..3));
}

#[test]
fn latin1() {
    // Each character up to U+00FF is one byte of a Latin-1 pattern, as RE2
    // reads it, and `\C` is any byte; another character is not Latin-1.
    let re = RegexBuilder::new("\u{E9}\\C").latin1(true).build().unwrap();
    assert_eq!(re.find(b"\xC3\xE9\n").map(|m| m.range()), Some(1..3));
    assert_eq!(
        RegexBuilder::new("\u{100}")
            .latin1(true)
            .build()
            .unwrap_err(),
        Error::Syntax("invalid UTF-8".into())
    );
}

#[test]
fn latin1_any_byte_includes_newlines_under_never_nl() {
    let re = RegexBuilder::new(r"\C")
        .latin1(true)
        .never_nl(true)
        .build()
        .unwrap();
    assert!(re.is_match(b"\n"));
}

#[test]
fn latin1_error_quotes_the_original_pattern() {
    // ru-re2 ends the message with the pattern's characters, RE2 with the
    // Latin-1 bytes it was given.
    let error = RegexBuilder::new("(\u{E9}").latin1(true).build();
    assert_eq!(error.unwrap_err().to_string(), "missing ): (\u{E9}");
}

#[test]
fn invalid_utf8_is_skipped() {
    let re = Regex::new(r"(\d+)").unwrap();
    let text = b"\xff12\xfe";
    assert_eq!(re.captures(text).unwrap().get(1).unwrap().range(), 1..3);
    assert_eq!(re.split(text).collect::<Vec<_>>(), [b"\xff", b"\xfe"]);
}

/// Malformed UTF-8 that RE2 matches as one character, one sequence of each
/// kind: an overlong three-byte form, a surrogate, an overlong four-byte
/// form and a value past U+10FFFF.
const LOOSE_UTF8: [&[u8]; 4] = [
    b"\xE0\x80\x80",
    b"\xED\xA0\x80",
    b"\xF0\x8F\xBF\xBF",
    b"\xF4\x90\x80\x80",
];

/// Malformed UTF-8 that neither matches: overlong two-byte forms (C0,
/// C1), a lead byte past F4 and a lone continuation byte.
const STRICT_UTF8: [&[u8]; 4] = [b"\xC0\x80", b"\xC1\xBF", b"\xF5\x80\x80\x80", b"\x80"];

/// Patterns with a class that holds every code point from U+0080 to
/// U+10FFFF.
const ANY_CHARACTER: [&str; 5] = [".", r"[^\\]", "(?i)[^a]", r"\D", r"\p{Any}"];

#[test]
fn malformed_utf8_does_not_match_a_character() {
    for pattern in ANY_CHARACTER {
        let re = ru_re2_test::Pair::new(pattern).unwrap();
        for text in LOOSE_UTF8.into_iter().chain(STRICT_UTF8) {
            assert_eq!(
                re.find(text).map(|m| m.range()),
                None,
                "{pattern} on {text:X?}"
            );
            assert_eq!(re.match_range(text, 0..text.len(), Anchor::Both), None);
        }
    }
    // A negated class that does not hold all of U+0080 to U+10FFFF still
    // holds the surrogates in RE2.
    let re = Regex::new("[^é]").unwrap();
    assert_eq!(re.find(LOOSE_UTF8[1]).map(|m| m.range()), None);
    // A single-surrogate escape is a valid `&str` pattern too: RE2 matches
    // the encoded surrogate with it, `bytes::Regex` never does.
    let re = Regex::new(r"\x{D800}").unwrap();
    for text in SURROGATES {
        assert_eq!(re.find(text).map(|m| m.range()), None, "{text:X?}");
    }
}

/// UTF-8-encoded surrogates, U+D800 and U+DFFF, which RE2 accepts in a
/// pattern.
const SURROGATES: [&[u8]; 2] = [b"\xED\xA0\x80", b"\xED\xBF\xBF"];

/// The length of the character at the start of `text`, or 1 if it is not
/// valid UTF-8.
fn char_len(text: &[u8]) -> usize {
    (1..=text.len().min(4))
        .find(|&len| str::from_utf8(&text[..len]).is_ok())
        .unwrap_or(1)
}

/// The matches of the loop in RE2's `GlobalReplace` with the searches of
/// `find_at`.
fn global_replace_matches(
    text: &[u8],
    latin1: bool,
    find_at: impl Fn(usize) -> Option<Range<usize>>,
) -> Vec<Range<usize>> {
    let (mut found, mut at, mut last_end) = (Vec::new(), 0, None);
    while at <= text.len() {
        let Some(range) = find_at(at) else { break };
        if range.is_empty() && Some(range.start) == last_end {
            at += if latin1 { 1 } else { char_len(&text[at..]) };
            continue;
        }
        at = range.end;
        last_end = Some(at);
        found.push(range);
    }
    found
}

/// Every method that iterates finds the matches of RE2's loop.
#[test]
fn iterators_step_as_re2() {
    const PATTERNS: [&str; 17] = [
        "",
        "x*",
        "(x)*",
        r"\B",
        r"\b",
        r"\b|\B",
        r"x|\B",
        r"é|\B",
        r"(é)??\B",
        "é*",
        "é*?",
        "a|é|",
        r"(?m)^|$",
        ".",
        "(.)??",
        r"[^a]*?\B",
        "x",
    ];
    const TEXTS: [&[u8]; 14] = [
        b"",
        b"ab",
        "é".as_bytes(),
        "aéb".as_bytes(),
        "xéx€x".as_bytes(),
        "ééx😀".as_bytes(),
        "  é\n€ ".as_bytes(),
        b"\xC3",
        b"x\xC3x\xA9",
        b"\xA9\xC3\xA9\xA9",
        b"\xE2\x82a",
        // A surrogate and a value past U+10FFFF are not characters.
        b"\xED\xA0\x80a",
        b"\xF4\x90\x80\x80",
        b"\xF0\x9F\x98",
    ];
    macro_rules! check {
        ($build:ident, $captures:ty) => {
            for (pattern, latin1) in PATTERNS.iter().flat_map(|p| [(p, false), (p, true)]) {
                let re = RegexBuilder::new(pattern).latin1(latin1).$build().unwrap();
                for text in TEXTS {
                    let context = format!("{pattern} on {text:?}, latin1: {latin1}");
                    let find_at = |at| re.find_at(text, at).map(|m| m.range());
                    let expected = global_replace_matches(text, latin1, find_at);
                    let found: Vec<_> = re.find_iter(text).map(|m| m.range()).collect();
                    assert_eq!(found, expected, "{context}");
                    assert_eq!(re.find_iter(text).count(), expected.len(), "{context}");
                    let found = re.captures_iter(text).map(|caps| caps.get_match().range());
                    assert_eq!(found.collect::<Vec<_>>(), expected, "{context}");

                    let mut parts = Vec::new();
                    let mut last = 0;
                    for range in &expected {
                        parts.push(&text[last..range.start]);
                        last = range.end;
                    }
                    parts.push(&text[last..]);
                    assert_eq!(re.split(text).collect::<Vec<_>>(), parts, "{context}");
                    for limit in 0..4 {
                        let found: Vec<_> = re.splitn(text, limit).collect();
                        let count = limit.min(parts.len());
                        assert_eq!(found.len(), count, "{context}");
                        let whole = count.saturating_sub(usize::from(limit <= parts.len()));
                        assert_eq!(found[..whole], parts[..whole], "{context}");
                    }

                    let replaced = parts.join(&b'-');
                    let literal = re.replace_all(text, &b"-"[..]);
                    assert_eq!(literal, replaced, "{context}");
                    let callback = re.replace_all(text, |_: &$captures| b"-");
                    assert_eq!(callback, replaced, "{context}");
                    let same = re.replace_all(text, &br"\0"[..]);
                    assert_eq!(same, text, "{context}");
                    let group = re.replace_all(text, &br"-\0"[..]);
                    assert_eq!(group.len(), text.len() + expected.len(), "{context}");
                }
            }
        };
    }
    check!(build, Captures<'_>);
    check!(build_longest, longest::Captures<'_>);
}

#[test]
fn replacing_keeps_valid_utf8() {
    let re = Regex::new("x*").unwrap();
    let text = "aéx€".as_bytes();
    assert_eq!(re.replace_all(text, &b"-"[..]), "-a-é-€-".as_bytes());
    assert_eq!(re.replacen(text, 2, &b"-"[..]), "-a-éx€".as_bytes());
    // `\B` holds between the bytes of a character, in RE2 too.
    let re = Regex::new(r"\B").unwrap();
    let found: Vec<_> = re.find_iter("aéb".as_bytes()).map(|m| m.range()).collect();
    assert_eq!(found, [Range { start: 2, end: 2 }]);
}

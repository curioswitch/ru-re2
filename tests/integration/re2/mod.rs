// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Ports of RE2's C++ tests, and ru-re2's own tests of RE2 syntax, options
//! and program sizes.
//!
//! `parse_test`, `re2_test` and `search_test` are ports of the files with
//! those names in `re2/testing`. They have the same tests in the same order,
//! with the same patterns, options, texts and results, except that `parse_test`
//! checks only whether each pattern compiles. Never change a case to fit
//! ru-re2. If a difference from RE2 rules it out, skip it and link to the
//! difference in DIFFERENCES.md. Put cases that RE2 does not have in the other
//! modules, where the expected matches are RE2's answers unless marked.

mod options;
mod parse_test;
mod posix;
mod program_size;
mod re2_test;
mod search_test;
mod syntax;

use std::ops::Range;

use ru_re2::__re2::{self, Encoding, Options};
use ru_re2::{RegexBuilder, bytes};
use ru_re2_test::{Anchor, BuildPair, Pair};

// The differences that rule out cases of the ports.
const ANY_BYTE: &str = "DIFFERENCES.md#c-works-only-in-latin-1-mode";
const GROUP_NAMES: &str = "DIFFERENCES.md#group-names-are-ascii-only";

/// Checks that a skipped case still needs to be skipped.
fn assert_skipped(pattern: &[u8], options: &Options, difference: &str) {
    assert!(
        __re2::compile(pattern, options).is_err(),
        "{:?} compiles, so it should not be skipped for {difference}",
        String::from_utf8_lossy(pattern)
    );
}

/// Formats a match as in RE2's test logs: the range of the match and of each
/// group, with "-" for a group that did not participate or for no match.
fn format(groups: Option<impl IntoIterator<Item = Option<Range<usize>>>>) -> String {
    let Some(groups) = groups else {
        return "-".into();
    };
    let groups: Vec<_> = groups
        .into_iter()
        .map(|group| group.map_or("-".into(), |r| format!("{}-{}", r.start, r.end)))
        .collect();
    groups.join(" ")
}

macro_rules! configure {
    ($builder:expr, $options:expr) => {
        $builder
            .case_insensitive(!$options.case_sensitive)
            .multi_line($options.multi_line)
            .dot_matches_new_line($options.dot_nl)
            .literal($options.literal)
            .never_nl($options.never_nl)
            .never_capture($options.never_capture)
            .posix_syntax($options.posix_syntax)
            .perl_classes($options.perl_classes)
            .word_boundary($options.word_boundary)
            .one_line($options.one_line)
    };
}

/// Configures the byte matchers. Each character of a Latin-1 pattern is a byte.
fn bytes_builder(pattern: &str, options: &Options) -> bytes::RegexBuilder {
    let mut builder = bytes::RegexBuilder::new(pattern);
    configure!(builder, options).latin1(options.encoding == Encoding::Latin1);
    builder
}

fn pair(pattern: &str, options: &Options) -> Pair {
    assert!(!options.longest_match);
    bytes_builder(pattern, options)
        .build_pair()
        .unwrap_or_else(|err| panic!("{pattern:?}: {err}"))
}

/// Checks the search from `start` to the end of the text with a type of the
/// Rust API.
macro_rules! check_api {
    ($re:expr, $text:expr, $start:expr, $expected:expr, $context:expr) => {{
        let (re, text, start) = (&$re, $text, $start);
        let groups = re.captures_at(text, start).map(|caps| {
            caps.iter()
                .map(|m| m.map(|m| m.range()))
                .collect::<Vec<_>>()
        });
        let whole = groups.as_ref().and_then(|groups| groups[0].clone());
        assert_eq!(format(groups), $expected, "{}", $context);
        let found = re.find_at(text, start).map(|m| m.range());
        assert_eq!(found, whole, "{}", $context);
        assert_eq!(re.is_match_at(text, start), whole.is_some(), "{}", $context);
    }};
}

/// Checks the leftmost match of a pattern and the match of the whole text.
fn check(options: &Options, pattern: &str, text: impl AsRef<[u8]>, found: &str, full: &str) {
    let text = text.as_ref();
    let context = format!("{pattern:?} on {text:?} with {options:?}");
    let start = if found.starts_with("0-") { found } else { "-" };
    macro_rules! check {
        ($build:ident, $build_pair:ident) => {{
            if options.encoding == Encoding::Utf8 {
                let re = configure!(RegexBuilder::new(pattern), options)
                    .$build()
                    .unwrap_or_else(|err| panic!("{pattern:?}: {err}"));
                let text = std::str::from_utf8(text).unwrap();
                check_api!(re, text, 0, found, context);
            }
            let re = bytes_builder(pattern, options)
                .$build_pair()
                .unwrap_or_else(|err| panic!("{pattern:?}: {err}"));
            check_api!(re, text, 0, found, context);
            for (anchor, expected) in [
                (Anchor::Unanchored, found),
                (Anchor::Start, start),
                (Anchor::Both, full),
            ] {
                check_range(&re, text, 0..text.len(), anchor, expected, &context);
            }
        }};
    }
    if options.longest_match {
        check!(build_longest, build_longest_pair);
    } else {
        check!(build, build_pair);
    }
}

/// Checks a search of the bindings' engine, with and without groups.
fn check_range<R>(
    re: &Pair<R>,
    text: &[u8],
    range: Range<usize>,
    anchor: Anchor,
    expected: &str,
    context: &str,
) {
    let context = format!("{context}, {range:?} {anchor:?}");
    let groups = re.captures_range(text, range.clone(), anchor);
    let whole = groups.as_ref().and_then(|groups| groups[0].clone());
    assert_eq!(format(groups), expected, "{context}");
    let matched = re.engine.is_match(text, range.clone(), anchor);
    assert_eq!(matched, whole.is_some(), "{context}");
    assert_eq!(re.match_range(text, range, anchor), whole, "{context}");
}

/// Checks that the searches of a part of the text agree. Assertions see the
/// text around it.
fn check_context(options: &Options, pattern: &str, text: &str, range: Range<usize>) {
    let context = format!("{pattern:?} on {text:?} {range:?} with {options:?}");
    macro_rules! check {
        ($build:ident, $build_pair:ident) => {{
            let re = bytes_builder(pattern, options).$build_pair().unwrap();
            let search = |anchor| format(re.captures_range(text, range.clone(), anchor));
            let found = search(Anchor::Unanchored);
            // The leftmost match is the anchored one if there is any.
            let start = if found.starts_with(&format!("{}-", range.start)) {
                found.clone()
            } else {
                "-".into()
            };
            for (anchor, expected) in [
                (Anchor::Unanchored, &found),
                (Anchor::Start, &start),
                (Anchor::Both, &search(Anchor::Both)),
            ] {
                let bytes = text.as_bytes();
                check_range(&re, bytes, range.clone(), anchor, expected, &context);
            }
            // The Rust API always searches to the end of the text.
            if range.end == text.len() {
                check_api!(re, text.as_bytes(), range.start, found, context);
                if options.encoding == Encoding::Utf8 && text.is_char_boundary(range.start) {
                    let re = configure!(RegexBuilder::new(pattern), options)
                        .$build()
                        .unwrap();
                    check_api!(re, text, range.start, found, context);
                }
            }
        }};
    }
    if options.longest_match {
        check!(build_longest, build_longest_pair);
    } else {
        check!(build, build_pair);
    }
}

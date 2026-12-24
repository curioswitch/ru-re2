// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

use super::{Anchor, Options, Regex};

fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid")
}

#[test]
fn matches_partially() {
    let regex = compile("b+");
    assert!(regex.is_match("abbc"));
    assert!(!regex.is_match("ac"));
    assert!(compile("^é$").is_match("é"));
}

#[test]
fn rejects_bad_patterns() {
    assert_eq!(
        Regex::new("(").expect_err("invalid").message(),
        "missing ): ("
    );
    // RE2 caps repeat counts at 1000.
    assert!(Regex::new("a{1001}").is_err());
    assert!(Regex::new("a{1000}").is_ok());
}

#[test]
fn default_options_keep_embedded_nul() {
    let error = Regex::new("\0(").expect_err("invalid");
    assert_eq!(error.message(), "missing ): \0(");
}

#[test]
fn with_options_keeps_whole_message_and_code() {
    let error = Regex::with_options(b"\0(", &Options::default()).expect_err("invalid");
    assert_eq!(error.message(), "missing ): \0(");
    // ErrorMissingParen.
    assert_eq!(error.code(), 6);
    let error = Regex::with_options(b"a\\", &Options::default()).expect_err("invalid");
    // ErrorTrailingBackslash.
    assert_eq!(error.code(), 8);
    let error = Regex::with_options(b"\xff", &Options::default()).expect_err("invalid");
    assert_eq!(error.message(), "invalid UTF-8");
    // ErrorBadUTF8.
    assert_eq!(error.code(), 13);
}

#[test]
fn options_apply() {
    let fold = Options {
        case_sensitive: false,
        ..Options::default()
    };
    let regex = Regex::with_options(b"abc", &fold).expect("valid");
    assert!(regex.is_match("xABC"));

    let literal = Options {
        literal: true,
        ..Options::default()
    };
    let regex = Regex::with_options(b"a.c(", &literal).expect("valid");
    assert!(regex.is_match("xa.c("));
    assert!(!regex.is_match("abc"));

    let dot_nl = Options {
        dot_nl: true,
        ..Options::default()
    };
    assert!(
        Regex::with_options(b"a.b", &dot_nl)
            .expect("v")
            .is_match("a\nb")
    );
    assert!(!compile("a.b").is_match("a\nb"));

    let never_capture = Options {
        never_capture: true,
        ..Options::default()
    };
    let regex = Regex::with_options(b"(a)(b)", &never_capture).expect("valid");
    assert_eq!(regex.number_of_capturing_groups(), 0);
}

#[test]
fn never_nl_and_max_mem() {
    let never_nl = Options {
        never_nl: true,
        ..Options::default()
    };
    // With never_nl, RE2 cuts the text at newlines, so a literal \n in the
    // pattern never matches.
    let regex = Regex::with_options(b"a\nb", &never_nl).expect("valid");
    assert!(!regex.is_match("a\nb"));

    let tiny = Options {
        max_mem: Some(1 << 16),
        ..Options::default()
    };
    let error = Regex::with_options(br"\pL{20}", &tiny).expect_err("budget too small");
    assert_eq!(error.message(), "pattern too large - compile failed");
    // ErrorPatternTooLarge.
    assert_eq!(error.code(), 15);
    assert!(Regex::with_options(br"\pL{20}", &Options::default()).is_ok());
}

#[test]
fn capturing_groups() {
    let regex = compile(r"(?P<year>\d+)-(\d+)-(?P<day>\d+)");
    assert_eq!(regex.number_of_capturing_groups(), 3);
    assert_eq!(
        regex.named_capturing_groups(),
        vec![("day".to_owned(), 3), ("year".to_owned(), 1)]
    );
    assert_eq!(compile("a").number_of_capturing_groups(), 0);
    assert_eq!(compile("a").named_capturing_groups(), []);
    let regex = compile("(?P<n>a)(b)(?P<m>c)(?P<n>d)");
    let groups = [("m".to_owned(), 3), ("n".to_owned(), 1)];
    assert_eq!(regex.named_capturing_groups(), groups);
    let names = [("n", 1), ("m", 3), ("n", 4)].map(|(name, index)| (name.to_owned(), index));
    assert_eq!(regex.capturing_group_names(), names);
}

#[test]
fn match_spans_anchors() {
    let regex = compile("a|ab");
    assert_eq!(
        regex.match_spans(b"ab", 0, 2, Anchor::Both),
        Some(vec![Some(0..2)])
    );
    assert_eq!(
        regex.match_spans(b"ab", 0, 2, Anchor::Start),
        Some(vec![Some(0..1)])
    );
    assert_eq!(regex.match_spans(b"xab", 0, 3, Anchor::Start), None);
    assert_eq!(
        regex.match_spans(b"xab", 0, 3, Anchor::Unanchored),
        Some(vec![Some(1..2)])
    );
}

#[test]
fn match_spans_positions_and_context() {
    let dollar = compile("a$");
    assert_eq!(dollar.match_spans(b"ab", 0, 1, Anchor::Unanchored), None);
    assert_eq!(dollar.match_spans(b"ab", 0, 2, Anchor::Unanchored), None);
    assert_eq!(
        dollar.match_spans(b"ba", 0, 2, Anchor::Unanchored),
        Some(vec![Some(1..2)])
    );
    // `^` matches only at the start of the text, not at startpos.
    let caret = compile("^b");
    assert_eq!(caret.match_spans(b"ab", 1, 2, Anchor::Unanchored), None);
    // `\b` does look at the byte before startpos.
    let boundary = compile(r"\bb");
    assert_eq!(boundary.match_spans(b"ab", 1, 2, Anchor::Unanchored), None);
    assert_eq!(
        boundary.match_spans(b" b", 1, 2, Anchor::Unanchored),
        Some(vec![Some(1..2)])
    );
}

#[test]
fn match_submatch_counts() {
    let regex = compile("(a)(b)?");
    assert_eq!(
        regex.match_submatches(b"xa", 0, 2, Anchor::Unanchored, 0),
        Some(vec![])
    );
    assert_eq!(
        regex.match_submatches(b"x", 0, 1, Anchor::Unanchored, 0),
        None
    );
    assert_eq!(
        regex.match_submatches(b"xa", 0, 2, Anchor::Unanchored, 1),
        Some(vec![Some(1..2)])
    );
    assert_eq!(
        regex.match_submatches(b"xa", 0, 2, Anchor::Unanchored, 4),
        Some(vec![Some(1..2), Some(1..2), None, None])
    );
    assert_eq!(regex.match_submatches(b"xa", 0, 2, Anchor::Start, 0), None);
}

#[test]
fn match_spans_out_of_range() {
    let regex = compile("");
    assert_eq!(regex.match_spans(b"ab", 2, 1, Anchor::Unanchored), None);
    assert_eq!(regex.match_spans(b"ab", 0, 3, Anchor::Unanchored), None);
    assert_eq!(regex.match_spans(b"ab", 3, 3, Anchor::Unanchored), None);
    assert_eq!(
        regex.match_spans(b"ab", 2, 2, Anchor::Unanchored),
        Some(vec![Some(2..2)])
    );
    assert_eq!(
        regex.match_spans(b"", 0, 0, Anchor::Both),
        Some(vec![Some(0..0)])
    );
}

#[test]
fn match_spans_unset_and_empty_groups() {
    let regex = compile("(a)|(b)(c?)");
    assert_eq!(
        regex.match_spans(b"xb", 0, 2, Anchor::Unanchored),
        Some(vec![Some(1..2), None, Some(1..2), Some(2..2)])
    );
    assert_eq!(
        regex.match_spans(b"a", 0, 1, Anchor::Both),
        Some(vec![Some(0..1), Some(0..1), None, None])
    );
}

#[test]
fn match_spans_non_utf8_text() {
    let regex = Regex::with_options(br"(?s)\xff", &Options::default());
    // `\xff` in a pattern is the code point U+00FF, not the byte 0xFF.
    assert!(regex.is_ok());
    let regex = compile(r"(?s).");
    assert_eq!(regex.match_spans(b"\xff", 0, 1, Anchor::Unanchored), None);
}

#[test]
fn program_sizes() {
    assert_eq!(compile("a+").program_size(), 6);
    assert_eq!(compile(r"\pL+").program_size(), 1201);
    assert!(compile("a+").reverse_program_size() > 0);
}

#[test]
fn empty_inputs() {
    let regex = compile("");
    assert!(regex.is_match(""));
    assert_eq!(
        regex.match_spans(&[], 0, 0, Anchor::Both),
        Some(vec![Some(0..0)])
    );
}

#[test]
fn matches_from_several_threads() {
    let regex = compile(r"(\w+)@(\w+)");
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                assert_eq!(
                    regex.match_spans(b"a@b", 0, 3, Anchor::Both),
                    Some(vec![Some(0..3), Some(0..1), Some(2..3)])
                );
            });
        }
    });
}

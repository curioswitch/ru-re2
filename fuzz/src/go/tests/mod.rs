//! Check when Go can resolve a discrepancy with RE2 before the harness
//! applies the individual compatibility rules.

use std::ops::Range;

use super::{Go, verdict_accepted};
use crate::compare::Subject;
use crate::differences::{ANY_BYTE, RE2_TOO_LARGE};
use crate::input::{Anchor, Options};
use crate::oracle::{Context, compile};
use crate::unicode::Unicode16;
use re2_oracle::{Anchor as Re2Anchor, Regex as Re2};

mod bytes_inside;
mod first_error;
mod rows;
mod unicode17;

fn spans(pairs: &[(usize, usize)]) -> Vec<Option<Range<usize>>> {
    pairs.iter().map(|&(start, end)| Some(start..end)).collect()
}

/// Checks the proposed capture spans for a single range search.
fn explains(
    pattern: &str,
    text: &str,
    (range, anchor): (Range<usize>, Anchor),
    found: &[(usize, usize)],
    silent: bool,
) -> bool {
    let found = (!found.is_empty()).then(|| spans(found));
    let options = Options::default();
    let re2 = Re2::new(pattern).expect("valid");
    let unicode = Unicode16::new(pattern, &options);
    let go = if silent {
        Go::silent(pattern, &options)
    } else {
        Go::new(pattern, &options)
    };
    let subject = Subject {
        pattern,
        text: text.as_bytes(),
        options: &options,
        string: true,
        unicode: &unicode,
        go: &go,
    };
    subject.explains(&re2, (range, anchor), usize::MAX, found.as_ref())
}

/// Compiles `pattern` as a target does. Panics on a verdict that neither
/// RE2, Go nor a difference accepts.
fn compiles(pattern: &str, options: Options) -> bool {
    let context = Context {
        target: "test",
        options,
        anchor: Anchor::Unanchored,
        range: 0..0,
        patterns: &[pattern],
        text: b"",
        rewrite: None,
    };
    let unicode = Unicode16::new(pattern, &options);
    compile(&context, &unicode, &Go::new(pattern, &options)).is_some()
}

#[test]
fn go_cannot_excuse_truncated_context() {
    // RE2 sees the `b` after the end of the range. Only Go sees
    // "a".
    let (pattern, text) = (r"a\b", "ab");
    let re2 = Re2::new(pattern).expect("valid");
    assert_eq!(
        re2.match_spans(text.as_bytes(), 0, 1, Re2Anchor::Both),
        None
    );
    let ours = [(0, 1)];
    let go = Go::new(pattern, &Options::default());
    let found = go.search(text.as_bytes(), 0..1, Anchor::Both);
    assert_eq!(found, Some(Some(spans(&ours))));
    assert!(!explains(pattern, text, (0..1, Anchor::Both), &ours, false));
    // Go has no answer for any other range that ends before the text.
    assert_eq!(go.search(text.as_bytes(), 0..1, Anchor::Unanchored), None);
    assert_eq!(go.search(text.as_bytes(), 0..1, Anchor::Start), None);
    assert!(!explains(pattern, text, (0..1, Anchor::Both), &[], false));
}

#[test]
fn go_cannot_excuse_an_undocumented_difference() {
    // This `Go` agrees with a ru-re2 that searches for the wrong pattern.
    let (pattern, text) = ("a", "ab");
    let options = Options::default();
    let re2 = Re2::new(pattern).expect("valid");
    let (unicode, go) = (Unicode16::new(pattern, &options), Go::new("b", &options));
    let subject = Subject {
        pattern,
        text: text.as_bytes(),
        options: &options,
        string: false,
        unicode: &unicode,
        go: &go,
    };
    let (search, found) = ((0..2, Anchor::Unanchored), spans(&[(1, 2)]));
    assert!(!subject.explains(&re2, search, 1, Some(&found)));
    assert!(!subject.explains_iter(&re2, 1, &[found]));
    assert!(!subject.explains_match(&re2, Anchor::Start, false));
}

#[test]
fn nullable_loop_priority() {
    // tests/integration/nullable.rs: ru-re2 and Go take the empty
    // match, RE2 the `a`.
    let (pattern, text) = (r"((?:^*|a*)*)", "ab");
    let ours = [(0, 0), (0, 0)];
    let re2 = Re2::new(pattern).expect("valid");
    let theirs = re2.match_spans(text.as_bytes(), 0, 2, Re2Anchor::Unanchored);
    assert_eq!(theirs, Some(spans(&[(0, 1), (0, 1)])));
    let go = Go::new(pattern, &Options::default());
    let found = go.search(text.as_bytes(), 0..2, Anchor::Unanchored);
    assert_eq!(found, Some(Some(spans(&ours))));
    let search = (0..2, Anchor::Unanchored);
    assert!(explains(pattern, text, search.clone(), &ours, false));
    assert!(
        explains(pattern, text, search.clone(), &ours, true),
        "row 19 too"
    );
    // Neither RE2 nor Go gives this answer.
    assert!(!explains(pattern, text, search, &[(0, 0), (0, 1)], false));
}

#[test]
fn u_1c89_names() {
    // U+1C89 is new in Unicode 16.0.0. RE2 rejects it in a name, as ru-re2
    // and Go do, with the same message wherever the name is.
    let options = Options::default();
    for pattern in [
        "(?P<\u{1C89}>a)",
        "(?P<\u{1C89}>a)**",
        "((?<a\u{1C89}>a)",
        "(?P<é>a)(",
    ] {
        let ours = ru_re2::Regex::new(pattern).expect_err(pattern).to_string();
        assert_eq!(Go::new(pattern, &options).verdict(), Err(ours), "{pattern}");
        assert!(!compiles(pattern, options), "{pattern}");
    }
    // RE2 accepts `é` in a name. Go rejects it, and so does ru-re2.
    assert!(Re2::new("(?P<é>a)").is_ok());
    assert!(!compiles("(?P<é>a)", options));
}

#[test]
fn every_name_is_go_s() {
    let options = Options::default();
    for c in (0..=0x10_FFFF).filter_map(char::from_u32) {
        let pattern = format!("(?P<{c}>a)");
        let ours = ru_re2::bytes::Regex::new(&pattern)
            .map(|_| ())
            .map_err(|e| e.to_string());
        let native = ru_re2::bytes::RegexBuilder::new(&pattern)
            .never_capture(true)
            .build()
            .map(drop)
            .map_err(|e| e.to_string());
        let go = Go::new(&pattern, &options).verdict();
        assert_eq!(go, ours, "{c:?}");
        assert_eq!(native, ours, "{c:?}");
    }
}

#[test]
fn never_nl_verdict() {
    let never_nl = Options {
        never_nl: true,
        ..Options::default()
    };
    // RE2 accepts the pattern and ru-re2 rejects it as Go does. No
    // difference explains this, only Go's verdict.
    let pattern = "(?P<é>a)";
    let ours = ru_re2::RegexBuilder::new(pattern).never_nl(true).build();
    let ours = ours.expect_err("Go's rule").to_string();
    let go = Go::new(pattern, &never_nl);
    assert_eq!(go.verdict(), Err(ours.clone()));
    let accepted = verdict_accepted((pattern, &never_nl), Ok(()), Err(&ours), || go.verdict());
    assert!(accepted);
    assert!(!compiles(pattern, never_nl));
    // With `never_nl`, Go can still check input without newlines.
    let go = Go::new("(?s:.)", &never_nl);
    assert_eq!(go.verdict(), Ok(()));
    let found = spans(&[(0, 1)]);
    let answer = go.search(b"a", 0..1, Anchor::Unanchored);
    assert_eq!(answer, Some(Some(found.clone())));
    assert_eq!(go.matches(b"a"), Some(vec![found]));
    assert_eq!(go.search(b"a\n", 0..2, Anchor::Unanchored), None);
    assert_eq!(go.matches(b"a\n"), None);
}

#[test]
fn error_mapping() {
    let accepted = |pattern, re2, ours, go: Result<(), &str>| {
        let options = Options::default();
        verdict_accepted((pattern, &options), re2, ours, || go.map_err(str::to_owned))
    };
    // Ours must match RE2's or Go's verdict, message for message.
    assert!(accepted(
        "(a",
        Err("missing ): (a"),
        Err("missing ): (a"),
        Ok(())
    ));
    assert!(accepted(r"\C", Ok(()), Err(ANY_BYTE), Err(ANY_BYTE)));
    assert!(accepted(
        r"\C(",
        Err("missing ): \\C("),
        Err(ANY_BYTE),
        Err(ANY_BYTE)
    ));
    assert!(accepted(r"\pL{1000}", Err(RE2_TOO_LARGE), Ok(()), Ok(())));
    assert!(!accepted(r"\C", Ok(()), Err(ANY_BYTE), Ok(())));
    assert!(!accepted(
        r"\C",
        Ok(()),
        Err(ANY_BYTE),
        Err("invalid escape sequence: \\q")
    ));
    assert!(!accepted(
        "(a",
        Err("missing ): (a"),
        Ok(()),
        Err("missing ): (a")
    ));
    // Go's error code mapped to RE2's, with Go's argument. The pattern has a
    // count too large to parse, which RE2 reads as a literal and Go rejects.
    let pattern = "a{1000000000}";
    let ours = ru_re2::Regex::new(pattern)
        .expect_err("Go's rule")
        .to_string();
    assert_eq!(ours, "invalid repetition size: {1000000000}");
    assert_eq!(Go::new(pattern, &Options::default()).verdict(), Err(ours));
    assert!(!compiles(pattern, Options::default()));
    // RE2 finds the pattern too large and Go rejects its syntax. Ours may
    // give Go's error.
    let pattern = r"\pL{1000}\C";
    let re2 = Re2::new(pattern).expect_err("too large");
    assert_eq!(re2.message(), RE2_TOO_LARGE);
    assert_eq!(
        Go::new(pattern, &Options::default()).verdict(),
        Err(ANY_BYTE.to_owned())
    );
    assert!(accepted(
        pattern,
        Err(RE2_TOO_LARGE),
        Err(ANY_BYTE),
        Err(ANY_BYTE)
    ));
    assert!(!compiles(pattern, Options::default()));
}

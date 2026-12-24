// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Verify that known differences in captures explain only the exact
//! replacement bytes produced by those captures.

use super::{check_rewrite_string, expand_rewrite, max_submatch, replace_matches, rewrite_match};
use crate::api::{Api, Str};
use crate::compare::{Subject, groups};
use crate::go::Go;
use crate::input::Options;
use crate::oracle::re2_options;
use crate::unicode::Unicode16;
use re2_oracle::Regex as Re2;
use ru_re2_test::{BuildPair, Pair};

/// Results for `Replace` and `GlobalReplace`. Each tuple records equality
/// with RE2, acceptance by the filter and acceptance after appending a
/// spurious `!` to the output.
type Verdicts = [(bool, bool, bool); 2];

/// Runs both replacement checks with the selected string or byte API.
fn verdicts(pattern: &str, text: &str, rewrite: &str, string: bool) -> Verdicts {
    if string {
        let ours = Str(ru_re2::Regex::new(pattern).expect("valid"));
        verdicts_of(&ours, pattern, text.as_bytes(), rewrite.as_bytes(), true)
    } else {
        let ours = Pair::new(pattern).expect("valid");
        verdicts_of(&ours, pattern, text.as_bytes(), rewrite.as_bytes(), false)
    }
}

fn verdicts_of(
    ours: &impl Api,
    pattern: &str,
    text: &[u8],
    rewrite: &[u8],
    string: bool,
) -> Verdicts {
    let re2 = Re2::new(pattern).expect("RE2 compiles the pattern");
    assert_eq!(re2.check_rewrite_string(rewrite), Ok(()));
    let options = Options::default();
    let unicode = Unicode16::new(pattern, &options);
    let subject = Subject {
        pattern,
        text,
        options: &options,
        string,
        unicode: &unicode,
        go: &Go::silent(pattern, &options),
    };
    let ours_rewrite = ours.rewrite(rewrite).expect("UTF-8");
    let corrupt = |output: &[u8]| [output, b"!"].concat();

    let first = groups(ours.captures(text), usize::MAX);
    let found = ours.replace_first(text, &ours_rewrite);
    let expected = re2.replace(text, rewrite).unwrap_or_else(|| text.to_vec());
    let replace =
        |output: &[u8]| subject.explains_replace(&re2, rewrite, output, (&first, usize::MAX));
    let replaced = (
        expected == found,
        replace(&found),
        replace(&corrupt(&found)),
    );

    let captures = ours.captures_iter(text);
    let (found, count) = ours.replace_all(text, &ours_rewrite);
    let expected = re2.global_replace(text, rewrite);
    let global = |output: &[u8], count| {
        subject.explains_global_replace(&re2, rewrite, (output, count), (&captures, usize::MAX))
    };
    let global_replaced = (
        expected.0 == found && expected.1 == count,
        global(&found, count) && !global(&found, count + 1),
        global(&corrupt(&found), count),
    );
    [replaced, global_replaced]
}

#[test]
fn rewrites_as_re2() {
    let text = b"abc";
    let spans = vec![Some(0..3), Some(1..2), None];
    let rewrite = |rewrite: &[u8]| rewrite_match(text, rewrite, &spans);
    assert_eq!(rewrite(br"<\0|\1|\2|\\>"), (true, br"<abc|b||\>".to_vec()));
    // A failed rewrite keeps the output before the error.
    assert_eq!(rewrite(br"<\3>"), (false, b"<".to_vec()));
    assert_eq!(rewrite(br"\1\a\1"), (false, b"b".to_vec()));
    assert_eq!(rewrite(br"a\"), (false, b"a".to_vec()));
    // RE2's `GlobalReplace` of `a*` on "baaac" with "-".
    let matches = [vec![Some(0..0)], vec![Some(1..4)], vec![Some(5..5)]];
    let replaced = replace_matches(b"baaac", b"-", &matches);
    let re2 = Re2::new("a*").expect("valid");
    assert_eq!(replaced, Some(re2.global_replace(b"baaac", b"-").0));
    let malformed = replace_matches(b"baaac", br"-\a", &matches);
    assert_eq!(malformed, Some(re2.global_replace(b"baaac", br"-\a").0));
    assert_eq!(
        replace_matches(b"ab", b"-", &[vec![Some(1..2)], vec![Some(0..1)]]),
        None
    );
}

#[test]
fn highest_group_of_a_rewrite() {
    assert_eq!(max_submatch(b"a"), 0);
    assert_eq!(max_submatch(br"\2\1"), 2);
    assert_eq!(max_submatch(br"\\2"), 0);
    // The scan goes on past an error.
    assert_eq!(max_submatch(br"\a\3\"), 3);
    // RE2 replaces nothing here, but keeps what comes before a mere `\a`.
    let re2 = Re2::new("a").expect("valid");
    assert_eq!(re2.global_replace(b"aa", br"x\a\1"), (b"aa".to_vec(), 0));
    assert_eq!(re2.global_replace(b"aa", br"x\a"), (b"xx".to_vec(), 2));
}

#[test]
fn string_replacements_respect_utf8_boundaries() {
    // RE2 replaces the empty match inside
    // the `é`. The `&str` type replaces none, so its outputs are the text.
    let expected = (false, true, false);
    assert_eq!(verdicts(r"\B", "x\u{E9}x", r"<\0>", true), [expected; 2]);
    // This does not apply to the `bytes` type.
    assert_eq!(
        verdicts(r"\B", "x\u{E9}x", r"<\0>", false),
        [(true, false, false); 2]
    );
}

#[test]
fn unassigned_code_points_at_utf8_boundaries() {
    // `str_char_boundary` with the rewrite: `\PC` does not match U+0378 in
    // ru-re2.
    let found = verdicts(r"\PC?\B", "x\u{378}\u{E9}x", r"<\0>", true);
    assert_eq!(found, [(false, true, false); 2]);
}

#[test]
fn unicode_rewrites_predict_replacements() {
    let found = verdicts(r"(\pC)", "a\u{378}b\u{378}", r"<\1>", true);
    assert_eq!(found, [(false, true, false); 2]);
    let found = verdicts(r"\pL", "a\u{1C89}", "-", false);
    assert_eq!(found, [(true, true, false), (false, true, false)]);
}

#[test]
fn empty_matches_advance_by_character() {
    // Each engine steps over the `é` and replaces two empty matches.
    assert_eq!(
        verdicts("x*", "\u{E9}", "-", false),
        [(true, false, false); 2],
    );
}

#[test]
fn replacements_must_preserve_nonempty_matches() {
    // The output for the matches of `\p{Latin}*` is explained.
    assert_eq!(
        verdicts(r"\p{Latin}*", "βxβ", r"<\0>", false)[1],
        (true, true, false)
    );
    // These matches miss the `x`. The output is the result of replacing
    // exactly them, and the filter must still reject it.
    let pattern = r"\p{Latin}*";
    let text = "βxβ".as_bytes();
    let re2 = Re2::new(pattern).expect("valid");
    let options = Options::default();
    let unicode = Unicode16::new(pattern, &options);
    let subject = Subject {
        pattern,
        text,
        options: &options,
        string: false,
        unicode: &unicode,
        go: &Go::silent(pattern, &options),
    };
    let captures: Vec<_> = [0..0, 2..2, 3..3, 5..5]
        .into_iter()
        .map(|span| vec![Some(span)])
        .collect();
    let output = replace_matches(text, br"<\0>", &captures).expect("in order");
    let explained =
        subject.explains_global_replace(&re2, br"<\0>", (&output, 4), (&captures, usize::MAX));
    assert!(!explained);
}

#[test]
fn rewrite_checked_with_ours_count() {
    // RE2 keeps the named group under `never_capture`, and ru-re2
    // does not. Validate `\1` against ru-re2's count.
    let options = Options {
        never_capture: true,
        ..Options::default()
    };
    let pattern = "(?P<n>a)";
    let re2 = Re2::with_options(pattern.as_bytes(), &re2_options(&options)).expect("valid");
    let mut builder = ru_re2::bytes::RegexBuilder::new(pattern);
    let ours = builder.never_capture(true).build_pair().expect("valid");
    assert_eq!((re2.number_of_capturing_groups(), ours.groups()), (1, 0));
    let accepts = |rewrite: &[u8]| ours.accepts(&rewrite.to_vec());
    assert_eq!(re2.check_rewrite_string(br"\1"), Ok(()));
    assert!(check_rewrite_string(&re2, br"\1", ours.groups()).is_err());
    assert!(!accepts(br"\1"));
    assert_eq!(check_rewrite_string(&re2, br"\0", 0), Ok(()));
    assert!(accepts(br"\0"));
    // With RE2's count, the check gives RE2's own answer.
    assert_eq!(check_rewrite_string(&re2, br"\1", 1), Ok(()));
    assert!(check_rewrite_string(&re2, br"\2", 1).is_err());
}

#[test]
fn expand_numbered_names() {
    // Even names made solely of digits stay literal after a dollar.
    let capture = Options::default();
    let never_capture = Options {
        never_capture: true,
        ..Options::default()
    };
    let cases = [
        ("(?P<0>a)", never_capture, "0", "x${0}y"),
        ("(?P<00>a)", never_capture, "00", "x${00}y"),
        ("(?P<1>a)", never_capture, "1", "x${1}y"),
        ("(?P<12>a)", never_capture, "12", "x${12}y"),
        ("(?P<n>a)", never_capture, "n", "x${n}y"),
        ("(?P<0>a)", capture, "0", "x${0}ay"),
        ("(?P<1>a)", capture, "1", "x${1}ay"),
        ("(?P<12>a)", capture, "12", "x${12}ay"),
        ("(?P<n>a)", capture, "n", "x${n}ay"),
    ];
    for (pattern, options, name, output) in cases {
        let text = "xay";
        let re2 = Re2::with_options(pattern.as_bytes(), &crate::oracle::re2_options(&options));
        let re2 = re2.expect("RE2 compiles the pattern");
        let index = re2.named_capturing_groups()[0].1;
        let mut bytes = ru_re2::bytes::RegexBuilder::new(pattern);
        let bytes = crate::configure!(&mut bytes, &options, latin1)
            .build_pair()
            .expect("valid");
        let mut string = ru_re2::RegexBuilder::new(pattern);
        let string = crate::configure!(&mut string, &options).build();
        let string = Str(string.expect("valid"));
        let check = |ours: &dyn Fn(&str) -> Vec<u8>, groups: usize, known: bool| {
            let rewrite = expand_rewrite(name, index, known, groups).expect("one digit");
            assert_eq!(ours(&rewrite), output.as_bytes(), "{pattern}");
            let expected = re2.replace(text.as_bytes(), rewrite.as_bytes());
            assert_eq!(expected.as_deref(), Some(output.as_bytes()), "{pattern}");
        };
        let known = |names: Vec<Option<&str>>| names.contains(&Some(name));
        let (bytes_known, string_known) = (known(bytes.names()), known(string.names()));
        check(
            &|rewrite| bytes.expand(text.as_bytes(), rewrite),
            bytes.groups(),
            bytes_known,
        );
        check(
            &|rewrite| string.expand(text.as_bytes(), rewrite),
            string.groups(),
            string_known,
        );
    }
}

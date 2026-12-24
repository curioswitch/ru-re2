// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

use super::Regex;
use crate::compare::Subject;
use crate::go::Go;
use crate::input::Options;
use crate::unicode::Unicode16;
use re2_oracle::Regex as Re2;

fn explains_matches(pattern: &str, text: &[u8], width: usize) -> bool {
    let options = Options::default();
    let re2 = Re2::new(pattern).expect("valid");
    let ours = Regex::new(pattern.as_bytes(), &options).expect("valid");
    let unicode = Unicode16::new(pattern, &options);
    let go = Go::new(pattern, &options);
    let subject = Subject {
        pattern,
        text,
        options: &options,
        string: false,
        unicode: &unicode,
        go: &go,
    };
    let cpp = crate::cpp::Cpp::new(pattern, &options);
    let (output, count) = cpp.global_replace(text, b"-");
    ours.explains_global_replace(&subject, &re2, b"-", (&output, count), width)
}

#[test]
fn matches_that_never_part_are_not_explained() {
    // The loops find the same matches at every step, so there is nothing to
    // explain.
    assert!(!explains_matches("a", b"xaya", 1));
    assert!(!explains_matches("(a)|b", b"xaby", 2));
    assert!(!explains_matches("x*", "é".as_bytes(), 1));
}

#[test]
fn matches_that_part_on_a_known_difference_are_explained() {
    // A nullable loop. ru-re2 takes the empty match
    // at 0, and RE2 takes the `a`.
    assert!(explains_matches(r"((?:^*|a*)*)", b"ab", 2));
}

#[test]
fn allowed_match_difference_still_requires_exact_rewrites() {
    let pattern = r"((?:^*|a*)*)";
    let text = b"ab";
    let options = Options::default();
    let re2 = Re2::new(pattern).unwrap();
    let ours = Regex::new(pattern.as_bytes(), &options).unwrap();
    let subject = Subject {
        pattern,
        text,
        options: &options,
        string: false,
        unicode: &Unicode16::new(pattern, &options),
        go: &Go::new(pattern, &options),
    };
    let first = ours.search(text, 0..text.len(), crate::input::Anchor::Unanchored, 2);
    let extract = |found, output: &[u8]| {
        subject.explains_extract(&re2, br"<\1>", &(found, output.to_vec()), (&first, 2))
    };
    assert!(extract(true, b"<>"));
    assert!(!extract(true, b"<!>"));
    assert!(!extract(false, b"<>"));
    let global = |output: &[u8], count| {
        ours.explains_global_replace(&subject, &re2, b"-", (output, count), 2)
    };
    assert!(global(b"-a-b-", 3));
    assert!(!global(b"-a-b!", 3));
    assert!(!global(b"-a-b-", 2));
}

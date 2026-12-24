// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Check that the harness ignores Go results that depend on Unicode 17
//! class membership or case mappings.

use super::explains;
use crate::go::Go;
use crate::input::{Anchor, Options};

/// A Latin case pair that is new in Unicode 17.0.0. RE2 and ru-re2 treat it
/// as unassigned.
const NEW_UPPER: &str = "\u{A7CE}";
const NEW_LOWER: &str = "\u{A7CF}";

#[test]
fn go_abstains_on_new_code_points() {
    let options = Options::default();
    let folding = Options {
        case_insensitive: true,
        ..Options::default()
    };
    for (pattern, options, text) in [
        (r"\pL", options, NEW_UPPER),
        (r"\PL", options, NEW_UPPER),
        (r"[^\pL]", options, NEW_UPPER),
        (r"x\pL+", options, "x\u{A7CF}"),
        (r"\x{A7CE}", folding, NEW_LOWER),
        (r"(?i)\x{16EA0}", options, "\u{16EBB}"),
        (r"\p{Han}", options, "\u{323B0}"),
    ] {
        let go = Go::new(pattern, &options);
        let text = text.as_bytes();
        assert_eq!(
            go.search(text, 0..text.len(), Anchor::Unanchored),
            None,
            "{pattern}"
        );
        assert_eq!(go.matches(text), None, "{pattern}");
    }
}

#[test]
fn go_answers_elsewhere() {
    let options = Options::default();
    // Go still answers for old code points with the same pattern, and for new
    // code points under a pattern that reads no tables.
    for (pattern, text, found) in [
        (r"\pL", "a", Some(0..1)),
        (r"\pL", "\u{378}", None),
        (r"(?i)k", "\u{212A}", Some(0..3)),
        (".", NEW_UPPER, Some(0..3)),
        (r"\x{A7CE}", NEW_UPPER, Some(0..3)),
        (r"\x{A7CE}", NEW_LOWER, None),
    ] {
        let go = Go::new(pattern, &options);
        let text = text.as_bytes();
        let answer = go.search(text, 0..text.len(), Anchor::Unanchored);
        assert_eq!(
            answer,
            Some(found.map(|span| vec![Some(span)])),
            "{pattern}"
        );
    }
}

/// A bug the comparison must catch. A ru-re2 that put U+A7CE in `\pL` would
/// give Go's answer, and no oracle accepts it.
#[test]
fn class_bug_on_new_code_points_fails() {
    let text = NEW_UPPER;
    let search = (0..text.len(), Anchor::Unanchored);
    assert!(!explains(r"\pL", text, search.clone(), &[(0, 3)], false));
    assert!(!explains(r"[\pL]", text, search.clone(), &[(0, 3)], false));
    assert!(!explains(r"\PL", text, search.clone(), &[], false));
    // The correct answers are accepted.
    assert!(explains(r"\pL", text, search.clone(), &[], false));
    assert!(explains(r"\PL", text, search, &[(0, 3)], false));
}

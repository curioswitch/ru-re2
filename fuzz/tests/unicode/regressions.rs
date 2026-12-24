// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Regression tests for rewrites that changed how RE2 reads a pattern:
//!
//! - An empty `\Q\E` dropped before a repetition.
//! - An empty Unicode set in a bracket expression joined its neighbours into
//!   a range or a POSIX class.
//! - An octal digit was written after a short octal escape.
//! - Capture names, which no longer depend on the Unicode tables.

use super::common::{re2, re2_find, re2_rewrite};
use re2_unicode16::{Options, Rewritten, rewrite};

const FOLD: Options = Options {
    case_insensitive: true,
    dot_nl: false,
    never_nl: false,
    never_capture: false,
    literal: false,
};

const NEVER_NL: Options = Options {
    never_nl: true,
    ..FOLD
};

/// Check the rewritten syntax and its effect on ASCII matches in RE2.
fn agree(pattern: &str, options: Options, expected: &str, texts: &[&str]) -> Rewritten {
    let rewritten = rewrite(pattern, &options).expect("rewrites");
    assert!(
        rewritten.pattern.contains(expected),
        "{pattern:?}: {}",
        rewritten.pattern
    );
    let original = re2(pattern, options).expect("RE2 compiles the original");
    let theirs = re2_rewrite(pattern, options);
    for text in texts
        .iter()
        .flat_map(|text| [(*text).to_owned(), format!("{text}a")])
    {
        let text = text.as_bytes();
        let found = re2_find(&theirs, text);
        if text.is_ascii() {
            assert_eq!(found, re2_find(&original, text), "{pattern:?} on {text:?}");
        }
    }
    rewritten
}

/// An empty `\Q\E` is a token to RE2: a repetition after it applies to the
/// repetition before it, and is not stacked on it.
#[test]
fn empty_quote_is_kept() {
    let none = Options::default();
    let texts = [
        "",
        "a",
        "aa",
        "aaa",
        "\u{19B}",
        "\u{19B}a",
        "\u{19B}aa",
        "\u{3B1}aa",
    ];
    for (pattern, options, expected) in [
        ("\u{19B}a*\\Q\\E?", FOLD, r"a*\Q\E?"),
        ("\u{19B}a{2}\\Q\\E?", FOLD, r"a{2}\Q\E?"),
        ("\u{19B}a*\\Q\\E*", FOLD, r"a*\Q\E*"),
        ("\u{19B}a+\\Q\\E{2}", FOLD, r"a+\Q\E{2}"),
        (r"\p{Greek}a*\Q\E?", none, r"a*\Q\E?"),
        (r"\pLa*\Q\E*", none, r"a*\Q\E*"),
        (r"\pLa*\Q\E\Q\E+", none, r"a*\Q\E\Q\E+"),
        (r"\pLa*\Q", none, r"a*\Q\E"),
    ] {
        let rewritten = agree(pattern, options, expected, &texts);
        assert!(!rewritten.is_identity(), "{pattern:?}");
    }
}

/// An empty set (`\P{Any}`, `\p{^Any}`) in a bracket expression is written
/// `\P{Any}`, which RE2 reads as the same set: a `-` after it starts its
/// own item, and does not make a range with the item before.
#[test]
fn empty_set_is_kept() {
    let none = Options::default();
    let texts = ["a", "m", "z", "-", ".", "\n", "\u{264}", "\u{A7CB}", "B"];
    for (pattern, options, expected, identity) in [
        (r"[a\P{Any}-z]", none, r"[a\P{Any}-z]", true),
        (r"[a\p{^Any}-z]", FOLD, r"[a\p{^Any}-z]", true),
        (r"[a\P{Any}\P{Any}-z]", none, r"[a\P{Any}\P{Any}-z]", true),
        (r"[a\P{Any}--z]", none, r"[a\P{Any}--z]", true),
        (r"[a\P{Any}-]", none, r"[a\P{Any}-]", true),
        (r"[\p{Zl}\P{Any}-a]", none, r"[\x{2028}\P{Any}-a]", false),
        (r"[^a\p{^Any}-z]\pL", none, r"[^a\P{Any}-z][", false),
        (
            "\\p{Lu}(?P<n>)[\u{264}\\P{Any}--]",
            FOLD,
            r"\x{A7CB}\P{Any}--]",
            false,
        ),
        // A range that starts at `-` and whose folding changed is written out
        // as ranges.
        (r"[a\P{Any}--\x{19B}]", FOLD, r"[a\P{Any}\x{2D}-", false),
        // First in a bracket expression, or alone in one.
        (r"[\P{Any}a]", none, r"[\P{Any}a]", true),
        (r"[\P{Any}]a]", none, r"[\P{Any}]a]", true),
        (r"[\P{Any}]\pL", none, r"[\P{Any}][", false),
        (r"[^\P{Any}]\pL", none, r"[^\P{Any}][", false),
        (r"[^\p{^Any}]\pL", NEVER_NL, r"[^\P{Any}][", false),
        (r"[\P{Any}\pL]", none, r"[\P{Any}A-Z", false),
        (r"\P{Any}|\pL", none, r"\P{Any}|[", false),
    ] {
        let rewritten = agree(pattern, options, expected, &texts);
        assert_eq!(rewritten.is_identity(), identity, "{pattern:?}");
        assert!(identity || rewritten.rules.unicode_version, "{pattern:?}");
    }
    for pattern in [r"[\P{Any}]", r"\P{Any}", r"[^\p{^Any}]", r"[\PC\P{Any}]"] {
        let rewritten = rewrite(pattern, &FOLD).expect("rewrites");
        assert!(!rewritten.rules.unicode_version, "{pattern:?}");
    }
}

/// An empty set must not join a `[` item, or a `[:name:` run of items, with
/// what comes after it into a POSIX class.
#[test]
fn empty_set_does_not_make_posix_class() {
    let none = Options::default();
    let texts = ["a", "b", ":", "]", ":]", "[", "x", "\u{3B1}", "\u{3B1}b"];
    for (pattern, options, expected) in [
        (r"[a[\P{Any}:alpha:]]", none, r"[a[\P{Any}:alpha:]]"),
        (r"[[:alpha:\P{Any}]]", none, r"[[:alpha:\P{Any}]]"),
        (r"[[:x:\P{Any}]", none, r"[[:x:\P{Any}]"),
        (r"[^:[\P{Any}:alpha:]", FOLD, r"[^:[\P{Any}:alpha:]"),
        (
            r"\p{Greek}[a[\P{Any}:alpha:]]",
            none,
            r"][a[\P{Any}:alpha:]]",
        ),
        (
            r"[[:alpha:\p{^Any}]]\p{Greek}",
            none,
            r"[[:alpha:\P{Any}]][",
        ),
        (r"[[:x:\P{Any}]\p{Greek}", FOLD, r"[[:x:\P{Any}]["),
        (r"[[\p{Greek}:alpha:]]", none, r"[[\x{370}-"),
    ] {
        agree(pattern, options, expected, &texts);
    }
}

/// An octal escape of fewer than 3 digits in a bracket expression is not
/// extended by an octal digit written after it.
#[test]
fn octal_escape_is_not_extended() {
    let none = Options::default();
    let texts = [
        "\0", "\u{1}", "\u{7}", "\u{8}", "\n", "0", "1", "5", "7", "8", "?", "\u{660}", "\u{19B}",
        "\u{A7DC}",
    ];
    for (pattern, options, expected) in [
        (r"[\0\p{Nd}]", none, r"[\0\x{30}-9"),
        (r"[^\0\p{Nd}]", none, r"[^\0\x{30}-9"),
        (r"[\01\p{N}]", none, r"[\01\x{30}-9"),
        (r"[\00\p{N}]", none, r"[\00\x{30}-9"),
        (r"[\0-\01\p{N}]", none, r"[\0-\01\x{30}-9"),
        (r"[\0\x31-\x{19B}]", FOLD, r"[\0\x{31}-"),
        (r"[\0\P{Any}1]\pL", none, r"[\0\P{Any}1]["),
        (r"[\07\P{Any}7]\pL", none, r"[\07\P{Any}7]["),
        // A complete escape and an escaped backslash are not extended.
        (r"[\012\p{Nd}]", none, r"[\0120-9"),
        (r"[\\0\p{Nd}]", none, r"[\\00-9"),
        (r"[\x{30}\p{Nd}]", none, r"[\x{30}0-9"),
    ] {
        let rewritten = agree(pattern, options, expected, &texts);
        assert!(!rewritten.is_identity(), "{pattern:?}");
    }
}

/// A capture name alone does not require rewriting.
#[test]
fn capture_name_with_new_letter_is_re2_s_error() {
    for pattern in [
        "(?P<a\u{1C89}>x)",
        "(?<a\u{897}>x)",
        "(?P<\u{1C89}>x)(\\pL)",
    ] {
        let rewritten = rewrite(pattern, &Options::default()).expect("rewrites");
        // Only the class makes this `unicode_version`.
        let class = pattern.contains("\\pL");
        assert_eq!(rewritten.rules.unicode_version, class, "{pattern:?}");
        re2(pattern, Options::default()).expect_err(pattern);
    }
    let only_name = rewrite("(?P<a\u{1C89}>x)", &Options::default()).expect("rewrites");
    assert!(only_name.is_identity());
    assert!(only_name.rules.is_empty());
    for pattern in ["(?P<a\u{19B}>x)", "(?P<a\u{1171E}>x)", "(?P<a\u{2427}>x)"] {
        let rewritten = rewrite(pattern, &FOLD).expect("rewrites");
        assert!(rewritten.rules.is_empty(), "{pattern:?}");
    }
}

/// For a name with each code point of the Unicode changes and their
/// neighbours, the rewrite is the original with no rule.
#[test]
fn capture_names_with_changed_code_points_are_no_rule() {
    let points = re2_unicode16::unicode_changes().flat_map(|range| {
        let (lo, hi) = (range.start().saturating_sub(1), range.end() + 1);
        lo..=hi
    });
    for c in points.filter_map(char::from_u32).filter(|&c| c != '>') {
        let pattern = format!("(?P<a{c}>x)");
        let rewritten = rewrite(&pattern, &Options::default()).expect("rewrites");
        assert!(rewritten.is_identity(), "{pattern:?}");
        assert!(rewritten.rules.is_empty(), "{pattern:?}");
    }
}

// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

use super::translate;
use super::unicode_groups::UNICODE_GROUPS;

fn translate(pattern: &str) -> Result<String, String> {
    translate::translate(pattern, translate::Options::default()).map_err(|error| error.to_string())
}

fn compile(pattern: &str) -> Result<regex::bytes::Regex, String> {
    let translated = translate(pattern)?;
    regex::bytes::Regex::new(&translated).map_err(|error| format!("{translated}: {error}"))
}

#[test]
fn rewrites() {
    for (pattern, expected) in [
        (r"^\d+$", "^[0-9]+$"),
        (
            r"\D\w\W\s\S",
            r"[^0-9][0-9A-Za-z_][^0-9A-Za-z_][\t\n\f\r ][^\t\n\f\r ]",
        ),
        (r"\bfoo\B", r"(?-u:\b)foo(?-u:\B)"),
        (r"\Aa.\z", r"\Aa.\z"),
        // Classes.
        (r"[\d-z]", r"[[0-9]\-z]"),
        (r"[^\w\s]", r"[^[0-9A-Za-z_][\t\n\f\r ]]"),
        (r"[a\D]", "[[^0-9][a]]"),
        (r"[[:alpha:]\d[:^digit:]]", "[[:alpha:][0-9][:^digit:]]"),
        ("[[a]]", r"[\[a]\]"),
        ("[a&&b~~c]", r"[a\&\&b\~\~c]"),
        ("[]a]", r"[\]a]"),
        ("[^]a-c-]", r"[^\]a-c\-]"),
        (r"\x{D800}[\x{D7FF}-\x{E000}]", "[0&&1][\u{d7ff}-\u{e000}]"),
        // A range across the surrogates stays one range. A negated class
        // that contains U+D7FF and U+E000 in two ranges gets a range that
        // joins them. Both avoid a wrong negation in `regex-syntax`.
        (
            r"[a-\x{10FFFF}][\x{D7FF}-\x{D800}]",
            "[a-\u{10ffff}][\u{d7ff}]",
        ),
        (
            r"[^\x{D7FF}\x{E000}][^\x{D7FF}a]",
            "[^\u{d7ff}\u{e000}\u{d7ff}-\u{e000}][^\u{d7ff}a]",
        ),
        (
            r"[^\p{Co}\x{D7FF}][^\pL\x{E000}]",
            "[^\\p{Co}\u{d7ff}\u{d7ff}-\u{e000}][^\\p{L}\u{e000}]",
        ),
        // Literals.
        ("a{,3}b{1,2", r"a\{,3\}b\{1,2"),
        ("a{01}", r"a\{01\}"),
        (r"\Qa.b\E+", r"a\.b+"),
        (r"\012\x41\x{1F600}\0", "\nA\u{1f600}\0"),
        (r"\n\r\t\a\f\v", "\n\r\t\u{7}\u{c}\u{b}"),
        (r"\<a\>\_", "<a>_"),
        ("a-b#c&d~e", r"a\-b\#c\&d\~e"),
        // Unicode classes.
        (
            r"\pL\PL\p{^Greek}\P{^Greek}",
            r"\p{L}\P{L}\P{Greek}\p{Greek}",
        ),
        (r"\pC[\PC]", r"\p{C}[\P{C}]"),
        (r"\p{Cs}\P{Cs}\p{Any}", "[0&&1][^0&&1][^0&&1]"),
        (r"\P{Any}\p{^Any}\p{^Cs}", "[0&&1][0&&1][^0&&1]"),
        (r"[a\P{Cs}][^a\p{Any}]", "[[^0&&1][a]][^[^0&&1][a]]"),
        (r"[\pL\p{Cs}][^\p{Cs}]", r"[\p{L}[0&&1]][^[0&&1]]"),
        // Groups and flags.
        ("(?i)a(?s-m:b)(?)c(?ii-i)", "(?i)a(?s-m:b)c(?-i)"),
        ("a|b||", "a|b||"),
        // Repetition.
        ("a{2,3}?b*?c{4,}", "a{2,3}?b*?c{4,}"),
        ("a(?i)*b", "a*(?i)b"),
        ("a*(?i)+", "(?:a*)+(?i)"),
        (r"a+\Q\E?", "(?:a+)?"),
        ("(ab)(?i){2}", "(ab){2}(?i)"),
        // RE2 takes the greediness from the `U` flag where the operator is.
        ("a(?U)*b(?-U)+?c(?U)??", "a*?(?U)b+(?-U)c?(?U)"),
        ("a*(?U)+(?U:b)*", "(?:a*)+?(?U)(?U:b)*"),
    ] {
        assert_eq!(translate(pattern).as_deref(), Ok(expected), "{pattern}");
    }
}

#[test]
fn unicode_groups_are_sorted() {
    assert!(UNICODE_GROUPS.is_sorted());
}

/// `regex-syntax` negates a Unicode group itself. That is correct only while
/// no group contains U+D7FF and U+E000 in two ranges (see
/// `Translator::class`). This test checks each group that RE2 accepts, with
/// and without case folding. It also checks that `Co` is the only group that
/// contains one of the two characters without the other, as the translator
/// assumes.
#[test]
fn negated_groups_are_complements() {
    for name in UNICODE_GROUPS {
        for fold in ["", "(?i)"] {
            let holds = |pattern: &str, text: &str| {
                let regex = compile(pattern).unwrap_or_else(|error| panic!("{error}"));
                regex.is_match(text.as_bytes())
            };
            let group = format!(r"{fold}^\p{{{name}}}$");
            let edges = ["\u{d7ff}", "\u{e000}"].map(|text| (text, holds(&group, text)));
            assert_eq!(edges[0].1 != edges[1].1, name == "Co", "{group}");
            for (text, positive) in edges {
                for negated in [
                    format!(r"\P{{{name}}}"),
                    format!(r"\p{{^{name}}}"),
                    format!(r"[^\p{{{name}}}]"),
                ] {
                    let pattern = format!("{fold}^{negated}$");
                    assert_ne!(holds(&pattern, text), positive, "{pattern} on {text:?}");
                }
            }
        }
    }
}

/// The rewrite of a negated class that contains U+D7FF and U+E000 adds no
/// nesting level. It compiles at every nest limit where `[^ab]` compiles.
#[test]
fn edge_classes_nest_as_others() {
    let builds = |class: &str, limit| {
        let translated = translate(class).unwrap_or_else(|error| panic!("{error}"));
        regex::bytes::RegexBuilder::new(&translated)
            .nest_limit(limit)
            .build()
            .is_ok()
    };
    for (limit, expected) in [(1, false), (2, true)] {
        assert_eq!(builds("[^ab]", limit), expected, "[^ab] at {limit}");
        for class in [r"[^\x{D7FF}\x{E000}]", r"[^\p{Co}\x{D7FF}]"] {
            assert_eq!(builds(class, limit), expected, "{class} at {limit}");
        }
    }
}

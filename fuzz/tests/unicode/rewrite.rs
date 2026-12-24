// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Fast tests of the rewriter: identity, the scanner, the rules, errors, the
//! data it embeds.

use super::common::{re2, re2_find, re2_rewrite};
use re2_unicode16::{Options, Rules, rewrite};

const FOLD: Options = Options {
    case_insensitive: true,
    dot_nl: false,
    never_nl: false,
    never_capture: false,
    literal: false,
};

/// The rewrite of `pattern`, which RE2 must accept with the same groups as
/// the original.
fn rewritten(pattern: &str, options: Options) -> String {
    let rewritten =
        rewrite(pattern, &options).unwrap_or_else(|error| panic!("rewrite {pattern:?}: {error}"));
    let original = re2(pattern, options).expect("RE2 compiles the original");
    let result = re2(&rewritten.pattern, rewritten.options).expect("RE2 compiles the rewrite");
    assert_eq!(
        result.number_of_capturing_groups(),
        original.number_of_capturing_groups(),
        "{pattern:?}"
    );
    assert_eq!(
        result.named_capturing_groups(),
        original.named_capturing_groups(),
        "{pattern:?}"
    );
    rewritten.pattern
}

#[test]
fn identity() {
    let anywhere = [
        "",
        "abc",
        r"a.b\C\d\s\w\D\S\W\b\B\A\z^$",
        r"[[:alpha:]][[:^word:]]",
        r"(?i)abc[a-z]\x{212A}k\x{17F}[\x{100}-\x{18F}]",
        r"(?P<name>a)(?<other>b)(?:c)(?i:d)(?-i)e",
        r"\Qa.b\E*\Q(",
        r"[]a][^]a][a-][-a][\x{100}-\x{18F}]",
        r"a{2,3}?b{2}c{,3}{",
        r"(?i)\Q.\E(?i:a)|b*",
    ];
    let without_folding = [
        "\u{19B}\u{264}\u{1C89}[\u{19B}-\u{264}]",
        r"\x{19B}\633[\x{19B}]\Q\x{19B}\E",
        r"(?-i)\x{19B}",
    ];
    let options = [
        Options::default(),
        Options {
            never_nl: true,
            dot_nl: true,
            never_capture: true,
            ..Options::default()
        },
        Options {
            never_nl: true,
            ..FOLD
        },
        Options {
            literal: true,
            ..FOLD
        },
    ];
    for options in options {
        for pattern in anywhere.iter().chain(&without_folding) {
            let result = rewrite(pattern, &options).expect("rewrites");
            let changes = if options.literal {
                pattern.contains('\u{19B}')
            } else {
                without_folding.contains(pattern) && !pattern.starts_with("(?-i)")
            };
            if options.case_insensitive && changes {
                assert!(!result.is_identity(), "{pattern:?} {options:?}");
                continue;
            }
            assert!(result.is_identity(), "{pattern:?} {options:?}: {result:?}");
            assert_eq!(result.pattern, *pattern);
            assert_eq!(result.options, options);
        }
    }
}

#[test]
fn unicode_escapes() {
    let cases = [
        (r"\pL", Options::default(), "["),
        (r"\p{Greek}", Options::default(), "[\\x{370}-\\x{373}"),
        (r"\P{Greek}", Options::default(), "[\\x{0}-\\x{36F}"),
        (r"\p{^Greek}", Options::default(), "[\\x{0}-\\x{36F}"),
        (r"\P{^Greek}", Options::default(), "[\\x{370}-\\x{373}"),
        (r"[\p{Greek}]", Options::default(), "[\\x{370}-\\x{373}"),
        (r"[^\p{Greek}]", Options::default(), "[^\\x{370}-\\x{373}"),
        (r"\p{Any}", Options::default(), "[\\x{0}-\\x{10FFFF}]"),
        (r"\P{Any}", Options::default(), r"\P{Any}"),
        (r"a\p{^Any}", Options::default(), r"a\p{^Any}"),
        (r"[a\P{Any}]", Options::default(), r"[a\P{Any}]"),
        (r"[\P{Any}]", Options::default(), r"[\P{Any}]"),
        (r"[^\P{Any}a]", Options::default(), r"[^\P{Any}a]"),
        (r"[\p{^Any}\pN]", Options::default(), r"[\P{Any}0-9"),
    ];
    for (pattern, options, prefix) in cases {
        let result = rewritten(pattern, options);
        assert!(result.starts_with(prefix), "{pattern:?}: {result}");
    }
}

#[test]
fn fold_changed_atoms() {
    let cases = [
        (r"\x{19B}", r"[\x{19B}\x{A7DC}]"),
        ("\u{19B}", r"[\x{19B}\x{A7DC}]"),
        (r"\633", r"[\x{19B}\x{A7DC}]"),
        (r"\x{A7DC}+", r"[\x{19B}\x{A7DC}]+"),
        (r"a\x{264}b", r"a[\x{264}\x{A7CB}]b"),
        (r"\x{1C89}", r"[\x{1C89}-\x{1C8A}]"),
        (r"[\x{19B}]", r"[\x{19B}\x{A7DC}]"),
        (r"[^\x{19B}a]", r"[^\x{19B}\x{A7DC}a]"),
        (r"[\x{190}-\x{19B}]", r"[\x{190}-\x{19B}"),
        ("\\Qa\u{19B}b\\E", "\\Qa\\E[\\x{19B}\\x{A7DC}]\\Qb\\E"),
        ("\\Q\u{19B}\\E*", r"[\x{19B}\x{A7DC}]*"),
        ("\\Qa\u{19B}", r"\Qa\E[\x{19B}\x{A7DC}]"),
        ("\\Q\u{19B}", r"[\x{19B}\x{A7DC}]"),
        ("\\Q\\\u{19B}\\E", r"\Q\\E[\x{19B}\x{A7DC}]"),
    ];
    for (pattern, expected) in cases {
        let result = rewrite(pattern, &FOLD).expect("rewrites");
        assert!(
            result.pattern.starts_with(expected),
            "{pattern:?}: {}",
            result.pattern
        );
        assert_eq!(
            result.rules,
            Rules {
                unassigned_c: false,
                unicode_version: true
            },
            "{pattern:?}"
        );
    }
}

#[test]
fn fold_scope() {
    let changed = r"[\x{19B}\x{A7DC}]";
    let cases = [
        (r"(?i)\x{19B}", format!("(?i){changed}")),
        (r"(?i:\x{19B})\x{19B}", format!(r"(?i:{changed})\x{{19B}}")),
        (
            r"((?i)\x{19B})\x{19B}",
            format!(r"((?i){changed})\x{{19B}}"),
        ),
        (r"(?i)a|\x{19B}", format!(r"(?i)a|{changed}")),
        (r"a|(?i)b|\x{19B}", format!(r"a|(?i)b|{changed}")),
        (r"(?i)(?-i)\x{19B}", r"(?i)(?-i)\x{19B}".into()),
        (
            r"(?i)(?-i:\x{19B})\x{19B}",
            format!(r"(?i)(?-i:\x{{19B}}){changed}"),
        ),
        (r"(?i)(?P<n>\x{19B})", format!("(?i)(?P<n>{changed})")),
        (
            r"(?i)(?<n>(?-i)\x{19B})\x{19B}",
            format!(r"(?i)(?<n>(?-i)\x{{19B}}){changed}"),
        ),
        (r"(?si-m)\x{19B}", format!("(?si-m){changed}")),
        (
            r"(?i)[[:alpha:]\x{19B}]",
            format!(r"(?i)[[:alpha:]{}]", &changed[1..changed.len() - 1]),
        ),
    ];
    for (pattern, expected) in cases {
        assert_eq!(
            rewritten(pattern, Options::default()),
            expected,
            "{pattern:?}"
        );
    }
}

#[test]
fn class_edges() {
    let greek_first = r"\x{370}-\x{373}";
    let cases = [
        // A `-` after an inlined set must not make a range with its last
        // code point.
        (r"[\p{Greek}-a]", r"\x{1D200}-\x{1D245}-a]"),
        (r"[\p{Zl}-a]", r"[\x{2028}-\x{2028}-a]"),
        (r"[\p{Zl}\-a]", r"[\x{2028}\-a]"),
        (r"[\p{Zl}a-]", r"[\x{2028}a-]"),
        (r"[\p{Greek}-]", r"\x{1D245}-]"),
        (r"[]\p{Greek}]", r"[]\x{370}"),
        (r"[^]\p{Greek}]", r"[^]\x{370}"),
        (r"[\]\p{Greek}\[]", r"[\]\x{370}"),
        (r"[\p{Greek}\pN]", r"\x{1D245}0-9"),
        (r"[[:digit:]\p{Greek}]", r"[[:digit:]\x{370}"),
        (r"[a-\x{370}\p{Greek}]", r"[a-\x{370}\x{370}"),
    ];
    for (pattern, expected) in cases {
        let result = rewritten(pattern, Options::default());
        assert!(result.contains(expected), "{pattern:?}: {result}");
    }
    assert!(rewritten(r"[\p{Greek}]", Options::default()).starts_with(&format!("[{greek_first}")));
}

#[test]
fn repetitions_after_rewrites() {
    for (pattern, suffix) in [
        (r"\pL{2,3}", "]{2,3}"),
        (r"\pL*?", "]*?"),
        (r"\p{Greek}+", "]+"),
        (r"(?i)\x{19B}{2}", r"\x{A7DC}]{2}"),
        (r"[\pL]?", "]?"),
        (r"\pL{2}{", "]{2}{"),
    ] {
        let result = rewritten(pattern, Options::default());
        assert!(result.ends_with(suffix), "{pattern:?}: {result}");
    }
}

#[test]
fn literal_option() {
    let options = Options {
        literal: true,
        ..FOLD
    };
    let result = rewrite("a.\u{19B}\n(\\", &options).expect("rewrites");
    assert_eq!(result.pattern, "a\\.[\\x{19B}\\x{A7DC}]\\x{A}\\(\\\\");
    assert!(!result.options.literal && result.options.case_insensitive);
    let unchanged = rewrite(
        "a.\u{19B}",
        &Options {
            literal: true,
            ..Options::default()
        },
    )
    .expect("rewrites");
    assert!(unchanged.is_identity());
    assert!(unchanged.options.literal);
    let text = "xA.\u{A7DC}\n(\\y".as_bytes();
    let regex = re2_rewrite("a.\u{19B}\n(\\", options);
    assert_eq!(re2_find(&regex, text), Some(vec![Some(1..9)]));
}

#[test]
fn rules() {
    let c = Rules {
        unassigned_c: true,
        unicode_version: false,
    };
    let version = Rules {
        unassigned_c: false,
        unicode_version: true,
    };
    let both = Rules {
        unassigned_c: true,
        unicode_version: true,
    };
    for (pattern, options, rules) in [
        (r"\pC", Options::default(), c),
        (r"[\P{^C}]", Options::default(), c),
        (r"\p{Cc}", Options::default(), version),
        (r"\pC\pL", Options::default(), both),
        (r"\pC\x{19B}", FOLD, both),
        (r"\pC\x{19B}", Options::default(), c),
        (r"abc", FOLD, Rules::default()),
    ] {
        assert_eq!(
            rewrite(pattern, &options).expect("rewrites").rules,
            rules,
            "{pattern:?}"
        );
    }
}

#[test]
fn errors() {
    for pattern in [
        r"\p{Foo}",
        r"\pX",
        r"\p{",
        r"\p",
        r"[\p{Greek}",
        r"[a",
        r"(a",
        r"a)",
        r"(?=a)",
        r"(?<!a)",
        r"(?P=n)",
        r"(?x)",
        r"(?i-)",
        r"(?--i)",
        r"(?P<n",
        r"\8",
        r"\1",
        r"\q",
        r"\x{110000}",
        r"\x{}",
        r"\xG0",
        r"[z-a]",
        r"[[:foo:]]",
        r"\E",
    ] {
        assert!(
            rewrite(pattern, &Options::default()).is_err(),
            "{pattern:?}"
        );
        assert!(re2(pattern, Options::default()).is_err(), "{pattern:?}");
    }
}

#[test]
fn group_names_match_re2() {
    let source = std::fs::read_to_string(format!(
        "{}/re2/unicode_groups.cc",
        re2_oracle::RE2_SOURCE_DIR
    ))
    .expect("RE2's unicode_groups.cc");
    let mut names: Vec<_> = source
        .lines()
        .filter_map(|line| line.strip_prefix("\t{ \""))
        .map(|rest| rest.split('"').next().expect("a name"))
        .collect();
    names.push("Any");
    assert_eq!(
        re2_unicode16::unicode_group_names().collect::<Vec<_>>(),
        names
    );
    for name in names {
        let set = re2_unicode16::unicode_group(name).unwrap_or_else(|| panic!("{name}"));
        assert!(!set.is_empty(), "{name}");
        assert!(
            re2(&format!(r"\p{{{name}}}"), Options::default()).is_ok(),
            "{name}"
        );
    }
    assert!(re2_unicode16::unicode_group("Foo").is_none());
}

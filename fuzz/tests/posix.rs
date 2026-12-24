// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Compares `posix_syntax`, `longest_match` and the options that depend on
//! them with RE2 on generated patterns, for the bindings and the Rust API. The
//! fuzz targets vary the same options, but need libFuzzer and more time.

use std::ops::Range;
use std::thread;

use re2_oracle::Regex as Re2;
use ru_re2::__re2::{self, Encoding, Engine, Options, SlotBuf};
use ru_re2::{RegexBuilder, bytes};
use ru_re2_fuzz::Spans;
use ru_re2_fuzz::input::ANCHORS;
use ru_re2_fuzz::oracle::re2_anchor;

/// `SplitMix64`, so that every run checks the same cases.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).expect("less than n")
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

const ATOMS: &[&str] = &[
    "a",
    "b",
    "é",
    ".",
    "^",
    "$",
    r"\n",
    "[ab]",
    "[^a]",
    "[b-]",
    "[[:alpha:]]",
    "[[:^space:]]",
];
const OPERATORS: &[&str] = &[
    "*", "+", "?", "{2}", "{1,2}", "{1,}", "**", "*?", "+*", "{2}?", "?{2}",
];

/// Syntax that depends on the options, and parts that are often invalid.
const TOKENS: &[&str] = &[
    "a",
    "b",
    "(",
    ")",
    "|",
    "*",
    "+",
    "?",
    "{2}",
    "{1001}",
    "(?:",
    "(?i)",
    "(?P<n>",
    "(?",
    r"\d",
    r"\D",
    r"\s",
    r"\W",
    r"\b",
    r"\B",
    r"\A",
    r"\z",
    r"\pL",
    r"\p{Greek}",
    r"\Q",
    r"\E",
    r"\8",
    r"\101",
    r"\x61",
    r"\",
    "[",
    "]",
    "-",
    "[a-b-c]",
    "[a-",
    "[a-]",
    "[-a]",
    "[[:alpha:]-z]",
    r"[\d-a]",
    r"[\w]",
    r"[\pL]",
    r"[^\S]",
    "[]a]",
    "[é-é-é]",
];

fn structured(random: &mut Random, depth: usize) -> String {
    if depth == 0 || random.one_in(4) {
        return random.pick(ATOMS).to_owned();
    }
    let first = structured(random, depth - 1);
    match random.below(4) {
        0 => first + &structured(random, depth - 1),
        1 => format!("({first}|{})", structured(random, depth - 1)),
        2 => format!("({first})"),
        _ => format!("({first}){}", random.pick(OPERATORS)),
    }
}

fn options(random: &mut Random) -> Options {
    Options {
        posix_syntax: !random.one_in(3),
        longest_match: !random.one_in(3),
        perl_classes: random.one_in(2),
        word_boundary: random.one_in(2),
        one_line: random.one_in(2),
        encoding: if random.one_in(4) {
            Encoding::Latin1
        } else {
            Encoding::Utf8
        },
        literal: random.one_in(16),
        never_nl: random.one_in(6),
        dot_nl: random.one_in(3),
        never_capture: random.one_in(6),
        case_sensitive: !random.one_in(3),
        ..Options::default()
    }
}

fn re2_options(options: &Options) -> re2_oracle::Options {
    re2_oracle::Options {
        case_sensitive: options.case_sensitive,
        dot_nl: options.dot_nl,
        never_nl: options.never_nl,
        never_capture: options.never_capture,
        literal: options.literal,
        latin1: options.encoding == Encoding::Latin1,
        posix_syntax: options.posix_syntax,
        longest_match: options.longest_match,
        perl_classes: options.perl_classes,
        word_boundary: options.word_boundary,
        one_line: options.one_line,
        max_mem: None,
    }
}

fn search(
    engine: &Engine,
    text: &str,
    range: Range<usize>,
    anchor: __re2::Anchor,
    groups: usize,
) -> Option<Spans> {
    let mut slots = SlotBuf::new(2 * groups);
    engine
        .search_slot_buf(text.as_bytes(), range, anchor, &mut slots)
        .then(|| {
            (0..groups)
                .map(|i| Some(slots.get(2 * i)?..slots.get(2 * i + 1)?))
                .collect()
        })
}

fn text(random: &mut Random) -> String {
    (0..random.below(8))
        .map(|_| random.pick(&["a", "a", "b", "b", "\n", "é", "B"]))
        .collect()
}

/// Compares the searches of one compiled pattern on random texts and ranges.
/// The ranges start and end between characters.
fn check_searches(random: &mut Random, re2: &Re2, engine: &Engine, context: &str) {
    let groups = engine.group_count();
    assert_eq!(groups, re2.number_of_capturing_groups() + 1, "{context}");
    for _ in 0..6 {
        let text = text(random);
        let ends: Vec<_> = (0..=text.len())
            .filter(|&at| text.is_char_boundary(at))
            .collect();
        let (i, j) = (random.below(ends.len()), random.below(ends.len()));
        for range in [0..text.len(), ends[i.min(j)]..ends[i.max(j)]] {
            for anchor in ANCHORS {
                let context = format!("{context} on {text:?} {range:?} {anchor:?}");
                let (start, end) = (range.start, range.end);
                let theirs = re2.match_spans(text.as_bytes(), start, end, re2_anchor(anchor));
                let found = search(engine, &text, range.clone(), anchor, groups);
                assert_eq!(found, theirs, "{context}");
                for groups in 0..groups {
                    let cut = search(engine, &text, range.clone(), anchor, groups);
                    let expected = found.as_ref().map(|found| &found[..groups]);
                    assert_eq!(cut.as_deref(), expected, "{context}, {groups} groups");
                }
            }
        }
    }
}

/// Sets the options of either Rust builder.
macro_rules! build {
    ($builder:expr, $options:expr) => {
        $builder
            .posix_syntax($options.posix_syntax)
            .perl_classes($options.perl_classes)
            .word_boundary($options.word_boundary)
            .one_line($options.one_line)
            .literal($options.literal)
            .never_nl($options.never_nl)
            .dot_matches_new_line($options.dot_nl)
            .never_capture($options.never_capture)
            .case_insensitive(!$options.case_sensitive)
    };
}

/// Finds all matches with RE2, by the rule of `GlobalReplace`. An empty match
/// right after the previous match does not count, and the search then moves on
/// by one character, or by one byte with Latin-1 and inside a character.
fn all_matches(re2: &Re2, text: &str, latin1: bool) -> Vec<Spans> {
    let mut found = Vec::new();
    let (mut at, mut last) = (0, None);
    while at <= text.len() {
        let anchor = re2_anchor(__re2::Anchor::Unanchored);
        let Some(spans) = re2.match_spans(text.as_bytes(), at, text.len(), anchor) else {
            break;
        };
        let whole = spans[0].clone().expect("the whole match");
        if whole.is_empty() && last == Some(whole.end) {
            let rest = text.get(at..).filter(|_| !latin1).unwrap_or_default();
            at += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        }
        at = whole.end;
        last = Some(whole.end);
        found.push(spans);
    }
    found
}

/// Compares the Rust API with RE2, or its error with RE2's error.
fn check_rust(
    random: &mut Random,
    pattern: &str,
    options: &Options,
    re2: Result<&Re2, &re2_oracle::Error>,
) {
    let context = format!("{pattern:?} with {options:?}");
    let latin1 = options.encoding == Encoding::Latin1;
    let mut bytes = bytes::RegexBuilder::new(pattern);
    build!(bytes, options).latin1(latin1);
    let mut string = RegexBuilder::new(pattern);
    build!(string, options);
    macro_rules! check {
        ($re:expr, $text:ident => $input:expr) => {
            match (re2, $re) {
                (Ok(re2), Ok(re)) => {
                    for _ in 0..4 {
                        let $text = text(random);
                        let context = format!("{context} on {:?}", $text);
                        let expected = all_matches(re2, &$text, latin1);
                        let found: Vec<Spans> = re
                            .captures_iter($input)
                            .map(|c| c.iter().map(|m| m.map(|m| m.range())).collect())
                            .collect();
                        assert_eq!(found, expected, "{context}");
                        let whole = expected.iter().map(|spans| spans[0].clone().unwrap());
                        assert!(
                            re.find_iter($input).map(|m| m.range()).eq(whole),
                            "{context}"
                        );
                        assert_eq!(re.is_match($input), !expected.is_empty(), "{context}");
                    }
                }
                (re2, re) => {
                    let theirs = re2.err().map(|e| e.message().to_owned());
                    assert_eq!(re.err().map(|e| e.to_string()), theirs, "{context}");
                }
            }
        };
    }
    if options.longest_match {
        check!(bytes.build_longest(), text => text.as_bytes());
    } else {
        check!(bytes.build(), text => text.as_bytes());
    }
    // The `&str` type does not have Latin-1. RE2 can
    // match `\B` inside a character.
    if latin1 || pattern.contains(r"\B") {
        return;
    }
    if options.longest_match {
        check!(string.build_longest(), text => text.as_str());
    } else {
        check!(string.build(), text => text.as_str());
    }
}

#[test]
fn generated_patterns() {
    let workers = (1..=4).map(|seed| thread::spawn(move || check_patterns(Random(seed), 5_000)));
    let workers: Vec<_> = workers.collect();
    for worker in workers {
        let (compiled, rejected) = worker.join().expect("no mismatch");
        // Neither side of the comparison may become rare.
        assert!(
            compiled > 2_500 && rejected > 1_000,
            "{compiled} {rejected}"
        );
    }
}

/// Returns how many patterns compiled and how many both sides rejected.
fn check_patterns(mut random: Random, count: usize) -> (usize, usize) {
    let (mut compiled, mut rejected) = (0, 0);
    for _ in 0..count {
        let mut options = options(&mut random);
        let pattern = if random.one_in(3) {
            (0..=random.below(6)).map(|_| random.pick(TOKENS)).collect()
        } else {
            structured(&mut random, 4)
        };
        // RE2 keeps named groups under `never_capture`.
        options.never_capture &= options.posix_syntax || !pattern.contains("(?P<n>");
        let context = format!("{pattern:?} with {options:?}");
        let re2 = Re2::with_options(pattern.as_bytes(), &re2_options(&options));
        let ours = __re2::compile(pattern.as_bytes(), &options);
        // RE2 reads the UTF-8 bytes of a non-ASCII Latin-1 pattern as separate
        // characters. The Rust API takes characters and not bytes.
        if pattern.is_ascii() || options.encoding == Encoding::Utf8 {
            check_rust(&mut random, &pattern, &options, re2.as_ref());
        }
        match (re2, ours) {
            (Ok(re2), Ok(ours)) => {
                compiled += 1;
                check_searches(&mut random, &re2, &ours, &context);
            }
            (re2, ours) => {
                rejected += 1;
                let theirs = re2.err().map(|e| (e.code(), e.message().to_owned()));
                let ours = ours.err().map(|e| {
                    let message = String::from_utf8_lossy(e.message()).into_owned();
                    (e.code() as i32, message)
                });
                assert_eq!(ours, theirs, "{context}");
            }
        }
    }
    (compiled, rejected)
}

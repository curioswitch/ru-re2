// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Compare which patterns compile and whether they match.
//! Check the original verdict and error message even for large patterns.
//! For matching, use the same Unicode reference and Go oracle as the other
//! targets. Latin-1 interprets each byte of both inputs as a character.
//! The first byte selects POSIX syntax, its related options and the
//! leftmost-longest match.

#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use ru_re2_fuzz::Go;
use ru_re2_fuzz::differences;
use ru_re2_fuzz::go::{undocumented, verdict_accepted};
use ru_re2_fuzz::input::{Anchor, Options};
use ru_re2_fuzz::oracle::{build_bytes, re2_anchor, re2_compile, too_large};
use ru_re2_fuzz::unicode::Unicode16;

#[derive(Arbitrary, Debug)]
struct Input<'a> {
    options: u8,
    pattern: &'a str,
    text: &'a str,
}

/// Returns whether both engines compiled the pattern.
fn compare(pattern: &str, text: &str, options: Options) -> bool {
    let unicode = Unicode16::new(pattern, &options);
    let go = Go::new(pattern, &options);
    let re2 = re2_compile(&unicode);
    let ours = build_bytes(pattern, &options);
    let (Ok(re2), Ok(ours)) = (&re2, &ours) else {
        let re2 = re2.as_ref().map(|_| ()).map_err(re2_oracle::Error::message);
        let ours = ours.as_ref().map(|_| ()).map_err(ToString::to_string);
        let ours = ours.as_ref().copied().map_err(String::as_str);
        if !differences::limits(re2, ours)
            && !verdict_accepted((pattern, &options), re2, ours, || go.verdict())
            && !ours.is_err_and(|error| {
                differences::latin1_paren_message(pattern, &options, re2, error)
            })
        {
            let note = undocumented(ours, &go.verdict());
            panic!(
                "compile{note}\tre2={re2:?}\tours={ours:?}\tpattern={pattern:?}\toptions={options:?}"
            );
        }
        return false;
    };
    if !too_large(re2) {
        let re2 = unicode.regex().unwrap_or(re2);
        let text = text.as_bytes();
        // Two unanchored searches may succeed on different parts of the text.
        for anchor in [Anchor::Unanchored, Anchor::Both] {
            let expected = re2.match_submatches(text, 0, text.len(), re2_anchor(anchor), 0);
            let expected = expected.is_some();
            let matched = ours.engine().is_match(text, 0..text.len(), anchor);
            if anchor == Anchor::Unanchored {
                assert_eq!(
                    ours.is_match(text),
                    matched,
                    "Rust and FFI disagree on {pattern:?} with {options:?} on {text:?}"
                );
            }
            if expected != matched {
                let go = go.search(text, 0..text.len(), anchor);
                assert!(
                    go.is_some_and(|spans| spans.is_some() == matched),
                    "match {anchor:?}\tre2={expected}\tours={matched}\tpattern={pattern:?}\ttext={text:?}\toptions={options:?}",
                );
            }
        }
    }
    true
}

fuzz_target!(|input: Input<'_>| {
    for latin1 in [false, true] {
        let options = Options {
            latin1,
            posix_syntax: input.options & 1 != 0,
            longest_match: input.options & 2 != 0,
            perl_classes: input.options & 4 != 0,
            word_boundary: input.options & 8 != 0,
            one_line: input.options & 16 != 0,
            ..Options::default()
        };
        let pattern = options
            .pattern(input.pattern.as_bytes())
            .expect("valid UTF-8");
        // The Rust API can anchor a search only in the pattern, and POSIX
        // syntax has no `\A` or `(?:`.
        if compare(&pattern, input.text, options) && !options.posix_syntax {
            compare(&format!(r"\A(?:{pattern})\z"), input.text, options);
        }
    }
});

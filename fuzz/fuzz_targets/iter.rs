// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Compare `find_iter` and `captures_iter` with the search loop used by
//! RE2's `GlobalReplace`. Compare complete sequences because a different
//! match end changes where the next search starts.
//!
//! For the C++ wrapper, check both the captured text and the remaining
//! input after each call to `Consume` or `FindAndConsume`.

#![no_main]

use libfuzzer_sys::fuzz_target;
use re2_oracle::Regex as Re2;
use ru_re2_fuzz::capi::Regex as Capi;
use ru_re2_fuzz::compare::{
    Subject, groups as cut_groups, loose_utf8_text, matches_on_boundaries, re2_matches, whole,
};
use ru_re2_fuzz::cpp::Cpp;
use ru_re2_fuzz::input::{Anchor, Input, too_expensive};
use ru_re2_fuzz::oracle::{re2_anchor, too_large};
use ru_re2_fuzz::unicode::Unicode16;
use ru_re2_fuzz::{Api, Context, Go, Spans, compile};

fuzz_target!(|data: &[u8]| {
    let Some(mut input) = Input::decode(data) else {
        return;
    };
    let (pattern, text) = (input.field(), input.field());
    let Some(pattern) = input.options.pattern(pattern) else {
        return;
    };
    let pattern = &*pattern;
    if too_expensive(pattern.as_bytes()) {
        return;
    }
    let context = Context {
        target: "iter",
        options: input.options,
        anchor: input.anchor,
        range: 0..text.len(),
        patterns: &[pattern],
        text,
        rewrite: None,
    };
    let unicode = Unicode16::new(pattern, &input.options);
    let go = Go::new(pattern, &input.options);
    let Some(compiled) = compile(&context, &unicode, &go) else {
        return;
    };
    if too_large(&compiled.re2) {
        return;
    }
    let reference = unicode.regex().unwrap_or(&compiled.re2);
    // `loose_utf8`: compare the bytes type on the masked text.
    let masked = loose_utf8_text(&context, &compiled.re2, &*compiled.bytes, &[]);
    let bytes_context = context.with_text(masked.as_deref().unwrap_or(text));
    let expected = re2_matches(reference, bytes_context.text, input.options.latin1);
    let re2 = (reference, &unicode, &go);
    check(&bytes_context, re2, &expected, &*compiled.bytes, false);
    check_cpp(&bytes_context, re2, (&compiled.capi, &compiled.cpp));
    if let Some(string) = &compiled.string
        && std::str::from_utf8(text).is_ok()
    {
        let expected = if text.is_ascii() {
            &expected
        } else {
            &matches_on_boundaries(reference, text)
        };
        check(&context, re2, expected, &**string, true);
    }
});

/// Compares one type's iterators with RE2's matches (`expected`). `re2` is
/// RE2's regex. `unicode` is the Unicode 16 oracle
/// for the pattern, and `go` is Go's regexp for it.
fn check(
    context: &Context<'_>,
    (re2, unicode, go): (&Re2, &Unicode16<'_>, &Go<'_>),
    expected: &[Spans],
    ours: &(impl Api + ?Sized),
    string: bool,
) {
    let (pattern, text, options) = (context.patterns[0], context.text, &context.options);
    let haystack = if string { "str" } else { "bytes" };
    let width = ours.groups() + 1;
    let subject = Subject {
        pattern,
        text,
        options,
        string,
        unicode,
        go,
    };
    let found = ours.find_iter(text);
    let captures = ours.captures_iter(text);
    let found_whole = whole(&captures);
    if found_whole != found {
        context.disagree(
            &format!("find_iter vs captures_iter ({haystack})"),
            &found,
            &found_whole,
        );
    }
    let expected_groups = expected
        .iter()
        .map(|spans| &spans[..width.min(spans.len())]);
    if !captures.iter().map(Vec::as_slice).eq(expected_groups)
        && !subject.explains_iter(re2, width, &captures)
    {
        context.disagree(&format!("captures_iter ({haystack})"), &expected, &captures);
    }
}

/// Compares RE2's `FindAndConsume` and `Consume` loops over the text with
/// the C++ wrapper's (`cpp`). `re2` is RE2's regex.
/// Each call is RE2's `Match` on what is left, taken as its own text,
/// unanchored or anchored at the start, here with a `StringPiece` for each
/// group.
///
/// A loop stops at a call that fails or consumes nothing. A call
/// that differs must give the C ABI's (`capi`) answer to that search, and
/// the difference must be explained as the `search` target explains one.
fn check_cpp(
    context: &Context<'_>,
    (re2, unicode, go): (&Re2, &Unicode16<'_>, &Go<'_>),
    (capi, cpp): (&Capi, &Cpp),
) {
    let (pattern, text, options) = (context.patterns[0], context.text, &context.options);
    let width = capi.groups() + 1;
    // What a call reports is the bytes consumed, as group 0, and the groups.
    let consumed = |spans: Option<Spans>| {
        let mut spans = cut_groups(spans, width)?;
        if let Some(whole) = &mut spans[0] {
            whole.start = 0;
        }
        Some(spans)
    };
    for (find, anchor) in [(true, Anchor::Unanchored), (false, Anchor::Start)] {
        let mut at = 0;
        loop {
            let rest = &text[at..];
            let found = cpp.consume(rest, find);
            let found = consumed(
                found.map(|(end, spans)| [Some(0..end)].into_iter().chain(spans).collect()),
            );
            let expected = re2.match_spans(rest, 0, rest.len(), re2_anchor(anchor));
            let expected = consumed(expected);
            if found != expected {
                let ours = cut_groups(
                    capi.search(rest, 0..rest.len(), anchor, 1 + capi.groups()),
                    width,
                );
                let subject = Subject {
                    pattern,
                    text: rest,
                    options,
                    string: false,
                    unicode,
                    go,
                };
                if !subject.explains(re2, (0..rest.len(), anchor), width, ours.as_ref())
                    || consumed(ours) != found
                {
                    let kind = if find {
                        "FindAndConsume (C++)"
                    } else {
                        "Consume (C++)"
                    };
                    context.disagree(&format!("{kind} at {at}"), &expected, &found);
                }
            }
            match found.and_then(|spans| spans[0].clone()) {
                Some(whole) if whole.end > 0 => at += whole.end,
                _ => break,
            }
        }
    }
}

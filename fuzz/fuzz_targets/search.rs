// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Compare the binding engine and C++ `RE2::Match` with RE2 when the
//! caller requests no offsets, just the whole match or all capture groups.
//!
//! For unanchored ranges that extend to the end of the input, also check
//! the public Rust methods. `is_match` and `find` must agree on whether a
//! match exists, and `find` must return the same range as capture 0.
//! Compare every group so an empty capture stays distinct from an unset one.

#![no_main]

use std::cell::OnceCell;
use std::fmt::Debug;
use std::ops::Range;

use libfuzzer_sys::fuzz_target;
use re2_oracle::Regex as Re2;
use ru_re2_fuzz::capi;
use ru_re2_fuzz::compare::{Subject, groups, loose_utf8_text, truncate};
use ru_re2_fuzz::cpp::Cpp;
use ru_re2_fuzz::differences::inside_character;
use ru_re2_fuzz::input::{Anchor, Input, too_expensive};
use ru_re2_fuzz::oracle::{re2_anchor, too_large};
use ru_re2_fuzz::unicode::Unicode16;
use ru_re2_fuzz::{Api, BytesApi, Context, Go, Spans, compile};

fuzz_target!(|data: &[u8]| {
    let Some(mut input) = Input::decode(data) else {
        return;
    };
    let (pattern, text) = (input.field(), input.field());
    if too_expensive(pattern) {
        return;
    }
    let Some(pattern) = input.options.pattern(pattern) else {
        // Only the bindings accept malformed UTF-8 pattern bytes. They reject
        // it whatever else is wrong with the pattern.
        let error = capi::Regex::new(pattern, &input.options)
            .err()
            .expect("malformed pattern accepted");
        assert_eq!(error.1, "invalid UTF-8");
        let mut set = capi::Set::new(&input.options, input.anchor);
        assert_eq!(set.add(pattern), Err(error));
        assert_eq!(set.add(b"a"), Ok(0));
        return;
    };
    let pattern = &*pattern;
    let context = Context {
        target: "search",
        options: input.options,
        anchor: input.anchor,
        range: input.range(text.len()),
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
    let searches = [
        (context.range.clone(), context.anchor),
        (context.range.start..text.len(), Anchor::Unanchored),
    ];
    let reference = unicode.regex().unwrap_or(&compiled.re2);
    let re2 = (reference, &unicode, &go);
    let masked = loose_utf8_text(&context, &compiled.re2, &*compiled.bytes, &searches);
    let bytes_context = context.with_text(masked.as_deref().unwrap_or(text));
    let bindings = (&*compiled.bytes, &compiled.cpp);
    check(&bytes_context, re2, &*compiled.bytes, Some(bindings));
    if let Some(string) = &compiled.string
        && std::str::from_utf8(text).is_ok()
    {
        check(&context, re2, &**string, None);
    }
});

/// A search result and the rule used to check discrepancies.
struct Checker<'a> {
    context: &'a Context<'a>,
    /// Names the type in messages: "bytes" or "str".
    haystack: &'static str,
}

impl Checker<'_> {
    /// Reports a failure if the results differ without a known explanation.
    fn same<T: PartialEq + Debug>(
        &self,
        kind: &str,
        re2: &T,
        ours: &T,
        explained: impl FnOnce() -> bool,
    ) {
        if re2 != ours && !explained() {
            let kind = format!("{kind} ({})", self.haystack);
            self.context.disagree(&kind, re2, ours);
        }
    }
}

/// Checks a single search through the Rust and C++ interfaces using
/// the same reference pattern, input range and anchor. The bindings search
/// bytes, so `bindings` is `None` for the `&str` type.
fn check(
    context: &Context<'_>,
    (re2, unicode, go): (&Re2, &Unicode16<'_>, &Go<'_>),
    ours: &(impl Api + ?Sized),
    bindings: Option<(&dyn BytesApi, &Cpp)>,
) {
    let string = bindings.is_none();
    let (pattern, text, options) = (context.patterns[0], context.text, &context.options);
    let checker = Checker {
        context,
        haystack: if string { "str" } else { "bytes" },
    };
    let width = ours.groups() + 1;
    let subject = Subject {
        pattern,
        text,
        options,
        string,
        unicode,
        go,
    };
    if let Some(bindings) = bindings {
        check_range(&checker, &subject, re2, bindings, width);
    }
    check_whole(&checker, &subject, re2, ours, width, 0);
    let start = context.range.start;
    if start > 0 {
        check_whole(&checker, &subject, re2, ours, width, start);
    }
}

/// Compares RE2's `Match` with each count of submatches against ru-re2's
/// range searches and the C ABI's `ru_re2_internal_match`, each cut to `width` spans.
/// A difference must be explained for ru-re2's search with all groups, and
/// the other searches must then agree with that search.
///
/// The reference uses the Unicode rewrite where applicable.
/// `Subject::explains` checks remaining differences against that reference.
fn check_range(
    checker: &Checker<'_>,
    subject: &Subject<'_>,
    re2: &Re2,
    (ours, cpp): (&dyn BytesApi, &Cpp),
    width: usize,
) {
    let context = checker.context;
    let (text, range, anchor) = (context.text, context.range.clone(), context.anchor);
    let search = |submatches: usize| {
        let spans =
            re2.match_submatches(text, range.start, range.end, re2_anchor(anchor), submatches);
        groups(spans, width)
    };
    let full = re2.number_of_capturing_groups() + 1;
    let ours_full = ours.captures_range(text, range.clone(), anchor);
    let explained = OnceCell::new();
    let explained = || {
        *explained.get_or_init(|| {
            subject.explains(re2, (range.clone(), anchor), width, ours_full.as_ref())
        })
    };
    // Only disagreements with RE2 can have an explanation. Every ru-re2
    // entry point must agree with our full result, even if it matches RE2.
    checker.same("full search", &search(full), &ours_full, explained);
    for submatches in [0, 1].into_iter().chain((width > 1).then_some(width)) {
        let projected = truncate(ours_full.as_deref(), submatches);
        if submatches != full {
            let kind = format!("search with {submatches} submatches");
            checker.same(&kind, &search(submatches).as_deref(), &projected, explained);
        }
        if submatches < width {
            let found = ours.search_slots(text, range.clone(), anchor, 2 * submatches);
            assert_eq!(
                found.as_deref(),
                projected,
                "slots {submatches} {context:?}"
            );
        }
        let found = cpp.search(text, range.clone(), anchor, submatches);
        assert_eq!(found.as_deref(), projected, "C++ {submatches} {context:?}");
    }
}

/// Compares RE2's unanchored `Match` from `start` to the end against
/// `regex`'s searches, cut to `width` spans. Also compares those searches
/// against each other. A difference must be explained for `captures`, and
/// the other searches must then agree with `captures`.
fn check_whole(
    checker: &Checker<'_>,
    subject: &Subject<'_>,
    re2: &Re2,
    ours: &(impl Api + ?Sized),
    width: usize,
    start: usize,
) {
    let text = checker.context.text;
    let search =
        |n: usize| re2.match_submatches(text, start, text.len(), re2_anchor(Anchor::Unanchored), n);
    let full = search(re2.number_of_capturing_groups() + 1);
    let whole = |spans: &Option<Spans>| -> Option<Range<usize>> {
        spans.as_ref().and_then(|spans| spans[0].clone())
    };
    let (is_match, find, captures) = if start == 0 {
        (ours.is_match(text), ours.find(text), ours.captures(text))
    } else {
        (
            ours.is_match_at(text, start),
            ours.find_at(text, start),
            ours.captures_at(text, start),
        )
    };
    let (expected, found) = (groups(full, width), captures);
    assert!(
        !subject.string || !inside_character(text, found.iter().flatten()),
        "string captures split a character {found:?} {:?}",
        checker.context
    );
    let whole_search = (start..text.len(), Anchor::Unanchored);
    let explained = OnceCell::new();
    let explained = || {
        *explained
            .get_or_init(|| subject.explains(re2, whole_search.clone(), width, found.as_ref()))
    };
    let at = format!("at {start}");
    checker.same(
        &format!("is_match {at}"),
        &search(0).is_some(),
        &is_match,
        || explained() && is_match == found.is_some(),
    );
    checker.same(&format!("find {at}"), &whole(&search(1)), &find, || {
        explained() && find == whole(&found)
    });
    checker.same(&format!("captures {at}"), &expected, &found, explained);
    // Compare ru-re2 with itself.
    checker.same(
        &format!("is_match vs find {at}"),
        &is_match,
        &find.is_some(),
        || false,
    );
    checker.same(
        &format!("find vs captures {at}"),
        &find,
        &whole(&found),
        || false,
    );
    let shortest = ours.shortest_match_at(text, start);
    if let Some(end) = shortest {
        assert!(
            (start..=text.len()).contains(&end),
            "shortest_match {end} {:?}",
            checker.context
        );
        assert!(
            !subject.string || !inside_character(text, &[Some(end..end)]),
            "shortest_match splits a character at {end} {:?}",
            checker.context
        );
    }
    checker.same(
        &format!("is_match vs shortest_match {at}"),
        &is_match,
        &shortest.is_some(),
        || false,
    );
}

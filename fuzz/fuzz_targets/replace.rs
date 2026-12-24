// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Check template validation, replacement counts and output bytes against
//! RE2's `Replace`, `GlobalReplace` and `Extract`. Exercise the Rust and C++
//! APIs, including literal dollar signs and numbered captures in callbacks.
//!
//! If the engines select different matches, verify those matches first.
//! Then expand the template independently to check the exact output.

#![no_main]

use libfuzzer_sys::fuzz_target;
use re2_oracle::Regex as Re2;
use ru_re2_fuzz::capi::Regex as Capi;
use ru_re2_fuzz::compare::{Subject, loose_utf8_text};
use ru_re2_fuzz::cpp::Cpp;
use ru_re2_fuzz::input::{Anchor, Input, too_expensive};
use ru_re2_fuzz::oracle::{Shown, re2_anchor, too_large};
use ru_re2_fuzz::replace::{check_rewrite_string, expand_rewrite, extract, max_submatch};
use ru_re2_fuzz::unicode::Unicode16;
use ru_re2_fuzz::{Api, Context, Go, compile};

fuzz_target!(|data: &[u8]| {
    let Some(mut input) = Input::decode(data) else {
        return;
    };
    let (pattern, text, rewrite) = (input.field(), input.field(), input.field());
    let Some(pattern) = input.options.pattern(pattern) else {
        return;
    };
    let pattern = &*pattern;
    if too_expensive(pattern.as_bytes()) {
        return;
    }
    let context = Context {
        target: "replace",
        options: input.options,
        anchor: input.anchor,
        range: 0..text.len(),
        patterns: &[pattern],
        text,
        rewrite: Some(rewrite),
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
    let re2 = (reference, &unicode, &go);
    // `loose_utf8`: compare the bytes type on the masked text.
    let masked = loose_utf8_text(&context, &compiled.re2, &*compiled.bytes, &[]);
    let bytes_context = context.with_text(masked.as_deref().unwrap_or(text));
    check(&bytes_context, rewrite, re2, &*compiled.bytes, false);
    check_cpp(
        &bytes_context,
        rewrite,
        re2,
        (&compiled.capi, &compiled.cpp),
    );
    if let Some(string) = &compiled.string
        && std::str::from_utf8(text).is_ok()
    {
        check(&context, rewrite, re2, &**string, true);
    }
});

/// Checks the Rust replacement methods against RE2 for one template.
fn check(
    context: &Context<'_>,
    rewrite: &[u8],
    (re2, unicode, go): (&Re2, &Unicode16<'_>, &Go<'_>),
    ours: &(impl Api + ?Sized),
    string: bool,
) {
    let (pattern, text, options) = (context.patterns[0], context.text, &context.options);
    let haystack = if string { "str" } else { "bytes" };
    let disagree = |kind: &str, re2: &dyn std::fmt::Debug, ours: &dyn std::fmt::Debug| -> ! {
        context.disagree(&format!("{kind} ({haystack})"), re2, ours)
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
    // Ours' first match, which `explained` uses to check an output of RE2's
    // `rewrite`.
    let found = ours.captures(text);
    let explained = |output: &[u8], rewrite: &[u8]| {
        subject.explains_replace(re2, rewrite, output, (&found, width))
    };
    expand(context, re2, ours, &explained);

    let Some(rewrite_ours) = ours.rewrite(rewrite) else {
        return;
    };
    let checked = check_rewrite_string(re2, rewrite, ours.groups());
    let accepted = ours.accepts(&rewrite_ours);
    if accepted != checked.is_ok() {
        disagree("CheckRewriteString", &checked, &accepted);
    }
    if !accepted {
        return;
    }
    let ours = (ours, &rewrite_ours);
    replace_first(context, rewrite, re2, ours, &explained, haystack);
    global_replace(context, rewrite, (re2, &subject), ours, width);
}

/// Checks the replacement bytes for a given template.
type Explained<'a> = dyn Fn(&[u8], &[u8]) -> bool + 'a;

/// Checks the first replacement against `RE2::Replace`. When outputs
/// agree, also compare the inserted text with `RE2::Extract`.
fn replace_first<A: Api + ?Sized>(
    context: &Context<'_>,
    rewrite: &[u8],
    re2: &Re2,
    (ours, rewrite_ours): (&A, &A::Rewrite),
    explained: &Explained<'_>,
    haystack: &str,
) {
    let text = context.text;
    let found = ours.replace_first(text, rewrite_ours);
    let expected = re2.replace(text, rewrite).unwrap_or_else(|| text.to_vec());
    if found != expected {
        if !explained(&found, rewrite) {
            let kind = format!("Replace ({haystack})");
            context.disagree(&kind, &Shown(&expected), &Shown(&found));
        }
        return;
    }
    let first = re2.match_submatches(text, 0, text.len(), re2_anchor(Anchor::Unanchored), 1);
    if let Some(span) = first.and_then(|spans| spans[0].clone()) {
        let expected = re2.extract(text, rewrite);
        // The part of the output that replaced the match is the rewritten
        // match.
        let extracted = &found[span.start..found.len() - (text.len() - span.end)];
        if expected.as_deref() != Some(extracted) {
            let kind = format!("Extract ({haystack})");
            context.disagree(&kind, &expected.as_deref().map(Shown), &Shown(extracted));
        }
    }
}

/// Compares `GlobalReplace` with `replace_all`, both the output and the
/// count.
fn global_replace<A: Api + ?Sized>(
    context: &Context<'_>,
    rewrite: &[u8],
    (re2, subject): (&Re2, &Subject<'_>),
    (ours, rewrite_ours): (&A, &A::Rewrite),
    width: usize,
) {
    let (text, string) = (context.text, subject.string);
    let (expected, expected_count) = re2.global_replace(text, rewrite);
    let (found, count) = ours.replace_all(text, rewrite_ours);
    if (&expected, expected_count) == (&found, count) {
        return;
    }
    let captures = ours.captures_iter(text);
    if !subject.explains_global_replace(re2, rewrite, (&found, count), (&captures, width)) {
        let haystack = if string { "str" } else { "bytes" };
        context.disagree(
            &format!("GlobalReplace ({haystack})"),
            &(Shown(&expected), expected_count),
            &(Shown(&found), count),
        );
    }
}

/// Dollar syntax stays literal even beside a capture reference.
fn expand(context: &Context<'_>, re2: &Re2, ours: &(impl Api + ?Sized), explained: &Explained<'_>) {
    let text = context.text;
    let names = ours.names();
    let references = re2
        .named_capturing_groups()
        .into_iter()
        .filter(|&(_, index)| index <= 9);
    for (name, index) in std::iter::once(("0".to_owned(), 0)).chain(references) {
        let known = index == 0 || names.get(index).is_some_and(Option::is_some);
        let Some(rewrite) = expand_rewrite(&name, index, known, ours.groups()) else {
            continue;
        };
        let expected = re2
            .replace(text, rewrite.as_bytes())
            .unwrap_or_else(|| text.to_vec());
        let found = ours.expand(text, &rewrite);
        if found != expected && !explained(&found, rewrite.as_bytes()) {
            context.disagree(&format!("${{{name}}}"), &Shown(&expected), &Shown(&found));
        }
    }
}

/// Compares RE2's `Replace`, `Extract` and `GlobalReplace` of `rewrite` with
/// the C++ wrapper's (`cpp`), which runs over the C ABI (`capi`). A
/// difference must be explained the way a difference in the `bytes` type is.
/// For `Replace` and `Extract`, the first match with all groups is explained
/// as a search. For `GlobalReplace`, the matches of RE2's loop over the C ABI
/// are explained where they differ from RE2's
/// (`capi::Regex::explains_global_replace`). A malformed rewrite must fail as
/// RE2's does, with the same partial output.
fn check_cpp(
    context: &Context<'_>,
    rewrite: &[u8],
    (re2, unicode, go): (&Re2, &Unicode16<'_>, &Go<'_>),
    (capi, cpp): (&Capi, &Cpp),
) {
    let (pattern, text, options) = (context.patterns[0], context.text, &context.options);
    let checked = check_rewrite_string(re2, rewrite, capi.groups());
    let accepted = cpp.check_rewrite_string(rewrite);
    if accepted != checked {
        context.disagree("CheckRewriteString (C++)", &checked, &accepted);
    }
    if max_submatch(rewrite) > capi.groups() {
        // RE2 may have more groups, so it can accept the rewrite.
        let found = (
            cpp.replace(text, rewrite),
            cpp.extract(text, rewrite),
            cpp.global_replace(text, rewrite),
        );
        let unchanged = text.to_vec();
        let expected = (None, (false, unchanged.clone()), (unchanged, 0));
        assert_eq!(found, expected, "missing group (C++) {context:?}");
        return;
    }
    let width = capi.groups() + 1;
    let subject = Subject {
        pattern,
        text,
        options,
        string: false,
        unicode,
        go,
    };
    let found = cpp.replace(text, rewrite);
    let expected = re2.replace(text, rewrite);
    let full = capi.search(text, 0..text.len(), Anchor::Unanchored, width);
    // A successful identity rewrite and a failed replacement leave the same bytes.
    let replaced = full.is_some() && checked.is_ok();
    assert_eq!(found.is_some(), replaced, "Replace (C++) {context:?}");
    if found != expected
        && !subject.explains_replace(
            re2,
            rewrite,
            found.as_deref().unwrap_or(text),
            (&full, width),
        )
    {
        let found = found.as_deref().map(Shown);
        context.disagree("Replace (C++)", &expected.as_deref().map(Shown), &found);
    }
    let found = cpp.extract(text, rewrite);
    // The oracle gives no output for a failed Extract.
    let expected = re2.extract(text, rewrite).map_or_else(
        || {
            let anchor = re2_anchor(Anchor::Unanchored);
            let first = re2.match_spans(text, 0, text.len(), anchor);
            extract(text, rewrite, first.as_ref())
        },
        |output| (true, output),
    );
    if found != expected && !subject.explains_extract(re2, rewrite, &found, (&full, width)) {
        let (expected, found) = ((expected.0, Shown(&expected.1)), (found.0, Shown(&found.1)));
        context.disagree("Extract (C++)", &expected, &found);
    }
    let found = cpp.global_replace(text, rewrite);
    let expected = re2.global_replace(text, rewrite);
    if found != expected
        && !capi.explains_global_replace(&subject, re2, rewrite, (&found.0, found.1), width)
    {
        let found = (Shown(&found.0), found.1);
        context.disagree(
            "GlobalReplace (C++)",
            &(Shown(&expected.0), expected.1),
            &found,
        );
    }
}

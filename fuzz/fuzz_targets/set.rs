// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Check sets of up to eight patterns under all three anchoring modes.
//! Compare the index or error from each insertion, the compilation result
//! and the sorted indices of matching patterns. Run the same checks through
//! the C ABI and each applicable Rust API.
//!
//! Go has no set API, so check disputed patterns individually with the
//! same anchor. If RE2 exhausts its DFA budget, check that ru-re2 builds
//! the set without requiring a reference match list.

#![no_main]

use libfuzzer_sys::fuzz_target;
use re2_oracle::{Regex as Re2, Set as Re2Set};
use ru_re2::__re2::{self, set_builder};
use ru_re2_fuzz::capi::Set as CapiSet;
use ru_re2_fuzz::compare::{Subject, on_boundaries};
use ru_re2_fuzz::configure;
use ru_re2_fuzz::cpp::Set as CppSet;
use ru_re2_fuzz::differences;
use ru_re2_fuzz::go::undocumented;
use ru_re2_fuzz::input::{ANCHORS, Anchor, Input, MAX_PATTERNS, Options, too_expensive};
use ru_re2_fuzz::oracle::{compatible, re2_anchor, re2_compile, re2_options, too_large};
use ru_re2_fuzz::unicode::Unicode16;
use ru_re2_fuzz::{Context, Go};

fuzz_target!(|data: &[u8]| {
    let Some(mut input) = Input::decode(data) else {
        return;
    };
    let count = usize::from(input.byte()) % MAX_PATTERNS + 1;
    let mut owned = Vec::with_capacity(count);
    for _ in 0..count {
        let Some(pattern) = input.options.pattern(input.field()) else {
            return;
        };
        owned.push(pattern);
    }
    let patterns: Vec<&str> = owned.iter().map(|pattern| &**pattern).collect();
    let text = input.field();
    // Apply RE2's fuzzer guards to each pattern that is added to a set.
    if patterns
        .iter()
        .any(|pattern| too_expensive(pattern.as_bytes()))
    {
        return;
    }
    let unicodes: Vec<Unicode16<'_>> = patterns
        .iter()
        .map(|pattern| Unicode16::new(pattern, &input.options))
        .collect();
    // Keep syntax errors for Add, but avoid building large sets.
    let mut singles = Vec::with_capacity(unicodes.len());
    for unicode in &unicodes {
        match re2_compile(unicode) {
            Ok(single) if too_large(&single) => return,
            Ok(single) => singles.push(Some(single)),
            Err(error) if error.message() == differences::RE2_TOO_LARGE => return,
            Err(_) => singles.push(None),
        }
    }
    let gos: Vec<Go<'_>> = patterns
        .iter()
        .map(|pattern| Go::new(pattern, &input.options))
        .collect();
    for anchor in ANCHORS {
        let context = Context {
            target: "set",
            options: input.options,
            anchor,
            range: 0..text.len(),
            patterns: &patterns,
            text,
            rewrite: None,
        };
        check(&context, (&unicodes, &gos), &singles);
    }
});

type Added = Result<usize, String>;

/// Check the result of one Add. A difference in error wording does not
/// shift indexes. Stop only when exactly one implementation added a pattern.
fn check_add(
    context: &Context<'_>,
    pattern: &str,
    go: &Go<'_>,
    expected: &Added,
    found: &Added,
    kind: &str,
) -> bool {
    let expected = expected.as_ref().map_err(String::as_str);
    let found = found.as_ref().map_err(String::as_str);
    if !compatible(pattern, &context.options, go, expected, found) {
        let go = go.verdict();
        let kind = format!("{kind}\tgo={go:?}{}", undocumented(found.map(|_| ()), &go));
        context.disagree(&kind, &expected, &found);
    }
    expected.is_ok() == found.is_ok()
}

/// Adds the patterns to the empty `$builder` and builds the set. For a
/// builder over `&[u8]`, pass `latin1` as the last argument. Each `add`
/// result is compared with RE2's in `$re2` and Go's verdicts in `$gos`.
/// Evaluates to `None` if the indexes no longer line up.
macro_rules! build {
    ($builder:expr, $context:expr, $re2:expr, $gos:expr $(, $latin1:ident)?) => {{
        let context: &Context<'_> = $context;
        let mut builder = $builder;
        configure!(&mut builder, &context.options $(, $latin1)?);
        let mut lined_up = true;
        for ((pattern, expected), go) in context.patterns.iter().zip($re2).zip($gos) {
            let found = builder.add(pattern).map_err(|error| error.to_string());
            if !check_add(context, pattern, go, expected, &found, "add") {
                lined_up = false;
                break;
            }
        }
        lined_up.then(|| builder.build().map_err(|error| error.to_string()))
    }};
}

/// Compares the sets of `context`'s patterns. `unicodes` are the Unicode 16
/// oracles for the patterns, `gos` are Go's regexps for them, and `singles`
/// are the patterns that RE2 compiled alone.
fn check(
    context: &Context<'_>,
    (unicodes, gos): (&[Unicode16<'_>], &[Go<'_>]),
    singles: &[Option<Re2>],
) {
    let mut re2 = Re2Set::new(&re2_options(&context.options), re2_anchor(context.anchor));
    let added: Vec<Added> = context
        .patterns
        .iter()
        .map(|pattern| re2.add(&context.options.re2_pattern(pattern)))
        .collect();
    // A set's indexes count only the patterns that it added. Set index
    // `index` is the pattern at `members[index]`.
    let members: Vec<usize> = added
        .iter()
        .enumerate()
        .filter_map(|(at, added)| added.is_ok().then_some(at))
        .collect();
    let compiled = re2.compile();
    // Valid UTF-8 has no loose sequence, so only the bytes type can
    // have a masked text.
    let latin1 = context.options.latin1;
    let masked = (!latin1)
        .then(|| differences::mask_loose_utf8(context.text))
        .flatten();
    let bytes_context = context.with_text(masked.as_deref().unwrap_or(context.text));
    let matched = re2.try_matches(bytes_context.text);
    // Start from the bindings' builder, because the public API cannot anchor
    // a set. For the same reason the `&str` type runs unanchored only.
    let bytes_builder = || set_builder(&__re2::Options::default(), context.anchor);
    let string = !latin1 && context.anchor == Anchor::Unanchored;
    if differences::set_out_of_memory(compiled, &matched) {
        // There are no RE2 matches to compare with, but ru-re2's sets must
        // still build.
        if let Some(Err(built)) = build!(bytes_builder(), context, &added, gos, latin1) {
            built_explained(context, &built, "bytes");
        }
        check_capi(context, (unicodes, gos), (singles, &members), &added, None);
        if string
            && let Some(Err(built)) =
                build!(ru_re2::RegexSetBuilder::new([""; 0]), context, &added, gos)
        {
            built_explained(context, &built, "str");
        }
        return;
    }
    let expected = matched.unwrap_or_else(|error| {
        panic!("RE2::Set::Match failed with {error:?}, which the harness rules out\t{context:?}")
    });
    if let Some(built) = build!(bytes_builder(), context, &added, gos, latin1) {
        let found = built.map(|set| {
            if masked.is_some() {
                loose_utf8_set(context, &re2, (singles, &members), &set, &expected);
            }
            let matched = set.matches(bytes_context.text);
            assert_eq!(
                set.is_match(bytes_context.text),
                matched.matched_any(),
                "{context:?}"
            );
            matched.into_iter().collect()
        });
        compare(
            &bytes_context,
            (unicodes, gos),
            (singles, &members),
            &expected,
            found,
            "bytes",
        );
    }
    let in_text = Some((&bytes_context, expected.as_slice()));
    check_capi(
        context,
        (unicodes, gos),
        (singles, &members),
        &added,
        in_text,
    );
    if !string {
        return;
    }
    let string = build!(ru_re2::RegexSetBuilder::new([""; 0]), context, &added, gos);
    if let (Some(built), Ok(text)) = (string, std::str::from_utf8(context.text)) {
        let found = built.map(|set| {
            let matched = set.matches(text);
            assert_eq!(set.is_match(text), matched.matched_any(), "{context:?}");
            matched.into_iter().collect()
        });
        compare(
            context,
            (unicodes, gos),
            (singles, &members),
            &expected,
            found,
            "str",
        );
    }
}

/// Compares the C ABI's set with RE2's, which added `added`. It checks each
/// add as the `build!` macro does. If RE2's set did not run out of memory,
/// it also compares the matches as [`compare`] does. `expected` is RE2's
/// result on the text of its context, which is the masked text, as
/// for the `bytes` type. The C++ wrapper's set must give exactly the C ABI
/// set's results.
fn check_capi(
    context: &Context<'_>,
    oracles: (&[Unicode16<'_>], &[Go<'_>]),
    singles: (&[Option<Re2>], &[usize]),
    added: &[Added],
    expected: Option<(&Context<'_>, &[usize])>,
) {
    // As RE2::Set does. An error from `regex` shows it.
    let options = Options {
        never_capture: true,
        ..context.options
    };
    let mut set = CapiSet::new(&options, context.anchor);
    let mut cpp = CppSet::new(&options, context.anchor);
    for ((pattern, expected), go) in context.patterns.iter().zip(added).zip(oracles.1) {
        let bytes = options.re2_pattern(pattern);
        let found = set.add(&bytes).map_err(|(_, message)| message);
        assert_eq!(cpp.add(&bytes), found, "Set::Add (C++) {context:?}");
        if !check_add(context, pattern, go, expected, &found, "add (C ABI)") {
            return;
        }
    }
    let compiled = set.compile();
    assert_eq!(
        cpp.compile(),
        compiled.is_ok(),
        "Set::Compile (C++) {context:?}"
    );
    // kNoError and the matches, or kNotCompiled.
    let found = match compiled {
        Ok(()) => (0, set.matches(context.text)),
        Err(_) => (1, Vec::new()),
    };
    assert_eq!(
        cpp.matches(context.text),
        found,
        "Set::Match (C++) {context:?}"
    );
    match (compiled, expected) {
        (Err((_, built)), _) => built_explained(context, &built, "C ABI"),
        (Ok(()), None) => {}
        (Ok(()), Some((context, expected))) => {
            let found = Ok(set.matches(context.text));
            compare(context, oracles, singles, expected, found, "C ABI");
        }
    }
}

/// Fails unless the build error `built` is acceptable for a set that RE2
/// builds. It is acceptable only if it comes from one of `regex`'s limits.
fn built_explained(context: &Context<'_>, built: &str, haystack: &str) {
    if !differences::limits(Ok(()), Err(built)) {
        context.disagree(&format!("build ({haystack})"), &Ok::<(), ()>(()), &built);
    }
}

/// Checks the `loose_utf8` prediction for a set (see `compare::loose_utf8_text`).
/// Ours (`set`) must match the same patterns in the real text and the masked
/// text. RE2's set (`re2`) matched `expected` in the masked text. It may
/// differ in the real text only for patterns whose match there, taken alone,
/// holds a loose sequence. `singles` are the patterns compiled alone, and
/// `members` are the positions of the set's patterns among them.
fn loose_utf8_set(
    context: &Context<'_>,
    re2: &Re2Set,
    (singles, members): (&[Option<Re2>], &[usize]),
    set: &ru_re2::bytes::RegexSet,
    expected: &[usize],
) {
    let (text, masked) = (context.text, differences::mask_loose_utf8(context.text));
    let masked = masked.expect("a text with loose sequences");
    let in_text: Vec<usize> = set.matches(text).into_iter().collect();
    let in_masked: Vec<usize> = set.matches(&masked).into_iter().collect();
    if in_text != in_masked {
        context.disagree("loose_utf8 masked (ours)", &in_text, &in_masked);
    }
    let Ok(in_text) = re2.try_matches(text) else {
        // RE2 ran out of memory on the real text, so there is nothing to
        // check.
        return;
    };
    let anchor = re2_anchor(context.anchor);
    let loose = |index: usize| {
        singles[members[index]].as_ref().is_some_and(|single| {
            let spans = single.match_spans(text, 0, text.len(), anchor);
            differences::loose_utf8(text, spans.iter().flatten(), false)
        })
    };
    let mut differing =
        (0..members.len()).filter(|index| in_text.contains(index) != expected.contains(index));
    if !differing.all(loose) {
        context.disagree("loose_utf8 masked (RE2)", &in_text, &expected);
    }
}

/// Compares what one set type built and matched (`found`) with RE2's
/// (`expected`). Set index `index` is the pattern at `members[index]`.
/// `singles` are the patterns compiled alone, `unicodes` are their Unicode
/// 16 oracles, and `gos` are Go's regexps for them.
fn compare(
    context: &Context<'_>,
    (unicodes, gos): (&[Unicode16<'_>], &[Go<'_>]),
    (singles, members): (&[Option<Re2>], &[usize]),
    expected: &[usize],
    found: Result<Vec<usize>, String>,
    haystack: &str,
) {
    let string = haystack == "str";
    let found = match found {
        Ok(found) => found,
        Err(built) => return built_explained(context, &built, haystack),
    };
    assert!(
        found.is_sorted_by(|a, b| a < b) && found.iter().all(|&i| i < members.len()),
        "invalid set indexes {found:?} ({haystack}) {context:?}"
    );
    for (index, &at) in members.iter().enumerate() {
        // A rewrite can change membership even when the two sets agree.
        let single = singles[at].as_ref();
        let rewritten = single.and_then(|_| unicodes[at].regex());
        let matched = found.contains(&index);
        let text = context.text;
        // A raw RE2 set can match only inside a character (`\B` on xéx).
        // Select the string reference before testing equality, just as for
        // the Unicode table rewrite.
        let expected = if string
            && !text.is_ascii()
            && let Some(regex) = rewritten.or(single)
        {
            on_boundaries(regex, text, 0..text.len()).is_some()
        } else if let Some(regex) = rewritten {
            regex
                .match_submatches(text, 0, text.len(), re2_anchor(context.anchor), 0)
                .is_some()
        } else {
            expected.contains(&index)
        };
        if matched != expected
            && !rewritten.or(single).is_some_and(|regex| {
                alone_explains(context, (regex, &unicodes[at], &gos[at]), matched, string)
            })
        {
            context.disagree(
                &format!("matches[{index}] ({haystack})"),
                &expected,
                &matched,
            );
        }
    }
}

/// Whether it is acceptable that ru-re2's set matched a pattern (`matched`)
/// where RE2's set did not, or the reverse. The set is of the `&str` type if
/// `string` is true, and of the `bytes` type otherwise. The judgment uses the
/// pattern alone, which RE2 compiled as `single`, searched anchored as the
/// set is. `unicode` is the Unicode 16 oracle for the pattern, and `go` is
/// Go's regexp for it. The difference is acceptable if any of these hold:
///
/// - Go's search matches as ru-re2's set did.
/// - The Unicode rules explain it, because RE2 with the pattern's rewrite matches
///   as ru-re2's set did.
/// - `str_char_boundary` explains it (see `Subject::explains_match`).
///
/// `nullable_loop_priority` changes which match RE2 reports and
/// never whether there is one, so it explains no set's answer.
fn alone_explains(
    context: &Context<'_>,
    (single, unicode, go): (&Re2, &Unicode16<'_>, &Go<'_>),
    matched: bool,
    string: bool,
) -> bool {
    let subject = Subject {
        pattern: unicode.pattern(),
        text: context.text,
        options: &context.options,
        string,
        unicode,
        go,
    };
    subject.explains_match(single, context.anchor, matched)
}

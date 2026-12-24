// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! The C ABI, called from Rust as the C++ wrapper calls it.

use std::ffi::c_char;
use std::{ptr, slice, thread};

use ru_re2_cpp::{
    ErrorInfo, Options, Regex, ru_re2_internal_compile, ru_re2_internal_error_info,
    ru_re2_internal_free, ru_re2_internal_group_name, ru_re2_internal_match,
    ru_re2_internal_num_captures, ru_re2_internal_program_size,
    ru_re2_internal_reverse_program_size,
};

mod codes;
mod set;

const UNANCHORED: i32 = 0;
const START: i32 = 1;
const BOTH: i32 = 2;

/// A compiled regex, freed on drop.
struct Re(*mut Regex);

impl Drop for Re {
    fn drop(&mut self) {
        // SAFETY: a handle of `ru_re2_internal_compile`, freed once.
        unsafe { ru_re2_internal_free(self.0) };
    }
}

fn compile_with(pattern: &[u8], options: &Options) -> Re {
    // SAFETY: a pattern and options of the given sizes.
    Re(unsafe { ru_re2_internal_compile(pattern.as_ptr().cast(), pattern.len(), options) })
}

fn compile(pattern: &str) -> Re {
    compile_with(pattern.as_bytes(), &Options::default())
}

/// The code, message and argument of an `ru_re2_internal_error`.
fn read_error(error: ErrorInfo) -> (i32, Vec<u8>, Vec<u8>) {
    // SAFETY: this is the error of a live handle, and its strings have these
    // lengths.
    let text = |data: *const c_char, len| unsafe {
        slice::from_raw_parts(data.cast::<u8>(), len).to_vec()
    };
    (
        error.code,
        text(error.message, error.message_len),
        text(error.arg, error.arg_len),
    )
}

fn error(re: &Re) -> (i32, String, String) {
    // SAFETY: a live handle.
    let (code, message, arg) = read_error(unsafe { ru_re2_internal_error_info(re.0) });
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (code, text(message), text(arg))
}

type Spans = Vec<Option<(usize, usize)>>;

/// Calls `ru_re2_internal_match` with `n` submatches. Returns the spans on a match.
fn search(re: &Re, text: &[u8], range: (usize, usize), anchor: i32, n: i32) -> Option<Spans> {
    let mut slots = vec![7; 2 * usize::try_from(n).unwrap_or(0)];
    let slots_ptr = if n == 0 {
        ptr::null_mut()
    } else {
        slots.as_mut_ptr()
    };
    let (start, end) = range;
    // SAFETY: a live handle, the text and 2 * n slots.
    let matched = unsafe {
        ru_re2_internal_match(
            re.0,
            text.as_ptr().cast(),
            text.len(),
            start,
            end,
            anchor,
            slots_ptr,
            n,
        )
    };
    let span = |pair: &[usize]| (pair != [usize::MAX; 2]).then(|| (pair[0], pair[1]));
    matched.then(|| slots.chunks(2).map(span).collect())
}

/// Group 0 of an unanchored search of all of `text`.
fn find(re: &Re, text: &str) -> Option<(usize, usize)> {
    search(re, text.as_bytes(), (0, text.len()), UNANCHORED, 1).map(|spans| spans[0].unwrap())
}

#[test]
fn errors() {
    assert_eq!(
        error(&compile("a(b")),
        (6, "missing ): a(b".into(), "a(b".into())
    );
    assert_eq!(
        error(&compile("a**")),
        (11, "bad repetition operator: **".into(), "**".into())
    );
    assert_eq!(
        error(&compile(r"x\8")),
        (2, r"invalid escape sequence: \8".into(), r"\8".into())
    );
    assert_eq!(
        error(&compile(r"\C")),
        (2, r"invalid escape sequence: \C".into(), r"\C".into())
    );
    assert_eq!(
        error(&compile("a\\")),
        (8, "trailing \\".into(), String::new())
    );
    assert_eq!(error(&compile("ab")), (0, String::new(), String::new()));
    let invalid = compile_with(b"\xFF", &Options::default());
    assert_eq!(error(&invalid), (13, "invalid UTF-8".into(), String::new()));
    // RE2 accepts surrogates in a pattern. ru-re2 requires valid UTF-8.
    let surrogate = compile_with(b"\xED\xA0\x80", &Options::default());
    assert_eq!(error(&surrogate).0, 13);
    // It checks that before it parses, so it does not report the `)` as RE2
    // does.
    let paren = compile_with(b")\xFF", &Options::default());
    assert_eq!(error(&paren), (13, "invalid UTF-8".into(), String::new()));
    // Exceeding `regex`'s nesting limit gives `ErrorPatternTooLarge` with
    // `regex`'s message.
    let nested = compile(&format!("{}a{}", "(".repeat(300), ")".repeat(300)));
    let (code, message, arg) = error(&nested);
    assert_eq!((code, arg.as_str()), (15, ""));
    assert!(
        message.contains("exceed the maximum number of nested"),
        "{message}"
    );
    let large = Options {
        max_mem: 1000,
        ..Options::default()
    };
    let too_large = compile_with(br"\pL{20}", &large);
    let pattern_too_large = (
        15,
        "pattern too large - compile failed".into(),
        String::new(),
    );
    assert_eq!(error(&too_large), pattern_too_large);
    // No search on an invalid regex.
    assert_eq!(search(&too_large, b"a", (0, 1), UNANCHORED, 1), None);
    // SAFETY: a live handle.
    unsafe {
        assert_eq!(ru_re2_internal_num_captures(too_large.0), -1);
        assert_eq!(ru_re2_internal_program_size(too_large.0), -1);
        assert_eq!(ru_re2_internal_reverse_program_size(too_large.0), -1);
    }
}

#[test]
fn latin1_errors() {
    let latin1 = Options {
        encoding: 2,
        ..Options::default()
    };
    // In these two cases RE2 quotes the Latin-1 pattern as given.
    // In the others it quotes the converted pattern.
    let (code, message, arg) = read_error_of(&compile_with(b"(\xE9", &latin1));
    assert_eq!(
        (code, &*message, &*arg),
        (6, &b"missing ): (\xE9"[..], &b"(\xE9"[..])
    );
    let (code, message, arg) = read_error_of(&compile_with(b"\xE9)", &latin1));
    assert_eq!(
        (code, &*message, &*arg),
        (7, &b"unexpected ): \xE9)"[..], &b"\xE9)"[..])
    );
    let (code, message, _) = read_error_of(&compile_with(b"[\xE9", &latin1));
    assert_eq!((code, &*message), (5, "missing ]: [é".as_bytes()));
}

fn read_error_of(re: &Re) -> (i32, Vec<u8>, Vec<u8>) {
    // SAFETY: a live handle.
    read_error(unsafe { ru_re2_internal_error_info(re.0) })
}

#[test]
fn options() {
    let with = |options: Options| compile_with(b"a.b", &options);
    let default = Options::default();
    assert_eq!(find(&with(default), "xa\nb aXb"), Some((5, 8)));
    let case = with(Options {
        case_sensitive: false,
        ..default
    });
    assert_eq!(find(&case, "A_B"), Some((0, 3)));
    let dot_nl = with(Options {
        dot_nl: true,
        ..default
    });
    assert_eq!(find(&dot_nl, "a\nb"), Some((0, 3)));
    // `never_nl` wins over `dot_nl`. It also removes `\n` from the pattern.
    let never_nl = Options {
        never_nl: true,
        dot_nl: true,
        ..default
    };
    assert_eq!(find(&with(never_nl), "a\nb"), None);
    assert_eq!(find(&compile_with(b"\n", &never_nl), "\n"), None);
    let literal = with(Options {
        literal: true,
        ..default
    });
    assert_eq!(find(&literal, "axb a.b"), Some((4, 7)));
    let capturing = compile_with(b"(a)(?P<n>b)", &default);
    let never_capture = compile_with(
        b"(a)(?P<n>b)",
        &Options {
            never_capture: true,
            ..default
        },
    );
    // SAFETY: live handles.
    unsafe {
        assert_eq!(ru_re2_internal_num_captures(capturing.0), 2);
        assert_eq!(ru_re2_internal_num_captures(never_capture.0), 0);
    }
    // Latin-1: each byte is a character.
    let latin1 = Options {
        encoding: 2,
        ..default
    };
    let re = compile_with(b"\xE9.", &latin1);
    assert_eq!(
        search(&re, b"\xE9\xFF", (0, 2), BOTH, 1),
        Some(vec![Some((0, 2))])
    );
    let re = compile_with(br"\C+", &latin1);
    assert_eq!(
        search(&re, b"\x80\xFF", (0, 2), BOTH, 1),
        Some(vec![Some((0, 2))])
    );
    let utf8 = compile_with(b"\xC3\xA9.", &default);
    assert_eq!(
        search(&utf8, "éé".as_bytes(), (0, 4), BOTH, 1),
        Some(vec![Some((0, 4))])
    );
    // max_mem: 5/4 of it limits the program. 0 or less leaves regex's
    // defaults.
    for (max_mem, ok) in [(200, false), (450, true), (0, true), (-1, true)] {
        let re = compile_with(br"(\d+)", &Options { max_mem, ..default });
        assert_eq!(error(&re).0 == 0, ok, "max_mem {max_mem}");
    }
}

#[test]
fn posix_options() {
    let default = Options::default();
    let longest = Options {
        longest_match: true,
        ..default
    };
    assert_eq!(find(&compile_with(b"a|ab", &default), "ab"), Some((0, 1)));
    assert_eq!(find(&compile_with(b"a|ab", &longest), "ab"), Some((0, 2)));
    let posix = Options {
        posix_syntax: true,
        ..default
    };
    assert_eq!(find(&compile_with(b"^b$", &posix), "a\nb"), Some((2, 3)));
    let one_line = Options {
        one_line: true,
        ..posix
    };
    assert_eq!(find(&compile_with(b"^b$", &one_line), "a\nb"), None);
    for (pattern, allowed) in [
        (
            r"\d",
            Options {
                perl_classes: true,
                ..posix
            },
        ),
        (
            r"\b",
            Options {
                word_boundary: true,
                ..posix
            },
        ),
    ] {
        let message = format!("invalid escape sequence: {pattern}");
        let rejected = compile_with(pattern.as_bytes(), &posix);
        assert_eq!(error(&rejected), (2, message, pattern.into()));
        assert!(find(&compile_with(pattern.as_bytes(), &allowed), "1").is_some());
    }
}

#[test]
fn sets_and_regexes_use_the_same_options() {
    for (max_mem, fits) in [(1, false), (8 << 20, true)] {
        let options = Options {
            max_mem,
            ..Options::default()
        };
        assert_eq!(error(&compile_with(b"a+", &options)).0 == 0, fits);
        let set = set::ReSet::new(&options, UNANCHORED);
        assert_eq!(set.add(b"a+"), 0);
        assert_eq!(set.compile(), fits);
    }
    for (encoding, latin1) in [(1, false), (2, true)] {
        let options = Options {
            encoding,
            ..Options::default()
        };
        assert_eq!(error(&compile_with(br"\C", &options)).0 == 0, latin1);
        let set = set::ReSet::new(&options, UNANCHORED);
        assert_eq!(set.add(br"\C") == 0, latin1);
    }
}

#[test]
fn anchors_and_ranges() {
    let re = compile("a|ab");
    let all = (0, 2);
    assert_eq!(
        search(&re, b"ab", all, UNANCHORED, 1),
        Some(vec![Some((0, 1))])
    );
    assert_eq!(search(&re, b"ab", all, START, 1), Some(vec![Some((0, 1))]));
    // ANCHOR_BOTH selects the alternative covering the range.
    assert_eq!(search(&re, b"ab", all, BOTH, 1), Some(vec![Some((0, 2))]));
    assert_eq!(search(&re, b"xab", (0, 3), START, 1), None);
    assert_eq!(
        search(&re, b"xab", (1, 3), START, 1),
        Some(vec![Some((1, 2))])
    );
    assert_eq!(search(&re, b"ab", all, 3, 1), None);
    assert_eq!(search(&re, b"ab", all, -1, 1), None);
    // The text around the range is context, as in RE2.
    let end = compile("a$");
    assert_eq!(search(&end, b"ab", (0, 1), UNANCHORED, 1), None);
    let boundary = compile(r"\bb");
    assert_eq!(search(&boundary, b"ab", (1, 2), UNANCHORED, 1), None);
    assert_eq!(
        search(&boundary, b"a b", (2, 3), START, 1),
        Some(vec![Some((2, 3))])
    );
    // Full matching sees the same context, even without capture slots.
    let word = compile(r"a\b");
    assert_eq!(search(&word, b"ab", (0, 1), UNANCHORED, 1), None);
    assert_eq!(search(&word, b"ab", (0, 1), BOTH, 1), None);
    assert_eq!(search(&word, b"ab", (0, 1), BOTH, 0), None);
    assert_eq!(
        search(&word, b"a!", (0, 1), BOTH, 1),
        Some(vec![Some((0, 1))])
    );
    // Invalid ranges match nothing, as in RE2.
    assert_eq!(search(&re, b"ab", (2, 1), UNANCHORED, 1), None);
    assert_eq!(search(&re, b"ab", (0, 3), UNANCHORED, 1), None);
    assert_eq!(search(&re, b"ab", (2, 2), UNANCHORED, 1), None);
    // An empty text may be a null pointer.
    let empty = compile("x*");
    // SAFETY: a live handle and no text or slots.
    let matched =
        unsafe { ru_re2_internal_match(empty.0, ptr::null(), 0, 0, 0, BOTH, ptr::null_mut(), 0) };
    assert!(matched);
}

#[test]
fn slots() {
    let re = compile("(a)(x)?(b)");
    let text = b"zab";
    let range = (0, 3);
    assert_eq!(search(&re, text, range, UNANCHORED, 0), Some(vec![]));
    assert_eq!(search(&re, b"zz", (0, 2), UNANCHORED, 0), None);
    assert_eq!(
        search(&re, text, range, UNANCHORED, 1),
        Some(vec![Some((1, 3))])
    );
    // An unset group, and groups past the regex's, are SIZE_MAX.
    let all = vec![Some((1, 3)), Some((1, 2)), None, Some((2, 3))];
    assert_eq!(search(&re, text, range, UNANCHORED, 4), Some(all.clone()));
    let mut more = all;
    more.extend([None, None]);
    assert_eq!(search(&re, text, range, UNANCHORED, 6), Some(more));
    // Requests for nonexistent groups must preserve the whole match even
    // when the pattern has no captures of its own.
    let plain = compile("a+");
    for anchor in [UNANCHORED, START, BOTH] {
        assert_eq!(
            search(&plain, b"aa", (0, 2), anchor, 3),
            Some(vec![Some((0, 2)), None, None])
        );
    }
    // A negative nsubmatch is 0, as in RE2 and as the header says.
    assert_eq!(search(&re, text, range, UNANCHORED, -1), Some(vec![]));
    assert_eq!(search(&re, text, range, UNANCHORED, i32::MIN), Some(vec![]));
    assert_eq!(search(&re, b"zz", (0, 2), UNANCHORED, -1), None);
    // A text that is not UTF-8, searched as bytes, with an empty match
    // inside a character, as in RE2.
    let not_boundary = compile(r"\B");
    assert_eq!(find(&not_boundary, "xé"), Some((2, 2)));
    let bytes = compile("b+");
    let text = b"\xFFbb\xFE";
    assert_eq!(
        search(&bytes, text, (0, 4), UNANCHORED, 1),
        Some(vec![Some((1, 3))])
    );
}

#[test]
fn group_names_and_sizes() {
    let re = compile("(?P<x>a)(b)(?P<1y>c)(?P<x>d)");
    let name = |index| {
        let mut len = 0;
        // SAFETY: a live handle, and a length to write.
        let name = unsafe { ru_re2_internal_group_name(re.0, index, &raw mut len) };
        // SAFETY: a name of `len` bytes.
        let text = || unsafe { slice::from_raw_parts(name.cast::<u8>(), len) };
        (!name.is_null()).then(text)
    };
    // SAFETY: a live handle.
    assert_eq!(unsafe { ru_re2_internal_num_captures(re.0) }, 4);
    let names: Vec<_> = (-1..=5).map(name).collect();
    let expected = [
        None,
        None,
        Some(&b"x"[..]),
        None,
        Some(b"1y"),
        Some(b"x"),
        None,
    ];
    assert_eq!(names, expected);
    let plus = compile("a+");
    // SAFETY: a live handle.
    unsafe {
        assert_eq!(ru_re2_internal_program_size(plus.0), 6);
        assert_eq!(ru_re2_internal_reverse_program_size(plus.0), 6);
    }
    // Only the reverse program is anchored.
    let end = compile("a+$");
    // SAFETY: a live handle.
    unsafe {
        assert_eq!(ru_re2_internal_program_size(end.0), 6);
        assert_eq!(ru_re2_internal_reverse_program_size(end.0), 4);
    }
}

/// A reference to a regex that the `threads` test shares between threads.
struct Shared<'a>(&'a Re);

// SAFETY: a compiled ru_re2 regex is safe to search from several threads at
// once, which is what the `threads` test checks.
unsafe impl Sync for Shared<'_> {}

impl Shared<'_> {
    // A method, so that a closure captures all of `Shared` and not its field.
    fn get(&self) -> &Re {
        self.0
    }
}

#[test]
fn threads() {
    let re = compile(r"(\d+)-(\d+)");
    let shared = Shared(&re);
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let re = shared.get();
                for _ in 0..100 {
                    assert_eq!(find(re, "x 12-34"), Some((2, 7)));
                }
            });
        }
    });
}

#[test]
fn small_dfa_cache() {
    // A quarter of max_mem goes to the lazy DFA cache.
    let options = Options {
        max_mem: 4096,
        ..Options::default()
    };
    let re = compile_with(b"[^a]*a+", &options);
    assert_eq!(error(&re).0, 0);
    let boolean = search(&re, b"a", (0, 1), UNANCHORED, 0);
    let span = search(&re, b"a", (0, 1), UNANCHORED, 1);
    assert_eq!(boolean, Some(vec![]));
    assert_eq!(span, Some(vec![Some((0, 1))]));
}

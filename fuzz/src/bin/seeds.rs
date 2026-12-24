// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Generate seeds from RE2 search cases, API examples and documented
//! compatibility differences. Include several anchors and option sets,
//! including Latin-1, POSIX syntax and the leftmost-longest match.
//!
//! Run `cargo make fuzz-seeds` to populate `fuzz/seeds/<target>/` or
//! `cargo run -p ru-re2-fuzz --features seeds --bin seeds -- OUT_DIR`
//! to choose another directory. The generator owns the numbered
//! `seed-00000` files and preserves unrelated entries.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use ru_re2_fuzz::input::{ANCHORS, Anchor, MAX_PATTERNS, Options, encode, encode_set};

/// One case: the options, the pattern, the text, and the range to search
/// (`None` for the whole text).
struct Case {
    options: Options,
    pattern: Vec<u8>,
    text: Vec<u8>,
    range: Option<Range<usize>>,
}

fn case(pattern: &str, text: &[u8]) -> Case {
    Case {
        options: Options::default(),
        pattern: pattern.into(),
        text: text.to_vec(),
        range: None,
    }
}

/// Patterns and texts covering the public API.
const API_PATTERNS: [&str; 24] = [
    "a",
    "a|ab",
    "ab|a",
    "a$",
    "^b",
    r"\bb",
    r"a\b",
    r"\B",
    r"(\d+)-(\d+)",
    "(a)|(b)",
    "x*",
    "(a*)+",
    "(?m)^b$",
    "(a+)(b*)",
    r"\Ab",
    r"b\z",
    "(?i)AB",
    ".",
    "(?s).+",
    "é|e",
    "(?U)(a+)(a*)",
    "[[:alpha:]]+",
    r"(?P<n>\w+)\s(\w+)?",
    r"\Q.\E|$",
];
const API_TEXTS: [&str; 9] = [
    "",
    "a",
    "ab",
    "ba",
    "abab",
    "1-2 33-44",
    "a\nb",
    "xéx",
    "aaab b",
];

/// One example of each difference that a target can reach, followed by
/// examples of Go's verdicts that differ from RE2's.
fn differences() -> Vec<Case> {
    let never_capture = Options {
        never_capture: true,
        ..Options::default()
    };
    let deep = format!("{}a{}", "(?:".repeat(251), ")".repeat(251));
    vec![
        case(r"\pC", "\u{378}".as_bytes()),
        case(r"\pL", "\u{1C89}".as_bytes()),
        case(r"(?i)\x{1C89}", "\u{1C8A}".as_bytes()),
        case(&deep, b"a"),
        case("(a){0}(b)", b"b"),
        case("(a)(b){0}", b"a"),
        case("(?P<gone>a){0}(?P<kept>b)", b"b"),
        case("(?P<1x>a)", b"a"),
        case("(?P<n>a)|(?P<n>b)", b"b"),
        Case {
            range: Some(0..2),
            ..case("ab$", b"abc")
        },
        case("x*", "é".as_bytes()),
        case(r"a\Cc", b"a\xFFc"),
        Case {
            options: never_capture,
            ..case("(?P<n>a)(b)", b"ab")
        },
        case(r"\B", "xéx".as_bytes()),
        case(".", b"\xED\xA0\x80"),
        case(r"\B|[^a]+.+", "xéx".as_bytes()),
        case(r"\B|é", "aéa".as_bytes()),
        // Go's verdicts that differ from RE2's: a name outside
        // `[A-Za-z0-9_]` and a count too large to parse.
        case("(?P<é>a)", b"a"),
        case("a{1000000000}", b"a"),
    ]
}

/// Cases under Latin-1, where patterns are bytes. They come from RE2's
/// `re2_test.cc`, followed by a Unicode class, an escape that is too large
/// and an any-byte escape.
fn latin1() -> Vec<Case> {
    let cases: [(&[u8], &[u8]); 8] = [
        (b"3\\\xB2\\ \\=\\ 9", b"3\xB2 = 9"),
        (b".........", "日本語".as_bytes()),
        (br"\w+X", b"a aX"),
        (b"\xA5\xD1|\xA5\x64", b"\xA5\xD1\xA5\xD1ac\xA5d"),
        (br"\pL+|\x{100}", b"a\xE9\xD7"),
        (b"(?i)\\C\xE9", b"\n\xC9"),
        // Python str inputs skip a start inside é and round up a split group.
        (b"\xA9a|a", "éa".as_bytes()),
        (b"(.)(.)", "é".as_bytes()),
    ];
    let options = Options {
        latin1: true,
        ..Options::default()
    };
    let case = |(pattern, text): (&[u8], &[u8])| Case {
        options,
        pattern: pattern.to_vec(),
        text: text.to_vec(),
        range: None,
    };
    cases.into_iter().map(case).collect()
}

/// Cases under `posix_syntax`, each with and without `longest_match` and the
/// options that turn parts of the Perl syntax back on.
fn posix() -> Vec<Case> {
    const PATTERNS: [(&str, &str); 16] = [
        ("(a|ab)(c|bcd)(d*)", "abcd"),
        ("(a*)(ab)*(b*)", "abb"),
        ("^b$", "a\nb\nc"),
        ("a**?", "aa"),
        ("(a+*){2}{3}", "aaaaaa"),
        ("a{0,2}*b", "aaab"),
        ("(a){0}?(b)", "ab"),
        ("^*a$+", "a\na"),
        ("[a-]|[]-]", "-]"),
        ("[a-b-c]", "-"),
        ("[[:alpha:]-z]", "-"),
        (r"\d+|[^\s\w]", "é12"),
        (r"\bé*\B", "xéx"),
        ("(?:a)", "a"),
        (r"\pL|\Ca", "a"),
        ("a{1000000000}", "a"),
    ];
    let mut cases = Vec::new();
    for (pattern, text) in PATTERNS {
        for longest_match in [false, true] {
            for extensions in [false, true] {
                let options = Options {
                    posix_syntax: true,
                    longest_match,
                    perl_classes: extensions,
                    word_boundary: extensions,
                    one_line: extensions,
                    ..Options::default()
                };
                cases.push(Case {
                    options,
                    ..case(pattern, text.as_bytes())
                });
            }
        }
    }
    cases
}

/// Decodes the C string literals of `source`, joining adjacent ones.
fn c_strings(source: &str) -> Vec<Vec<u8>> {
    let mut strings = Vec::new();
    let mut bytes = source.bytes().peekable();
    let mut current: Option<Vec<u8>> = None;
    while let Some(byte) = bytes.next() {
        match byte {
            b'"' => {
                let string = current.get_or_insert_with(Vec::new);
                while let Some(byte) = bytes.next() {
                    match byte {
                        b'"' => break,
                        b'\\' => string.push(c_escape(&mut bytes)),
                        _ => string.push(byte),
                    }
                }
            }
            b',' => strings.extend(current.take()),
            _ => {}
        }
    }
    strings.extend(current);
    strings
}

/// Decodes the escape that follows a backslash.
fn c_escape(bytes: &mut std::iter::Peekable<impl Iterator<Item = u8>>) -> u8 {
    let Some(byte) = bytes.next() else {
        return b'\\';
    };
    let digits = |bytes: &mut std::iter::Peekable<_>, first: u8, radix: u32, most: usize| {
        let mut value = char::from(first).to_digit(radix).unwrap_or(0);
        for _ in 1..most {
            let Some(digit) = bytes
                .peek()
                .and_then(|&b: &u8| char::from(b).to_digit(radix))
            else {
                break;
            };
            value = value * radix + digit;
            bytes.next();
        }
        u8::try_from(value & 0xFF).expect("masked to a byte")
    };
    match byte {
        b'n' => b'\n',
        b't' => b'\t',
        b'r' => b'\r',
        b'0'..=b'7' => digits(bytes, byte, 8, 3),
        b'x' => {
            let first = bytes.next().unwrap_or(b'0');
            digits(bytes, first, 16, 2)
        }
        _ => byte,
    }
}

/// Returns the `{ "regexp", "text" }` rows of RE2's `search_test.cc`.
fn search_test() -> io::Result<Vec<Case>> {
    let path = Path::new(re2_oracle::RE2_SOURCE_DIR).join("re2/testing/search_test.cc");
    let source = fs::read_to_string(&path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
    let cases: Vec<Case> = source
        .lines()
        .filter(|line| line.trim_start().starts_with("{ \""))
        .filter_map(|line| {
            let [pattern, text] = <[Vec<u8>; 2]>::try_from(c_strings(line)).ok()?;
            Some(Case {
                options: Options::default(),
                pattern,
                text,
                range: None,
            })
        })
        .collect();
    println!("{}: {} cases", path.display(), cases.len());
    Ok(cases)
}

fn api_cases() -> Vec<Case> {
    API_PATTERNS
        .iter()
        .flat_map(|pattern| {
            API_TEXTS
                .iter()
                .map(move |text| case(pattern, text.as_bytes()))
        })
        .collect()
}

/// The option sets that each case is also written with.
fn option_sets() -> [Options; 7] {
    [
        Options::default(),
        Options {
            case_insensitive: true,
            dot_nl: true,
            ..Options::default()
        },
        Options {
            never_nl: true,
            never_capture: true,
            ..Options::default()
        },
        Options {
            latin1: true,
            ..Options::default()
        },
        Options {
            longest_match: true,
            ..Options::default()
        },
        Options {
            posix_syntax: true,
            ..Options::default()
        },
        Options {
            posix_syntax: true,
            longest_match: true,
            perl_classes: true,
            word_boundary: true,
            one_line: true,
            ..Options::default()
        },
    ]
}

/// RE2 rewrite strings, plus one with an invalid escape and one in `regex`'s
/// syntax.
const REWRITES: [&[u8]; 9] = [
    br"\0", br"\1", br"[\0]", br"\\", br"\2/\1", b"x", br"\9", br"\0\a", b"$1",
];

fn write_target(dir: &Path, target: &str, seeds: &[Vec<u8>]) -> io::Result<()> {
    let dir = dir.join(target);
    fs::create_dir_all(&dir)?;
    // OUT_DIR can also contain hand-written cases or a libFuzzer corpus.
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name();
        if let Some(index) = name.as_encoded_bytes().strip_prefix(b"seed-")
            && index.len() == 5
            && index.iter().all(u8::is_ascii_digit)
        {
            fs::remove_file(entry.path())?;
        }
    }
    for (index, seed) in seeds.iter().enumerate() {
        fs::write(dir.join(format!("seed-{index:05}")), seed)?;
    }
    println!("{}: {} seeds", dir.display(), seeds.len());
    Ok(())
}

fn main() -> io::Result<()> {
    let dir = env::args_os().nth(1).map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("seeds"),
        PathBuf::from,
    );
    let mut cases = differences();
    cases.extend(latin1());
    cases.extend(posix());
    cases.extend(api_cases());
    cases.extend(search_test()?);
    // The empty class must not change capture priority in the lazy loop.
    cases.push(case(r"(((\P{Any})?a)*?)+", b"aa"));
    println!("{} cases", cases.len());

    let (mut search, mut iter, mut replace) = (Vec::new(), Vec::new(), Vec::new());
    for (index, case) in cases.iter().enumerate() {
        let fields: [&[u8]; 2] = [&case.pattern, &case.text];
        for anchor in ANCHORS {
            search.push(encode(case.options, anchor, case.range.clone(), &fields));
        }
        for options in option_sets() {
            let options = if options == Options::default() {
                case.options
            } else {
                options
            };
            search.push(encode(options, Anchor::Unanchored, None, &fields));
            iter.push(encode(options, Anchor::Unanchored, None, &fields));
        }
        let rewrite = REWRITES[index % REWRITES.len()];
        let fields: [&[u8]; 3] = [&case.pattern, &case.text, rewrite];
        replace.push(encode(case.options, Anchor::Unanchored, None, &fields));
    }
    // Only the C++ and Python bindings can receive malformed UTF-8 patterns.
    for pattern in [b"\xFF".as_slice(), b"a**\xFF", b"\xED\xA0\x80"] {
        search.push(encode(
            Options::default(),
            Anchor::Unanchored,
            None,
            &[pattern, b""],
        ));
    }
    let mut set: Vec<Vec<u8>> = cases
        .chunks(MAX_PATTERNS)
        .flat_map(|chunk| {
            let patterns: Vec<&[u8]> = chunk.iter().map(|case| case.pattern.as_slice()).collect();
            chunk
                .iter()
                .map(move |case| encode_set(case.options, &patterns, &case.text))
        })
        .collect();
    // A pattern that RE2 does not add shifts the indexes of the patterns
    // after it. Here `.` is set index 0, and it matches the surrogate in
    // RE2.
    let patterns: [&[u8]; 2] = [br"\L", b"."];
    set.push(encode_set(Options::default(), &patterns, b"\xED\xA0\x80"));
    write_target(&dir, "search", &search)?;
    write_target(&dir, "iter", &iter)?;
    write_target(&dir, "replace", &replace)?;
    write_target(&dir, "set", &set)
}

#[test]
fn regenerating_seeds_preserves_other_files() -> io::Result<()> {
    let root = env::temp_dir().join(format!("ru-re2-seeds-{}", std::process::id()));
    fs::create_dir(&root)?;
    write_target(&root, "search", &[vec![1], vec![2]])?;
    let search = root.join("search");
    fs::create_dir(search.join("manual"))?;
    fs::write(search.join("manual/case"), [3])?;
    fs::write(search.join("seed-other"), [4])?;

    write_target(&root, "search", &[vec![5]])?;
    assert_eq!(fs::read(search.join("seed-00000"))?, [5]);
    assert!(!search.join("seed-00001").try_exists()?);
    assert_eq!(fs::read(search.join("manual/case"))?, [3]);
    assert_eq!(fs::read(search.join("seed-other"))?, [4]);
    fs::remove_dir_all(root)
}

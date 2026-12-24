// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Compare the C++ binding with RE2.

use std::hint::black_box;
use std::sync::{Barrier, LazyLock};
use std::thread;
use std::time::{Duration, Instant};

use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, Throughput, criterion_group, criterion_main};
use ru_re2_bench::{Library, Regex, libraries};

const SIZES: &[(&str, usize)] = &[
    ("16", 16),
    ("32", 32),
    ("1K", 1 << 10),
    ("32K", 32 << 10),
    ("1M", 1 << 20),
    ("32M", 32 << 20),
];

/// Pseudorandom numbers, the same on every run.
struct Random(u32);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_shl(1) ^ 1;
        if self.0 >> 31 != 0 {
            self.0 ^= 0x8888_8eef;
        }
        self.0
    }

    /// Returns a number below `n`.
    fn below(&mut self, n: u8) -> u8 {
        u8::try_from(self.next() % u32::from(n)).expect("less than a u8")
    }
}

/// Lines of printable ASCII.
fn text(len: usize) -> &'static [u8] {
    static TEXT: LazyLock<Vec<u8>> = LazyLock::new(|| {
        let mut random = Random(!0);
        (0..SIZES.iter().map(|&(_, len)| len).max().unwrap_or(0))
            .map(|_| {
                let x = random.next();
                if x.is_multiple_of(31) {
                    b'\n'
                } else {
                    u8::try_from(x % 0x5f + 0x20).expect("ASCII")
                }
            })
            .collect()
    });
    &TEXT[..len]
}

/// Lowercase words of 2 to 10 letters, and the number that have 9.
fn words(count: usize) -> (Vec<u8>, usize) {
    let mut random = Random(!0);
    let (mut text, mut nines) = (Vec::new(), 0);
    for _ in 0..count {
        let len = 2 + random.below(9);
        nines += usize::from(len == 9);
        text.extend((0..len).map(|_| b'a' + random.below(26)));
        text.push(b' ');
    }
    (text, nines)
}

/// Measures `run` for each library in the group `name`, on what `setup`
/// returns. Checks first that `run` returns `expected`.
fn compare<T, R: PartialEq + std::fmt::Debug>(
    c: &mut Criterion,
    name: &str,
    bytes: Option<usize>,
    expected: &R,
    setup: impl Fn(&'static Library) -> T,
    run: impl Fn(&T) -> R,
) {
    let mut group = c.benchmark_group(name);
    if let Some(bytes) = bytes {
        group.throughput(Throughput::Bytes(bytes as u64));
        if bytes >= 1 << 20 {
            group.sample_size(10);
        }
    }
    for (library_name, library) in libraries() {
        group.bench_function(library_name, |b| {
            let state = setup(library);
            assert_eq!(run(&state), *expected, "{name}/{library_name}");
            b.iter(|| run(black_box(&state)));
        });
    }
    group.finish();
}

/// Measures `run` on the compiled `pattern`.
fn regex<R: PartialEq + std::fmt::Debug>(
    c: &mut Criterion,
    name: &str,
    pattern: &str,
    expected: &R,
    run: impl Fn(&Regex) -> R,
) {
    compare(
        c,
        name,
        None,
        expected,
        |library| library.compile(pattern),
        run,
    );
}

fn find(c: &mut Criterion) {
    let text = b"acbbaaabbdd";
    regex(c, "Find", "a+b+", &Some(5), |re| re.find(text, 1));
    regex(c, "FindAllNoMatches", "a+b+", &0, |re| {
        re.find_all(b"acddee", 1)
    });
    let ten = b"acddeeabbax".repeat(10);
    regex(c, "FindAllTenMatches", "a+b+", &10, |re| {
        re.find_all(&ten, 1)
    });
    regex(c, "FindSubmatch", "a(a+b+)b", &Some(3), |re| {
        re.find(text, 2)
    });
}

fn short(c: &mut Criterion) {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
    const ONE_PASS: &[u8] = b"abcddddddeeeededd";
    let literal = [&[b'x'; 50][..], b"y"].concat();
    let class = [&[b'x'; 80][..], b"w"].concat();
    let in_range = [&[b'b'; 80][..], b"c"].concat();
    let long = ALPHABET.repeat(1 << 15);
    let cases: &[(&str, &str, &[u8], bool)] = &[
        ("Literal", "y", &literal, true),
        ("NotLiteral", ".y", &literal, true),
        ("MatchClass", "[abcdw]", &class, true),
        ("MatchClass_InRange", "[ac]", &in_range, true),
        ("AnchoredLiteralShortNonMatch", "^zbc(d|e)", ALPHABET, false),
        ("AnchoredLiteralLongNonMatch", "^zbc(d|e)", &long, false),
        ("AnchoredShortMatch", "^.bc(d|e)", ALPHABET, true),
        ("AnchoredLongMatch", "^.bc(d|e)", &long, true),
        ("OnePassShortA", "^.bc(d|e)*$", ONE_PASS, true),
        ("NotOnePassShortA", ".bc(d|e)*$", ONE_PASS, true),
        ("OnePassShortB", "^.bc(?:d|e)*$", ONE_PASS, true),
        ("NotOnePassShortB", ".bc(?:d|e)*$", ONE_PASS, true),
        (
            "OnePassLongPrefix",
            "^abcdefghijklmnopqrstuvwxyz.*$",
            ALPHABET,
            true,
        ),
        (
            "OnePassLongNotPrefix",
            "^.bcdefghijklmnopqrstuvwxyz.*$",
            ALPHABET,
            true,
        ),
    ];
    for &(name, pattern, text, matches) in cases {
        regex(c, name, pattern, &matches, |re| re.find(text, 0).is_some());
    }
    regex(c, "ReplaceAll", "[cjrw]", &22, |re| {
        re.replace_all(ALPHABET)
    });
}

fn quote_meta(c: &mut Criterion) {
    let special = r"$()*+.?[\]^{|}";
    let plain = "abcdefghijklmnopqrstuvwxyz";
    for (name, text, expected) in [
        ("QuoteMetaAll", special, 2 * special.len()),
        ("QuoteMetaNone", plain, plain.len()),
    ] {
        let bytes = Some(text.len());
        compare(
            c,
            name,
            bytes,
            &expected,
            |library| library,
            |library| library.quote_meta(text),
        );
    }
}

fn compile(c: &mut Criterion) {
    let hard = "((abc)*|".repeat(50) + &")".repeat(50);
    for (name, pattern) in [
        ("Onepass", "^a.[l-nA-Cg-j]?e$"),
        ("Medium", "^((a|b|[d-z0-9])*(日){4,5}.)+$"),
        ("Hard", &hard),
        ("Email", EMAIL),
        ("Unicode", r"^\p{L}[\p{L}\p{N}_]{0,62}$"),
        ("Repeat", r"\w{50}"),
    ] {
        let name = format!("Compile/{name}");
        compare(
            c,
            &name,
            None,
            &(),
            |library| library,
            |library| {
                drop(library.compile(black_box(pattern)));
            },
        );
    }
}

fn matches(c: &mut Criterion) {
    for (name, pattern) in [
        ("Easy0", "ABCDEFGHIJKLMNOPQRSTUVWXYZ$"),
        ("Easy0i", "(?i)ABCDEFGHIJklmnopqrstuvwxyz$"),
        ("Easy1", "A[AB]B[BC]C[CD]D[DE]E[EF]F[FG]G[GH]H[HI]I[IJ]J$"),
        ("Medium", MEDIUM),
        ("Hard", "[ -~]*ABCDEFGHIJKLMNOPQRSTUVWXYZ$"),
        (
            "Hard1",
            "ABCD|CDEF|EFGH|GHIJ|IJKL|KLMN|MNOP|OPQR|QRST|STUV|UVWX|WXYZ",
        ),
    ] {
        sizes(c, &format!("Match/{name}"), pattern, false);
    }
    sizes(c, "Match_onepass_regex", r"(?s)\A.*\z", true);
}

fn sizes(c: &mut Criterion, name: &str, pattern: &str, expected: bool) {
    for &(size, len) in SIZES {
        compare(
            c,
            &format!("{name}/{size}"),
            Some(len),
            &expected,
            |library| library.compile(pattern),
            |re| re.find(text(len), 0).is_some(),
        );
    }
}

/// Searches from one thread and from every core, sharing the regex. The time is
/// for one search by one thread, so it stays the same if searches scale.
fn parallel(c: &mut Criterion) {
    let line = b"this is a long line that contains foo bar baz";
    let submatch = [text(1 << 10), b" gopher@example.com"].concat();
    let cores = thread::available_parallelism().map_or(1, usize::from);
    let cases: &[(&str, &str, &[u8], usize)] = &[
        ("MatchParallelShared", "foo (ba+r)? baz", line, 0),
        ("ParallelMatch", r"\d", b"abc7def", 0),
        ("ParallelSearch/FindIndex", MEDIUM, text(1 << 10), 1),
        ("ParallelSearch/Match", MEDIUM, text(1 << 10), 0),
        (
            "ParallelSearch/FindSubmatchIndex",
            r"(\w+)@(\w+)\.com",
            &submatch,
            3,
        ),
    ];
    for &(name, pattern, text, submatches) in cases {
        for threads in [1, cores] {
            let mut group = c.benchmark_group(format!("{name}/threads={threads}"));
            for (library_name, library) in libraries() {
                bench_threads(
                    &mut group,
                    library_name,
                    threads,
                    &library.compile(pattern),
                    |re| re.find(text, submatches),
                );
            }
            group.finish();
        }
    }
}

fn bench_threads<R>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    name: &str,
    threads: usize,
    re: &Regex,
    run: impl Fn(&Regex) -> R + Sync,
) {
    group.bench_function(name, |b| {
        b.iter_custom(|iters| {
            let barrier = Barrier::new(threads);
            let search = || {
                barrier.wait();
                let start = Instant::now();
                for _ in 0..iters {
                    black_box(run(black_box(re)));
                }
                start.elapsed()
            };
            thread::scope(|scope| {
                let handles: Vec<_> = (0..threads).map(|_| scope.spawn(search)).collect();
                let times = handles
                    .into_iter()
                    .map(|handle| handle.join().expect("a search"));
                times.max().unwrap_or(Duration::ZERO)
            })
        });
    });
}

const SET: &[&str] = &[
    "",
    ".",
    "^.$",
    "a",
    "a*",
    "a+",
    "a?",
    "a|b",
    "a*|b*",
    "(a*|b)(c*|d)",
    "[a-z]",
    r"[a-abc-c\-\]\[]",
    "[a-z]+",
    "[abc]",
    "[^1234]",
    r"[^\n]",
    r"\!\\",
];

fn set(c: &mut Criterion) {
    let long = b"abcdef123</html><!-- test -->13988889181demo@gmail.com";
    for (name, text) in [("Set/findAll", &long[..]), ("Set/match", b"abcd123")] {
        // Every pattern but `^.$` and `\!\\`.
        let expected = SET.len() - 2;
        compare(
            c,
            name,
            None,
            &expected,
            |library| library.compile_set(SET),
            |set| set.matches(text),
        );
    }
    // An empty match before each byte and at the end, from the first pattern.
    let alternation = format!("({})", SET.join(")|("));
    let groups = SET.len() + 2;
    regex(c, "Set/findSubmatch", &alternation, &8, |re| {
        re.find_all(b"abcd123", groups + 1)
    });
}

fn captures(c: &mut Criterion) {
    const HTTP: &str = "(?-s)^(?:GET|POST) +([^ ]+) HTTP";
    let path =
        "/asdfhjasdhfasdlfhasdflkjasdfkljasdhflaskdjhfalksdjfhasdlkfhasdlkjfhasdljkfhadsjklf";
    let request = format!("GET {path} HTTP/1.1");
    regex(c, "EmptyPartialMatch", "", &Some(0), |re| re.find(b"", 0));
    regex(c, "HTTPPartialMatch", HTTP, &Some(path.len()), |re| {
        re.find(request.as_bytes(), 2)
    });
    regex(c, "SmallHTTPPartialMatch", HTTP, &Some(4), |re| {
        re.find(b"GET /abc HTTP/1.1", 2)
    });
    for &(size, len) in &SIZES[2..5] {
        let text = [text(len), b"(650) 253-0001"].concat();
        compare(
            c,
            &format!("SearchPhone/{size}"),
            Some(text.len()),
            &Some(8),
            |library| library.compile(r"(\d{3}-|\(\d{3}\)\s+)(\d{3}-\d{4})"),
            |re| re.find(&text, 3),
        );
    }
}

fn more(c: &mut Criterion) {
    regex(c, "FullMatchEmail", EMAIL, &true, |re| {
        re.full_match(b"john.doe@example.com")
    });
    let (words, nines) = words(1 << 17);
    let unicode = "héllo wörld 日本 ".repeat(1 << 12);
    let cases: &[(&str, &str, &[u8], usize)] = &[
        ("FindAllAlternation", "QXQ|ZYZ|WVW", &words, 0),
        ("FindAllWords", r"\b\w{9}\b", &words, nines),
        ("FindAllUnicode", r"\p{L}+", unicode.as_bytes(), 3 << 12),
    ];
    for &(name, pattern, text, expected) in cases {
        compare(
            c,
            name,
            Some(text.len()),
            &expected,
            |library| library.compile(pattern),
            |re| re.find_all(text, 1),
        );
    }
}

const EMAIL: &str = r"[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}";
const MEDIUM: &str = "[XYZ]ABCDEFGHIJKLMNOPQRSTUVWXYZ$";

criterion_group! {
    name = benches;
    config = Criterion::default()
        .warm_up_time(Duration::from_millis(500))
        .measurement_time(Duration::from_secs(2));
    targets = find, short, quote_meta, compile, matches, parallel, set, captures, more
}
criterion_main!(benches);

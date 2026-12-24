# How ru-re2 works

ru-re2 translates RE2 patterns into Rust `regex` syntax. It delegates matching
to `regex` and `regex-automata`. The Rust crate needs only `alloc`, and the
C++ and Python bindings use the same byte engine.

- [README](README.md) covers installation, building and development.
- [Rustdoc](src/lib.rs) and the [Python README](https://github.com/curioswitch/ru-re2/blob/main/crates/ru-re2-python/README.md) cover the public APIs.
- [Differences](DIFFERENCES.md) describes where behavior differs from RE2.
  Tests refer to the numbered [difference rules](#104-difference-rules).

## 4. Compatibility boundaries

The reference is the pinned C++ release of RE2. Go 1.27's `regexp` provides
a second implementation of the syntax and leftmost-first semantics. The
translator handles `posix_syntax`, so every API supports it. The bindings
have `longest_match` as an option, and the Rust API as [separate types](#6-rust-api).
The C++ wrapper deletes unsupported methods, and the Python API raises for
them.

The byte API can search arbitrary input. UTF-8 patterns reject `\C` because
it can split a code point. In Latin-1 each byte is a character. The translator
sets `(?-u)`, clips Unicode classes at U+00FF, emits high bytes as `\xHH`,
and uses ASCII case folding. In this mode `\C` matches every byte, including
newline under `never_nl`. A Rust Latin-1 pattern containing a character above
U+00FF is invalid. The bindings convert each incoming Latin-1 byte to its
corresponding code point before translation.

## 5. Compilation and search

### 5.1 Range searches

`find_at` can search past the desired end. Slicing the input loses context
for `$` and `\b`. Checking the start after an unanchored search can also
turn a lexer loop into repeated scans of the remaining text.

The Rust API translates each pattern and builds a single `regex` matcher.
The binding crates `ru-re2-cpp` and `ru-re2-python` enable
`__ru_re2_internal_ffi__`. This feature exposes the [shared Rust code](src/ffi/mod.rs)
through the hidden `ru_re2::__re2` module. The bindings compile the translated
pattern directly with `regex-automata`. The module can also
build the Rust API's types with the bindings' options and errors, for bindings
that need no range searches. The [engine](src/ffi/engine.rs) passes the search range
and anchoring to `regex_automata::Input` while keeping the full input
available to assertions.

A boolean search can stop on the first match unless it must cover the
whole range. Searches that return offsets must also resolve greedy
repetitions.

| Anchor | Start | End and context |
|---|---|---|
| Unanchored | Anywhere in range | Full input |
| Start | Exactly at range start | Full input |
| Both | Exactly at range start | Exactly at range end, with full input as context |

`Unanchored` and `Start` use the same leftmost-first matcher. For `Both`,
the engine anchors the start and uses a second matcher built from the same
HIR with `MatchKind::All`. At a fixed start the last matching endpoint is
the longest. For example, `a|ab` on `ab` must consider `ab` even though
`a` already matched. The engine accepts the result only when its endpoint
equals the range end. A boolean query uses `search_half` to obtain that
endpoint. A capture search checks group 0's end in the returned slots.

With `longest_match`, `Unanchored` and `Start` also use the second matcher.
The [shared matcher](src/matcher.rs) implements this for the bindings and the
Rust `longest` types.
A leftmost-longest match starts where the leftmost-first one does, since both
take the first position that matches at all. An unanchored search finds that
start with the first matcher, then runs the second one from there. Its last
matching endpoint is the longest. A search that needs no end offset skips
the second step.

When every branch already requires the absolute end of input, the first
matcher suffices. All three modes let `$`, `\b` and other assertions
inspect text after the search range.

For an empty range, `Start` and `Unanchored` have exactly one candidate.
Use the latter's bounded search. The single-byte literal prefix path in
`regex-automata` 0.4.19 can read the byte immediately after an empty span
for patterns such as `a\P{Any}?`. See [the regression cases](https://github.com/curioswitch/ru-re2/blob/main/tests/integration/range.rs).

### 5.2 Translation

[The translator](src/re2/translate/mod.rs) walks the pattern once with
an explicit stack of groups. Each group tracks the previous atom, the
active greediness flag, and the largest product of nested repetition
counts. A flag change between an atom and its quantifier can change the
quantifier's greediness. The translator holds flag changes back until the
next token. It writes a quantifier ahead of them and adjusts its lazy
suffix.

`regex` rejects a capture name that starts with a digit or that an earlier
group has. The translator puts `_.` before the first kind and a prefix with
a number, such as `_..1.`, before the second. The APIs
[convert names](src/re2/group_name.rs) in both directions. RE2 names cannot
contain a dot, so a converted name is always distinct. A lookup by name finds
the leftmost group.

`regex` drops an atom under `{0}` along with its capture groups, but RE2 still
counts and names them. The translator [replaces such an atom](src/re2/translate/repeat.rs)
with an optional branch that declares the same groups after an empty class.
For example, `(?P<n>a(b)){0}` becomes `(?:[0&&1](?P<n>)()){0,1}`. The branch
cannot match, so its groups never participate. The contents of the groups are
not compiled. `regex-syntax` cannot tell that the branch is impossible, so
`static_captures_len` is `None` for these patterns.

`posix_syntax` turns off the Perl and Unicode escapes, `(?` groups and lazy
operators. It allows consecutive repetition operators. As in RE2, a run of
`*`, `+` and `?` merges into one operator, which also keeps a long run from
exceeding the nesting limit. `^` and `$` match at line boundaries unless
`one_line` is set.

Bracket expressions follow RE2's rules for literal brackets, escapes and
POSIX classes. After an unsuccessful search for `:]`, no later suffix
can contain that terminator. The parser remembers the miss. The table in
[unicode_groups.rs](src/re2/unicode_groups.rs) restricts Unicode property
names to those accepted by RE2. In a union with a negated item, such as
`\D`, `[:^word:]` or `\P{Greek}`, the translator puts literals and ranges in
brackets of their own. This lets `regex-syntax` reuse the folded complement
instead of walking most of Unicode again.

### 5.3 Search syntax

The builders check the translated pattern at the requested nesting limit.
The bindings also use it for size estimates. Both matchers apply two
further rules when compiling the search expression.

- In a string pattern that can match empty, RE2's ASCII `\B` must be at
  a UTF-8 boundary. At a boundary exactly one of Unicode `\b` and `\B`
  holds. Inside a character both fail. The string translation combines
  this check with the ASCII test so an earliest search cannot stop
  inside a character (row 15).
- An empty class gives enclosing expressions an unknown minimum length
  in `regex-syntax`. This affects the way a zero-or-more loop is compiled.
  In that case the search expression can represent the class as a
  character after the absolute end, preserving both its impossibility
  and the position of each capture (row 19).

`regex` parses the pattern it is given, so `RegexBuilder::build` skips its own
parse when neither rule can apply. It looks in the translated text for `\B`,
`[^` and `&&`, since the translator writes every class that may be empty as a
negation or an intersection. With full DFA support, a lazy cache below the
default also needs the parse, for the reason below.

Cargo can enable `regex-automata/dfa-build` through another dependency.
With a small lazy cache, `regex-automata` 0.4.19 can choose its
`ReverseInner` strategy without successfully building either reverse
automaton for the prefix. Searching then panics. The range engine disables
the optional full DFA. The ordinary `regex` builder exposes no equivalent
switch. With full DFA support and a cache below the default, unanchored
concatenations without a fast prefix filter get the prefix `(?s:\z.)?`
for strings or `(?s-u:\z.)?` for bytes. A character cannot follow the end
of the input, so this matches only the empty string and adds no captures.
Its variable width and universal class prevent the reverse strategy.
The added states count toward the ordinary NFA size limit.

## 6. Rust API

The string and byte types retain the original RE2 patterns alongside
the compiled matchers. This lets `as_str`, `patterns` and formatting show
the input as written. The underlying `regex` values hold the translation.
For the pattern `[[a]]`, `re.as_ref().as_str()` returns `[\[a]\]`.
They also have the [translated capture names](#52-translation). For
`(?P<1x>a)(?P<n>b)(?P<n>c)` these are `_.1x`, `n` and `_..1.n`. The `Debug`
output of `Captures` comes from `regex`, so it shows them too.

A [Rust regex](src/newtype.rs) shares the original pattern with its builder
and clones through an `Arc<str>`. Methods such as `find` and `is_match`
forward to the underlying `regex` value. `Regex`, `RegexSet` and
`Captures` do not implement `Deref`, which would silently expose any `regex`
method that they lack, with its own template syntax and capture names. `AsRef`
and `From` give the value to a library that needs a `regex` type. The bindings keep the translated pattern
for program size estimates. Without `std`, concurrent calls may compile the
same `regex!` literal more than once. Only one result is stored.

A [set](src/set.rs) shares its pattern strings with its builder. When
`add` succeeds, `Arc::make_mut` copies the list if another set or builder
still holds it. Previously built sets keep their patterns and indices.

After an empty match, `regex`'s iterators over bytes step one byte, and RE2
steps one UTF-8 character. So `bytes::Matches`, `Split` and `SplitN` are
ru-re2's own types. They use `regex`'s iterator and [drop the empty
matches](src/step.rs) that it finds inside a character it should have stepped
over. A match of `\B` that a search finds there first is kept, as in RE2. The
replacement methods use the same iterators. For `&str` and Latin-1, `regex`
already steps as RE2 does.

The [replacement methods](src/replace.rs) accept RE2 templates directly.
The [translator](src/rewrite.rs) converts each single-digit reference
to a braced Rust reference, so `\12` becomes `${1}2`. It escapes literal
dollar signs when expanding groups. Templates without references use
`NoExpand` to skip capture extraction. An invalid template leaves the
input unchanged.

The string and byte APIs wrap captures so `Captures::expand` uses the same
syntax for direct searches, iterators and replacement callbacks. The wrapper
also looks up groups by their names in the RE2 pattern. Callback
output is appended literally. The underlying `regex` values use `regex`'s
replacement syntax.

The [`longest` modules](src/longest.rs) search for the leftmost-longest match.
`regex` always searches leftmost-first, and other crates cannot construct its
`Match`, `Captures` or `CaptureLocations`. A builder option would therefore
leave some methods of `Regex` leftmost-first. `longest::Regex` has its own
result types and no underlying `regex` value. `build_longest` creates it
from the ordinary builder, so both kinds share all options. It has no
`shortest_match`, whose result does not depend on the kind of match. Each
module compiles the [`Replacer` trait](src/replacer.rs) for its own `Captures`.

## 7. Errors, options and limits

### 7.1 Error conversion

Translation errors carry an RE2 code and the offending text. Parser errors
retain their kind until the public boundary. Inferring a code by inspecting
an error message would also inspect the quoted pattern. The bindings accept
pattern bytes, so error arguments can contain invalid UTF-8 or NUL.

### 7.2 Builders

The four builders use the same [setters and `Options` struct](src/options.rs).
At build time, `apply_options!` forwards the flags and any explicit limits
to both backends. The translator handles
`literal`, `never_nl`, `never_capture`, Latin-1 and the POSIX syntax
options. The Rust builders omit
`unicode`, `octal`, `ignore_whitespace`, `crlf` and `line_terminator`.
Changing options after adding a pattern to a set requires revalidating
that pattern during the final build.

### 7.3 Binding options

Both bindings use the same [option conversion](src/ffi/mod.rs). Positive
`max_mem` maps to a per-program NFA limit of `max_mem + max_mem / 4` and
a lazy DFA cache capacity of `max_mem / 4`. Nonpositive values select
the defaults. As in RE2, `perl_classes`, `word_boundary` and `one_line` have
no effect without `posix_syntax`. The C++ wrapper handles logging.

### 7.4 Resource limits

The default nesting limit is 250. The default NFA limit is 10 MiB per
program and the default lazy DFA capacity is 2 MiB per cache. Concurrent
searches can use separate caches. These settings do not bound total process
memory. Callers that accept untrusted patterns should also bound their input
length and the number of compiled regexes they retain.

The bindings check both range matchers against the configured limit.
A full match may require an NFA where the Rust API can use a literal
dictionary. The same size limit can therefore admit a pattern in the
Rust API and reject it in the bindings.
[Range tests](https://github.com/curioswitch/ru-re2/blob/main/tests/integration/range.rs) exercise both sides of the size limit.

## 8. C++ binding

### 8.1 API coverage

The C++ binding provides `RE2`, `RE2::Set`, `RE2::Arg` and `LazyRE2`.
The `ru-re2-cpp` crate links the C++ wrappers to Rust through a private
C ABI. Its functions use the `ru_re2_internal_` prefix. Only the C++
headers are installed. The wrappers handle numeric conversion, rewriting and
convenience functions. See [the compatibility table](DIFFERENCES.md) for
unsupported methods.

### 8.2 Ownership and concurrency

[The private header](https://github.com/curioswitch/ru-re2/blob/main/crates/ru-re2-cpp/cpp/capi.h) defines the contract.
Read-only calls may share a live handle. Mutations and destruction require
exclusive access, even after a failed compile. Each match writes into the
caller's own output storage. Groups that did not match have `SIZE_MAX` for
both offsets. The [slot layout](src/ffi/slot.rs) relies on the
transparent representation of `NonMaxUsize` and the zero niche of its option.

Errors are returned by value, with strings that the handle owns. The next
failed add or compile of a set invalidates them. A set search that panics
returns its own value, and the C++ wrapper reports it as `kInconsistent`.
The Rust and C++ halves of the binding build from the same revision and
share one options layout.

### 8.3 Program size

Envoy and cel-cpp reject a pattern whose RE2 program is too large. `regex`
has no such program, so [the estimator](src/ffi/program_size.rs) adds up
the instructions that RE2 would emit for each part of the parsed pattern.
It models only what matters for ordinary ASCII patterns:

- alternatives that share a prefix
- a literal after a leading `^`, which RE2 leaves out of the program
- anchors, loops and capture groups
- the ranges in a class

It does not reproduce RE2's compiler, and one pattern with a different
count is not a bug. [The tests](https://github.com/curioswitch/ru-re2/blob/main/tests/integration/re2/program_size.rs)
include sizes for patterns from Envoy, cel-cpp and protovalidate, and for
route and host tables near Envoy's limit of 100. Each estimate must be
within 15% of RE2's count, or within 6 instructions for a small program.
Change the estimator only if a common kind of pattern falls outside that.

### 8.4 Compatibility headers

The default namespace is `ru_re2`. The compatibility headers use the inline
namespace `re2::ru_re2_v0`. This gives existing callers the spelling
`re2::RE2` while keeping separate linker symbols when another translation
unit uses upstream RE2. Mixing the two types across a function boundary is
unsupported. A forward declaration of `re2::RE2` declares a second class,
which makes the name ambiguous in a file that also includes the header.

The Bazel root overrides both `re2` and `ru-re2`. The compatibility module
aliases `@re2//:re2` to `@ru-re2//:re2_compat`. [The swap tool](https://github.com/curioswitch/ru-re2/tree/main/crates/ru-re2-swap)
edits the consumer's module file and uses Bazel's JSON graph to check
the overrides and the requested `rules_rust` version. It does not run the
consumer's build. Run it in a disposable checkout. The swap workflow pins
Envoy and cel-cpp revisions, and the container images that build them on
Linux. A runner upgrade therefore does not change their compiler or system
libraries.

Upstream RE2 disables `-Wmissing-field-initializers` for the rest of each
translation unit. The ru-re2 headers leave the compiler settings alone.
Envoy omits fields in several files that include RE2 and builds with
`-Werror`. Only the
[swap workflow](https://github.com/curioswitch/ru-re2/blob/main/.github/workflows/swap.yaml)
keeps that warning nonfatal for Envoy's sources.

### 8.5 Linking

CMake uses Corrosion to build the Rust static library. The default wrapper
uses `std::string_view`. Enable `RU_RE2_INSTALL_RE2_COMPAT` for the abseil
wrapper. The install test builds an external consumer against both packages.

Bazel builds the same C++ sources in both namespaces. By default `ru-re2-cpp`
bundles Rust's standard library. For a binary with a shared Rust runtime,
set `@ru-re2//:rust_runtime` to the consumer's static runtime. The rlibs must
precede that archive for GNU ld. Dynamic linking on Linux also needs
`default_allocator_library` set to an empty library, because `rules_rust`'s
default calls allocator symbols that Rust 1.87 and later mangle. [Link tests](https://github.com/curioswitch/ru-re2/tree/main/crates/ru-re2-cpp/tests/link)
combine both RE2 implementations and another Rust crate.

## 9. Python package

The [PyO3 extension](https://github.com/curioswitch/ru-re2/tree/main/crates/ru-re2-python/src)
implements the Python API. A shared 128-entry Rust LRU cache keys compiled
patterns by their type, contents, flags and a snapshot of the mutable `Options`.
The keys borrow immutable `str` and `bytes` storage through PyO3. Other pattern
types bypass the cache. Compilation happens outside the cache lock.
The first call to `Set.Compile()` consumes the builder. On success, a
`OnceLock` makes the immutable set available to concurrent searches.

The scanner and `Set.Match` borrow `str` and `bytes` directly. For other
contiguous inputs they hold a buffer export until the search or iterator
finishes. The slice ends before a callback or yield. Long searches detach
for every kind of input. They do not lock the object, because detaching would
release the lock and writes through other views would not take it. Callers must
not write to the text during a search. Strided buffers and exporters that redirect
ownership to another object are copied once.

Bulk operations reuse capture storage. Literal substitutions need only
the whole match. Each match returned to Python or passed to a callback
owns its offsets and retains the original input for slicing.

A byte pattern can find a candidate inside a UTF-8 character of a Python
string. Skipping to the candidate's end can miss a valid overlapping
match. Retrying at every character can scan the same suffix repeatedly.
On the first such candidate the scanner switches to a cached matcher
that requires a character boundary at the start. It uses the same size
limits and reports a compilation error if the extra assertion exceeds
them. Later searches of strings with that pattern keep using it, although it
can be slower on non-ASCII text, because trying the original matcher first in
each search can also scan the same suffix repeatedly. Searches of bytes
continue to use the original matcher.

The matcher uses UTF-8 byte offsets, but Python indexes a `str` by character.
For a non-ASCII `str`, the scanner converts `pos` and `endpos` to bytes before
the search and each match's offsets to characters after it. An iterator counts
from the previous match. A separate call with a nonzero `pos` counts from the
start of the string, so a lexer loop scans the prefix again for each token.

Long searches can release the GIL. After a short match near the start of
a search, the iterator keeps the GIL for the next search to avoid the
overhead of repeatedly releasing and reacquiring it. Each iterator tracks
this independently.

The [Python release workflow](https://github.com/curioswitch/ru-re2/blob/main/.github/workflows/release-python.yaml)
builds all three [wheel variants](https://github.com/curioswitch/ru-re2/blob/main/crates/ru-re2-python/README.md#wheels)
from the same sources. The free-threaded stable ABI build enables
`pyo3/abi3t-py315`.

## 10. How compatibility is tested

### 10.1 Reference implementations

The unpublished [ru-re2-test](https://github.com/curioswitch/ru-re2/blob/main/crates/ru-re2-test/src/lib.rs)
crate compiles the same pattern and options with the Rust byte API and the
bindings' range engine. Tests and fuzz targets compare the resulting
matches and capture offsets.

The RE2 oracle serializes cache installation across target directories.
It verifies each release archive and stages its contents before replacing
an older copy and building the C++ shim. `RU_RE2_ORACLE_SYSTEM=1` selects
a local installation. pkg-config checks the SONAME, so verify the release
separately. Go's oracle uses the local Go 1.27 toolchain. Its startup
self-test checks the private search entry point against `FindSubmatchIndex`.

### 10.2 Fuzz targets

All targets vary `posix_syntax`, `longest_match`, `perl_classes`,
`word_boundary` and `one_line`. Under `longest_match` they use the `longest`
types.

`syntax` tests the public byte builder without captures, in UTF-8 and
Latin-1. It checks compilation even when the pattern exceeds the search
targets' program size limit. `search`, `iter`, `replace` and `set` decode the format in
[input.rs](https://github.com/curioswitch/ru-re2/blob/main/fuzz/src/input.rs). They compare the Rust and native APIs with
RE2 and consult Go where applicable. All five targets select the matching
reference before comparing results, using RE2 with the Unicode tables
specified by the [difference rules](#104-difference-rules). When Go cannot check
a disputed nullable loop, the harness replays the translated expression
with a Pike VM and marks each outer nullable loop with a capture. The
selected branch must include a marked loop and reproduce all reported
groups. RE2 still checks the leftmost start and accepts the whole span.

The `python` target shares the `search` input format. It embeds CPython
with PyO3 and registers the linked Rust extension as a built-in module.
Rust coverage guides libFuzzer. CPython and the pinned google-re2 wheel
run without instrumentation. The target compares compilation, group
metadata, ranged searches, iteration, splitting and substitution on
bytes and strings, including Latin-1 byte patterns on strings. It computes
the expected matches one google-re2 search at a time over bytes, resuming at
the next character boundary after a rejected start and stepping forward after
an empty match. Go isn't linked into it, so row 19 applies the replay to each
of those searches in which a nullable loop takes part. google-re2 must still
find the same start and accept the whole span. Its own `findall`, `split` and
`subn` then run over the expected matches.

A known difference in spans alone cannot explain arbitrary replacement
output. For C++ the harness replays searches through `ru-re2-cpp`, including RE2's
empty-match advancement, checks each divergence, and reconstructs the exact
bytes and count. Keep a minimized regression test when a target fails.

### 10.3 Test suites

The [Rust integration tests](https://github.com/curioswitch/ru-re2/tree/main/tests/integration)
share one Cargo target. API tests cover behavior specific to ru-re2, and
`crates/api-parity` runs common consumer code against both ru-re2 and
`regex`. Put minimized failures in `regression.rs` and tests of private
implementation details next to the code they exercise.

A port of an RE2 test keeps the patterns, options, texts and results of the
original. If a [difference](https://github.com/curioswitch/ru-re2/blob/main/DIFFERENCES.md)
rules a case out, skip the case with a link to the difference instead of
changing it.

| Suite | Command |
|---|---|
| Rust API, regressions and RE2 compatibility | `cargo test -p ru-re2` |
| Shared Rust API | `cargo make api-parity` |
| [Ports of RE2's tests](https://github.com/curioswitch/ru-re2/tree/main/tests/integration/re2) of parsing, searching, options and quoting, and program sizes | `cargo test -p ru-re2 --test integration re2::` |
| [Ports of RE2's exhaustive and random tests](https://github.com/curioswitch/ru-re2/blob/main/fuzz/tests/exhaustive.rs) | `cargo make test-exhaustive` |
| Differential fuzzing | `cargo make fuzz` |
| Unicode rewriter over every code point | `cargo make test-exhaustive` |
| Upstream C++ suites, [exclusions](https://github.com/curioswitch/ru-re2/blob/main/crates/ru-re2-cpp/tests/upstream/manifest.txt) and consumer tests | `cargo make test-cpp` and `cargo make bazel` |
| Python API and regressions, and a [port of RE2's Python tests](https://github.com/curioswitch/ru-re2/blob/main/crates/ru-re2-python/tests/test_re2.py) | `cargo make python` |

google-re2 can report an empty match twice
([google/re2#595](https://github.com/google/re2/issues/595)). The `python`
fuzz target expects it once.

### 10.4 Difference rules

[DIFFERENCES.md](DIFFERENCES.md) describes the differences for users. Tests
and comments refer to them by the row numbers below. The fuzz filters in
[differences.rs](https://github.com/curioswitch/ru-re2/blob/main/fuzz/src/differences.rs)
use the names. When you add a difference, add a row here, and describe it in
the guide if users could care about it. Don't reuse the retired numbers 5, 7, 10, 11, 13, 18 and 21.

| Row | Name | Cause and details |
|---|---|---|
| 1 | `unassigned_c` | `\p{C}` is `regex`'s `Other`, which includes `Cn`. RE2's `C` is only `Cc`, `Cf`, `Co` and `Cs`. |
| 2 | `unicode_version` | RE2 has Unicode 15.1.0 tables and ru-re2 has 16.0.0. The guide mentions this only in its introduction. |
| 3 | `limits` | See [resource limits](#74-resource-limits). Where RE2 rejects a pattern as too large, ru-re2 may report Go's syntax error, as for `\pL{1000}\C`. |
| 4 | `program_size` | See [program size](#83-program-size). |
| 6 | `capture_names` | Names follow Go's `isValidCaptureName`. RE2 accepts letters, marks, decimal digits, `Nl` and `Pc` (`re2/parse.cc:2054-2085`). |
| 8 | `set_out_of_memory` | RE2's set DFA cannot fall back to the NFA. `Set::Compile` fails if it cannot run a test search (`re2/compile.cc:1247-1256`), and `Set::Match` reports `kOutOfMemory` (`re2/set.cc:148-164`). |
| 9 | `max_mem` | See [binding options](#73-binding-options). With 0 or less, RE2 allows 100,000 instructions. |
| 12 | `rejects_any_byte` | The filter accepts the error only if RE2 compiles the pattern and `\C` is its first error in ru-re2. |
| 14 | `never_capture_named` | RE2's parser checks `NeverCapture` for `(` but not for `(?P<name>` (`re2/parse.cc:2316`, `:2151`). |
| 15 | `str_char_boundary` | A `&str` search reports the next match of RE2's whose positions are all on character boundaries, or none. In Python, a Latin-1 position inside a character moves to its end, and `lastindex` still compares byte offsets. |
| 16 | `loose_utf8` | See [malformed text](#malformed-text-row-16). |
| 17 | `surrogate_pattern` | RE2's pattern decoder rejects overlong forms and values past U+10FFFF, but not surrogates (`StringViewToRune`, `re2/parse.cc:1424-1449`). |
| 19 | `nullable_loop_priority` | See [nullable loops](#nullable-loops-row-19). |
| 20 | `repeat_count_overflow` | RE2's `ParseInteger` gives up and `{` becomes a literal. The error comes before any error of the operator itself and omits a following `?`, as in Go. |
| 22 | `absent_apis` | `regex` has nothing equivalent. C++ declares the methods deleted, with a reason where C++26 allows it. |
| 23 | `re_flags` | `re.U` is an error for a bytes pattern, and so is passing both `options` and `flags`. |
| 24 | `template_text` | google-re2 decodes the whole template with `unicode_escape`, which reads UTF-8 as Latin-1. ru-re2 decodes only the escapes. It warns for each invalid one, once per call. google-re2 warns for the first between two group references, once per match. |
| 25 | `python_surface` | Types, argument checks, buffers and logging in Python. |
| 26 | `latin1_paren_message` | RE2 quotes `whole_regexp_`, the pattern as given, for `missing )` and `unexpected )`. It quotes the pattern as UTF-8 for other errors. A Rust error is a `String`, so `bytes::Regex` always quotes UTF-8. Too minor for the guide. |
| 27 | `malformed_pattern_error` | The bindings validate the whole pattern before parsing. RE2 decodes as it parses, and does not decode the name of a POSIX class at all. |

#### Go as a second reference

The fuzz targets consult Go (`crates/go-oracle` and `fuzz/src/go.rs`)
when ru-re2 and RE2 disagree. For searches, iteration and rewrites, a
result that matches Go passes. Otherwise, the fuzz filters check whether
one of the rows explains the result.

**Compilation.** The harness accepts a different compilation result from
Go only for the cases in rows 3, 6, 12 and 20 (`go::go_verdict_row`).
For example, Go accepts property names such as `\p{greek}`, `\pl` and
`\p{Letter}`. Accepting those in ru-re2 would require a new row.
For rows 6, 12 and 20, an earlier RE2 error takes precedence. In
`\p{greek}\C`, the parser must report the error in `\p{greek}` first.

**When Go cannot serve as a reference.** The harness relies on RE2 and
the rows for the following searches.

- `posix_syntax` and `longest_match`. Go does not check compilation under
  `posix_syntax` either, so row 20 must give the exact error for the first
  overflowing count.
- Latin-1 input. For compilation checks the harness can still pass the
  pattern characters to Go and replace `\C` with `.`.
- Input containing a newline when `never_nl` is enabled.
- Invalid UTF-8 or ranges that start or end inside a character.
- Ranges ending before the end of the input when an assertion can
  observe the omitted suffix. For patterns without such assertions,
  the harness can safely pass Go the prefix ending at the range boundary.
- Searches where Unicode 17.0.0 could change the result. The harness
  checks for `\p`, `\P` or case folding and for input characters whose
  classes or case mappings changed since Unicode 16.0.0 (`go::tables`).

Go has no `never_capture`, so only group 0 is compared under it.

**Empty matches inside a character.** Go and `Regex` search only at
character boundaries (row 15). RE2 and `bytes::Regex` can also report
empty matches within a character. For example, `\B` on `"bǆaa"` matches
`2..2` in RE2 and `bytes::Regex` and `4..4` in Go.

For byte searches, `Subject::go_search` and `go_matches` supplement the
Go results with empty matches that RE2 finds when anchored inside a
character. A single search, `Replace` or set search uses the earliest
match. Iteration and `GlobalReplace` include every such match outside
the spans returned by Go, except in a character that they step over after an
empty match.

#### Unicode data (rows 1 and 2)

Unicode 16.0.0 added 5,185 code points, introduced uppercase forms for U+019B
and U+0264, and moved U+1171E from `Mn` to `Mc`. The 50 affected ranges are
listed in `crates/re2-unicode16/src/set.rs`. For example, U+1C89 is new in
16.0.0. `\pL` matches it, and `(?i)\x{1C89}` matches U+1C8A, in ru-re2 and Go
but not in RE2.

The fuzz targets do not take Go's answer for characters that Unicode 17.0.0
changed. These are its new code points, existing letters that gained a case
pair, such as U+A7D3, and U+0295, which moved from `Ll` to `Lo`.

A different match span alone cannot distinguish a Unicode version change
from a bug. To check these rows, `crates/re2-unicode16` rewrites patterns
so RE2 can use the same character sets as ru-re2. Its scanner parses
RE2 syntax independently of the ru-re2 translator.

- Each Unicode class becomes an explicit list of character ranges.
- For case-insensitive searches, literals and bracket ranges whose case
  mappings changed expand to all their Unicode 16.0.0 equivalents.
- Groups, flags and other syntax stay unchanged.

Row 1 applies to substitutions for the Unicode `C` category. Row 2
applies to other Unicode substitutions and changes in case folding.
RE2 must accept the rewrite and produce exactly the ru-re2 result with
the same options. When a second difference applies, the tests account for it
after choosing the Unicode reference. For example, `(?P<n>\x{1C89})`
under case folding and `never_capture` uses the new case pair in row 2
and omits the named group as described in row 14.

#### Malformed text (row 16)

RE2 compiles a class that holds every code point from U+0080 to U+10FFFF as
three lead-byte ranges, each followed by any continuation bytes
(`Add_80_10ffff`, `re2/compile.cc:655-660`). Such classes include `.`,
negated classes, `\D` and `\p{Any}`. They match these malformed sequences:

- overlong three-byte forms, `E0 80..9F xx`
- surrogates, `ED A0..BF xx`, which any class spanning them matches, and
  which `\x{D800}` can name
- overlong four-byte forms, `F0 80..8F xx xx`
- values above U+10FFFF, `F4 90..BF xx xx`

Neither engine matches overlong two-byte forms (`C0`, `C1`), lead bytes from
`F5` or lone continuation bytes. After an empty match, RE2's `GlobalReplace`
steps over a surrogate as one character. For `x*` on `ED A0 80` it makes 2
replacements and `bytes::Regex` makes 4, as Go does.

#### Nullable loops (row 19)

A repeated expression can match the empty string before trying an
alternative that consumes input. RE2's DFA, NFA and BitState engines agree
with each other. The difference arises during compilation.

- `Prog::Flatten` (`re2/prog.cc`) copies loop and alternation instructions
  into lists, and a capture instruction inside a loop changes which ones. On
  `"ab"`, `(?:(?:^|a)*)+?` gives `0..1` but `((?:^|a)*)+?` gives `0..0`.
- RE2 merges nested repetitions of different operators, so `(?:a??)*?`
  becomes `a*?` (`PushRepeatOp`, `re2/parse.cc`, and
  `Regexp::StarPlusOrQuest`, `re2/regexp.cc`). It also merges runs of
  repetitions of one character (`CoalesceWalker`, `re2/simplify.cc`). A
  capture group stops the merge. Go merges only nested repetitions of the
  same operator and greediness, and `regex` merges none.

The capture discrepancy in [rust-lang/regex#1432](https://github.com/rust-lang/regex/issues/1432)
is separate. A class that can never match must not change the priority of a
nested loop. For `((([^\x00-\x{10FFFF}])?a)*?)+` on `"aa"`, anchored at both
ends, group 1 spans `0..2` in ru-re2, RE2 and Go.

Whenever the harness can compare against Go, it requires an exact match for
all spans, captures and replacement output. Otherwise the filter accepts a
difference only if all of the following checks pass.

- The pattern that ru-re2 gives `regex` has a `*`, `+` or `{n,}` whose
  operand can match empty and can consume.
- A Pike VM replay with additional captures around nullable loops shows that
  a loop participated in the selected branch and that the original captures
  agree.
- Both engines find a match that starts at the same position. RE2's match is
  that of the rewrite for rows 1 and 2, on the full text, with row 15's
  stepping where it applies.
- RE2 accepts the reported span anchored at both ends with the same
  surrounding context. Every participating capture fits inside the match.
- At each iteration RE2 checks the next leftmost start from the end ru-re2
  reported. The iterator may skip an empty match at the previous end only
  where RE2 accepts that empty span. The same check applies when the iterator
  stops.
- A replaced output replaces exactly the matches that ru-re2 reports.
- Inside a character, where a `bytes` type's empty match is RE2's and not
  Go's, the filter excuses only which empty groups the match sets.

The filter never applies to `longest_match`, where ru-re2 must give RE2's
captures. Where Go has no answer, RE2 can confirm that a span matches, but the
filter cannot establish which valid end or in-bounds captures ru-re2 should
prefer. The [nullable loop tests](https://github.com/curioswitch/ru-re2/blob/main/tests/integration/nullable.rs)
check capture priority, iteration, replacements and set membership.

## 11. Measuring changes

Run `cargo make python-bench` for compile, search and lexer timings.
The [benchmark](https://github.com/curioswitch/ru-re2/blob/main/crates/ru-re2-python/bench/bench.py) reports comparisons
with google-re2 and Python's `re`. Repeat on an idle machine.

## 12. Release checks

Run `cargo make check` and `cargo make test-exhaustive` before tagging a green
commit. Rust CI runs on every pull request and push to main. The C++ and
Python workflows run when their files or the library change. Python pull
requests cover one interpreter per wheel ABI on each platform. Pushes to main
and manual runs use the full matrix. They also cross-build with Zig and test
the published crate. C++ always uses the full matrix. The consumer checks with
Envoy and cel-cpp run only on main and manually.

CI runs unit tests and doctests on the unpacked Rust crate and checks
small caches with full DFA support enabled by a downstream dependency.
The standard CI matrix tests `ru-re2`, `ru-re2-cpp` and the API parity
examples on Linux, macOS and Windows. Linux x86-64 also reports coverage.
A separate job tests the fuzz harness and the reference implementations and
runs the exhaustive tests. The fuzz workflow runs every target nightly, with
AddressSanitizer.
[Miri](https://github.com/curioswitch/ru-re2/blob/main/.github/workflows/miri.yaml) checks the C ABI for invalid pointer use and data races. It runs on
main and on pull requests that change the C ABI.
See the [development commands](README.md#development) for local prerequisites.

Pushing a `v*` tag starts both release workflows. Each checks its package
version against the tag before publishing. The [Rust workflow](https://github.com/curioswitch/ru-re2/blob/main/.github/workflows/release.yaml)
publishes `ru-re2` to crates.io. The [Python workflow](https://github.com/curioswitch/ru-re2/blob/main/.github/workflows/release-python.yaml)
tests the wheels and publishes them with the source distribution to PyPI.
Manual runs perform a dry run for Rust and publish to TestPyPI for Python.

## 13. Upgrading dependencies

The [Rust](https://github.com/curioswitch/ru-re2/blob/main/.github/workflows/ci.yaml),
[C++](https://github.com/curioswitch/ru-re2/blob/main/.github/workflows/ci-cpp.yaml) and
[Python](https://github.com/curioswitch/ru-re2/blob/main/.github/workflows/ci-python.yaml)
workflows define the tested platforms. Rust CI also checks the minimum
Rust toolchain and runs compile checks for embedded `no_std`, WebAssembly
and big-endian targets.

- When upgrading `regex` within or beyond 1.13, compare `Builder::default`,
  `build_one_string` and `build_one_bytes` with [Config](src/compile.rs).
  Run `crates/api-parity/regenerate.sh PATH_TO_REGEX_SRC`, inspect the
  inventory diff and update the consumer tests and builder options.
- For `regex-automata` changes, recheck the slot representation, literal
  prefix behavior, empty matches and set parsing. Run Miri.
  Recheck the `ReverseInner` guard with
  `cargo test --locked -p ru-re2 -p ru-re2-cpp --features regex-automata/dfa-build --test integration --test capi small_dfa_cache`.
- Recheck Unicode tables, class negation around surrogates and case folding
  on `regex-syntax` upgrades. Revisit rows 1 and 2 and the Unicode versions in the
  introduction of [DIFFERENCES.md](DIFFERENCES.md). Rerun the string
  boundary and nested-loop regressions in `tests/integration/regression.rs`.
- Compare `crates.bzl` with `cargo tree -p ru-re2-cpp -e normal -f '{p} [{f}]'`.
  Cargo.lock provides Bazel's checksums and versions.
- The Python release workflow uses `cargo-about` to generate
  `THIRD_PARTY_LICENSES.txt` for the Rust dependencies bundled in wheels.

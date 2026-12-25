# ru-re2


[![License](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)
[![CI](https://github.com/curioswitch/ru-re2/actions/workflows/ci.yaml/badge.svg)](https://github.com/curioswitch/ru-re2/actions/workflows/ci.yaml)

ru-re2 (pronounced `roo-ree-two`) is a regex library for Rust supporting
[RE2 syntax](https://github.com/google/re2/wiki/Syntax). It does not implement a
regex engine - that is left to the venerable [`regex`](https://github.com/rust-lang/regex) crate
that is the de-facto standard for Rust code. This library works by translating RE2
syntax into a form that evaluates correctly with `regex`. While the syntax of `regex` is quite similar
to RE2, there are enough differences that keep our translation logic significant, though not massive.
You can see the list of translations in [DESIGN.md](./DESIGN.md#translations).

Use it when a schema, configuration format or API requires RE2 syntax, for example when
supporting [CEL](https://cel.dev/).

Rust `regex` is a strong library and generally matches faster than RE2, for small patterns as well as large inputs.
This project also provides a [Python package](https://github.com/curioswitch/ru-re2/blob/main/crates/ru-re2-python/README.md)
and a [C++ library](#c) to let existing projects using RE2 try ru-re2 with drop-in replacements.
Python wheel coverage is complete and will run on any Python version including future ones and free-threaded.
If you are moving from RE2 or google-re2, see the [compatibility guide](DIFFERENCES.md) for some small behavior differences.

## Usage

Add ru-re2 to `Cargo.toml`.

```toml
[dependencies]
ru-re2 = "0.1"
```

Compile a pattern once and reuse it. In this example, `\Q` and `\E`
make the brackets in `[WARN]` literal.

```rust
use ru_re2::Regex;

let warnings = Regex::new(r"\Q[WARN]\E (?P<message>.+)").unwrap();
let log = "[WARN] low disk space\n[INFO] cleanup started\n[WARN] disk full";
for caps in warnings.captures_iter(log) {
    println!("{}", &caps["message"]);
}
```

Use `bytes::Regex` for input that may contain invalid UTF-8 and `RegexSet`
to check several patterns at once. To match the entire input, use
`\A` and `\z` around the pattern.

```rust
use ru_re2::Regex;

let port = Regex::new(r"\A\d+\z").unwrap();
assert!(port.is_match("8080"));
assert!(!port.is_match("port=8080"));
```

Replacement strings use RE2 syntax. For example, `\1` inserts the first
capture group and `$1` inserts a literal dollar sign followed by `1`.

```rust
use ru_re2::Regex;

let date = Regex::new(r"(\d{4})-(\d{2})-(\d{2})").unwrap();
assert_eq!(date.replace("2026-03-14", r"\3/\2/\1"), "14/03/2026");
```

`Regex` prefers earlier alternatives. For RE2's `longest_match`, build a
`longest::Regex` instead. `RegexBuilder::build_longest` sets its options.

```rust
use ru_re2::{Regex, longest};

assert_eq!(Regex::new("a|ab").unwrap().find("ab").unwrap().as_str(), "a");
assert_eq!(longest::Regex::new("a|ab").unwrap().find("ab").unwrap().as_str(), "ab");
```

See [docs.rs](https://docs.rs/ru-re2) for the Rust API documentation.
For `no_std` builds with `alloc`, set `default-features = false`.

## C++

Choose the interface that matches your project.

| Interface | Headers | Namespace | CMake target | Bazel target |
|---|---|---|---|---|
| Native | `ru_re2/re2.h` | `ru_re2` | `ru_re2::ru_re2` | `@ru-re2//:ru_re2` |
| RE2 compatibility | `re2/re2.h`, `re2/set.h`, `re2/stringpiece.h` | `re2` | `re2::re2` | `@ru-re2//:re2_compat` |

Both interfaces provide `RE2`, `RE2::Set`, `RE2::Arg` and `LazyRE2`.
The native interface uses `std::string_view`. The
compatibility headers use Abseil and the inline namespace `re2::ru_re2_v0`.

```cpp
#include "ru_re2/re2.h"

int n;
bool ok = ru_re2::RE2::FullMatch("a42", "a(\\d+)", &n);  // n == 42
```

When migrating from RE2, check for a few differences.

- `ProgramFanout`, `ReverseProgramFanout`, `PossibleMatchRange`,
  `Regexp()` and `Options::ParseFlags()` are deleted. The `hooks` namespace
  is absent.
- Include `re2/re2.h` instead of forward-declaring `re2::RE2`.
- Error messages go directly to stderr, not through Abseil logging. Use
  `RE2::Quiet` or `set_log_errors(false)` to silence them.
- Some patterns behave differently. See the
  [compatibility guide](DIFFERENCES.md) for details.
- The headers preserve your compiler settings. If switching from RE2
  reveals `-Wmissing-field-initializers` warnings, initialize the omitted
  fields explicitly.

### CMake

Building requires CMake 3.22 or later, a C++17 compiler and Rust. CMake
downloads Corrosion during configuration. To install the compatibility
headers and `re2::re2` as well, install Abseil and add
`-DRU_RE2_INSTALL_RE2_COMPAT=ON` to the first command.

```bash
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --parallel
cmake --install build --prefix /path/to/prefix
```

Link the native library from your project's `CMakeLists.txt`.

```cmake
find_package(ru_re2 REQUIRED)
target_link_libraries(app ru_re2::ru_re2)
```

For the compatibility interface, use `find_package(re2 REQUIRED)` and
link `re2::re2`. You can link both targets into one binary.

### Bazel

The Bazel module `ru-re2` uses the default `rules_rust` toolchain and
fetches the crate versions in `Cargo.lock` through `crates.bzl`. C++
projects need no separate Rust setup.

To replace RE2 throughout a build, add both overrides below to the root
`MODULE.bazel`. Bazel only applies overrides from the root module. The
first override redirects `@re2//:re2` to the compatibility library,
including transitive dependencies and uses of
`repo_name = "com_googlesource_code_re2"`. The second selects the matching
ru-re2 source tree. Replace the placeholder URL, version and integrity
hash with the values for your archive.

```starlark
archive_override(
    module_name = "re2",
    integrity = "sha256-...",
    strip_prefix = "ru-re2-<version>/crates/ru-re2-cpp/compat/bazel",
    urls = ["https://.../ru-re2-<version>.tar.gz"],
)
archive_override(
    module_name = "ru-re2",
    integrity = "sha256-...",
    strip_prefix = "ru-re2-<version>",
    urls = ["https://.../ru-re2-<version>.tar.gz"],
)
```

For a local checkout, use these overrides instead. With `git_override`,
use the same `strip_prefix` values as in the archive example.

```starlark
local_path_override(module_name = "re2", path = "<checkout>/crates/ru-re2-cpp/compat/bazel")
local_path_override(module_name = "ru-re2", path = "<checkout>")
```

Check that `bazel mod graph` shows a single `re2@_`. To try the change in
a disposable checkout, run this command from the ru-re2 checkout.

```bash
cargo run -p ru-re2-swap -- <workspace> .
```

It appends the local overrides and a dependency on `ru-re2` to the
workspace's `MODULE.bazel`, and checks the module graph. Then run Bazel in
the workspace as usual. It rejects overrides from a different checkout. CI
uses this tool to test Envoy and cel-cpp.

#### Sharing the Rust runtime

By default, `ru-re2-cpp` links as a static library that includes the Rust
standard library. If your binary includes other Rust code, you can supply
one `rust_static_library` with the allocator shim for the entire binary.
Build the remaining Rust code, including ru-re2, as rlibs that use that
runtime. In this configuration, `@ru-re2//:static` no longer matches.

To set the runtime flag, add `bazel_dep(name = "ru-re2", version = "0.1.0")`
to the root module. For example, Envoy uses the following target.

```bash
bazel build //... --@ru-re2//:rust_runtime=//source/extensions/dynamic_modules/sdk/rust:rust_runtime
```

If you link statically, no other change is needed. If you link dynamically,
which is the default for `cc_test` on Linux, also set this flag.

```bash
--@rules_rust//rust/settings:default_allocator_library=@rules_rust//ffi/cc/empty
```

## Performance

Benchmarks are run against every change to the library on `main` in the
[bench](https://github.com/curioswitch/ru-re2/actions/workflows/bench.yaml) workflow. GitHub action
runners are highly virtualized and do not have stable performance across runs, but the relative numbers
within a run should still be somewhat, though not precisely, informative.

The benchmarks compare the C++ library with RE2. Full results can be viewed in the workflow,
a sample of results for one run looks like this

```text
name \ time/op                                   re2     ru-re2
Find                                          127 ns     116 ns     -9.0%
FindSubmatch                                  276 ns     209 ns    -24.4%
FindAllNoMatches                             72.0 ns    76.6 ns     +6.3%
FindAllAlternation                           1.53 ms    56.5 µs    -96.3%
FindAllWords                                 3.34 ms    3.23 ms     -3.3%
FindAllUnicode                               1.29 ms    1.13 ms    -12.3%
ReplaceAll                                    508 ns     323 ns    -36.4%
MatchClass                                    194 ns    66.8 ns    -65.6%
AnchoredLiteralShortNonMatch                 35.8 ns    57.5 ns    +60.5%
OnePassLongPrefix                            70.4 ns     100 ns    +42.2%
HTTPPartialMatch                              410 ns     323 ns    -21.3%
SmallHTTPPartialMatch                        91.9 ns     115 ns    +24.7%
FullMatchEmail                               86.0 ns    83.5 ns     -2.8%
Compile/Onepass                              4.54 µs    27.6 µs   +506.9%
Compile/Medium                               9.35 µs    34.7 µs   +271.2%
Compile/Hard                                 87.2 µs     242 µs   +177.4%
Compile/Email                                5.59 µs    22.2 µs   +297.8%
Compile/Unicode                              28.1 ms    16.7 ms    -40.6%
Compile/Repeat                               28.2 µs    36.3 µs    +28.9%
Match/Easy0/16                               64.8 ns    47.0 ns    -27.5%
Match/Easy0/1K                               64.8 ns    58.9 ns     -9.0%
Match/Easy0/1M                               65.9 ns    60.0 ns     -8.9%
Match/Hard/16                                64.6 ns    47.0 ns    -27.2%
Match/Hard/1K                                64.8 ns    59.4 ns     -8.3%
Match/Hard/1M                                64.7 ns    59.1 ns     -8.6%
Match/Hard1/16                               83.2 ns    74.0 ns    -11.2%
Match/Hard1/32                                111 ns    62.5 ns    -43.5%
Match/Hard1/1K                               1.72 µs     143 ns    -91.7%
Match/Hard1/32K                              53.3 µs    2.78 µs    -94.8%
Match/Hard1/1M                               1.70 ms    88.1 µs    -94.8%
Match/Hard1/32M                              54.5 ms    2.88 ms    -94.7%
Match_onepass_regex/16                       96.2 ns    81.8 ns    -15.0%
Match_onepass_regex/1K                       1.73 µs    2.00 µs    +15.5%
Match_onepass_regex/1M                       1.73 ms    1.98 ms    +14.8%
SearchPhone/1K                               1.88 µs    2.62 µs    +39.0%
SearchPhone/32K                              53.8 µs     108 µs   +101.1%
SearchPhone/1M                               1.72 ms    4.18 ms   +143.8%
MatchParallelShared/threads=1                87.1 ns    98.2 ns    +12.8%
MatchParallelShared/threads=4                 500 ns     188 ns    -62.4%
ParallelSearch/FindSubmatchIndex/threads=1   1.91 µs     231 ns    -87.9%
ParallelSearch/FindSubmatchIndex/threads=4   2.74 µs     431 ns    -84.3%
Set/Routes                                    115 ns     111 ns     -2.9%
Set/Words/Line                                202 ns    72.4 ns    -64.2%
Set/Words/32K                                54.5 µs    2.99 µs    -94.5%
Set/Fields/Line                               267 ns     545 ns   +104.4%
Set/Fields/32K                               73.1 µs     183 µs   +150.6%
Set/Dense/Line                                875 ns    2.75 µs   +214.8%
Set/Dense/32K                                 293 µs     980 µs   +234.1%
Set/RoutesSubmatch                            264 ns     443 ns    +67.7%
```

Most searches of small inputs take a similar time or are faster with ru-re2. RE2 is faster for some
anchored patterns, such as `AnchoredLiteralShortNonMatch`, where both take less than 100ns.

The match benchmarks show how performance changes with input size. The expressions for `Easy0` and `Hard`
end with `$`, and both libraries can reject the text from its end, so the size does not matter. Notable
is `Hard1`, which has to read all of it. The expression is
`ABCD|CDEF|EFGH|GHIJ|IJKL|KLMN|MNOP|OPQR|QRST|STUV|UVWX|WXYZ`, a simple OR of literals, and ru-re2 is
about 20 times faster from 32KB. `regex` has vectorized searches for sets of literals like this one,
which also help `FindAllAlternation`. Without literals to search for, RE2 can be faster, as in
`Match_onepass_regex` and `SearchPhone`, which looks for a phone number at the end of the text.

The parallel benchmarks search from several threads that share one compiled expression. With four threads
instead of one, a short search such as `MatchParallelShared` takes RE2 about 6 times as long, compared to
1.9 times for ru-re2. Longer searches, such as `FindSubmatchIndex`, take less than twice as long in both.

The compilation benchmarks show that ru-re2 is usually slower to compile expressions, by about 3 to 6
times for four of the six here. This includes translating the expression before `regex` compiles it.
It is a common tradeoff in regex libraries to take longer to compile for faster execution - compile an expression once
and reuse it where possible.

The set benchmarks use `RE2::Set` to match 6 to 8 expressions at once. `Routes` matches a path against 8
anchored routes, and the others search one log line or 32KB of logs. The two libraries take a similar
time for `Routes`. `Words` looks for literals such as `ERROR`, where vectorized searches make ru-re2
about 18 times faster for 32KB. RE2 is 2 to 2.5 times faster for `Fields`, with expressions such as
`id=[0-9]+`, and more than 3 times faster for `Dense`, with expressions such as `\w+` that match almost
everywhere. `RoutesSubmatch` instead searches for the routes joined with `|` into one expression, to also
find the ID in the path.

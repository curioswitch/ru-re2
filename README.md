# ru-re2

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

The benchmarks compare the C++ library with RE2, using cases from
[go-re2](https://github.com/wasilibs/go-re2) and RE2 itself. Full results can be viewed in the workflow,
a sample of results for one run looks like this

```text
name \ time/op                                   re2     ru-re2
Find                                         94.9 ns    83.8 ns    -11.7%
FindSubmatch                                  202 ns     152 ns    -25.1%
FindAllNoMatches                             47.4 ns    50.0 ns     +5.5%
FindAllAlternation                           1.33 ms    47.2 µs    -96.5%
FindAllWords                                 2.86 ms    2.97 ms     +4.0%
FindAllUnicode                               1.04 ms     964 µs     -7.6%
ReplaceAll                                    434 ns     252 ns    -41.9%
MatchClass                                    160 ns    51.4 ns    -67.9%
AnchoredLiteralShortNonMatch                 20.0 ns    38.8 ns    +94.0%
OnePassLongPrefix                            46.6 ns    77.7 ns    +66.8%
HTTPPartialMatch                              336 ns     290 ns    -13.5%
SmallHTTPPartialMatch                        68.0 ns    97.2 ns    +43.0%
FullMatchEmail                               65.1 ns    63.4 ns     -2.6%
Compile/Onepass                              3.42 µs    20.6 µs   +503.3%
Compile/Medium                               7.35 µs    25.8 µs   +250.3%
Compile/Hard                                 67.8 µs     201 µs   +196.8%
Compile/Email                                4.30 µs    17.6 µs   +308.6%
Compile/Unicode                              23.2 ms    13.4 ms    -42.4%
Compile/Repeat                               22.7 µs    28.4 µs    +25.2%
Match/Easy0/16                               42.2 ns    28.5 ns    -32.4%
Match/Easy0/1K                               42.2 ns    38.8 ns     -7.9%
Match/Easy0/1M                               41.7 ns    37.4 ns    -10.3%
Match/Hard/16                                42.2 ns    28.6 ns    -32.3%
Match/Hard/1K                                42.2 ns    38.7 ns     -8.1%
Match/Hard/1M                                41.6 ns    37.3 ns    -10.3%
Match/Hard1/16                               61.1 ns    50.6 ns    -17.1%
Match/Hard1/32                               84.4 ns    41.3 ns    -51.1%
Match/Hard1/1K                               1.58 µs     112 ns    -92.9%
Match/Hard1/32K                              49.3 µs    2.35 µs    -95.2%
Match/Hard1/1M                               1.58 ms    73.5 µs    -95.4%
Match/Hard1/32M                              50.6 ms    2.40 ms    -95.3%
Match_onepass_regex/16                       75.3 ns    59.4 ns    -21.1%
Match_onepass_regex/1K                       1.52 µs    1.73 µs    +13.5%
Match_onepass_regex/1M                       1.51 ms    1.73 ms    +15.1%
SearchPhone/1K                               1.64 µs    2.32 µs    +41.6%
SearchPhone/32K                              47.5 µs    74.3 µs    +56.6%
SearchPhone/1M                               1.51 ms    3.70 ms   +145.3%
MatchParallelShared/threads=1                64.9 ns    74.2 ns    +14.3%
MatchParallelShared/threads=4                 303 ns     121 ns    -60.1%
ParallelSearch/FindSubmatchIndex/threads=1   1.68 µs     195 ns    -88.4%
ParallelSearch/FindSubmatchIndex/threads=4   2.13 µs     287 ns    -86.5%
Set/findAll                                   745 ns    3.17 µs   +325.8%
Set/match                                     157 ns     527 ns   +234.5%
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
instead of one, a short search such as `MatchParallelShared` takes RE2 about 5 times as long, compared to
1.6 times for ru-re2. Longer searches are affected less in both.

The compilation benchmarks show that ru-re2 is usually slower to compile expressions, by about 3 to 6
times for four of the six here. This includes translating the expression before `regex` compiles it.
Compile an expression once and reuse it where possible. `RE2::Set` is also slower to match in these
benchmarks, where 15 of the 17 small expressions in the set match.

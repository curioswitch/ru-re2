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

Run `cargo doc -p ru-re2 --open` for the Rust API documentation.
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

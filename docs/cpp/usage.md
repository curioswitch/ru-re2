# C++ usage

The C++ library provides `RE2`, `RE2::Set`, `RE2::Arg` and `LazyRE2` with RE2's API. It requires a C++17 compiler and
Rust to build. See [CMake](./cmake.md) and [Bazel](./bazel.md) for setup.

## Choosing an interface

| Interface | Headers | Namespace | CMake target | Bazel target |
|---|---|---|---|---|
| Native | `ru_re2/re2.h` | `ru_re2` | `ru_re2::ru_re2` | `@ru-re2//:ru_re2` |
| RE2 compatibility | `re2/re2.h`, `re2/set.h`, `re2/stringpiece.h` | `re2` | `re2::re2` | `@ru-re2//:re2_compat` |

Use the native interface in new code. It takes `std::string_view` and does not depend on Abseil. Use the compatibility
headers to replace RE2 without changing the code that includes it. They use Abseil and the inline namespace
`re2::ru_re2_v0`, which keeps their linker symbols distinct from those of RE2.

The examples below use the native interface.

## Matching

`FullMatch` matches the entire text and `PartialMatch` finds a match anywhere in it. Pass pointers to receive the
capture groups.

```cpp
#include "ru_re2/re2.h"

int n;
bool ok = ru_re2::RE2::FullMatch("a42", "a(\\d+)", &n);  // n == 42
```

Construct an `RE2` to reuse a pattern. Check `ok()` if the pattern may be invalid.

```cpp
const ru_re2::RE2 re(R"(\Q[WARN]\E (?P<message>.+))");
if (!re.ok()) {
  std::cerr << re.error() << "\n";
}
std::string message;
ru_re2::RE2::PartialMatch("[WARN] disk full", re, &message);  // message == "disk full"
```

`FindAndConsume` advances past each match, so it can visit every match in a text.

```cpp
std::string_view input = "a=1 b=2";
std::string key;
int value;
while (ru_re2::RE2::FindAndConsume(&input, R"((\w+)=(\d+))", &key, &value)) {
  std::cout << key << " is " << value << "\n";
}
```

## Replacing text

`Replace` changes the first match and `GlobalReplace` changes every match. `\1` inserts a capture group.

```cpp
std::string date = "2026-03-14";
ru_re2::RE2::Replace(&date, R"((\d+)-(\d+)-(\d+))", R"(\3/\2/\1)");  // date == "14/03/2026"
```

## Options

Pass `RE2::Options` to configure a pattern, or one of the presets `RE2::Latin1`, `RE2::POSIX` and `RE2::Quiet`.

```cpp
ru_re2::RE2::Options options;
options.set_case_sensitive(false);
const ru_re2::RE2 error("error", options);
```

Error messages go directly to stderr. Use `RE2::Quiet` or `set_log_errors(false)` to silence them.

## Matching several patterns

`RE2::Set` checks several patterns in a single search. Call `Compile` once after adding all patterns.

```cpp
ru_re2::RE2::Set files(ru_re2::RE2::DefaultOptions, ru_re2::RE2::UNANCHORED);
std::string error;
files.Add("^src/", &error);    // 0
files.Add("^tests/", &error);  // 1
files.Add("\\.rs$", &error);   // 2
files.Compile();

std::vector<int> matches;
files.Match("src/lib.rs", &matches);  // matches contains 0 and 2
```

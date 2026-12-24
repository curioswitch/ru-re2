---
icon: material/home
---

# ru-re2

ru-re2 (pronounced `roo-ree-two`) is a regex library for Rust supporting
[RE2 syntax](https://github.com/google/re2/wiki/Syntax). Use it when a schema, configuration format or API requires RE2
patterns, for example when supporting [CEL](https://cel.dev/).

```rust
use ru_re2::Regex;

let warnings = Regex::new(r"\Q[WARN]\E (?P<message>.+)").unwrap();
let log = "[WARN] low disk space\n[INFO] cleanup started\n[WARN] disk full";
for caps in warnings.captures_iter(log) {
    println!("{}", &caps["message"]);
}
```

[Get started with Rust](./rust/usage.md)

## How it works

ru-re2 is a translator, not a regex engine. It parses a pattern with RE2's rules, writes an equivalent pattern in the
syntax of the [`regex`](https://github.com/rust-lang/regex) crate, and leaves matching to that crate, the de-facto
standard for Rust code. The two syntaxes are similar, but not enough to pass patterns through unchanged. For example,
`\d` matches only ASCII digits in RE2, and `\Q...\E` quotes literal text.

`regex` generally matches faster than RE2, for small patterns as well as large inputs.

The [design document](https://github.com/curioswitch/ru-re2/blob/main/DESIGN.md) lists every translation.

## Features

- RE2 syntax and replacement templates, with an API that follows the `regex` crate
- Strings, byte slices that may contain invalid UTF-8, and sets that match several patterns in one pass
- RE2's options, including leftmost-longest matching, POSIX syntax and Latin-1
- `no_std` support with `alloc`
- No unsafe code in the Rust crate

## C++ and Python

Projects that already use RE2 can try ru-re2 with drop-in replacements.

- The [C++ library](./cpp/usage.md) provides `RE2`, `RE2::Set` and the other types of RE2's API. Compatibility headers
  let it stand in for RE2 throughout a [CMake](./cpp/cmake.md) or [Bazel](./cpp/bazel.md) build.
- The [Python package](./python/usage.md) implements the google-re2 API for Python 3.11 and later, including
  free-threaded Python.

Most patterns work the same way as in RE2. The
[compatibility guide](https://github.com/curioswitch/ru-re2/blob/main/DIFFERENCES.md) lists the differences.

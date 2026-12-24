# Rust options

Set options with `RegexBuilder` or `RegexSetBuilder`. The builders in `ru_re2::bytes` have the same options.

```rust
use ru_re2::RegexBuilder;

let error = RegexBuilder::new("error").case_insensitive(true).build().unwrap();
assert!(error.is_match("ERROR: disk full"));
```

All options are off by default.

| Option | Effect |
|---|---|
| `case_insensitive` | Ignore case |
| `multi_line` | Allow `^` and `$` to match at line boundaries |
| `dot_matches_new_line` | Allow `.` to match a newline |
| `swap_greed` | Swap greedy and lazy repetition, so `a+` is lazy and `a+?` is greedy |
| `literal` | Treat the entire pattern as literal text |
| `never_nl` | Prevent matches from including a newline, even when the pattern contains one |
| `never_capture` | Make all groups non-capturing, including named groups |
| `posix_syntax` | Accept only [POSIX syntax](#posix-syntax) |

## Longest match

`Regex` prefers earlier alternatives. For RE2's `longest_match`, use `longest::Regex` instead, which finds the longest
match at the leftmost position.

```rust
use ru_re2::{Regex, longest};

assert_eq!(Regex::new("a|ab").unwrap().find("ab").unwrap().as_str(), "a");
assert_eq!(longest::Regex::new("a|ab").unwrap().find("ab").unwrap().as_str(), "ab");
```

To combine it with other options, call `build_longest` on the builder instead of `build`.

## POSIX syntax

`posix_syntax` accepts only POSIX egrep syntax. Escapes such as `\d`, `\b` and `\pL` and groups that start with `(?` are
errors, and `^` and `$` match at line boundaries. Three more options adjust this syntax. They have no effect without it.

| Option | Effect |
|---|---|
| `perl_classes` | Allow `\d`, `\s`, `\w` and their negations |
| `word_boundary` | Allow `\b` and `\B` |
| `one_line` | Make `^` and `$` match only at the start and end of the input |

POSIX tools also find the longest match, so combine `posix_syntax` with `build_longest` to match as they do.

```rust
use ru_re2::RegexBuilder;

let name = RegexBuilder::new("(sam|samwise)")
    .posix_syntax(true)
    .case_insensitive(true)
    .build_longest()
    .unwrap();
assert_eq!(name.replace_all("Samwise and Sam", r"<\1>"), "<Samwise> and <Sam>");
```

## Latin-1

The builders in `ru_re2::bytes` have a `latin1` option that treats each input byte as a character. For example, `é`
matches the single byte `0xE9`. This mode also enables `\C`, which matches any byte.

```rust
use ru_re2::bytes::RegexBuilder;

let latin1 = RegexBuilder::new(r"é\C").latin1(true).build().unwrap();
assert_eq!(latin1.find(b"\xE9\xFF").unwrap().as_bytes(), b"\xE9\xFF");
```

## Limits

A pattern that exceeds a limit fails to compile.

| Option | Limits | Default |
|---|---|---|
| `size_limit` | The approximate size of each compiled program | 10 MiB |
| `dfa_size_limit` | The approximate capacity of each search cache. Concurrent searches can use separate caches. | 2 MiB |
| `nest_limit` | The nesting depth of the pattern | 250 |

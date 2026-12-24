# Rust usage

Add ru-re2 to `Cargo.toml`.

```toml
[dependencies]
ru-re2 = "0.1"
```

See [docs.rs](https://docs.rs/ru-re2) for the full API documentation.

## Searching

Compile a pattern once with `Regex::new` and reuse it. In this example, `\Q` and `\E` make the brackets in `[WARN]`
literal.

```rust
use ru_re2::Regex;

let warning = Regex::new(r"\Q[WARN]\E (?P<message>.+)").unwrap();
let caps = warning.captures("[WARN] disk almost full").unwrap();
assert_eq!(&caps["message"], "disk almost full");
```

The API follows the `regex` crate.

| Task | Method or type |
|---|---|
| Check whether a pattern matches | `is_match` |
| Find the first match or all non-overlapping matches | `find` or `find_iter` |
| Extract capture groups | `captures` or `captures_iter` |
| Start a search at a byte offset | `find_at` |
| Find out which patterns match | `RegexSet` |

For a string literal, the `regex!` macro compiles the pattern on first use.

```rust
use ru_re2::regex;

fn is_ticket(id: &str) -> bool {
    regex!(r"^[A-Z]+-\d+$").is_match(id)
}

assert!(is_ticket("BUG-42"));
```

A search finds a match anywhere in the input. To match the entire input, use `\A` and `\z` around the pattern.

```rust
use ru_re2::Regex;

let port = Regex::new(r"\A\d+\z").unwrap();
assert!(port.is_match("8080"));
assert!(!port.is_match("port=8080"));
```

## Pattern syntax

Patterns use [RE2 syntax](https://github.com/google/re2/wiki/Syntax). Some of it differs from the `regex` crate.

- `\d`, `\w`, `\s` and word boundaries (`\b` and `\B`) use ASCII definitions. Use Unicode properties such as `\p{L}`
  for letters.
- To match literal text, enclose it in `\Q...\E`. For text supplied at runtime, use `escape` before inserting it into a
  pattern.
- Counted repetitions such as `a{2,5}` allow counts up to 1,000. The product of nested counts must also fit within this
  limit.
- Capture names consist of ASCII letters, digits and underscores.

Look-around and backreferences are unsupported.

## Replacing matches

Replacement strings use RE2 syntax too. `\0` inserts the whole match and `\1` through `\9` insert capture groups. Use
`\\` for a backslash. Dollar signs are literal.

```rust
use ru_re2::Regex;

let date = Regex::new(r"(\d{4})-(\d{2})-(\d{2})").unwrap();
assert_eq!(date.replace("2026-03-14", r"\3/\2/\1"), "14/03/2026");
```

`replace` changes the first match and `replace_all` changes every match.

## Matching several patterns

A `RegexSet` checks several patterns in one pass and reports the indices of those that match.

```rust
use ru_re2::RegexSet;

let set = RegexSet::new([r"^src/", r"^tests/", r"\.rs$"]).unwrap();
let indices: Vec<_> = set.matches("src/lib.rs").into_iter().collect();
assert_eq!(indices, [0, 2]);
```

## Searching bytes

Use the types in `ru_re2::bytes` for input that may contain invalid UTF-8. Patterns are still `&str`.

```rust
use ru_re2::bytes::Regex;

let id = Regex::new(r"id=(\d+)").unwrap();
let caps = id.captures(b"\xFFid=42\xFE").unwrap();
assert_eq!(&caps[1], b"42");
```

To treat each byte as a character, use [Latin-1 mode](./options.md#latin-1).

## `no_std`

Disable the default `std` feature to use the full API with `alloc`.

```toml
[dependencies]
ru-re2 = { version = "0.1", default-features = false }
```

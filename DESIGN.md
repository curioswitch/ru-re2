# Design

ru-re2 is a translator, not a regex engine. It parses a pattern with RE2's rules, writes an equivalent pattern in `regex` syntax, and leaves matching to `regex` and `regex-automata`.

C++ RE2 is the reference for behavior. Where RE2 and Go's `regexp` disagree, matching Go is often acceptable. [DIFFERENCES.md](DIFFERENCES.md) lists every difference that users could notice.

## Structure

- **Translator** (`src/re2`): a single pass over the pattern. It reports RE2's error codes, and rejects syntax that only `regex` accepts, such as `(?x)`, `a**` and `\p{Letter}`.
- **Rust API** (`src`): wrappers around `regex` types that keep the original pattern, group names and replacement syntax visible to the caller. They don't implement `Deref`, because that would expose `regex` methods with different semantics.
- **Range engine** (`src/ffi`): used by the C++ and Python bindings. RE2 can stop a search before the end of the text while `$` and `\b` still see what follows. `regex` can't, so the bindings use `regex-automata` directly.
- **Bindings** (`crates/ru-re2-cpp`, `crates/ru-re2-python`): both search bytes with the range engine. The C++ headers can also stand in for RE2's own, in a separate inline namespace so that both libraries can be linked into one binary.

## Translations

These are the places where a pattern can't be passed to `regex` as written. Syntax not listed here is either the same in both or only needs escaping.

| Gap | RE2 pattern | `regex` pattern |
|---|---|---|
| **Classes** | | |
| `\d`, `\w` and `\s` are ASCII only, and `\s` excludes vertical tab | `\s` | `[\t\n\f\r ]` |
| `\b` and `\B` are ASCII only | `\bfoo` | `(?-u:\b)foo` |
| Brackets don't nest, and there are no set operators | `[[a]]`<br>`[a&&b]` | `[\[a]\]`<br>`[a\&\&b]` |
| `^` can negate a property inside the braces | `\p{^Greek}` | `\P{Greek}` |
| Surrogates are valid in a pattern but match nothing | `\x{D800}`<br>`\p{Cs}` | `[0&&1]` |
| **Literals** | | |
| `\Q...\E` quotes text | `\Qa.b\E+` | `a\.b+` |
| Octal escapes | `\101` | `A` |
| A malformed repeat count is literal text | `a{,3}`<br>`a{01}` | `a\{,3\}`<br>`a\{01\}` |
| **Groups** | | |
| A name can start with a digit | `(?P<1x>a)` | `(?P<_.1x>a)` |
| Names can repeat, and a lookup finds the leftmost | `(?P<n>a)(?P<n>b)` | `(?P<n>a)(?P<_..1.n>b)` |
| Groups under `{0}` still count | `(?P<n>a(b)){0}` | `(?:[0&&1](?P<n>)()){0,1}` |
| **Repetition** | | |
| An operator can follow a flag group and applies to the atom before it | `a(?i)*` | `a*(?i)` |
| Operators can stack across a flag group | `a*(?i)+` | `(?:a*)+(?i)` |
| Greediness comes from the `U` flag at the operator | `a(?U)*` | `a*?(?U)` |
| **Options** | | |
| `latin1` treats each byte as a character | `é`<br>`\C` | `(?-u)\xE9`<br>`(?-u)(?s:.)` |
| `never_nl` keeps newlines out of matches | `a\nb`<br>`[^a]`<br>`\pL` | `a[0&&1]b`<br>`[^a\n]`<br>`[\p{L}&&[^\n]]` |
| `never_capture` | `(a)(?P<n>b)` | `(?:a)(?:b)` |
| `literal` | `a.b` | `a\.b` |
| `posix_syntax` merges consecutive operators | `a*+` | `a*` |

`[0&&1]` is a class that matches nothing. Replacement templates are translated too: `\12` becomes `${1}2`.

### Workarounds for `regex`

These rewrites avoid problems in `regex` and its dependencies. Recheck them when upgrading.

| Problem | RE2 pattern | `regex` pattern |
|---|---|---|
| In a string, an ASCII `\B` can match inside a character ([regex#1425](https://github.com/rust-lang/regex/issues/1425)) | `\B` | `(?-u:\B(?u:\b\|\B))` |
| An empty class inside a loop can change which captures are reported ([regex#1432](https://github.com/rust-lang/regex/issues/1432)) | `(?:[^\x00-\x{10FFFF}]a)*` | `(?:(?:\z0)a)*` |
| A negated class is wrong if separate items end at U+D7FF and start at U+E000 | `[^\x{D7FF}\x{E000}]` | The same class with the range U+D7FF to U+E000 added |
| Case folding is slow for a class that mixes literals with a negated item | `[a\D]` | `[[^0-9][a]]` |

`regex-automata` can also panic when another crate enables its `dfa-build` feature and the lazy DFA cache is small. The Rust API adds a prefix that matches only the empty string to the patterns at risk, and the range engine turns the full DFA off.

## Full and longest matches

`regex` is always leftmost-first, so for `a|ab` on `ab` it stops at `a`. RE2's full match and `longest_match` need `ab`. For these we build a second matcher that considers every match, and run it from a fixed start, where the last end it finds is the longest.

`regex` has no option for this and its result types can't be constructed outside the crate, so the Rust API has separate `longest` types.

## Limits

Memory limits are `regex`'s and apply to each compiled program and each search cache, not to the total. The bindings derive both from `max_mem`.

`regex` has no equivalent of RE2's program size, which some projects use to reject expensive patterns. The bindings estimate it from the parsed pattern. The estimate only needs to be close for ordinary ASCII patterns, so a count that differs from RE2's is not in itself a bug.

## Testing

Unit tests can't cover the ways two regex libraries might disagree, so the main check is differential. Ports of RE2's exhaustive tests and the fuzz targets run the same inputs through ru-re2 and RE2, and consult Go when those two disagree. The Python target compares with google-re2.

The harness accepts a disagreement only if a rule for a known difference explains it. The rules are in `fuzz/src`. A new difference needs a rule there, and an entry in [DIFFERENCES.md](DIFFERENCES.md) if users could notice it.

See [DEVELOPMENT.md](DEVELOPMENT.md) for the commands.

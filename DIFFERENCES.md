# Differences from RE2

This guide is for people moving to ru-re2 from RE2's C++ library or its Python package, google-re2. Most patterns work the same way. The cases that don't are listed here, with what you can do about them. A difference that isn't listed here is likely a bug.

If you're adding RE2 syntax to a new Rust project, you can skip this guide. Syntax that both RE2 and Go's `regexp` package accept also works in ru-re2, up to its [size and nesting limits](#very-large-or-deeply-nested-patterns-fail).

Where RE2 and Go disagree, ru-re2 often behaves like Go. The table shows where it does, and which APIs are affected: Rust `&str` types (`str`), Rust `&[u8]` types (`bytes`), Python or C++.

| Difference | Same as Go? | APIs |
|---|---|---|
| **[Patterns that don't compile](#patterns-that-dont-compile)** | | |
| [`\C` works only in Latin-1 mode](#c-works-only-in-latin-1-mode) | Yes | All |
| [Group names are ASCII only](#group-names-are-ascii-only) | Yes | All |
| [Very large or deeply nested patterns fail](#very-large-or-deeply-nested-patterns-fail) | No | All |
| [Repeat counts of a billion or more are errors](#repeat-counts-of-a-billion-or-more-are-errors) | Yes | All |
| [Patterns must be valid UTF-8](#patterns-must-be-valid-utf-8) | Yes, but the error can differ | Python, C++ |
| **[Different matches](#different-matches)** | | |
| [`\B` never matches inside a character of a string](#b-never-matches-inside-a-character-of-a-string) | Yes | str, Python |
| [Malformed UTF-8 never matches](#malformed-utf-8-never-matches) | No, Go differs from both | bytes, Python, C++ |
| [Repeating something that can match nothing](#repeating-something-that-can-match-nothing) | Yes | All |
| [`\p{C}` includes unassigned characters](#pc-includes-unassigned-characters) | Yes | All |
| [`never_capture` also applies to named groups](#never_capture-also-applies-to-named-groups) | n/a | All |
| **[Memory and program size](#memory-and-program-size)** | | |
| [`max_mem` is not a total](#max_mem-is-not-a-total) | n/a | Python, C++ |
| [Program sizes are estimates](#program-sizes-are-estimates) | n/a | Python, C++ |
| [Set searches don't run out of memory](#set-searches-dont-run-out-of-memory) | n/a | All |
| **[API differences](#api-differences)** | | |
| [Missing methods, additions and smaller changes](#python) | n/a | Python |
| [Missing methods](#c) | n/a | C++ |

This guide compares ru-re2 with RE2 2026-12-08, google-re2 1.1.20261208 and Go 1.27. They use different versions of Unicode: 16.0.0 in ru-re2, 15.1.0 in RE2 and 17.0.0 in Go. The few characters that changed between those versions can match differently.

## Patterns that don't compile

RE2 accepts these patterns and ru-re2 rejects them. We expect very few real-world patterns to be affected. The most likely ones use `\C` or are very large, such as a generated list of tens of thousands of words.

### `\C` works only in Latin-1 mode

In RE2, `\C` matches any single byte, even part of a character. ru-re2 rejects it in UTF-8 mode with `invalid escape sequence: \C`.

To match arbitrary bytes, use Latin-1 mode, where `\C` works as in RE2. In Rust, set `latin1` on a `bytes` builder. In Python, use a `bytes` pattern with the `LATIN1` encoding.

### Group names are ASCII only

Names can contain only ASCII letters, digits and underscores. RE2 also allows letters and digits from other scripts, so it accepts `(?P<é>a)`. ru-re2 gives `invalid named capture group: (?P<é>`.

### Very large or deeply nested patterns fail

ru-re2 uses the limits of the `regex` crate, which differ from RE2's.

| Limit | Default | Example that only RE2 accepts | How to raise it |
|---|---|---|---|
| Compiled size | 10 MiB | `\pL{245}` | `size_limit` in Rust, `max_mem` in Python and C++ |
| Nesting depth | 250 | 300 nested groups | `nest_limit` in Rust only |

RE2 has a size limit too, but no nesting limit. It rejects `\pL{447}`, for example.

### Repeat counts of a billion or more are errors

`a{1000000000}` gives `invalid repetition size: {1000000000}`. RE2 can't read a number that large, so it treats the braces as ordinary text and matches the string `a{1000000000}`. Both reject smaller counts above 1,000.

### Patterns must be valid UTF-8

This affects Python and C++, where a pattern can be any bytes. Outside Latin-1 mode, ru-re2 rejects every pattern that isn't valid UTF-8 with `invalid UTF-8`. RE2 differs in two ways:

- It accepts encoded surrogates (U+D800 to U+DFFF), such as the bytes `ED A0 80`, which valid UTF-8 can't contain.
- If the pattern has another mistake before the invalid bytes, it reports that mistake instead. For `b")\xFF"` it reports the unmatched parenthesis, as Go does.

## Different matches

### `\B` never matches inside a character of a string

RE2 searches bytes, so `\B` can match between the bytes of a character. In `"xéx"`, it matches in the middle of `é`. ru-re2 never reports such a position in a string, so it finds no match there. When you search bytes, ru-re2 gives the same result as RE2.

In Python, google-re2 converts byte positions to character positions, which can be wrong or past the end of the string. For `\B` in `"x中"`, which has length 2, it reports matches at 2, 3 and 4. ru-re2 reports one match, at 2.

Two details apply only to Python strings:

- A Latin-1 pattern can match part of a character. ru-re2 extends such a match to the end of the character.
- `Set.match` doesn't return positions, so it still counts a match inside a character, as google-re2 does.

### Malformed UTF-8 never matches

In UTF-8 mode, ru-re2 matches only valid UTF-8. RE2 lets `.`, `\D` and negated classes like `[^a]` match some invalid sequences as if they were one character. For example, `.` in RE2 matches the three bytes `ED A0 80`, an encoded surrogate. In ru-re2 it doesn't.

The sequences that RE2 accepts are surrogates, some overlong encodings and values above U+10FFFF. Neither library matches other invalid bytes, such as `FF`. After an empty match, RE2's `GlobalReplace` also steps over a surrogate as one character, while ru-re2's Rust `bytes` types step one byte.

Go treats each invalid byte as the character U+FFFD, so `.` matches one byte at a time.

If your input may not be UTF-8, use Latin-1 mode.

### Repeating something that can match nothing

When a repeated expression can match the empty string, RE2 sometimes picks a different match length or different groups. ru-re2 gives the same result as Go.

| Pattern | Text | RE2 | ru-re2 and Go |
|---|---|---|---|
| `(?:(?:^\|a)*)+?` | `ab` | matches `a` | matches the empty string |
| `x((?:a??)*?)+y` | `xaay` | group 1 is `aa` | group 1 is `a` |

Simpler patterns of this kind, such as `(a*)+` and `(?:^|a)*`, give the same result in all three. The libraries always agree on whether there is a match, so `is_match` and sets are unaffected.

The difference comes from the way RE2 simplifies nested repeats, which can change which match it prefers. Even within RE2, adding a capture group to a pattern can change the result.

### `\p{C}` includes unassigned characters

In ru-re2, `\p{C}` matches code points that Unicode hasn't assigned, such as U+0378. RE2 leaves them out, so there `\P{C}` matches them instead.

### `never_capture` also applies to named groups

With `never_capture`, ru-re2 captures no groups. RE2 still captures the named ones, so `(?P<n>a)(b)` has one group in RE2 and none in ru-re2.

## Memory and program size

### `max_mem` is not a total

In RE2, `max_mem` limits all the memory that a regex uses. In ru-re2's Python and C++ APIs, it limits each part separately:

- Each compiled program can use up to 1¼ times `max_mem`.
- Each search cache can use up to a quarter of `max_mem`. Threads that search at the same time have separate caches, so total memory grows with the number of threads.

The default of 8 MiB allows 10 MiB per program and 2 MiB per cache. If you set a very small `max_mem`, a pattern may fit in one library and not in the other. In Rust, use `size_limit` and `dfa_size_limit`.

### Program sizes are estimates

`ProgramSize` and `ReverseProgramSize` in C++, and `programsize` and `reverseprogramsize` in Python, estimate the size that RE2 would report. If you reject patterns above some size, a pattern near your limit may be accepted with one library and rejected with the other.

| Pattern | RE2 | ru-re2 |
|---|---|---|
| `^[a-z0-9-]+\.example\.com$` | 18 | 18 |
| `^(?:/users/.*\|/orders/.*)$` | 35 | 33 |
| `\p{Nd}+` | 91 | 154 |

Estimates for ordinary ASCII patterns are usually within 15%. Unicode classes can be much further off.

### Set searches don't run out of memory

In RE2, a set search can fail when `max_mem` is too small. A ru-re2 set search never does. In C++, `RE2::Set::Match` never reports `kOutOfMemory`.

## API differences

### Python

`Filter`, `possiblematchrange`, `programfanout` and `reverseprogramfanout` are not supported. They raise `NotImplementedError`.

ru-re2 adds a few conveniences:

- You can pass [`re` flags](https://github.com/curioswitch/ru-re2/blob/main/crates/ru-re2-python/README.md#patterns-and-options) such as `re.I`, and patterns have a `flags` attribute.
- `start`, `end` and `span` on a match accept a group's name.
- `Options` accepts keyword arguments, and can be copied and pickled.
- The types of patterns and matches are public, as `Regexp` and `Match`. `_Regexp` and `_Match` are aliases of them.
- `PatternError` replaces `error`, and the methods of `Set` have lowercase names, such as `searchset` and `add`. The original names still work and don't warn at runtime, but type checkers can report them as deprecated.

Replacement templates keep non-ASCII text as written. `sub('a', 'é', 'a')` returns `'é'`, where google-re2 returns `'Ã©'`. Invalid escapes still warn or raise, but the details of the messages differ.

If you search a `bytearray`, `mmap` or other buffer:

- Don't change it during a search or while iterating over matches. See [thread safety](https://github.com/curioswitch/ru-re2/blob/main/crates/ru-re2-python/README.md#thread-safety). Resizing a `bytearray` while iterating raises `BufferError`.
- The buffer must have one dimension and one-byte items, or ru-re2 raises `BufferError`. If its items aren't next to each other in memory, ru-re2 searches only the items. google-re2 also reads the memory between them.

Other small differences:

- `log_errors` has no effect. ru-re2 never logs.
- Boolean options must be `True` or `False`. google-re2 also accepts values such as `0` and `None`.
- `pos` and `endpos` raise `OverflowError` for integers that don't fit in a C integer.
- `finditer` checks the text's type when you call it, not at the first `next()`, and it doesn't return a generator. Each match's `pos` is the one you passed.
- Matches can't be pickled. Copying a match returns the same object, and so does copying a pattern in most cases.
- `Set` has no constructor. Use `searchset`, `matchset` or `fullmatchset`. `Set.match` returns indexes in ascending order.
- For subclasses of `str` and `bytes`, an overridden `len()` or slice is ignored.
- Some `TypeError` and `AttributeError` messages are worded differently.

### C++

Code that uses any of these doesn't compile:

- `RE2::ProgramFanout`, `RE2::ReverseProgramFanout`, `RE2::PossibleMatchRange` and `RE2::Regexp`
- `RE2::Options::ParseFlags`
- `re2/filtered_re2.h`
- the `re2::hooks` namespace and `RE2::FUZZING_ONLY_set_maximum_global_replace_count`
- a forward declaration such as `namespace re2 { class RE2; }`, if the file also includes `re2/re2.h` and uses `re2::RE2`

The [README](README.md#c) lists other things to check when moving from RE2.

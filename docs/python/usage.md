# Python usage

`ru_re2` implements the [google-re2](https://pypi.org/project/google-re2/) API and can be installed alongside google-re2.
It searches `str`, `bytes` and byte buffers such as `bytearray`, `mmap` and NumPy arrays. If you already use google-re2,
start with [migrating](./migrating.md).

## Installation

ru-re2 is available on [PyPI](https://pypi.org/project/ru-re2/) for Python 3.11 and later.

=== "uv"

    ```bash
    uv add ru-re2
    ```

=== "pip"

    ```bash
    pip install ru-re2
    ```

## Searching

Compile a pattern once and reuse it. In this example, `\Q` and `\E` make the brackets in `[WARN]` literal.

```python
import ru_re2 as re2

warning = re2.compile(r"\Q[WARN]\E (?P<message>.+)")
line = "[WARN] disk almost full"
assert warning.search(line).group("message") == "disk almost full"
assert warning.sub(r"Warning: \g<message>", line) == "Warning: disk almost full"
```

Functions such as [`search`][ru_re2.search] and [`sub`][ru_re2.sub] take a pattern and keep recently compiled patterns
in a cache. Call [`compile`][ru_re2.compile] to hold on to a pattern yourself and to search part of a text.

## Patterns and options

Pass an [`Options`][ru_re2.Options] object or flags from Python's `re` module, as `options` or `flags`.

=== "Flags"

    ```python
    import re

    import ru_re2 as re2

    assert re2.search("error", "ERROR: disk full", flags=re.I)
    ```

=== "Options"

    ```python
    import ru_re2 as re2

    options = re2.Options(case_sensitive=False)
    assert re2.search("error", "ERROR: disk full", options)
    ```

| Flag | Effect |
|---|---|
| `re.I` | Ignore case |
| `re.S` | Allow `.` to match newlines |
| `re.M` | Allow `^` and `$` to match at line boundaries |
| `re.U` | Accepted for string patterns and sets. String patterns include it by default. |

Compiled patterns retain a snapshot of their options and support pickling. The `flags` attribute records the flags you
passed and includes `re.U` for string patterns. Inline flags affect matching without changing this attribute.

An invalid pattern or option raises [`PatternError`][ru_re2.PatternError].

## Replacing text

[`sub`][ru_re2.sub] takes a template or a callable. In a template, `\1` and `\g<name>` insert a group.

```python
import ru_re2 as re2

date = re2.compile(r"(?P<year>\d{4})-(\d{2})-(\d{2})")
assert date.sub(r"\3/\2/\g<year>", "2026-03-14") == "14/03/2026"
assert re2.sub(r"\d+", lambda m: str(int(m.group()) + 1), "v1.9") == "v2.10"
```

Use [`escape`][ru_re2.escape] to insert literal text into a pattern.

## Matching multiple patterns

A [`Set`][ru_re2.Set] checks several patterns in a single search. Use `searchset` to find patterns anywhere in the
input, `matchset` to match at the start, or `fullmatchset` to match the entire input. `add` returns the pattern's index.
`match` returns the matching indices in ascending order, or `None` if nothing matches.

```python
import ru_re2 as re2

files = re2.Set.searchset()
source = files.add(r"^src/")
test = files.add(r"^tests/")
rust = files.add(r"\.rs$")
files.compile()
assert files.match("src/lib.rs") == [source, rust]
assert files.match("tests/README.md") == [test]
```

Call `compile` once after adding all patterns. Even if compilation fails, subsequent calls to `add` or `compile` raise
[`PatternError`][ru_re2.PatternError].

## Search ranges and offsets

The methods of a compiled pattern accept `pos` and `endpos`. For `str` input, they and match offsets count characters.
For `bytes` input, they count bytes. After an empty match, iteration advances one character or one byte, respectively.

With `search`, `match` and `fullmatch`, assertions such as `$` and `\b` can see text beyond `endpos`.

```python
import ru_re2 as re2

pattern = re2.compile(r"cat\b")
assert pattern.search("catalog", endpos=3) is None
assert pattern.fullmatch("catalog", endpos=3) is None
assert pattern.fullmatch("cat!", endpos=3).span() == (0, 3)
```

## Bytes and Latin-1

By default, patterns match UTF-8, and invalid UTF-8 in `bytes` never matches. To match arbitrary bytes, use a `bytes`
pattern with the `LATIN1` encoding. This also enables `\C`, which matches any single byte.

```python
import ru_re2 as re2

latin1 = re2.Options(encoding=re2.Options.Encoding.LATIN1)
assert re2.search(rb"\xff\C", b"\x00\xff\x01", latin1).span() == (1, 3)
```

## Thread safety

Threads can share compiled patterns and sets. Give each thread its own iterator. Calling `next()` while another call on
the same iterator is still running raises `ValueError`. Long searches can release the GIL. Importing the module on a
free-threaded build leaves the GIL disabled.

Searches read contiguous byte buffers, such as `bytearray`, `mmap` and one-dimensional NumPy `uint8` arrays, without
copying or locking them.

!!! warning

    Do not mutate the text during a search or while a `finditer` iterator is active. This includes writes through
    another view, thread or replacement callback. Concurrent writes cause undefined behavior.

A buffer export prevents a `bytearray` from resizing, but not writes to existing bytes. Match objects read groups from
the original text. Use `bytes` if you need stable group contents.

# ru-re2

`ru_re2` lets you search strings and bytes with RE2 patterns in Python
3.11 and later. It implements the [google-re2](https://pypi.org/project/google-re2/)
API and can be installed alongside google-re2.

```sh
python -m pip install ru-re2
```

```python
import ru_re2 as re2

warning = re2.compile(r"\Q[WARN]\E (?P<message>.+)")
line = "[WARN] disk almost full"
assert warning.search(line).group("message") == "disk almost full"
assert warning.sub(r"Warning: \g<message>", line) == "Warning: disk almost full"
```

## Patterns and options

Pass an `Options` object or flags from Python's `re` module. For example,
`re2.compile("error", flags=re.I)` also matches `ERROR`. You can pass
flags as the second argument to `compile`.

| Flag | Effect |
|---|---|
| `re.I` | Ignore case |
| `re.S` | Allow `.` to match newlines |
| `re.M` | Allow `^` and `$` to match at line boundaries |
| `re.U` | Accepted for string patterns and sets. String patterns include it by default. |

Compiled patterns retain a snapshot of their options and support pickling.
The `flags` attribute records the flags you passed and includes `re.U` for
string patterns. Inline flags affect matching without changing this attribute.

## Matching multiple patterns

Use `SearchSet` to find patterns anywhere in the input, `MatchSet` to
match at the start, or `FullMatchSet` to match the entire input.
`Add` returns the pattern's index. `Match` returns the matching indices
in ascending order, or `None` if nothing matches.

```python
import ru_re2 as re2

files = re2.Set.SearchSet()
source = files.Add(r"^src/")
test = files.Add(r"^tests/")
rust = files.Add(r"\.rs$")
files.Compile()
assert files.Match("src/lib.rs") == [source, rust]
assert files.Match("tests/README.md") == [test]
```

Call `Compile()` once after adding all patterns. Even if compilation fails,
subsequent calls to `Add()` or `Compile()` raise `re2.error`.

## Search ranges and offsets

For `str` input, `pos`, `endpos` and match offsets count characters. For
`bytes` input, they count bytes. After an empty match, iteration advances
one character or one byte, respectively.

With `search`, `match` and `fullmatch`, assertions such as `$` and `\b`
can see text beyond `endpos`.

```python
import ru_re2 as re2

pattern = re2.compile(r"cat\b")
assert pattern.search("catalog", endpos=3) is None
assert pattern.fullmatch("catalog", endpos=3) is None
assert pattern.fullmatch("cat!", endpos=3).span() == (0, 3)
```

## Thread safety

Threads can share compiled patterns and sets. Give each thread its own
iterator. Calling `next()` while another call on the same iterator is
still running raises `ValueError`. Long searches can release the GIL.

Searches read contiguous byte buffers, such as `bytearray`, `mmap` and
one-dimensional NumPy `uint8` arrays, without copying or locking them.
Do not mutate the text during a search or while a `finditer` iterator is
active. This includes writes through another view, thread or replacement
callback. A buffer export prevents a `bytearray` from resizing, but
concurrent writes to existing bytes can crash the interpreter. Match
objects read groups from the original text. Use `bytes` if you need
stable group contents.

## Migrating from google-re2

The [compatibility guide](https://github.com/curioswitch/ru-re2/blob/main/DIFFERENCES.md)
lists known differences to check when porting existing code from google-re2.

- Iteration reports an empty match at most once per position. For `str`
  input, matches always start on character boundaries. In Latin-1 mode,
  offsets inside a character round up to the next boundary. If a byte
  match starts within a character, the search checks the next valid
  start even when the byte match extends past it. This can require a
  second matcher, which is subject to the same `max_mem` limit.
- Only Latin-1 mode supports `\C`. You can enable it for `bytes` patterns
  and sets with `re2.Options(encoding=re2.Options.Encoding.LATIN1)`.
- `Filter`, `possiblematchrange`, `programfanout` and `reverseprogramfanout`
  raise `NotImplementedError`.

## Wheels

| Wheel | Supported CPython versions |
|---|---|
| `abi3-py311` | 3.11 and later with the GIL |
| `cp314t` | Free-threaded 3.14 |
| `abi3t-py315` (PEP 803) | 3.15 and later, with or without the GIL |

Importing the module on a free-threaded build leaves the GIL disabled.

## Performance

Benchmarks are run against every change to the library on `main` in the
[bench](https://github.com/curioswitch/ru-re2/actions/workflows/bench.yaml) workflow. GitHub action
runners are highly virtualized and do not have stable performance across runs, but the relative numbers
within a run should still be somewhat, though not precisely, informative.

The benchmarks compare this library with google-re2 and `re` from the standard library. Full results can
be viewed in the workflow, a sample of median times for one run looks like this. The percentages compare
ru-re2 with google-re2.

```text
name \ time/op              google-re2     ru-re2                   re
search/Literal                 2.76 µs     330 ns    -88.1%    90.1 ns
search/MatchClass              2.98 µs     351 ns    -88.2%     394 ns
search/Digits                  2.60 µs     460 ns    -82.3%     164 ns
search/AnchoredShortMatch      1.15 µs     360 ns    -68.8%     135 ns
search/NestedAlternation       1.44 µs     250 ns    -82.7%    9.12 ms
group/Find                     1.82 µs     590 ns    -67.6%     351 ns
group/FindSubmatch             1.99 µs     631 ns    -68.3%     340 ns
group/HTTPPartialMatch         4.28 µs     731 ns    -82.9%     253 ns
fullmatch/Email                2.62 µs     410 ns    -84.4%     178 ns
findall/TenMatches             17.0 µs    1.89 µs    -88.9%    1.72 µs
findall/Literal                35.4 µs    21.9 µs    -38.1%     285 µs
findall/Alternation            1.54 ms    53.7 µs    -96.5%    2.87 ms
findall/Words                  51.5 ms    4.11 ms    -92.0%    12.1 ms
findall/Unicode                33.8 ms    1.98 ms    -94.1%    1.06 ms
sub/ReplaceAll                 13.7 µs     881 ns    -93.6%     525 ns
sub/Whitespace                 10.8 µs     791 ns    -92.7%     459 ns
escape/QuoteMetaAll             601 ns     170 ns    -71.7%     374 ns
match/Easy0/16                 1.03 µs     128 ns    -87.6%    58.4 ns
match/Easy0/1K                 1.04 µs     210 ns    -79.8%     458 ns
match/Easy0/1M                 1.04 µs     250 ns    -76.0%     386 µs
match/Hard/16                  1.04 µs     126 ns    -87.9%    58.2 ns
match/Hard/1K                  1.04 µs     210 ns    -79.8%    52.9 µs
match/Hard/1M                  1.04 µs     178 ns    -82.9%    79.4 ms
match/Hard1/16                 1.05 µs     148 ns    -85.9%     163 ns
match/Hard1/1K                 2.57 µs     212 ns    -91.7%    5.88 µs
match/Hard1/1M                 1.53 ms    72.7 µs    -95.3%    7.74 ms
match/onepass_regex/16         1.14 µs     380 ns    -66.7%     134 ns
match/onepass_regex/1K         2.61 µs    2.03 µs    -22.2%     137 ns
match/onepass_regex/1M         1.53 ms    1.74 ms    +13.7%     138 ns
search_threaded/1K              115 µs    83.3 µs    -27.4%     102 µs
search_threaded/1M              220 µs     107 µs    -51.5%    25.6 ms
compile/Onepass                13.0 µs    22.1 µs    +69.7%    14.2 µs
compile/Medium                 17.8 µs    27.7 µs    +56.0%    28.8 µs
compile/Hard                   85.0 µs     203 µs   +138.3%     610 µs
compile/Email                  14.1 µs    20.2 µs    +43.1%    26.4 µs
compile/Unicode                20.6 ms    13.7 ms    -33.6%          -
compile/Repeat                 32.8 µs    32.7 µs     -0.2%    8.15 µs
set/findAll                    1.54 µs    3.78 µs   +144.9%          -
set/match                       871 ns     942 ns     +8.2%          -
```

Most of the benchmarks test simple expressions with small input. In these, ru-re2 is much faster than
google-re2, where even the simplest search takes about 1µs. Most of that is the overhead of its Python
bindings, while ru-re2 is implemented entirely in a native extension. `re` usually performs best here. If
you only use simple, trusted expressions with small input, and do not need RE2 syntax, you should use
`re`.

The match benchmarks show the tradeoffs for complexity vs input size. `re` slows down with larger input
and more complex expressions, often significantly. It takes 79ms to search 1MB with `Hard`, compared to
less than 1µs for ru-re2. Notable is `Hard1`, where ru-re2 is also about 20 times faster than google-re2
for 1MB. The expression is `ABCD|CDEF|EFGH|GHIJ|IJKL|KLMN|MNOP|OPQR|QRST|STUV|UVWX|WXYZ`, a simple OR of
literals, which the underlying [`regex`](https://github.com/rust-lang/regex) crate can find with
vectorized searches.

`NestedAlternation` searches for `(a|a)*b` in 16 characters. `re` takes 9ms because its time doubles with
each character. ru-re2 and google-re2 do not backtrack, so their time grows linearly with the input
instead.

The compilation benchmarks show that ru-re2 is often slower than google-re2 to compile expressions, by up
to 2.4 times here. They clear the cache of compiled expressions each time. Otherwise, `compile` and
functions such as `search` reuse an expression that was compiled before. `Set` is also slower to match
many small expressions, as in `set/findAll`.

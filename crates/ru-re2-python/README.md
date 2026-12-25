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

Use `searchset` to find patterns anywhere in the input, `matchset` to
match at the start, or `fullmatchset` to match the entire input.
`add` returns the pattern's index. `match` returns the matching indices
in ascending order, or `None` if nothing matches.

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

Call `compile()` once after adding all patterns. Even if compilation fails,
subsequent calls to `add()` or `compile()` raise `re2.PatternError`.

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
concurrent writes to existing bytes cause undefined behavior. Match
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
- Some names from google-re2 are deprecated, such as `error` for `PatternError`
  and `Set.Add` for `Set.add`. They still work without a warning, but type
  checkers can report them.

## Wheels

| Wheel | Supported CPython versions |
|---|---|
| `abi3-py311` | 3.11 and later with the GIL |
| `cp314t` | Free-threaded 3.14 |
| `abi3t-py315` (PEP 803) | 3.15 and later, with or without the GIL |

Importing the module on a free-threaded build leaves the GIL disabled.

The `cp314t` and `abi3t-py315` wheels allocate with `PyMem_RawMalloc`, so
`tracemalloc` includes the memory that compiled patterns and searches use.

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
search/Literal                 3.08 µs     211 ns    -93.1%    90.6 ns
search/MatchClass              3.25 µs     147 ns    -95.5%     552 ns
search/Digits                  2.80 µs     277 ns    -90.1%     175 ns
search/AnchoredShortMatch      1.06 µs     268 ns    -74.6%     136 ns
search/NestedAlternation       1.41 µs     192 ns    -86.3%    10.5 ms
group/Find                     1.84 µs     397 ns    -78.4%     391 ns
group/FindSubmatch             2.06 µs     503 ns    -75.6%     285 ns
group/HTTPPartialMatch         4.99 µs     643 ns    -87.1%     285 ns
fullmatch/Email                2.78 µs     237 ns    -91.5%     194 ns
findall/TenMatches             17.8 µs    1.45 µs    -91.9%    1.98 µs
findall/Literal                52.3 µs    41.9 µs    -20.0%     352 µs
findall/Alternation            1.82 ms    73.5 µs    -96.0%    3.20 ms
findall/Words                  59.9 ms    3.91 ms    -93.5%    14.8 ms
findall/Unicode                38.4 ms    1.65 ms    -95.7%    1.21 ms
sub/ReplaceAll                 16.4 µs     715 ns    -95.6%     703 ns
sub/Whitespace                 12.9 µs     726 ns    -94.4%     489 ns
escape/QuoteMetaAll             587 ns    96.7 ns    -83.5%     396 ns
match/Easy0/16                  952 ns    64.9 ns    -93.2%    59.0 ns
match/Easy0/1K                  953 ns     159 ns    -83.3%     510 ns
match/Easy0/1M                  945 ns     214 ns    -77.4%     568 µs
match/Hard/16                   938 ns    65.7 ns    -93.0%    59.0 ns
match/Hard/1K                   937 ns     159 ns    -83.0%    69.4 µs
match/Hard/1M                   945 ns     123 ns    -86.9%     103 ms
match/Hard1/16                  953 ns    90.9 ns    -90.5%     184 ns
match/Hard1/1K                 2.71 µs     184 ns    -93.2%    7.50 µs
match/Hard1/1M                 1.77 ms     114 µs    -93.6%    10.2 ms
match/onepass_regex/16         1.05 µs     230 ns    -78.1%     138 ns
match/onepass_regex/1K         2.80 µs    2.22 µs    -20.8%     137 ns
match/onepass_regex/1M         1.77 ms    2.12 ms    +19.8%     140 ns
search_threaded/1M             2.78 ms    4.83 ms    +73.8%    49.1 ms
compile/Onepass                16.2 µs    27.8 µs    +71.4%    22.9 µs
compile/Medium                 22.1 µs    34.4 µs    +56.1%    51.1 µs
compile/Hard                    100 µs     218 µs   +118.0%     690 µs
compile/Email                  17.6 µs    22.2 µs    +25.7%    45.0 µs
compile/Unicode                24.0 ms    14.0 ms    -41.8%          -
compile/Repeat                 38.2 µs    33.1 µs    -13.2%    10.3 µs
set/findAll                    1.41 µs    4.65 µs   +229.8%          -
set/match                       821 ns     982 ns    +19.6%          -
```

Most of the benchmarks test simple expressions with small input. In these, ru-re2 is much faster than
google-re2, where even the simplest search takes about 1µs. Most of that is the overhead of its Python
bindings, while ru-re2 is implemented entirely in a native extension. `re` usually performs best here. If
you only use simple, trusted expressions with small input, and do not need RE2 syntax, you should use
`re`.

The match benchmarks show the tradeoffs for complexity vs input size. `re` slows down with larger input
and more complex expressions, often significantly. It takes about 100ms to search 1MB with `Hard`,
compared to less than 1µs for ru-re2. Notable is `Hard1`, where ru-re2 is also about 15 times faster than
google-re2 for 1MB. The expression is `ABCD|CDEF|EFGH|GHIJ|IJKL|KLMN|MNOP|OPQR|QRST|STUV|UVWX|WXYZ`, a
simple OR of literals, which the underlying [`regex`](https://github.com/rust-lang/regex) crate can find
with vectorized searches. With other expressions, google-re2 can be faster for large input, as in
`match/onepass_regex` and `search_threaded`, which searches 1MB for `\d{3}-\d{4}x` in each of 4 threads.

`NestedAlternation` searches for `(a|a)*b` in 16 characters. `re` takes about 10ms because its time
doubles with each character. ru-re2 and google-re2 do not backtrack, so their time grows linearly with
the input instead.

The compilation benchmarks show that ru-re2 is often slower than google-re2 to compile expressions, by up
to 2.2 times here. They clear the cache of compiled expressions each time. Otherwise, `compile` and
functions such as `search` reuse an expression that was compiled before. `Set` is also slower to match
many small expressions, as in `set/findAll`.

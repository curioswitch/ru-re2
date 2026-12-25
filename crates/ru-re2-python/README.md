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
search/Literal                 3.57 µs     291 ns    -91.8%     117 ns
search/MatchClass              3.78 µs     199 ns    -94.7%     540 ns
search/Digits                  3.42 µs     381 ns    -88.8%     226 ns
search/AnchoredShortMatch      1.36 µs     330 ns    -75.8%     166 ns
search/NestedAlternation       1.75 µs     231 ns    -86.8%    11.5 ms
group/Find                     2.23 µs     541 ns    -75.8%     451 ns
group/FindSubmatch             2.50 µs     661 ns    -73.5%     353 ns
group/HTTPPartialMatch         5.56 µs     772 ns    -86.1%     363 ns
fullmatch/Email                3.43 µs     361 ns    -89.5%     241 ns
findall/TenMatches             21.9 µs    1.81 µs    -91.7%    2.34 µs
findall/Literal                56.0 µs    26.2 µs    -53.1%     325 µs
findall/Alternation            1.78 ms    63.7 µs    -96.4%    3.92 ms
findall/Words                  66.7 ms    4.38 ms    -93.4%    16.0 ms
findall/Unicode                44.6 ms    2.05 ms    -95.4%    1.39 ms
sub/ReplaceAll                 18.3 µs     862 ns    -95.3%     675 ns
sub/Whitespace                 14.3 µs     881 ns    -93.9%     575 ns
escape/QuoteMetaAll             751 ns     141 ns    -81.2%     467 ns
match/Easy0/16                 1.21 µs    84.1 ns    -93.1%    78.6 ns
match/Easy0/1K                 1.21 µs     181 ns    -85.1%     542 ns
match/Easy0/1M                 1.22 µs     152 ns    -87.5%     496 µs
match/Hard/16                  1.20 µs    83.4 ns    -93.1%    78.4 ns
match/Hard/1K                  1.22 µs     190 ns    -84.5%    77.2 µs
match/Hard/1M                  1.22 µs     153 ns    -87.5%     109 ms
match/Hard1/16                 1.25 µs     109 ns    -91.3%     217 ns
match/Hard1/1K                 2.97 µs     181 ns    -93.9%    7.88 µs
match/Hard1/1M                 1.76 ms    87.0 µs    -95.1%    9.45 ms
match/onepass_regex/16         1.36 µs     310 ns    -77.2%     166 ns
match/onepass_regex/1K         3.04 µs    2.15 µs    -29.2%     177 ns
match/onepass_regex/1M         1.74 ms    2.01 ms    +15.6%     165 ns
search_threaded/1M             2.61 ms    4.56 ms    +74.6%    54.1 ms
compile/Onepass                17.9 µs    29.3 µs    +64.1%    26.9 µs
compile/Medium                 24.3 µs    37.6 µs    +54.3%    54.0 µs
compile/Hard                    111 µs     246 µs   +120.8%     863 µs
compile/Email                  19.6 µs    24.5 µs    +24.7%    47.5 µs
compile/Unicode                24.3 ms    14.3 ms    -41.0%          -
compile/Repeat                 42.9 µs    36.5 µs    -15.0%    14.4 µs
set/Routes                      941 ns     301 ns    -68.0%          -
set/Words/Line                  992 ns     230 ns    -76.8%          -
set/Words/32K                  52.5 µs    3.08 µs    -94.1%          -
set/Fields/Line                1.22 µs     832 ns    -31.9%          -
set/Fields/32K                 66.1 µs     171 µs   +158.8%          -
set/Dense/Line                 1.69 µs    3.09 µs    +82.3%          -
set/Dense/32K                   275 µs     956 µs   +247.1%          -
```

Most of the benchmarks test simple expressions with small input. In these, ru-re2 is much faster than
google-re2, where even the simplest search takes about 1µs. Most of that is the overhead of its Python
bindings, while ru-re2 is implemented entirely in a native extension. `re` usually performs best here. If
you only use simple, trusted expressions with small input, and do not need RE2 syntax, you should use
`re`.

The match benchmarks show the tradeoffs for complexity vs input size. `re` slows down with larger input
and more complex expressions, often significantly. It takes about 110ms to search 1MB with `Hard`,
compared to less than 1µs for ru-re2. Notable is `Hard1`, where ru-re2 is also about 20 times faster than
google-re2 for 1MB. The expression is `ABCD|CDEF|EFGH|GHIJ|IJKL|KLMN|MNOP|OPQR|QRST|STUV|UVWX|WXYZ`, a
simple OR of literals, which the underlying [`regex`](https://github.com/rust-lang/regex) crate can find
with vectorized searches. With other expressions, google-re2 can be faster for large input, as in
`match/onepass_regex` and `search_threaded`, which searches 1MB for `\d{3}-\d{4}x` in each of 4 threads.

`NestedAlternation` searches for `(a|a)*b` in 16 characters. `re` takes more than 10ms because its time
doubles with each character. ru-re2 and google-re2 do not backtrack, so their time grows linearly with
the input instead.

The compilation benchmarks show that ru-re2 is often slower than google-re2 to compile expressions.
It is a common tradeoff in regex libraries to take longer to compile for faster execution - compile an expression once
and reuse it where possible.

The set benchmarks match 6 to 8 expressions at once, which `re` does not support. `Routes` matches a path
against 8 anchored routes, and the others search one log line or 32KB of logs. ru-re2 is faster for
`Routes`, and about 17 times faster to find literals such as `ERROR` in 32KB with `Words`. google-re2 is
about 2.5 times faster in 32KB for `Fields`, with expressions such as `id=[0-9]+`, and 3.5 times faster
for `Dense`, with expressions such as `\w+` that match almost everywhere.

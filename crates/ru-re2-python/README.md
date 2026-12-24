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

The `cp314t` and `abi3t-py315` wheels allocate with `PyMem_RawMalloc`, so
`tracemalloc` includes the memory that compiled patterns and searches use.

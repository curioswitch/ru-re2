# Migrating from google-re2

ru-re2 implements the google-re2 API, so in most code you only need to change the import.

```diff
-import re2
+import ru_re2 as re2
```

Most patterns work the same way. The
[compatibility guide](https://github.com/curioswitch/ru-re2/blob/main/DIFFERENCES.md) lists every known difference.
These are the ones to check first.

- Iteration reports an empty match at most once per position. For `str` input, matches always start on character
  boundaries.
- Only [Latin-1 mode](./usage.md#bytes-and-latin-1) supports `\C`.
- `max_mem` limits each compiled program and search cache separately, not their total.
- `Filter`, `possiblematchrange`, `programfanout` and `reverseprogramfanout` raise `NotImplementedError`.
- `log_errors` has no effect. ru-re2 never logs.

ru-re2 also adds a few conveniences.

- You can pass [`re` flags](./usage.md#patterns-and-options), and patterns have a `flags` attribute.
- `start`, `end` and `span` on a match accept a group's name.
- `Options` accepts keyword arguments, and can be copied and pickled.

## Deprecated names

ru-re2 uses more conventional names for part of the API. The names in google-re2 still work and do not warn at runtime,
but they are marked as deprecated for type checkers. Until you switch to the new names, you may need to disable or
ignore your type checker's rule for deprecated names.

| google-re2 | ru-re2 |
|---|---|
| `error` | [`PatternError`][ru_re2.PatternError] |
| `Set.SearchSet` | [`Set.searchset`][ru_re2.Set.searchset] |
| `Set.MatchSet` | [`Set.matchset`][ru_re2.Set.matchset] |
| `Set.FullMatchSet` | [`Set.fullmatchset`][ru_re2.Set.fullmatchset] |
| `Set.Add` | [`Set.add`][ru_re2.Set.add] |
| `Set.Compile` | [`Set.compile`][ru_re2.Set.compile] |
| `Set.Match` | [`Set.match`][ru_re2.Set.match] |

The types of patterns and matches are public, as [`Regexp`][ru_re2.Regexp] and [`Match`][ru_re2.Match]. `_Regexp` and
`_Match` are aliases of them.

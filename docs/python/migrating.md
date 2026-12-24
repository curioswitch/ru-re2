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

# Migrating from RE2

The compatibility headers have the same names and namespace as RE2's, so most projects only need to change the build.
See [CMake](./cmake.md#compatibility-headers) and [Bazel](./bazel.md#replacing-re2).

Most patterns work the same way. The
[compatibility guide](https://github.com/curioswitch/ru-re2/blob/main/DIFFERENCES.md) lists every known difference.
Check for these in your code.

- `ProgramFanout`, `ReverseProgramFanout`, `PossibleMatchRange`, `Regexp()` and `Options::ParseFlags()` are deleted. The
  `hooks` namespace and `re2/filtered_re2.h` are absent.
- Include `re2/re2.h` instead of forward-declaring `re2::RE2`.
- Error messages go directly to stderr, not through Abseil logging. Use `RE2::Quiet` or `set_log_errors(false)` to
  silence them.
- `max_mem` limits each compiled program and search cache separately, not their total.
- The headers preserve your compiler settings. If switching from RE2 reveals `-Wmissing-field-initializers` warnings,
  initialize the omitted fields explicitly.

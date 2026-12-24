# Bazel

The Bazel module `ru-re2` uses the default `rules_rust` toolchain and fetches the crate versions in `Cargo.lock` through
`crates.bzl`. C++ projects need no separate Rust setup.

## Replacing RE2

To replace RE2 throughout a build, add both overrides below to the root `MODULE.bazel`. Bazel only applies overrides
from the root module. The first override redirects `@re2//:re2` to the compatibility library, including transitive
dependencies and uses of `repo_name = "com_googlesource_code_re2"`. The second selects the matching ru-re2 source tree.
Replace the placeholder URL, version and integrity hash with the values for your archive.

```starlark
archive_override(
    module_name = "re2",
    integrity = "sha256-...",
    strip_prefix = "ru-re2-<version>/crates/ru-re2-cpp/compat/bazel",
    urls = ["https://.../ru-re2-<version>.tar.gz"],
)
archive_override(
    module_name = "ru-re2",
    integrity = "sha256-...",
    strip_prefix = "ru-re2-<version>",
    urls = ["https://.../ru-re2-<version>.tar.gz"],
)
```

For a local checkout, use these overrides instead. With `git_override`, use the same `strip_prefix` values as in the
archive example.

```starlark
local_path_override(module_name = "re2", path = "<checkout>/crates/ru-re2-cpp/compat/bazel")
local_path_override(module_name = "ru-re2", path = "<checkout>")
```

Check that `bazel mod graph` shows a single `re2@_`. To try the change in a disposable checkout, run this command from
the ru-re2 checkout.

```bash
cargo run -p ru-re2-swap -- <workspace> .
```

It appends the local overrides and a dependency on `ru-re2` to the workspace's `MODULE.bazel`, and checks the module
graph. Then run Bazel in the workspace as usual. It rejects overrides from a different checkout. CI uses this tool to
test Envoy and cel-cpp.

## Sharing the Rust runtime

By default, `ru-re2-cpp` links as a static library that includes the Rust standard library. If your binary includes
other Rust code, you can supply one `rust_static_library` with the allocator shim for the entire binary. Build the
remaining Rust code, including ru-re2, as rlibs that use that runtime. In this configuration, `@ru-re2//:static` no
longer matches.

To set the runtime flag, add `bazel_dep(name = "ru-re2", version = "0.1.0")` to the root module. For example, Envoy uses
the following target.

```bash
bazel build //... --@ru-re2//:rust_runtime=//source/extensions/dynamic_modules/sdk/rust:rust_runtime
```

If you link statically, no other change is needed. If you link dynamically, which is the default for `cc_test` on Linux,
also set this flag.

```bash
--@rules_rust//rust/settings:default_allocator_library=@rules_rust//ffi/cc/empty
```

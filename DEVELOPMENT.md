# Development

## Layout

- `src/` contains the Rust API and shared pattern translation.
- `src/ffi/` contains the range engine and program-size estimator for the bindings.
- `crates/ru-re2-cpp/` contains the C++ binding and consumer tests.
- `crates/ru-re2-python/` contains the PyO3 bindings, generated type stub and tests.
- `tests/` holds the Rust integration tests and RE2 cases.
- `crates/ru-re2-test/` compares the Rust API with the bindings in tests and fuzz targets.
- `crates/api-parity/` compiles consumer examples against both Rust libraries.
- `crates/re2-oracle/`, `crates/go-oracle/` and `crates/re2-unicode16/` provide
  the references for the five native fuzz targets in `fuzz/`. The Python
  target compares the bindings with the pinned google-re2 wheel.
- `crates/ru-re2-bench/` benchmarks the C++ binding against RE2.
- `crates/ru-re2-swap/` replaces RE2 with ru-re2 in a Bazel workspace.
- `crates/xtask/` contains the code for `cargo make test-cpp` and `cargo make bazel`.

[DESIGN.md](DESIGN.md) describes the architecture and the pattern translations.

## Checks

Run `cargo test -p ru-re2` for the Rust suite without native dependencies.
The [integration tests](https://github.com/curioswitch/ru-re2/tree/main/tests/integration)
are grouped by API, regressions and compatibility with RE2. For example,
`cargo test -p ru-re2 --test integration replace::` runs the replacement tests.

For other checks, install [cargo-make](https://github.com/sagiegurari/cargo-make)
and run the tasks defined in `Makefile.toml`.

| Command | What it checks |
|---|---|
| `cargo make check` | Runs `lint`, `test`, `test-fuzz`, `test-cpp`, `bazel` and `python` |
| `cargo make lint` | Clippy, rustfmt, rustdoc including private items, and license headers with [HawkEye](https://github.com/fast/hawkeye) |
| `cargo make test` | Tests for `ru-re2`, `ru-re2-cpp` and `ru-re2-swap`, `no_std` and API compatibility on Linux, macOS and Windows |
| `cargo make coverage` | Measures the standard tests with cargo-llvm-cov and llvm-tools-preview |
| `cargo make test-asan` | Tests for `ru-re2` and `ru-re2-cpp` under AddressSanitizer (nightly with rust-src) |
| `cargo make test-tsan` | Shared regex searches under ThreadSanitizer (nightly with rust-src) |
| `cargo make test-zigbuild --target <triple>` | Builds and runs tests with Zig and cargo-zigbuild |
| `cargo make api-parity` | Runs the same examples against `regex` and ru-re2 |
| `cargo make check-no-std` | Builds for `thumbv7em-none-eabihf` |
| `cargo make check-targets` | Builds for WebAssembly and s390x Linux with both rustup targets installed |
| `cargo make check-msrv` | Checks `ru-re2` and `ru-re2-cpp` with the Rust 1.88 toolchain and jq |

## Documentation

The site in `docs/` covers Rust, C++ and Python. It is built with
[Zensical](https://zensical.org/) and needs only uv. The Python API reference
comes from the docstrings in `crates/ru-re2-python/ru_re2/_ru_re2.pyi`.

| Command | Purpose |
|---|---|
| `cargo make docs` | Build the site into `site/` and fail on warnings |
| `cargo make docs-serve` | Serve the site locally and rebuild it on changes |

The [docs workflow](https://github.com/curioswitch/ru-re2/blob/main/.github/workflows/docs.yaml)
builds the site on pull requests and publishes it to GitHub Pages from `main`.

## Compatibility tests

The Rust tests include ports of RE2's own tests. The exhaustive tests and the
native fuzz targets compare ru-re2 with live reference implementations. They
and `test-fuzz` require Go 1.27.x and a C++17 compiler, and download and
verify pinned RE2 and Abseil sources.

| Command | What it checks |
|---|---|
| `cargo make test-fuzz` | Tests the fuzz harness, its Unicode rewriter and the reference implementations |
| `cargo test -p ru-re2 --test integration re2::` | Runs the tests ported from RE2 |
| `cargo make test-exhaustive` | Runs the port of RE2's exhaustive tests and checks the Unicode rewriter over every code point, in release mode |
| `cargo make fuzz-seeds` | Generates inputs in `fuzz/seeds` |
| `FUZZ_SECONDS=60 cargo make fuzz` | Runs all six targets with nightly Rust, cargo-fuzz, Clang, Go 1.27 and uv |
| `FUZZ_TARGETS=python cargo make fuzz` | Compares the Python bindings with google-re2 using the search seeds and dictionary |

Every difference from RE2 that the fuzz targets can reach must have a rule in
`fuzz/src`. The exhaustive tests are marked `#[ignore]` because of their size.

To run selected fuzz targets, use `FUZZ_TARGETS="search set" cargo make fuzz`.
The native targets build RE2 from source with sanitizer flags, ignoring
`RU_RE2_ORACLE_SYSTEM`. The Python target uses uv to install the google-re2
wheel in `target/fuzz-python`. To replay a failure with the same interpreter,
run `bash fuzz/run.sh run python fuzz/artifacts/python/<file> --`.

## Benchmarks

| Command | What it compares |
|---|---|
| `cargo make bench` | The C++ binding with RE2, both built from source. Arguments go to Criterion, so `cargo make bench Compile` runs only the compile benchmarks. |
| `cargo make python-bench` | The Python package with google-re2 and `re` |

The cases come from [go-re2](https://github.com/wasilibs/go-re2) and RE2. The
[benchmark workflow](https://github.com/curioswitch/ru-re2/actions/workflows/bench.yaml)
runs both on every change to `main`, with the results in its logs.

## C++ checks

| Command | What it checks |
|---|---|
| `cargo make test-capi-miri` | Tests `ru-re2-cpp` with Miri. Set `RU_RE2_MIRI_TOOLCHAIN` to a nightly toolchain with Miri installed. |
| `cargo make test-cpp` | Checks the native header with strict warnings, builds with CMake and runs the RE2 suites and install test. Requires `c++`. Set `CMAKE_PREFIX_PATH` so CMake can find Abseil. |
| `cargo make bazel` | Builds the root module at its minimum dependency versions, checks the module graph and runs the RE2 suites and link tests for each linker and link mode. Requires Bazelisk and LLD. |

The Bazel task runs in `crates/ru-re2-cpp/tests` and uses the version in
that directory's `.bazelversion` unless you set `USE_BAZEL_VERSION`. It
shuts down its Bazel servers when it finishes. On macOS it uses Homebrew's
`lld@22` by default. Set `RU_RE2_LLD` to select another `ld64.lld`.

## Python checks

Run `cargo make python` from the repository root to build, test and lint
the Python package. It enables Rust debug assertions and overflow checks.
Use `cargo make python-lint` for lint checks alone. The Rust `lint` and
`test` tasks require neither uv nor Python.

For Python development, run `uv sync --locked` in `crates/ru-re2-python`.
This builds the extension and installs the development tools in `.venv`.
Run Poe tasks from the same directory.

| Command | Purpose |
|---|---|
| `uv run poe all` | Run tests and lint checks |
| `uv run poe test` | Run the Python tests |
| `uv run poe generate-stub` | Regenerate `ru_re2/_ru_re2.pyi` from the Rust bindings with maturin |
| `uv run poe lint` | Run Ruff, Pyright, ty, mypy, Clippy, rustfmt and Tombi |
| `uv run poe format` | Format Python, Rust and TOML files |
| `uv run poe bench` | Install the optional google-re2 wheel, run the benchmarks and save the results in `.benchmarks/` |
| `uv run poe bench-compare` | Compare the saved benchmark results |
| `uv run poe test-bench` | Install the google-re2 wheel and run each benchmark once |

To test wheels in `dist/` on your platform, run these commands from the
repository root. The checker uses the `test` dependency group in a fresh
environment for each wheel and interpreter. uv downloads missing interpreters.

```sh
uv run scripts/check_wheels.py dist/*.whl
```

[Python CI](https://github.com/curioswitch/ru-re2/blob/main/.github/workflows/ci-python.yaml)
tests the package on Linux, macOS and Windows.
The [release workflow](https://github.com/curioswitch/ru-re2/blob/main/.github/workflows/release-python.yaml)
builds and tests wheels and builds a source distribution. Each includes
the RE2 and `regex` attributions in `NOTICE.txt` and Rust dependency licenses generated
by cargo-about. For a local release build, run this command in
`crates/ru-re2-python` before invoking maturin.

```sh
cargo about generate --locked --fail about.hbs --output-file THIRD_PARTY_LICENSES.txt
```

Python CI validates the bundled license inputs on changes to dependencies,
manifests and licenses. Changes to the release workflow, wheel checker or
Python packaging files also exercise the full wheel build on pull requests.
Manual runs publish to TestPyPI.
Pushing a tag like `v0.1.0` publishes to PyPI if the version matches
`crates/ru-re2-python/pyproject.toml`.

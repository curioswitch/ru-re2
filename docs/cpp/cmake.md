# CMake

Building requires CMake 3.22 or later, a C++17 compiler and Rust. CMake downloads
[Corrosion](https://github.com/corrosion-rs/corrosion) during configuration.

```bash
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --parallel
cmake --install build --prefix /path/to/prefix
```

Link the library from your project's `CMakeLists.txt`.

```cmake
find_package(ru_re2 REQUIRED)
target_link_libraries(app ru_re2::ru_re2)
```

## Compatibility headers

To install the compatibility headers and `re2::re2` as well, install Abseil and add `-DRU_RE2_INSTALL_RE2_COMPAT=ON` to
the first command.

```cmake
find_package(re2 REQUIRED)
target_link_libraries(app re2::re2)
```

You can link both targets into one binary.

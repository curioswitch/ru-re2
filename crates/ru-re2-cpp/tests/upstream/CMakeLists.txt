# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

# Run RE2's re2_test.cc, set_test.cc and re2_arg_test.cc
# against the compatibility library re2::re2 with GoogleTest and Abseil.
# - set_test.cc and re2_arg_test.cc run unmodified.
# - re2_test.cc runs without #include "re2/regexp.h" and without the TESTs
#   that manifest.txt lists (strip.cmake).
# - differences.cc tests the deleted methods, the POSIX options and the C++ wrapper.
# - wrapper.cc tests the parts of the wrapper that RE2's tests do not cover.
# - set_error_kinds.cc tests the wrapper's RE2::Set on a stand-in for the C ABI.
# - link.cc links another Rust static library with its own std. As with Bazel,
#   it is skipped on Windows.
# With RU_RE2_INSTALL_RE2_COMPAT, it also installs both packages into the
# build directory, then builds and runs consumer/ against them.

FetchContent_Declare(googletest
  URL https://github.com/google/googletest/releases/download/v1.18.0/googletest-1.18.0.tar.gz
  URL_HASH SHA256=6e3191c1455468b3fc35a417fb565c1c5071aee1b7e7f85e30cf48a98d37d8b5)
set(INSTALL_GTEST OFF CACHE BOOL "" FORCE)
set(gtest_force_shared_crt ON CACHE BOOL "" FORCE)
FetchContent_MakeAvailable(googletest)

# RE2's sources. `cargo build -p re2-oracle --features sources` downloads
# them.
set(RU_RE2_RE2_SOURCE_DIR ${PROJECT_SOURCE_DIR}/crates/re2-oracle/third_party/re2
  CACHE PATH "RE2 sources for the upstream tests")
set(tests ${RU_RE2_RE2_SOURCE_DIR}/re2/testing)
set(stripped ${CMAKE_CURRENT_BINARY_DIR}/re2_test.cc)
add_custom_command(OUTPUT ${stripped}
  COMMAND ${CMAKE_COMMAND} -DIN=${tests}/re2_test.cc -DOUT=${stripped}
    -DMANIFEST=${CMAKE_CURRENT_SOURCE_DIR}/manifest.txt -P ${CMAKE_CURRENT_SOURCE_DIR}/strip.cmake
  DEPENDS ${tests}/re2_test.cc manifest.txt strip.cmake)

add_executable(re2_tests ${stripped} ${tests}/set_test.cc ${tests}/re2_arg_test.cc differences.cc
  wrapper.cc)
target_compile_options(re2_tests PRIVATE $<$<CXX_COMPILER_ID:MSVC>:/utf-8>)
target_link_libraries(re2_tests re2::re2 GTest::gtest_main absl::log absl::str_format)
include(GoogleTest)
gtest_discover_tests(re2_tests)

add_executable(set_error_kinds set_error_kinds.cc ${binding}/cpp/set.cc)
target_include_directories(set_error_kinds PRIVATE ${binding}/include ${binding}/cpp)
target_link_libraries(set_error_kinds GTest::gtest_main)
gtest_discover_tests(set_error_kinds)

if(NOT WIN32)
  set(other ${CMAKE_CURRENT_BINARY_DIR}/libother.a)
  add_custom_command(OUTPUT ${other}
    COMMAND ${Rust_COMPILER_CACHED} --crate-type staticlib --target ${Rust_CARGO_TARGET_CACHED}
      -o ${other} ${binding}/tests/link/other.rs
    DEPENDS ${binding}/tests/link/other.rs)
  add_executable(link_test link.cc ${other})
  target_link_libraries(link_test ru_re2::ru_re2 ${other})
  add_test(NAME link COMMAND link_test)
endif()

if(RU_RE2_INSTALL_RE2_COMPAT)
  set(prefix ${CMAKE_CURRENT_BINARY_DIR}/cpp-prefix)
  list(JOIN Rust_CARGO_TARGET_LINK_NATIVE_LIBS "," native)
  add_test(NAME install COMMAND ${CMAKE_COMMAND} --install ${PROJECT_BINARY_DIR} --prefix ${prefix}
    --config $<CONFIG>)
  add_test(NAME consumer COMMAND ${CMAKE_CTEST_COMMAND} --build-and-test
    ${CMAKE_CURRENT_SOURCE_DIR}/consumer ${CMAKE_CURRENT_BINARY_DIR}/cpp-consumer
    --build-generator ${CMAKE_GENERATOR} --build-config $<CONFIG>
    --build-options -DCMAKE_PREFIX_PATH=${prefix} -Dabsl_DIR=${absl_DIR} -DCMAKE_BUILD_TYPE=$<CONFIG>
      -DRU_RE2_NATIVE_LIBS=${native}
    --test-command consumer)
  set_tests_properties(install PROPERTIES FIXTURES_SETUP prefix)
  set_tests_properties(consumer PROPERTIES FIXTURES_REQUIRED prefix)
endif()

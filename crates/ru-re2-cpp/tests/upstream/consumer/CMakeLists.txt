# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

# A consumer of the installed packages, using find_package(ru_re2) and
# find_package(re2) with RE2's version, with both namespaces in one binary.
# The installed Rust static library must list the same native libraries as in
# the build tree, which RU_RE2_NATIVE_LIBS holds, comma-separated. Only MSVC
# fails to link without them.
cmake_minimum_required(VERSION 3.22...3.31)
project(consumer LANGUAGES CXX)
find_package(ru_re2 REQUIRED)
find_package(re2 11 REQUIRED)
# CMake skips a package without the requested version and can then pick up a
# real RE2 from the system.
cmake_path(IS_PREFIX CMAKE_PREFIX_PATH "${re2_DIR}" NORMALIZE installed)
if(NOT installed)
  message(FATAL_ERROR "found re2 in ${re2_DIR}, not in ${CMAKE_PREFIX_PATH}")
endif()
get_target_property(native ru_re2_cpp-static INTERFACE_LINK_LIBRARIES)
string(REPLACE "," ";" expected "${RU_RE2_NATIVE_LIBS}")
if(NOT expected OR NOT native STREQUAL expected)
  message(FATAL_ERROR "ru_re2_cpp-static links '${native}', not '${expected}'")
endif()
add_executable(consumer main.cc)
target_link_libraries(consumer ru_re2::ru_re2 re2::re2)

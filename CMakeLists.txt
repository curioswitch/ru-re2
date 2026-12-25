# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

# ru-re2 for C++. This builds:
# - The Rust part of the C++ binding, built with Corrosion.
# - The C++ wrapper ru_re2::ru_re2 (ru_re2/re2.h, namespace ru_re2), which
#   calls Rust through a private C ABI.
# - With RU_RE2_INSTALL_RE2_COMPAT=ON, the compat library re2::re2 (re2/re2.h,
#   namespace re2::ru_re2_v0). It needs abseil.
# Both libraries install with package configs, for find_package(ru_re2) and
# find_package(re2). RU_RE2_BUILD_TESTS=ON adds the RE2 suite and the install test
# (crates/ru-re2-cpp/tests/upstream).

cmake_minimum_required(VERSION 3.22...3.31)
file(STRINGS crates/ru-re2-cpp/Cargo.toml version REGEX "^version = ")
string(REGEX REPLACE "^version = \"(.*)\"$" "\\1" version "${version}")
project(ru_re2 VERSION ${version} LANGUAGES CXX)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS crates/ru-re2-cpp/Cargo.toml)

option(RU_RE2_INSTALL_RE2_COMPAT "Build and install the compat library re2::re2" OFF)
option(RU_RE2_BUILD_TESTS "Build RE2's C++ tests against the compat library" OFF)

include(FetchContent)
include(GNUInstallDirs)
FetchContent_Declare(Corrosion
  URL https://github.com/corrosion-rs/corrosion/archive/refs/tags/v0.6.1.tar.gz
  URL_HASH SHA256=e9e95b1ee2bad52681f347993fb1a5af5cce458c5ce8a2636c9e476e4babf8e3)
FetchContent_MakeAvailable(Corrosion)

set(binding ${CMAKE_CURRENT_SOURCE_DIR}/crates/ru-re2-cpp)
set(sources ${binding}/cpp/re2.cc ${binding}/cpp/rewrite.cc ${binding}/cpp/set.cc ${binding}/cpp/arg.cc)
corrosion_import_crate(MANIFEST_PATH ${binding}/Cargo.toml CRATES ru-re2-cpp CRATE_TYPES staticlib LOCKED)
# LTO merges Rust's std into the same object as the C ABI. Its symbols then
# clash with those of any other Rust static library in the binary.
corrosion_set_env_vars(ru_re2_cpp CARGO_PROFILE_RELEASE_LTO=off)

add_library(ru_re2 STATIC ${sources})
add_library(ru_re2::ru_re2 ALIAS ru_re2)
target_compile_features(ru_re2 PUBLIC cxx_std_17)
target_include_directories(ru_re2 PUBLIC
  $<BUILD_INTERFACE:${binding}/include> $<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}>)
target_link_libraries(ru_re2 PRIVATE ru_re2_cpp)

if(RU_RE2_INSTALL_RE2_COMPAT OR RU_RE2_BUILD_TESTS)
  # As in RE2, a parent project's Abseil takes precedence over an installed one.
  if(NOT TARGET absl::base)
    find_package(absl REQUIRED)
  endif()
  add_library(re2_compat STATIC ${sources})
  add_library(re2::re2 ALIAS re2_compat)
  set_target_properties(re2_compat PROPERTIES EXPORT_NAME re2)
  target_compile_definitions(re2_compat PRIVATE RU_RE2_COMPAT)
  target_compile_features(re2_compat PUBLIC cxx_std_17)
  target_include_directories(re2_compat PUBLIC
    $<BUILD_INTERFACE:${binding}/compat> $<BUILD_INTERFACE:${binding}/include>
    $<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}>)
  # The same Abseil dependencies as RE2's CMakeLists.txt, so that consumers of
  # re2::re2 get what they expect.
  target_link_libraries(re2_compat PRIVATE ru_re2_cpp PUBLIC
    absl::absl_check absl::absl_log absl::base absl::core_headers absl::fixed_array absl::flags
    absl::flat_hash_map absl::flat_hash_set absl::hash absl::inlined_vector absl::optional
    absl::span absl::str_format absl::strings absl::synchronization)
endif()

include(CMakePackageConfigHelpers)
set(cmake_dir ${CMAKE_INSTALL_LIBDIR}/cmake)
corrosion_install(TARGETS ru_re2_cpp EXPORT ru_re2Targets)
install(TARGETS ru_re2 EXPORT ru_re2Targets)
install(FILES
  ${binding}/include/ru_re2/re2.h
  ${binding}/include/ru_re2/re2.inc
  ${binding}/include/ru_re2/arg.inc
  DESTINATION ${CMAKE_INSTALL_INCLUDEDIR}/ru_re2)
install(EXPORT ru_re2Targets NAMESPACE ru_re2:: DESTINATION ${cmake_dir}/ru_re2)
install(FILES LICENSE NOTICE.txt DESTINATION ${CMAKE_INSTALL_DATADIR}/doc/ru_re2)
file(WRITE ${CMAKE_CURRENT_BINARY_DIR}/ru_re2Config.cmake.in [=[
@PACKAGE_INIT@
if(NOT TARGET ru_re2::ru_re2)
  include("${CMAKE_CURRENT_LIST_DIR}/ru_re2TargetsCorrosion.cmake")
  # corrosion_install leaves out the native libraries that the static library
  # needs. MSVC does not link them by default, so list them here.
  set_target_properties(ru_re2_cpp-static PROPERTIES
    INTERFACE_LINK_LIBRARIES "@Rust_CARGO_TARGET_LINK_NATIVE_LIBS@"
    INTERFACE_LINK_OPTIONS "@Rust_CARGO_TARGET_LINK_OPTIONS@")
  include("${CMAKE_CURRENT_LIST_DIR}/ru_re2Targets.cmake")
endif()
]=])
write_basic_package_version_file(ru_re2ConfigVersion.cmake COMPATIBILITY SameMinorVersion)
set(configs ru_re2)

if(RU_RE2_INSTALL_RE2_COMPAT)
  install(TARGETS re2_compat EXPORT re2Targets)
  install(DIRECTORY ${binding}/compat/re2 DESTINATION ${CMAKE_INSTALL_INCLUDEDIR})
  install(EXPORT re2Targets NAMESPACE re2:: DESTINATION ${cmake_dir}/re2)
  file(WRITE ${CMAKE_CURRENT_BINARY_DIR}/re2Config.cmake.in [=[
@PACKAGE_INIT@
include(CMakeFindDependencyMacro)
find_dependency(absl)
find_dependency(ru_re2 HINTS "${CMAKE_CURRENT_LIST_DIR}/..")
include("${CMAKE_CURRENT_LIST_DIR}/re2Targets.cmake")
]=])
  # RE2's own package version, which is its SONAME, so that find_package(re2 11)
  # accepts this package. Keep it and tests/upstream/consumer in sync with
  # RE2_SONAME in crates/re2-oracle/build.rs.
  write_basic_package_version_file(re2ConfigVersion.cmake
    VERSION 11.0.0 COMPATIBILITY SameMajorVersion)
  list(APPEND configs re2)
endif()

foreach(config IN LISTS configs)
  configure_package_config_file(${CMAKE_CURRENT_BINARY_DIR}/${config}Config.cmake.in
    ${CMAKE_CURRENT_BINARY_DIR}/${config}Config.cmake INSTALL_DESTINATION ${cmake_dir}/${config})
  install(FILES
    ${CMAKE_CURRENT_BINARY_DIR}/${config}Config.cmake
    ${CMAKE_CURRENT_BINARY_DIR}/${config}ConfigVersion.cmake
    DESTINATION ${cmake_dir}/${config})
endforeach()
install(FILES ${CMAKE_BINARY_DIR}/corrosion/ru_re2TargetsCorrosion.cmake DESTINATION ${cmake_dir}/ru_re2)

if(RU_RE2_BUILD_TESTS)
  enable_testing()
  add_subdirectory(${binding}/tests/upstream upstream)
endif()

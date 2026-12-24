# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

# Writes OUT, a copy of RE2's re2_test.cc (IN) without #include
# "re2/regexp.h" and without each TEST that MANIFEST lists. Fails if a listed
# TEST is missing.
#   cmake -DIN=re2_test.cc -DOUT=out.cc -DMANIFEST=manifest.txt -P strip.cmake

file(READ "${IN}" source)
string(REPLACE "#include \"re2/regexp.h\"\n" "" source "${source}")
file(STRINGS "${MANIFEST}" entries REGEX "^[A-Za-z]")
foreach(entry IN LISTS entries)
  string(REGEX MATCH "^([A-Za-z0-9_]+)\\.([A-Za-z0-9_]+)" name "${entry}")
  string(FIND "${source}" "\nTEST(${CMAKE_MATCH_1}, ${CMAKE_MATCH_2}) {\n" start)
  if(start EQUAL -1)
    message(FATAL_ERROR "${IN} has no TEST ${name}")
  endif()
  string(SUBSTRING "${source}" ${start} -1 rest)
  string(FIND "${rest}" "\n}\n" length)
  string(SUBSTRING "${source}" 0 ${start} before)
  math(EXPR end "${start} + ${length} + 2")
  string(SUBSTRING "${source}" ${end} -1 after)
  set(source "${before}${after}")
endforeach()
file(WRITE "${OUT}" "${source}")

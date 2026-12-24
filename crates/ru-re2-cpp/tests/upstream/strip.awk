# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

# The Bazel version of strip.cmake. Prints RE2's re2_test.cc (the second
# file) without #include "re2/regexp.h" and without each TEST that the
# manifest (the first file) lists. Fails if a listed TEST is missing.
#   awk -f strip.awk manifest.txt re2_test.cc > out.cc

NR == FNR {
  if ($0 ~ /^[A-Za-z]/) {
    split($1, name, ".")
    strip["TEST(" name[1] ", " name[2] ") {"] = 1
  }
  next
}
$0 == "#include \"re2/regexp.h\"" { next }
$0 in strip { skipping = 1; found[$0] = 1; next }
skipping { if ($0 == "}") skipping = 0; next }
{ print }
END {
  for (test in strip) {
    if (!(test in found)) {
      print "re2_test.cc has no " test > "/dev/stderr"
      exit 1
    }
  }
}

# Copyright (c) CurioSwitch (oss@curioswitch.org)
# SPDX-License-Identifier: MIT

# Prints one line per public item (and per trait impl) of one regex source
# file. Run by regenerate.sh, which passes the file twice: the first pass
# collects the file's public type names, the second prints.
#
#   type <module>::<Name>
#   fn <module>::<Type>::<method>
#   impl <module> <Trait> for <Self>
#
# Impl lines have lifetimes, paths and impl generics removed, so
# `impl<'h> core::ops::Index<&'n str> for Captures<'h>` prints as
# `impl string Index<&str> for Captures`. Both `impl ... for` blocks and
# `#[derive(...)]` attributes on public types are listed.

function indent_of(line) { match(line, /^ */); return RLENGTH }

# Removes the `<...>` generics that directly follow `impl`.
function strip_impl_generics(line,    depth, i, ch) {
  sub(/^ *impl */, "", line)
  if (substr(line, 1, 1) != "<") return line
  depth = 0
  for (i = 1; i <= length(line); i++) {
    ch = substr(line, i, 1)
    if (ch == "<") depth++
    if (ch == ">") { depth--; if (depth == 0) return substr(line, i + 1) }
  }
  return line
}

function normalize(text) {
  gsub(/'[a-z_]+(, *| +)?/, "", text)
  gsub(/(core|std)::(fmt|ops|iter|str|error)::/, "", text)
  gsub(/ReplacerRef<[^>]*>/, "ReplacerRef", text)
  gsub(/<>/, "", text)
  gsub(/^ +| +$/, "", text)
  return text
}

# The type name without references or generics: `&Cow<str>` is `Cow`.
function base_name(text) {
  sub(/^[&* ]+/, "", text)
  sub(/[<\[ ].*/, "", text)
  return text
}

# Whether an impl line belongs to the public API: its Self type or its trait
# arguments name a public type of this file, or it implements Replacer.
function is_public_impl(trait, self_type,    arg) {
  if (base_name(self_type) in public_types) return 1
  if (base_name(trait) == "Replacer") return 1
  arg = trait
  if (sub(/^[A-Za-z]+</, "", arg)) {
    sub(/>$/, "", arg)
    if (base_name(arg) in public_types) return 1
  }
  return 0
}

FNR == NR {
  if ($0 ~ /^ *pub (struct|enum|trait|type) /) {
    name = $3
    sub(/[<(;{=].*/, "", name)
    public_types[name] = 1
  }
  next
}

/^ *pub\(crate\) mod (string|bytes) \{/ {
  module = ($0 ~ /mod string/) ? "string" : "bytes"
}

/^ *#\[derive\(/ {
  derives = $0
  sub(/^ *#\[derive\(/, "", derives)
  sub(/\)\].*/, "", derives)
  next
}
/^ *#\[/ { next }

/^ *pub (struct|enum|trait|type) / {
  name = $3
  sub(/[<(;{=].*/, "", name)
  print "type " module "::" name
  if ($2 == "struct" || $2 == "enum") {
    count = split(derives, derived, / *, */)
    for (i = 1; i <= count; i++) {
      print "impl " module " " derived[i] " for " name
    }
  }
  derives = ""
  if ($2 == "trait") { current = name; current_indent = indent_of($0) }
  next
}

{ if ($0 !~ /^ *$/) derives = "" }

/^ *impl(<[^>]*>)? +[A-Za-z]+(<[^>]*>)? *\{ *$/ {
  line = $0
  sub(/^ *impl(<[^>]*>)? +/, "", line)
  sub(/[<{ ].*/, "", line)
  current = line
  current_indent = indent_of($0)
  next
}

/^impl.* for / {
  rest = strip_impl_generics($0)
  sub(/ *(\{.*)?$/, "", rest)
  split_at = index(rest, " for ")
  trait = normalize(substr(rest, 1, split_at - 1))
  self_type = normalize(substr(rest, split_at + 5))
  if (is_public_impl(trait, self_type)) {
    print "impl " module " " trait " for " self_type
  }
  current = ""
  next
}
/^ *impl.* for / { current = ""; next }

/^ *(pub )?fn [a-z_0-9]+/ && current != "" {
  line = $0
  is_pub = (line ~ /^ *pub /)
  if (indent_of(line) != current_indent + 4) next
  sub(/^ *(pub )?fn /, "", line)
  sub(/[<(].*/, "", line)
  if (is_pub || current == "Replacer") {
    print "fn " module "::" current "::" line
  }
}

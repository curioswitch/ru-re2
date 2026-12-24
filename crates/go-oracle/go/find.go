// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

package main

import (
	"io"
	"regexp"
	_ "unsafe" // for go:linkname
)

// regexpFind is regexp's unexported search, (*Regexp).find in Go 1.27. It
// returns the leftmost match in b at or after pos, with b[:pos] as context for
// ^, \b and \B. build.rs pins Go 1.27, which has this signature.
// go_oracle_self_test checks the behavior against FindSubmatchIndex, because
// a changed signature would still link.
//
//go:linkname regexpFind regexp.(*Regexp).find
func regexpFind(re *regexp.Regexp, r io.RuneReader, b []byte, s string, pos int, ncap int, dstCap []int) []int

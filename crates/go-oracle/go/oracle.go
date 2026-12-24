// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Package main exposes Go's regexp package through a C interface.
// The Rust build links it as a C archive.
//
// Inputs are borrowed only during the call. Free output buffers with
// go_oracle_buffer_free and release each runtime/cgo.Handle with
// go_oracle_free after all concurrent searches have finished.
package main

/*
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
*/
import "C"

import (
	"errors"
	"regexp"
	"regexp/syntax"
	"runtime"
	"runtime/cgo"
	"sync"
	"unicode"
	"unsafe"
)

// Flags of go_oracle_new.
const (
	flagFoldCase = 1 << 0
	flagDotNL    = 1 << 1
	flagLiteral  = 1 << 2
)

// Anchors of go_oracle_match.
const (
	anchorNone  = 0
	anchorStart = 1
	anchorBoth  = 2
)

// Statuses below zero.
const (
	statusBadArgs = -1
	// Go cannot perform this search with the requested semantics.
	statusAbstain = -2
)

// search is one compiled regexp and the slots its search fills.
type search struct {
	re *regexp.Regexp
	// regexp's prog.NumCap, which can be fewer than 2*(1+NumSubexp) after
	// Simplify drops a group (x{0}).
	numCap int
}

type oracle struct {
	search
	// The pattern regexp.Compile read, for the wrapper below.
	expr string
	// The pattern followed by \z, for anchorBoth, built on first use; its
	// re is nil where wrapping changed the pattern's meaning (an
	// unterminated \Q swallows the wrapper, which then fails to compile).
	bothOnce sync.Once
	both     search
}

// goPattern is the pattern regexp.Compile reads for RE2's pattern and
// options: literal is QuoteMeta, case folding and dot_nl are inline flags.
func goPattern(pattern string, flags uint32) string {
	if flags&flagLiteral != 0 {
		pattern = regexp.QuoteMeta(pattern)
	}
	prefix := ""
	if flags&flagFoldCase != 0 {
		prefix += "i"
	}
	if flags&flagDotNL != 0 {
		prefix += "s"
	}
	if prefix != "" {
		pattern = "(?" + prefix + ")" + pattern
	}
	return pattern
}

// parseFlags are the syntax flags regexp.Compile parses goPattern's result
// with, as flags on the pattern itself: errors then quote the pattern
// without the prefix.
func parseFlags(flags uint32) syntax.Flags {
	parse := syntax.Perl
	if flags&flagFoldCase != 0 {
		parse |= syntax.FoldCase
	}
	if flags&flagDotNL != 0 {
		parse |= syntax.DotNL
	}
	if flags&flagLiteral != 0 {
		parse |= syntax.Literal
	}
	return parse
}

// compile is regexp.Compile with the slots its search fills.
func compile(expr string) (search, error) {
	re, err := regexp.Compile(expr)
	if err != nil {
		return search{}, err
	}
	parsed, err := syntax.Parse(expr, syntax.Perl)
	if err != nil {
		return search{}, err
	}
	prog, err := syntax.Compile(parsed.Simplify())
	if err != nil {
		return search{}, err
	}
	return search{re: re, numCap: prog.NumCap}, nil
}

func cBuffer(data []byte) (*C.char, C.size_t) {
	buffer := (*C.char)(C.malloc(C.size_t(len(data) + 1)))
	copy(unsafe.Slice((*byte)(unsafe.Pointer(buffer)), len(data)+1), append(data, 0))
	return buffer, C.size_t(len(data))
}

func borrow(data *C.char, length C.size_t) []byte {
	if length == 0 {
		return []byte{}
	}
	return unsafe.Slice((*byte)(unsafe.Pointer(data)), int(length))
}

func get(handle C.uintptr_t) *oracle {
	return cgo.Handle(handle).Value().(*oracle)
}

// go_oracle_new compiles the pattern with the supplied flags. On success
// it writes the handle to *out and returns 1. On failure it writes the
// syntax error code to *code and the offending fragment to *expr, then
// returns 0.
//
//export go_oracle_new
func go_oracle_new(pattern *C.char, patternLen C.size_t, flags C.uint32_t, out *C.uintptr_t, code **C.char, codeLen *C.size_t, expr **C.char, exprLen *C.size_t) C.int {
	original := string(borrow(pattern, patternLen))
	goExpr := goPattern(original, uint32(flags))
	compiled, err := compile(goExpr)
	if err != nil {
		// The same error, quoting the pattern without the flags' prefix.
		if _, parseErr := syntax.Parse(original, parseFlags(uint32(flags))); parseErr != nil {
			err = parseErr
		}
		var syntaxErr *syntax.Error
		if !errors.As(err, &syntaxErr) {
			syntaxErr = &syntax.Error{Code: syntax.ErrInternalError, Expr: err.Error()}
		}
		*code, *codeLen = cBuffer([]byte(syntaxErr.Code))
		*expr, *exprLen = cBuffer([]byte(syntaxErr.Expr))
		return 0
	}
	o := &oracle{search: compiled, expr: goExpr}
	*out = C.uintptr_t(cgo.NewHandle(o))
	return 1
}

//export go_oracle_free
func go_oracle_free(handle C.uintptr_t) {
	cgo.Handle(handle).Delete()
}

//export go_oracle_buffer_free
func go_oracle_buffer_free(buffer unsafe.Pointer) {
	C.free(buffer)
}

//export go_oracle_number_of_capturing_groups
func go_oracle_number_of_capturing_groups(handle C.uintptr_t) C.int {
	return C.int(get(handle).re.NumSubexp())
}

// go_oracle_capturing_group_names writes the names of groups 1..n, each
// followed by NUL ("" for an unnamed group).
//
//export go_oracle_capturing_group_names
func go_oracle_capturing_group_names(handle C.uintptr_t, out **C.char, outLen *C.size_t) {
	var names []byte
	for _, name := range get(handle).re.SubexpNames()[1:] {
		names = append(append(names, name...), 0)
	}
	*out, *outLen = cBuffer(names)
}

// find is regexp's own search of text[:end] from start, with text[:start]
// as context, padded to 2*(1+NumSubexp) slots of -1 like
// FindSubmatchIndex.
func (s search) find(text []byte, start, end int) []int {
	match := regexpFind(s.re, nil, text[:end], "", start, s.numCap, nil)
	if match == nil {
		return nil
	}
	padded := make([]int, 2*(1+s.re.NumSubexp()))
	for i := range padded {
		padded[i] = -1
		if i < len(match) {
			padded[i] = match[i]
		}
	}
	return padded
}

// bothSearch adds an end assertion when doing so preserves the capture layout.
func (o *oracle) bothSearch() search {
	o.bothOnce.Do(func() {
		both, err := compile(`(?:` + o.expr + `)\z`)
		if err == nil && both.re.NumSubexp() == o.re.NumSubexp() {
			o.both = both
		}
	})
	return o.both
}

// go_oracle_match finds the leftmost match starting at or after startpos.
// The search keeps the prefix as context but cannot see beyond endpos.
// Only anchorBoth supports a shortened range. Callers must check whether
// the omitted suffix could affect an assertion.
//
// An anchored search requires the first match to start at startpos.
// For anchorBoth, append \z so the search considers only full matches.
//
// Write two offsets per group, using -1 for unmatched groups. Return 1
// for a match, 0 for no match, or statusAbstain for unsupported searches.
//
//export go_oracle_match
func go_oracle_match(handle C.uintptr_t, text *C.char, textLen, startpos, endpos C.size_t, anchor C.int, nspans C.int, spans *C.int64_t) C.int {
	o := get(handle)
	if startpos > endpos || endpos > textLen || nspans < 0 || int(nspans) > 1+o.re.NumSubexp() {
		return statusBadArgs
	}
	s := o.search
	switch anchor {
	case anchorNone, anchorStart:
		if endpos < textLen {
			return statusAbstain
		}
	case anchorBoth:
		if s = o.bothSearch(); s.re == nil {
			return statusAbstain
		}
	default:
		return statusBadArgs
	}
	start := int(startpos)
	match := s.find(borrow(text, textLen), start, int(endpos))
	if match == nil || (anchor != anchorNone && match[0] != start) {
		return 0
	}
	out := unsafe.Slice((*int64)(unsafe.Pointer(spans)), 2*int(nspans))
	for i := range out {
		out[i] = int64(match[i])
	}
	return 1
}

// go_oracle_find_all is FindAllSubmatchIndex(text, -1): count matches of
// 2*(1+NumSubexp) slots each, in one malloc'd array.
//
//export go_oracle_find_all
func go_oracle_find_all(handle C.uintptr_t, text *C.char, textLen C.size_t, out **C.int64_t, count *C.size_t) {
	o := get(handle)
	matches := o.re.FindAllSubmatchIndex(borrow(text, textLen), -1)
	width := 2 * (1 + o.re.NumSubexp())
	buffer := (*C.int64_t)(C.malloc(C.size_t(8 * (len(matches)*width + 1))))
	slots := unsafe.Slice((*int64)(unsafe.Pointer(buffer)), len(matches)*width)
	for i, match := range matches {
		for j := 0; j < width; j++ {
			slots[i*width+j] = int64(match[j])
		}
	}
	*out, *count = buffer, C.size_t(len(matches))
}

// go_oracle_self_test checks that the linknamed search is regexp's own: at
// position 0 it must agree with FindSubmatchIndex. A changed signature
// would not fail to link, only misbehave. Returns 1 if it agrees.
//
//export go_oracle_self_test
func go_oracle_self_test() C.int {
	for _, c := range []struct{ pattern, text string }{
		{`(a+)(b)?`, "xaab"},
		{`(x)|(y)`, "zzy"},
		{`\bfoo\b`, "a foo b"},
		{`(a){0}b`, "ab"},
	} {
		s, err := compile(c.pattern)
		if err != nil {
			return 0
		}
		got := s.find([]byte(c.text), 0, len(c.text))
		want := s.re.FindSubmatchIndex([]byte(c.text))
		if len(got) != len(want) {
			return 0
		}
		for i := range got {
			if got[i] != want[i] {
				return 0
			}
		}
	}
	return 1
}

// go_oracle_version writes runtime.Version() and unicode.Version.
//
//export go_oracle_version
func go_oracle_version(out **C.char, outLen *C.size_t) {
	*out, *outLen = cBuffer([]byte(runtime.Version() + " unicode " + unicode.Version))
}

// go_oracle_simple_fold returns unicode.SimpleFold(r): the next code point
// of r's case folding orbit, the one regexp's case folding uses.
//
//export go_oracle_simple_fold
func go_oracle_simple_fold(r C.int32_t) C.int32_t {
	return C.int32_t(unicode.SimpleFold(rune(r)))
}

func main() {}

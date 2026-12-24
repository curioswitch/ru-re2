// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2008 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

//! Port of RE2's `re2/testing/random_test.cc` and of the random parts of its
//! generators, with RE2's seeds and counts.
//!
//! C++ specifies the numbers of `std::minstd_rand0`, but not how
//! `std::uniform_int_distribution` uses them. This port uses them as libc++
//! does, so its cases are those of RE2's test when built with libc++.

use super::{EGREP_OPS, Patterns, apply, check_all, letters, variants};

const REGEXP_SEED: u32 = 404;
const REGEXP_COUNT: usize = 100;
const STRING_SEED: u32 = 200;
const STRING_COUNT: usize = 100;

/// `std::minstd_rand0`.
struct Rng(u32);

impl Rng {
    /// The generator never returns 0 or this prime.
    const MODULUS: u32 = 0x7FFF_FFFF;

    fn next(&mut self) -> u32 {
        let next = u64::from(self.0) * 16807 % u64::from(Self::MODULUS);
        self.0 = u32::try_from(next).unwrap();
        self.0
    }

    /// Returns a number from 0 to `max`, as libc++'s
    /// `uniform_int_distribution` does. It takes the low bits that `max`
    /// needs, until they are in range. It takes none if there is no choice.
    fn uniform(&mut self, max: usize) -> usize {
        if max == 0 {
            return 0;
        }
        let mask = u32::MAX >> u32::try_from(max).unwrap().leading_zeros();
        // Below this limit, every value of the low bits is as likely.
        let limit = (Self::MODULUS - 1) & !mask;
        loop {
            let bits = self.next() - 1;
            let value = usize::try_from(bits & mask).unwrap();
            if bits < limit && value <= max {
                return value;
            }
        }
    }

    fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.uniform(from.len() - 1)]
    }
}

impl Patterns<'_> {
    /// Extends the postfix program that left `stack` at random until it is a
    /// single expression (`GenerateRandomPostfix`). Returns `None` if it got
    /// stuck.
    fn generate_random(
        &self,
        rng: &mut Rng,
        stack: &[String],
        ops: usize,
        atoms: usize,
    ) -> Option<[String; 4]> {
        loop {
            // Stop if there is a single expression, but only sometimes.
            if let [pattern] = stack
                && rng.uniform(self.max_atoms - atoms) == 0
            {
                return Some(variants(pattern));
            }
            // Too many operators are needed to get back to one expression.
            if ops + stack.len() > self.max_ops + 1 {
                return None;
            }
            if ops < self.max_ops
                && rng.uniform(1) == 0
                && let Some(stack) = apply(rng.pick(self.ops), stack)
                && let Some(found) = self.generate_random(rng, &stack, ops + 1, atoms)
            {
                return Some(found);
            }
            if atoms < self.max_atoms && rng.uniform(1) == 0 {
                let stack = [stack, &[(*rng.pick(self.atoms)).to_owned()]].concat();
                if let Some(found) = self.generate_random(rng, &stack, ops, atoms + 1) {
                    return Some(found);
                }
            }
        }
    }
}

/// Random strings of at most `max_len` letters, after the empty one
/// (`StringGenerator::Random`).
fn random_strings(max_len: usize, letters: &[String]) -> Vec<String> {
    let mut rng = Rng(STRING_SEED);
    let mut strings = vec![String::new()];
    strings.resize_with(STRING_COUNT, || {
        let len = rng.uniform(max_len);
        (0..len).map(|_| rng.pick(letters).as_str()).collect()
    });
    strings
}

/// Checks random patterns on random texts (`RandomTest`).
fn random(patterns: &Patterns, max_len: usize, text: &str) {
    let mut rng = Rng(REGEXP_SEED);
    let generated: Vec<String> = (0..REGEXP_COUNT)
        .filter_map(|_| patterns.generate_random(&mut rng, &[], 0, 0))
        .flatten()
        .collect();
    check_all(&generated, &random_strings(max_len, &letters(text)), "", "");
}

fn egrep(max: usize, atoms: &[&str]) {
    let patterns = Patterns {
        max_atoms: max,
        max_ops: max,
        atoms,
        ops: EGREP_OPS,
    };
    random(&patterns, 15, "abc");
}

#[test]
#[ignore = "exhaustive"]
fn small_egrep_literals() {
    egrep(5, &["a", "b", "c", "."]);
}

#[test]
#[ignore = "exhaustive"]
fn big_egrep_literals() {
    egrep(10, &["a", "b", "c", "."]);
}

#[test]
#[ignore = "exhaustive"]
fn small_egrep_captures() {
    egrep(5, &["a", "(b)", "."]);
}

#[test]
#[ignore = "exhaustive"]
fn big_egrep_captures() {
    egrep(10, &["a", "(b)", "."]);
}

/// Every operator, with literals, groups and classes such as `\d`.
#[test]
#[ignore = "exhaustive"]
fn complicated() {
    let patterns = Patterns {
        max_atoms: 10,
        max_ops: 10,
        atoms: &[
            ".", "(?:^)", "(?:$)", r"\a", r"\f", r"\n", r"\r", r"\t", r"\v", r"\d", r"\D", r"\s",
            r"\S", r"\w", r"\W", r"(?:\b)", r"(?:\B)", "a", "(a)", "b", "c", "-", r"\\",
        ],
        ops: &[
            "%s%s", "%s|%s", "%s*", "%s*?", "%s+", "%s+?", "%s?", "%s??", "%s{0}", "%s{0,}",
            "%s{1}", "%s{1,}", "%s{0,1}", "%s{0,2}", "%s{1,2}", "%s{2}", "%s{2,}", "%s{3,4}",
            "%s{4,5}",
        ],
    };
    random(&patterns, 20, "abc123\x01\x02\x03\t\r\n\x0B\x0C\x07");
}

// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright 2006 The RE2 Authors.  All Rights Reserved.
// Use of this source code is governed by a BSD-style
// license that can be found in the LICENSE file.

//! Repetition operators (`*`, `+`, `?` and counted repeats) and RE2's limits
//! on their counts.

use alloc::string::String;
use core::iter;

use super::class::NOTHING;
use super::{Error, ErrorCode, Translator, error};

/// The largest repeat count RE2 allows. The product of nested counts must
/// not exceed it either.
const MAX_REPEAT: u32 = 1000;

/// A change to an atom that already has a repetition operator.
#[derive(Default)]
pub(super) struct Edit {
    /// The number of `(?:` to insert before it. It gets one for each operator
    /// after the first, as in `a*(?i)*`.
    wraps: usize,
    /// If the atom has capturing groups and is under `{0}`, its end offset in
    /// `out`. See [`Translator::repeat_zero`].
    zero: Option<usize>,
}

impl Translator<'_> {
    /// Returns the output of a successful translation.
    pub(super) fn finish(mut self) -> String {
        self.flush_flags();
        let mut out = String::with_capacity(self.out.len());
        let mut copied = 0;
        for (at, edit) in &self.edits {
            out.push_str(&self.out[copied..*at]);
            out.extend(iter::repeat_n("(?:", edit.wraps));
            copied = *at;
            if let Some(end) = edit.zero {
                out.push_str("(?:");
                out.push_str(NOTHING);
                let first = self.captures.partition_point(|capture| capture < at);
                for &capture in self.captures[first..].iter().take_while(|&&at| at < end) {
                    let group = &self.out[capture..end];
                    let name = group.starts_with("(?P<").then(|| group.find('>'));
                    out.push_str(&group[..=name.flatten().unwrap_or(0)]);
                    out.push(')');
                }
                out.push(')');
                copied = end;
            }
        }
        out.push_str(&self.out[copied..]);
        out
    }

    /// Applies `{0}` to the current atom, which starts at `start` and has
    /// capturing groups.
    ///
    /// RE2 still counts and names these groups, but `regex` drops them with
    /// the atom. So `(?P<n>a(b)){0}` becomes `(?:[0&&1](?P<n>)()){0,1}`, whose
    /// group cannot match. Only the groups are kept, so that the atom does not
    /// count toward the size limit. They are written by
    /// [`finish`](Self::finish), because an enclosing atom may also be under
    /// `{0}`.
    fn repeat_zero(&mut self, start: usize) {
        while let Some(edit) = self.edits.last_entry()
            && *edit.key() >= start
        {
            edit.remove();
        }
        let zero = Some(self.out.len());
        self.edits.insert(start, Edit { wraps: 0, zero });
        self.out.push_str("{0,1}");
    }

    /// Parses `{n}`, `{n,}` or `{n,m}` into `(min, max)`. The maximum of
    /// `{n,}` is `None`.
    ///
    /// Returns `None` for anything else, and the `{` is then a literal.
    ///
    /// A count too large to parse is `ErrorRepeatSize`, which blames the
    /// braces. Go's `regexp/syntax` reports it before any other error of the
    /// operator. RE2 reads such a `{` as a literal instead.
    pub(super) fn counts(&mut self) -> Option<Result<(u32, Option<u32>), Error>> {
        let bytes = self.rest().as_bytes();
        let mut at = 1;
        let low = integer(bytes, &mut at)?;
        let high = if *bytes.get(at)? == b',' {
            at += 1;
            if *bytes.get(at)? == b'}' {
                None
            } else {
                Some(integer(bytes, &mut at)?)
            }
        } else {
            Some(low)
        };
        if bytes.get(at) != Some(&b'}') {
            return None;
        }
        let begin = self.pos;
        self.pos += at + 1;
        Some(match (low, high) {
            (Count::Value(low), None) => Ok((low, None)),
            (Count::Value(low), Some(Count::Value(high))) => Ok((low, Some(high))),
            _ => Err(error(ErrorCode::ErrorRepeatSize, self.since(begin))),
        })
    }

    /// Applies the repetition operator that starts at `begin`, with its
    /// optional `?`, to the current atom. `previous` is the start of the
    /// token before it if that was also a repetition, which RE2 rejects.
    ///
    /// POSIX syntax has no lazy operators, so `a*?` is two operators there.
    /// They may follow each other, and RE2 merges `*`, `+` and `?`: a
    /// repeated operator is kept, and different ones become `*`.
    ///
    /// RE2 takes the greediness from the `U` flag where the operator is. The
    /// operator is written right after the atom, ahead of the flag groups in
    /// `flags`. If those changed `U`, as in `a(?U)*`, the `?` is added or
    /// dropped to keep RE2's greediness.
    pub(super) fn repeat(
        &mut self,
        begin: usize,
        counts: Option<(u32, Option<u32>)>,
        previous: Option<usize>,
    ) -> Result<(), Error> {
        let posix = self.options.posix_syntax;
        let lazy_suffix = !posix && self.eat(b'?');
        if let Some(previous) = previous
            && !posix
        {
            return Err(error(ErrorCode::ErrorRepeatOp, self.since(previous)));
        }
        let op = self.since(begin);
        if let Some((low, high)) = counts
            && (high.is_some_and(|high| high < low) || high.unwrap_or(low) > MAX_REPEAT)
        {
            return Err(error(ErrorCode::ErrorRepeatSize, op));
        }
        let Some(atom) = &mut self.current.atom else {
            return Err(error(ErrorCode::ErrorRepeatArgument, op));
        };
        if let Some((low, high)) = counts {
            atom.repeats *= high.unwrap_or(low).max(1);
            if atom.repeats > MAX_REPEAT {
                return Err(error(ErrorCode::ErrorRepeatSize, op));
            }
        }
        self.current.repeats = self.current.repeats.max(atom.repeats);
        if previous.is_some()
            && counts.is_none()
            && let Some(last @ ('*' | '+' | '?')) = self.out.chars().next_back()
        {
            if !op.starts_with(last) {
                self.out.pop();
                self.out.push('*');
            }
            return Ok(());
        }
        if let Some((_, Some(0))) = counts
            && self.captures.last().is_some_and(|&at| at >= atom.start)
        {
            atom.repeated = true;
            let start = atom.start;
            self.repeat_zero(start);
            return Ok(());
        }
        // After the first operator, the atom and its operators so far become
        // the operand: `(?:a*)*` for `a*(?i)*`.
        if atom.repeated {
            self.edits.entry(atom.start).or_default().wraps += 1;
            self.out.push(')');
        }
        atom.repeated = true;
        let (op, question) = match (atom.ungreedy != self.current.ungreedy, lazy_suffix) {
            (false, _) => (op, ""),
            (true, true) => (&op[..op.len() - 1], ""),
            (true, false) => (op, "?"),
        };
        self.out.push_str(op);
        self.out.push_str(question);
        Ok(())
    }
}

/// A repeat count read by [`integer`].
#[derive(Clone, Copy)]
enum Count {
    Value(u32),
    /// 1,000,000,000 or more. RE2 and Go do not compute such a count.
    TooLarge,
}

/// Parses a repeat count that starts at `bytes[*at]` and moves `at` past it.
/// Like RE2, it rejects a leading zero.
fn integer(bytes: &[u8], at: &mut usize) -> Option<Count> {
    let digits = &bytes[*at..];
    if !digits.first()?.is_ascii_digit() {
        return None;
    }
    if digits[0] == b'0' && digits.get(1).is_some_and(u8::is_ascii_digit) {
        return None;
    }
    let mut value = Some(0);
    for digit in digits.iter().take_while(|digit| digit.is_ascii_digit()) {
        value = value
            .filter(|&value| value < 100_000_000)
            .map(|value| value * 10 + u32::from(digit - b'0'));
        *at += 1;
    }
    Some(value.map_or(Count::TooLarge, Count::Value))
}

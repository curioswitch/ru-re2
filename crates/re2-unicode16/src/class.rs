// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Bracket expressions, after RE2's `ParseCharClass` (`re2/parse.cc`).

use crate::groups::{PERL_CLASSES, POSIX_GROUPS};
use crate::scan::{EMPTY, Scanner, push_ranges};
use crate::set;
use crate::{Error, escape};

impl Scanner<'_> {
    /// Rewrites the bracket expression at `self.at`.
    ///
    /// A Unicode class escape inside it is inlined, because RE2 has no nested
    /// classes. So is the folding closure of a range whose folding changed.
    /// Negation applies to the union of all items, as in RE2.
    pub(crate) fn class(&mut self) -> Result<(), Error> {
        let start = self.at;
        self.copy(1);
        if self.rest().first() == Some(&b'^') {
            self.copy(1);
        }
        let mut first = true;
        loop {
            match self.rest().first() {
                None => return Err(Error::new("missing ]", start)),
                Some(b']') if !first => {
                    self.copy(1);
                    return Ok(());
                }
                Some(_) => {}
            }
            first = false;
            self.class_item()?;
        }
    }

    /// One item of a bracket expression: a POSIX class, a Unicode class
    /// escape, a Perl class, or a code point or range.
    fn class_item(&mut self) -> Result<(), Error> {
        let rest = self.rest();
        if rest.len() > 2
            && rest.starts_with(b"[:")
            && let Some(len) = posix_name_len(rest)
        {
            let name = &self.pattern[self.at..self.at + len];
            if !POSIX_GROUPS.contains(&name) {
                return Err(Error::new("invalid character class range", self.at));
            }
            self.copy(len);
            return Ok(());
        }
        if rest.len() > 2 && (rest.starts_with(b"\\p") || rest.starts_with(b"\\P")) {
            let set = self.unicode_group()?;
            self.inline(&set);
            return Ok(());
        }
        if rest.len() >= 2 && rest[0] == b'\\' && PERL_CLASSES.contains(&rest[1]) {
            self.copy(2);
            return Ok(());
        }
        let item_start = self.at;
        let lo = self.class_char(item_start)?;
        let rest = self.rest();
        let hi = if rest.len() >= 2 && rest[0] == b'-' && rest[1] != b']' {
            self.at += 1;
            let hi = self.class_char(item_start)?;
            if hi < lo {
                return Err(Error::new("invalid character class range", item_start));
            }
            hi
        } else {
            lo
        };
        if self.fold && set::intersects(set::fold_changed(), lo, hi) {
            self.rules.unicode_version = true;
            self.inline(&set::fold_closure(&[(lo, hi)]));
            return Ok(());
        }
        self.out.push_str(&self.pattern[item_start..self.at]);
        Ok(())
    }

    /// A code point in a bracket expression, as RE2's `ParseCCCharacter`.
    fn class_char(&mut self, item_start: usize) -> Result<u32, Error> {
        match self.peek() {
            None => Err(Error::new("missing ]", item_start)),
            Some('\\') => {
                let (c, end) = escape::parse(self.pattern, self.at)?;
                self.at = end;
                Ok(c)
            }
            Some(c) => {
                self.at += c.len_utf8();
                Ok(u32::from(c))
            }
        }
    }

    /// Writes `set` inside the bracket expression.
    ///
    /// An empty set is written `\P{Any}`. RE2 reads that as the empty set
    /// whatever the flags, so it is never substituted. Writing nothing would
    /// instead join the items around it: `[a\P{Any}-z]`, `[\0\P{Any}1]` and
    /// `[[\P{Any}:alpha:]]` would change meaning.
    fn inline(&mut self, set: &[(u32, u32)]) {
        if set.is_empty() {
            self.out.push_str(EMPTY);
            return;
        }
        let range_last = self.rest().first() == Some(&b'-');
        push_ranges(&mut self.out, set, range_last);
    }
}

/// The length of `[:name:]` at the start of `rest`, as RE2's `ParseCCName`
/// finds it, or `None` if there is no `:]`.
fn posix_name_len(rest: &[u8]) -> Option<usize> {
    (2..rest.len().saturating_sub(1))
        .find(|&q| rest[q] == b':' && rest[q + 1] == b']')
        .map(|q| q + 2)
}

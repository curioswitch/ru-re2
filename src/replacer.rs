// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

// Includes work from:
//
// Copyright (c) 2014 The Rust Project Developers
// Licensed under the MIT license that can be found in the NOTICE.txt file.

//! The `Replacer` trait. Each module with its own `Captures` type loads this
//! file, because callbacks receive that type.

use alloc::borrow::Cow;
use core::ops::Range;

use super::{Buffer, Captures, NoExpand, Text, literal};
use crate::rewrite::template_methods;

/// Replaces at most `limit` of `matches`, or all of them if `limit` is zero.
/// Each item has the range to replace and the value for `append`.
pub(super) fn splice<M>(
    haystack: &Text,
    limit: usize,
    matches: impl Iterator<Item = (Range<usize>, M)>,
    mut append: impl FnMut(&M, &mut Buffer),
) -> Cow<'_, Text> {
    let mut result = None;
    let mut last = 0;
    let count = if limit == 0 { usize::MAX } else { limit };
    for (range, m) in matches.take(count) {
        let dst = result.get_or_insert_with(|| Buffer::with_capacity(haystack.len()));
        super::append(dst, &haystack[last..range.start]);
        append(&m, dst);
        last = range.end;
    }
    let Some(mut dst) = result else {
        return Cow::Borrowed(haystack);
    };
    super::append(&mut dst, &haystack[last..]);
    Cow::Owned(dst)
}

/// A replacement template, literal [`NoExpand`] value or callback.
pub trait Replacer {
    /// Appends the replacement for one match.
    fn replace_append(&mut self, caps: &Captures<'_>, dst: &mut Buffer);

    /// Returns a fixed replacement when capture groups are unnecessary.
    fn no_expansion(&mut self) -> Option<Cow<'_, Text>> {
        None
    }

    /// Borrows this replacer for reuse across calls.
    fn by_ref(&mut self) -> ReplacerRef<'_, Self> {
        ReplacerRef(self)
    }

    // Translate built-in templates once per search, before visiting matches.
    #[doc(hidden)]
    fn template(&self) -> Option<&Text> {
        None
    }
}

/// A borrowed replacer returned by [`Replacer::by_ref`].
#[derive(Debug)]
pub struct ReplacerRef<'a, R: ?Sized>(&'a mut R);

impl<R: Replacer + ?Sized> Replacer for ReplacerRef<'_, R> {
    fn replace_append(&mut self, caps: &Captures<'_>, dst: &mut Buffer) {
        self.0.replace_append(caps, dst);
    }

    fn no_expansion(&mut self) -> Option<Cow<'_, Text>> {
        self.0.no_expansion()
    }

    fn template(&self) -> Option<&Text> {
        self.0.template()
    }
}

impl Replacer for NoExpand<'_> {
    fn replace_append(&mut self, _: &Captures<'_>, dst: &mut Buffer) {
        super::append(dst, self.0);
    }

    fn no_expansion(&mut self) -> Option<Cow<'_, Text>> {
        Some(Cow::Borrowed(self.0))
    }
}

impl<F, T> Replacer for F
where
    F: FnMut(&Captures<'_>) -> T,
    T: AsRef<Text>,
{
    fn replace_append(&mut self, caps: &Captures<'_>, dst: &mut Buffer) {
        super::append(dst, self(caps).as_ref());
    }
}

impl Replacer for &Text {
    template_methods!();
}
impl Replacer for Buffer {
    template_methods!();
}
impl Replacer for &Buffer {
    template_methods!();
}
impl Replacer for Cow<'_, Text> {
    template_methods!();
}
impl Replacer for &Cow<'_, Text> {
    template_methods!();
}

// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Run the same comparisons against string and byte matchers, for the
//! leftmost-first and the leftmost-longest match.
//! Callers must provide valid UTF-8 when testing the string API.

use std::ops::{Deref, Range};

use ru_re2::__re2::Engine;
use ru_re2_test::Pair;

pub use crate::Spans;
use crate::input::Anchor;

/// A `Regex` over `&str`. The [`Api`] methods have the names of the type's
/// own methods, so they are implemented for this wrapper.
pub struct Str<R>(pub R);

impl<R> Deref for Str<R> {
    type Target = R;

    fn deref(&self) -> &R {
        &self.0
    }
}

/// A regex over bytes with the bindings' range engine.
pub trait BytesApi: Api<Rewrite = Vec<u8>> {
    fn engine(&self) -> &Engine;
    /// See [`Pair::captures_range`].
    fn captures_range(&self, text: &[u8], range: Range<usize>, anchor: Anchor) -> Option<Spans>;
    /// See [`Pair::search_slots`].
    fn search_slots(
        &self,
        text: &[u8],
        range: Range<usize>,
        anchor: Anchor,
        count: usize,
    ) -> Option<Spans>;
}

impl<R> BytesApi for Pair<R>
where
    Self: Api<Rewrite = Vec<u8>>,
{
    fn engine(&self) -> &Engine {
        &self.engine
    }

    fn captures_range(&self, text: &[u8], range: Range<usize>, anchor: Anchor) -> Option<Spans> {
        Pair::captures_range(self, text, range, anchor)
    }

    fn search_slots(
        &self,
        text: &[u8],
        range: Range<usize>,
        anchor: Anchor,
        count: usize,
    ) -> Option<Spans> {
        Pair::search_slots(self, text, range, anchor, count)
    }
}

/// The methods of a ru-re2 `Regex` that the targets compare, over bytes.
pub trait Api {
    /// Owned replacement text for this API.
    type Rewrite;

    /// The number of capturing groups, not counting group 0.
    fn groups(&self) -> usize;
    fn is_match_at(&self, text: &[u8], start: usize) -> bool;
    /// The `longest` types have no such method, and give the end of the match.
    fn shortest_match_at(&self, text: &[u8], start: usize) -> Option<usize>;
    fn find_at(&self, text: &[u8], start: usize) -> Option<Range<usize>>;
    fn captures_at(&self, text: &[u8], start: usize) -> Option<Spans>;
    fn is_match(&self, text: &[u8]) -> bool;
    fn find(&self, text: &[u8]) -> Option<Range<usize>>;
    fn captures(&self, text: &[u8]) -> Option<Spans>;
    fn find_iter(&self, text: &[u8]) -> Vec<Range<usize>>;
    fn captures_iter(&self, text: &[u8]) -> Vec<Spans>;
    /// The group names, in group order.
    fn names(&self) -> Vec<Option<&str>>;
    /// Converts a template. Returns `None` if this type cannot take
    /// `rewrite`, which happens for a `&str` type when the rewrite is not
    /// UTF-8.
    fn rewrite(&self, rewrite: &[u8]) -> Option<Self::Rewrite>;
    /// Whether the template is valid for the number of groups. An invalid
    /// one replaces nothing.
    fn accepts(&self, rewrite: &Self::Rewrite) -> bool;
    /// Calls `replacen(text, 1, rewrite)`.
    fn replace_first(&self, text: &[u8], rewrite: &Self::Rewrite) -> Vec<u8>;
    /// Calls `replace_all(text, rewrite)` and also returns the number of
    /// replacements.
    fn replace_all(&self, text: &[u8], rewrite: &Self::Rewrite) -> (Vec<u8>, usize);
    /// Expands a template through a replacement callback.
    fn expand(&self, text: &[u8], replacement: &str) -> Vec<u8>;
}

/// Implements [`Api`] for one `Regex` type, whose `Replacer` appends to
/// `$buffer`. The other arguments are conversions:
///
/// - `$haystack` turns `&[u8]` into the type's haystack.
/// - `$bytes` turns `&[u8]` into the type's rewrite or replacement, if it
///   can.
/// - `$output` turns a replaced haystack back into bytes.
///
/// `$shortest` calls or replaces `shortest_match_at`.
macro_rules! api {
    (
        $regex:ty,
        $buffer:ty,
        $haystack:ident,
        $bytes:ident,
        $output:ident,
        $shortest:expr $(,)?
    ) => {
        /// Counts the replacements of the rewrite it wraps.
        struct Counted<'r> {
            rewrite: &'r $buffer,
            count: usize,
        }

        impl Replacer for Counted<'_> {
            fn replace_append(&mut self, caps: &Captures<'_>, dst: &mut $buffer) {
                self.count += 1;
                Replacer::replace_append(&mut self.rewrite, caps, dst);
            }
        }

        impl Api for $regex {
            type Rewrite = $buffer;

            fn groups(&self) -> usize {
                self.captures_len() - 1
            }

            fn is_match_at(&self, text: &[u8], start: usize) -> bool {
                (**self).is_match_at($haystack(text), start)
            }

            fn shortest_match_at(&self, text: &[u8], start: usize) -> Option<usize> {
                let shortest: fn(&Regex, _, usize) -> Option<usize> = $shortest;
                shortest(&**self, $haystack(text), start)
            }

            fn find_at(&self, text: &[u8], start: usize) -> Option<Range<usize>> {
                (**self).find_at($haystack(text), start).map(|m| m.range())
            }

            fn captures_at(&self, text: &[u8], start: usize) -> Option<Spans> {
                (**self)
                    .captures_at($haystack(text), start)
                    .map(|caps| caps.iter().map(|m| m.map(|m| m.range())).collect())
            }

            fn is_match(&self, text: &[u8]) -> bool {
                (**self).is_match($haystack(text))
            }

            fn find(&self, text: &[u8]) -> Option<Range<usize>> {
                (**self).find($haystack(text)).map(|m| m.range())
            }

            fn captures(&self, text: &[u8]) -> Option<Spans> {
                (**self)
                    .captures($haystack(text))
                    .map(|caps| caps.iter().map(|m| m.map(|m| m.range())).collect())
            }

            fn find_iter(&self, text: &[u8]) -> Vec<Range<usize>> {
                (**self)
                    .find_iter($haystack(text))
                    .map(|m| m.range())
                    .collect()
            }

            fn captures_iter(&self, text: &[u8]) -> Vec<Spans> {
                (**self)
                    .captures_iter($haystack(text))
                    .map(|caps| caps.iter().map(|m| m.map(|m| m.range())).collect())
                    .collect()
            }

            fn names(&self) -> Vec<Option<&str>> {
                self.capture_names().collect()
            }

            fn rewrite(&self, rewrite: &[u8]) -> Option<$buffer> {
                $bytes(rewrite).map(ToOwned::to_owned)
            }

            fn accepts(&self, rewrite: &$buffer) -> bool {
                // Use a pattern that always matches, and a prefix that makes
                // the output of every valid template visible.
                let groups = Regex::new(&"()".repeat(self.groups())).expect("empty groups");
                let visible = [b"!".as_slice(), rewrite.as_ref()].concat();
                let visible = $bytes(&visible).expect("still UTF-8");
                !groups.replace($haystack(b""), visible).is_empty()
            }

            fn replace_first(&self, text: &[u8], rewrite: &$buffer) -> Vec<u8> {
                let first = (**self).replace($haystack(text), rewrite);
                assert_eq!(first, (**self).replacen($haystack(text), 1, rewrite));
                $output(first)
            }

            fn replace_all(&self, text: &[u8], rewrite: &$buffer) -> (Vec<u8>, usize) {
                let mut counted = Counted { rewrite, count: 0 };
                let out = $output((**self).replace_all($haystack(text), counted.by_ref()));
                assert_eq!(out, $output((**self).replace_all($haystack(text), rewrite)));
                (out, counted.count)
            }

            fn expand(&self, text: &[u8], replacement: &str) -> Vec<u8> {
                let replacement = $bytes(replacement.as_bytes()).expect("a str replacement");
                let expanded = (**self).replace($haystack(text), |caps: &Captures<'_>| {
                    let mut dst = <$buffer>::new();
                    caps.expand(replacement, &mut dst);
                    dst
                });
                assert_eq!(expanded, (**self).replace($haystack(text), replacement));
                $output(expanded)
            }
        }
    };
}

mod string {
    use std::borrow::Cow;

    fn haystack(text: &[u8]) -> &str {
        std::str::from_utf8(text).expect("the &str Regex is only given UTF-8")
    }

    fn convert(bytes: &[u8]) -> Option<&str> {
        std::str::from_utf8(bytes).ok()
    }

    fn output(out: Cow<'_, str>) -> Vec<u8> {
        out.into_owned().into_bytes()
    }

    mod first {
        use super::super::{Api, Range, Spans, Str};
        use super::{convert, haystack, output};
        use ru_re2::{Captures, Regex, Replacer};

        api!(
            Str<Regex>,
            String,
            haystack,
            convert,
            output,
            |re, text, start| re.shortest_match_at(text, start),
        );
    }

    mod longest {
        use super::super::{Api, Range, Spans, Str};
        use super::{convert, haystack, output};
        use ru_re2::longest::{Captures, Regex, Replacer};

        api!(
            Str<Regex>,
            String,
            haystack,
            convert,
            output,
            |re, text, start| re.find_at(text, start).map(|m| m.end()),
        );
    }
}

mod bytes {
    use std::borrow::Cow;

    fn haystack(text: &[u8]) -> &[u8] {
        text
    }

    #[allow(clippy::unnecessary_wraps, reason = "the &str type's shape")]
    fn convert(bytes: &[u8]) -> Option<&[u8]> {
        Some(bytes)
    }

    fn output(out: Cow<'_, [u8]>) -> Vec<u8> {
        out.into_owned()
    }

    mod first {
        use super::super::{Api, Pair, Range, Spans};
        use super::{convert, haystack, output};
        use ru_re2::bytes::{Captures, Regex, Replacer};

        api!(
            Pair<Regex>,
            Vec<u8>,
            haystack,
            convert,
            output,
            |re, text, start| re.shortest_match_at(text, start),
        );
    }

    mod longest {
        use super::super::{Api, Pair, Range, Spans};
        use super::{convert, haystack, output};
        use ru_re2::bytes::longest::{Captures, Regex, Replacer};

        api!(
            Pair<Regex>,
            Vec<u8>,
            haystack,
            convert,
            output,
            |re, text, start| re.find_at(text, start).map(|m| m.end()),
        );
    }
}

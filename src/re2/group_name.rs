// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Spell capture names so that `regex` accepts them.
//!
//! Unlike RE2, `regex` rejects a name that starts with a digit and a name
//! that an earlier group has. The translator puts `_.` before the first kind
//! and `_..1.`, `_..2.` and so on before the second. `regex` allows dots after
//! the first character, but the translator rejects them, so these names never
//! collide with another name in the pattern.

use alloc::borrow::Cow;
use alloc::format;

const PREFIX: &str = "_.";
const REPEAT: &str = "_..";

/// Returns the name `regex` knows the leftmost group called `name` by. Any
/// string is valid. If it is not a name in the pattern, `regex` has no group
/// with the result.
pub(crate) fn encode(name: &str) -> Cow<'_, str> {
    if name.starts_with(|c: char| c.is_ascii_digit()) || name.starts_with(PREFIX) {
        Cow::Owned([PREFIX, name].concat())
    } else {
        Cow::Borrowed(name)
    }
}

/// Like [`encode`], for a group with `earlier` groups of the same name to its
/// left. [`encode`] never returns the name of such a repeat.
pub(crate) fn encode_nth(name: &str, earlier: usize) -> Cow<'_, str> {
    if earlier == 0 {
        encode(name)
    } else {
        Cow::Owned(format!("{REPEAT}{earlier}.{name}"))
    }
}

/// Returns the name in the RE2 pattern of the group `regex` calls `name`.
pub(crate) fn decode(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(_, name)| name)
}

/// Whether an earlier group has the same name in the RE2 pattern as the group
/// `regex` calls `name`.
#[cfg(feature = "__ru_re2_internal_ffi__")]
pub(crate) fn is_repeat(name: &str) -> bool {
    name.starts_with(REPEAT)
}

#[cfg(test)]
mod tests {
    use super::{REPEAT, decode, encode, encode_nth};

    #[test]
    fn round_trip() {
        for (name, earlier, encoded) in [
            ("n", 0, "n"),
            ("_1", 0, "_1"),
            ("1", 0, "_.1"),
            ("1x", 0, "_.1x"),
            ("n", 1, "_..1.n"),
            ("1x", 12, "_..12.1x"),
        ] {
            assert_eq!(encode_nth(name, earlier), encoded);
            assert_eq!(decode(encoded), name);
        }
    }

    #[test]
    fn lookups_do_not_find_encoded_names() {
        for (name, encoded) in [
            ("", ""),
            ("_.1x", "_._.1x"),
            ("_..1.n", "_._..1.n"),
            (".1.n", ".1.n"),
            ("1.n", "_.1.n"),
            ("._..1.n", "._..1.n"),
        ] {
            assert_eq!(encode(name), encoded);
            assert!(!encoded.starts_with(REPEAT));
        }
    }
}

// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Decide when Go's Unicode 17 tables could affect a search.
//!
//! If the input contains a character whose class membership or case
//! mapping changed since Unicode 16, Go could agree with an incorrect
//! result. Use the rewritten RE2 pattern as the reference in that case.
//!
//! Read Unicode 16 data from `re2-unicode16`. For Unicode 17, compile each
//! property in Go and use `go_oracle::fold_orbit` for case mappings.

use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::sync::{LazyLock, Mutex};

use go_oracle::{Anchor, Regex};

use crate::input::Options;

/// One of RE2's `\p` names, with ru-re2's set for it and, if Go accepts the
/// name, Go's regexp for `\p{name}`.
struct Group {
    unicode16: Vec<RangeInclusive<u32>>,
    go: Option<Regex>,
}

static GROUPS: LazyLock<Vec<Group>> = LazyLock::new(|| {
    re2_unicode16::unicode_group_names()
        .map(|name| Group {
            unicode16: re2_unicode16::unicode_group(name).expect("one of RE2's names"),
            go: Regex::new(&format!(r"\p{{{name}}}")).ok(),
        })
        .collect()
});

/// The answers that [`differs`] has already computed.
static DIFFERS: LazyLock<Mutex<HashMap<char, bool>>> = LazyLock::new(Mutex::default);

/// Whether `pattern` with `options` reads Unicode tables. That is true if it
/// has a `\p` or `\P` class, or folds case through the option or an `i` flag.
/// A pattern that does neither matches the same text under any Unicode
/// version. The check is conservative, so `\\p` and `(?-i)` also count.
#[must_use]
pub fn reads_tables(pattern: &str, options: &Options) -> bool {
    if options.case_insensitive {
        return true;
    }
    if options.literal {
        return false;
    }
    let folds = pattern.split("(?").skip(1).any(|flags| {
        flags
            .chars()
            .take_while(|c| "imsU-".contains(*c))
            .any(|c| c == 'i')
    });
    folds || pattern.contains(r"\p") || pattern.contains(r"\P")
}

/// Whether Go's tables and ru-re2's differ on a character of `text`, as
/// [`differs`] says. Only the valid UTF-8 parts of `text` are checked,
/// because Go abstains on the rest anyway.
#[must_use]
pub fn text_differs(text: &[u8]) -> bool {
    text.utf8_chunks()
        .flat_map(|chunk| chunk.valid().chars())
        .any(differs)
}

/// Whether Go's tables and ru-re2's could give a different answer on `c`
/// for some pattern. That is true if the case folding orbit of `c` differs,
/// or if a code point of either orbit is in a different set of RE2's `\p`
/// groups. Under case folding, a class matches `c` if it has a code point of
/// `c`'s orbit, so these two checks decide every answer on `c`. The result
/// is memoized per code point.
///
/// # Panics
///
/// Panics if a thread panicked while holding the memo. A fuzz target does
/// not survive that.
#[must_use]
pub fn differs(c: char) -> bool {
    if let Some(&known) = DIFFERS.lock().expect("not poisoned").get(&c) {
        return known;
    }
    let answer = compute(c);
    DIFFERS.lock().expect("not poisoned").insert(c, answer);
    answer
}

fn compute(c: char) -> bool {
    let go = go_oracle::fold_orbit(c);
    let unicode16: Vec<char> = re2_unicode16::fold_orbit(u32::from(c))
        .into_iter()
        .flatten()
        .filter_map(char::from_u32)
        .collect();
    go != unicode16 || go.iter().chain(&unicode16).any(|&c| groups_differ(c))
}

/// Whether `c` is in a different set of RE2's `\p` groups in Go than in
/// ru-re2. A name that Go rejects does not count, because Go then rejects
/// the whole pattern.
fn groups_differ(c: char) -> bool {
    let mut text = [0; 4];
    let text = c.encode_utf8(&mut text).as_bytes();
    GROUPS.iter().any(|group| {
        let Some(go) = &group.go else {
            return false;
        };
        let go = go.match_spans(text, 0, text.len(), Anchor::Both);
        let go = go
            .expect("Go answers a whole-text search of UTF-8")
            .is_some();
        let unicode16 = group
            .unicode16
            .iter()
            .any(|range| range.contains(&u32::from(c)));
        go != unicode16
    })
}

#[cfg(test)]
mod tests {
    use super::{differs, reads_tables, text_differs};
    use crate::input::Options;

    #[test]
    fn unicode_17_code_points_differ() {
        // A Latin case pair that is new in Unicode 17.0.0, a Beria Erfe pair,
        // and a Han ideograph from 17.0.0's CJK extension J.
        for c in [
            '\u{A7CE}',
            '\u{A7CF}',
            '\u{16EA0}',
            '\u{16EBB}',
            '\u{323B0}',
        ] {
            assert!(differs(c), "{c:?}");
        }
        assert!(text_differs("ab\u{A7CE}".as_bytes()));
        assert!(text_differs(b"\xff\xea\x9f\x8f"));
    }

    #[test]
    fn unchanged_code_points_agree() {
        // Code points that are unassigned in every version, the Kelvin sign
        // orbit, Greek sigma, and U+1C89, whose case pair is new in Unicode
        // 16.0.0.
        for c in [
            'a', 'k', '\u{212A}', 'ς', '\u{378}', '\u{1C89}', '\u{1C8A}', '中',
        ] {
            assert!(!differs(c), "{c:?}");
        }
        assert!(!text_differs("abc\u{378}".as_bytes()));
        assert!(!text_differs(b"\xff"));
    }

    #[test]
    fn patterns_that_read_tables() {
        let default = Options::default();
        let folding = Options {
            case_insensitive: true,
            ..Options::default()
        };
        let literal = Options {
            literal: true,
            ..Options::default()
        };
        for pattern in [r"\pL", r"[\P{Greek}]", "(?i)a", "(?mi:a)", r"x(?s-i)"] {
            assert!(reads_tables(pattern, &default), "{pattern}");
        }
        for pattern in ["a", r"\w+", "(?s:.)", "(?P<i>x)", "[i]"] {
            assert!(!reads_tables(pattern, &default), "{pattern}");
        }
        assert!(reads_tables("a", &folding));
        assert!(!reads_tables(r"\pL(?i)", &literal));
    }
}

// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Inspect Go's case folding when comparing Unicode versions.
//! Go 1.27 uses Unicode 17.0.0. See [`version`](crate::version) for the
//! versions linked into this build.

use crate::ffi;

/// Returns the sorted set of characters equivalent to `c` under
/// `unicode.SimpleFold`, including `c` itself.
///
/// # Panics
///
/// Panics if the Go wrapper returns an invalid Unicode scalar value.
#[must_use]
pub fn fold_orbit(c: char) -> Vec<char> {
    let mut orbit = vec![c];
    loop {
        let last = *orbit.last().expect("not empty");
        // SAFETY: a plain function of an integer.
        let next = unsafe {
            ffi::go_oracle_simple_fold(i32::try_from(u32::from(last)).expect("a char fits"))
        };
        let next = u32::try_from(next)
            .ok()
            .and_then(char::from_u32)
            .expect("SimpleFold returns a code point");
        if next == c {
            break;
        }
        orbit.push(next);
    }
    orbit.sort_unstable();
    orbit
}

#[cfg(test)]
mod tests {
    use super::fold_orbit;

    #[test]
    fn orbits() {
        assert_eq!(fold_orbit('k'), ['K', 'k', '\u{212A}']);
        assert_eq!(fold_orbit('\u{212A}'), ['K', 'k', '\u{212A}']);
        assert_eq!(fold_orbit('1'), ['1']);
        assert_eq!(fold_orbit('σ'), ['Σ', 'ς', 'σ']);
        // A case pair new in Unicode 17.0.0, which RE2's and ru-re2's
        // tables do not have.
        assert_eq!(fold_orbit('\u{A7CE}'), ['\u{A7CE}', '\u{A7CF}']);
    }
}

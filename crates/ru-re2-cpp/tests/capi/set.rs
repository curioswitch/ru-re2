// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! `ru_re2_internal_set_*`.

use std::ptr;

use ru_re2_cpp::{
    Options, Set, ru_re2_internal_set_add, ru_re2_internal_set_compile, ru_re2_internal_set_error,
    ru_re2_internal_set_free, ru_re2_internal_set_match, ru_re2_internal_set_new,
};

use super::{BOTH, START, UNANCHORED, read_error};

/// A set, freed on drop.
pub(super) struct ReSet(*mut Set);

impl Drop for ReSet {
    fn drop(&mut self) {
        // SAFETY: a handle of `ru_re2_internal_set_new`, freed once.
        unsafe { ru_re2_internal_set_free(self.0) };
    }
}

impl ReSet {
    pub(super) fn new(options: &Options, anchor: i32) -> Self {
        // SAFETY: `options` is a valid shared reference.
        Self(unsafe { ru_re2_internal_set_new(options, anchor) })
    }

    pub(super) fn add(&self, pattern: &[u8]) -> i32 {
        // SAFETY: a live handle and the pattern.
        unsafe { ru_re2_internal_set_add(self.0, pattern.as_ptr().cast(), pattern.len()) }
    }

    pub(super) fn compile(&self) -> bool {
        // SAFETY: a live handle.
        unsafe { ru_re2_internal_set_compile(self.0) }
    }

    pub(super) fn error(&self) -> (i32, Vec<u8>, Vec<u8>) {
        // SAFETY: a live handle.
        read_error(unsafe { ru_re2_internal_set_error(self.0) })
    }

    /// Returns the count that `ru_re2_internal_set_match` returned and up to
    /// `capacity` of the matching indexes.
    fn matches(&self, text: &[u8], capacity: usize) -> (i32, Vec<i32>) {
        let mut matches = vec![-1; capacity];
        // SAFETY: a live handle, the text and `capacity` indexes.
        let count = unsafe {
            ru_re2_internal_set_match(
                self.0,
                text.as_ptr().cast(),
                text.len(),
                matches.as_mut_ptr(),
                capacity,
            )
        };
        (count, matches)
    }

    fn is_match(&self, text: &[u8]) -> i32 {
        // SAFETY: a live handle and the text, without indexes.
        unsafe {
            ru_re2_internal_set_match(self.0, text.as_ptr().cast(), text.len(), ptr::null_mut(), 0)
        }
    }
}

#[test]
fn set() {
    let set = ReSet::new(&Options::default(), UNANCHORED);
    assert_eq!(set.error().0, 0);
    assert_eq!(
        (set.add(b"a"), set.add(b"b("), set.add(b"b"), set.add(b"c")),
        (0, -1, 1, 2)
    );
    assert_eq!(set.error(), (6, b"missing ): b(".to_vec(), b"b(".to_vec()));
    assert_eq!(set.matches(b"ab", 3), (-1, vec![-1; 3]));
    assert!(set.compile());
    assert_eq!(set.matches(b"cxa", 3), (2, vec![0, 2, -1]));
    assert_eq!(set.matches(b"cxa", 1), (2, vec![0]));
    assert_eq!(set.matches(b"cxa", 0), (2, vec![]));
    assert_eq!((set.is_match(b"xbx"), set.is_match(b"x")), (1, 0));
    // Not after compiling, as in RE2.
    assert_eq!(set.add(b"d"), -1);
    assert!(!set.compile());
    let set = ReSet::new(&Options::default(), BOTH);
    assert_eq!((set.add(b"a"), set.add(b"ab"), set.add(b"b")), (0, 1, 2));
    assert!(set.compile());
    assert_eq!(set.matches(b"ab", 3), (1, vec![1, -1, -1]));
    let set = ReSet::new(&Options::default(), START);
    assert_eq!((set.add(b"a"), set.add(b"b")), (0, 1));
    assert!(set.compile());
    assert_eq!(set.matches(b"ab", 2), (1, vec![0, -1]));
    // An empty set compiles and matches nothing.
    let empty = ReSet::new(&Options::default(), UNANCHORED);
    assert!(empty.compile());
    assert_eq!(empty.matches(b"a", 1), (0, vec![-1]));
}

#[test]
fn set_errors() {
    let latin1 = Options {
        encoding: 2,
        case_sensitive: false,
        ..Options::default()
    };
    let set = ReSet::new(&latin1, UNANCHORED);
    assert_eq!((set.add(b"\xE9"), set.add(b"(\xE9")), (0, -1));
    assert_eq!(
        set.error(),
        (6, b"missing ): (\xE9".to_vec(), b"(\xE9".to_vec())
    );
    assert!(set.compile());
    assert_eq!(set.matches(b"\xE9", 1), (1, vec![0]));
    // An invalid anchor fails every add and compile.
    let set = ReSet::new(&Options::default(), 3);
    assert_eq!(set.add(b"a"), -1);
    let (code, message, _) = set.error();
    assert_eq!(code, 1, "{}", String::from_utf8_lossy(&message));
    assert!(!set.compile());
    assert_eq!(set.matches(b"a", 1).0, -1);
    // The options of the set apply to each pattern.
    let posix = Options {
        posix_syntax: true,
        ..Options::default()
    };
    let set = ReSet::new(&posix, UNANCHORED);
    assert_eq!((set.add(br"\d"), set.add(b"a**")), (-1, 0));
    // A size limit fails the compile, not the add.
    let small = Options {
        max_mem: 1000,
        ..Options::default()
    };
    let set = ReSet::new(&small, UNANCHORED);
    assert_eq!(set.add(br"\pL{20}"), 0);
    assert!(!set.compile());
    let expected = (15, b"pattern too large - compile failed".to_vec(), vec![]);
    assert_eq!(set.error(), expected);
    // Nor after a failed compile, as in RE2.
    assert_eq!(set.add(b"a"), -1);
    assert!(!set.compile());
    assert_eq!(set.matches(b"a", 1).0, -1);
    // Malformed UTF-8 fails the add.
    let set = ReSet::new(&Options::default(), UNANCHORED);
    assert_eq!(set.add(b"a\xE9"), -1);
    assert_eq!(set.error(), (13, b"invalid UTF-8".to_vec(), vec![]));
}

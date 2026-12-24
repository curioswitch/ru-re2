// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! `regex::bytes::RegexSet` and `regex::bytes::SetMatches`.

use std::iter::FusedIterator;

use crate::api::bytes::{RegexSet, SetMatches, SetMatchesIntoIter, SetMatchesIter};

#[test]
fn construction() {
    fn assert_send_sync<T: Send + Sync>() {}
    let set = RegexSet::new([r"\d+", r"[a-z]+", r"^$"]).unwrap();
    let from_vec = RegexSet::new(vec![String::from("a"), String::from("b")]).unwrap();
    assert_eq!(from_vec.patterns(), ["a", "b"]);
    assert_eq!(set.patterns(), [r"\d+", r"[a-z]+", r"^$"]);
    assert_eq!(set.len(), 3);
    assert!(!set.is_empty());
    let empty = RegexSet::empty();
    assert!(empty.is_empty());
    assert_eq!(empty.len(), 0);
    let defaulted = RegexSet::default();
    assert!(defaulted.is_empty());
    assert!(!defaulted.is_match(b"anything"));
    let cloned = set.clone();
    assert_eq!(cloned.patterns(), set.patterns());
    assert!(format!("{set:?}").contains("RegexSet"));
    assert!(RegexSet::new(["("]).is_err());
    assert_send_sync::<RegexSet>();
}

#[test]
fn searching() {
    let set = RegexSet::new([r"\bfoo\b", r"\d+", r"z"]).unwrap();
    assert!(set.is_match(b"a foo"));
    assert!(!set.is_match(b"a bar"));
    assert!(set.is_match_at(b"foo 1", 4));
    assert!(!set.is_match_at(b"foo 1", 5));
    let matches: SetMatches = set.matches(b"foo 12");
    assert_eq!(matches.iter().collect::<Vec<_>>(), [0, 1]);
    let at: SetMatches = set.matches_at(b"foo 12", 3);
    assert_eq!(at.iter().collect::<Vec<_>>(), [1]);
    let mut flags = [false; 3];
    assert!(set.matches_read_at(&mut flags, b"foo 12", 0));
    assert_eq!(flags, [true, true, false]);
    let mut again = [false; 3];
    assert!(set.read_matches_at(&mut again, b"z", 0));
    assert_eq!(again, [false, false, true]);
}

#[test]
fn set_matches() {
    let set = RegexSet::new([r"a", r"b", r"c"]).unwrap();
    let some: SetMatches = set.matches(b"ab");
    assert!(some.matched_any());
    assert!(!some.matched_all());
    assert!(some.matched(0));
    assert!(!some.matched(2));
    assert_eq!(some.len(), 3);
    let all: SetMatches = set.matches(b"abc");
    assert!(all.matched_all());
    let none: SetMatches = set.matches(b"x");
    assert!(!none.matched_any());
    let cloned: SetMatches = some.clone();
    assert!(cloned.matched(1));
    let _ = format!("{some:?}");
}

#[test]
fn set_match_iterators() {
    fn assert_fused<I: FusedIterator + DoubleEndedIterator>(_: &I) {}
    let set = RegexSet::new([r"a", r"b", r"c"]).unwrap();
    let matches: SetMatches = set.matches(b"ac");
    let by_ref: SetMatchesIter<'_> = matches.iter();
    assert_eq!(by_ref.collect::<Vec<_>>(), [0, 2]);
    let mut by_ref: SetMatchesIter<'_> = (&matches).into_iter();
    assert_eq!(by_ref.next_back(), Some(2));
    assert_eq!(by_ref.next(), Some(0));
    assert_eq!(by_ref.next(), None);
    let _ = by_ref.clone();
    let _ = format!("{by_ref:?}");
    let fused_ref: SetMatchesIter<'_> = matches.iter();
    assert_fused(&fused_ref);
    let owned: SetMatchesIntoIter = matches.clone().into_iter();
    assert_fused(&owned);
    let _ = format!("{owned:?}");
    assert_eq!(owned.rev().collect::<Vec<_>>(), [2, 0]);
    let mut owned: SetMatchesIntoIter = matches.into_iter();
    let _ = owned.size_hint();
    assert_eq!(owned.next(), Some(0));
    assert_eq!(owned.next_back(), Some(2));
    assert_eq!(owned.next(), None);
    let mut total = 0;
    let only_b: SetMatches = set.matches(b"b");
    for index in only_b {
        total += index;
    }
    assert_eq!(total, 1);
    let only_c: SetMatches = set.matches(b"c");
    for index in &only_c {
        total += index;
    }
    assert_eq!(total, 3);
}

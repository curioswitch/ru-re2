// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! `regex::Regex` and the types its methods return.

use std::borrow::Cow;
use std::iter::FusedIterator;

use crate::api::{
    CaptureLocations, CaptureMatches, CaptureNames, Captures, Locations, Match, Matches, NoExpand,
    Regex, Replacer, ReplacerRef, Split, SplitN, SubCaptureMatches,
};
use crate::template;

#[test]
fn construction() {
    fn assert_send_sync<T: Send + Sync>() {}
    let re = Regex::new(r"(?P<word>\w+)-(\d+)").unwrap();
    let cloned: Regex = re.clone();
    assert_eq!(cloned.as_str(), re.as_str());
    assert_eq!(re.to_string(), r"(?P<word>\w+)-(\d+)");
    assert!(format!("{re:?}").contains("word"));
    let parsed: Regex = r"a+".parse().unwrap();
    let from_str = Regex::try_from("a+").unwrap();
    let from_string = Regex::try_from(String::from("a+")).unwrap();
    assert_eq!(parsed.as_str(), from_str.as_str());
    assert_eq!(parsed.as_str(), from_string.as_str());
    assert!(Regex::try_from("(").is_err());
    let _ = crate::api::regex!(r"a+b").is_match("aab");
    assert_send_sync::<Regex>();
}

#[test]
fn searching() {
    let re = Regex::new(r"(\d+)-(\d+)").unwrap();
    let hay = "ab 12-34 cd 56-78";
    assert!(re.is_match(hay));
    let found: Match<'_> = re.find(hay).unwrap();
    assert_eq!(found.as_str(), "12-34");
    let caps: Captures<'_> = re.captures(hay).unwrap();
    assert_eq!(&caps[0], "12-34");
    assert_eq!(re.shortest_match(hay), Some(7));
    assert!(!re.is_match("none"));
    assert!(re.find("none").is_none());
    assert!(re.captures("none").is_none());
    assert!(re.shortest_match("none").is_none());
}

#[test]
fn positional_searching() {
    let re = Regex::new(r"\b(\d+)\b").unwrap();
    let hay = "12 345 6";
    assert!(re.is_match_at(hay, 3));
    assert_eq!(re.find_at(hay, 3).unwrap().range(), 3..6);
    assert_eq!(re.shortest_match_at(hay, 3), Some(6));
    assert_eq!(&re.captures_at(hay, 3).unwrap()[1], "345");
    let mut locations: CaptureLocations = re.capture_locations();
    let first = re.captures_read(&mut locations, hay).unwrap();
    assert_eq!(first.range(), 0..2);
    assert_eq!(locations.get(1), Some((0, 2)));
    let later = re.captures_read_at(&mut locations, hay, 3).unwrap();
    assert_eq!(later.range(), 3..6);
    let hidden = re.read_captures_at(&mut locations, hay, 7).unwrap();
    assert_eq!(hidden.range(), 7..8);
    let mut via_locations: Locations = re.locations();
    assert!(re.captures_read(&mut via_locations, hay).is_some());
    assert_eq!(via_locations.pos(0), Some((0, 2)));
}

#[test]
fn iterators() {
    fn assert_fused<I: FusedIterator>(_: &I) {}
    let re = Regex::new(r"(\d)(\w)?").unwrap();
    let hay = "1a 2 3c";
    let found: Matches<'_, '_> = re.find_iter(hay);
    assert_eq!(
        found.map(|m| m.as_str()).collect::<Vec<_>>(),
        ["1a", "2", "3c"]
    );
    let caps: CaptureMatches<'_, '_> = re.captures_iter(hay);
    assert_eq!(caps.count(), 3);
    let split: Split<'_, '_> = re.split(hay);
    assert_eq!(split.collect::<Vec<_>>(), ["", " ", " ", ""]);
    let splitn: SplitN<'_, '_> = re.splitn(hay, 2);
    assert_eq!(splitn.collect::<Vec<_>>(), ["", " 2 3c"]);
    let found_again: Matches<'_, '_> = re.find_iter(hay);
    let captures_again: CaptureMatches<'_, '_> = re.captures_iter(hay);
    let split_again: Split<'_, '_> = re.split(hay);
    let limited: SplitN<'_, '_> = re.splitn(hay, 2);
    let _ = format!("{found_again:?}");
    let _ = format!("{captures_again:?}");
    let _ = format!("{split_again:?}");
    let _ = format!("{limited:?}");
    assert_fused(&found_again);
    assert_fused(&captures_again);
    assert_fused(&split_again);
    assert_fused(&limited);
    let mut found: Matches<'_, '_> = re.find_iter(hay);
    assert!(found.size_hint().0 <= 3);
    assert!(found.next().is_some());
    assert_eq!(found.by_ref().count(), 2);
    assert!(found.next().is_none());
}

#[test]
fn replacing() {
    let re = Regex::new(r"(?P<first>\w+)\s(?P<second>\w+)").unwrap();
    let hay = "one two three four";
    let one: Cow<'_, str> = re.replace(hay, template::SWAP);
    assert_eq!(one, "two one three four");
    let all: Cow<'_, str> = re.replace_all(hay, template::JOIN);
    assert_eq!(all, "two_one four_three");
    let limited: Cow<'_, str> = re.replacen(hay, 1, "x");
    assert_eq!(limited, "x three four");
    let unlimited = re.replacen(hay, 0, "x");
    assert_eq!(unlimited, "x x");
    assert!(matches!(re.replace("none", "x"), Cow::Borrowed(_)));
}

#[test]
fn properties() {
    fn assert_traits<I: ExactSizeIterator + FusedIterator>(_: &I) {}
    let re = Regex::new(r"(?P<a>x)(y)(?P<c>z)?").unwrap();
    assert_eq!(re.as_str(), r"(?P<a>x)(y)(?P<c>z)?");
    let names: CaptureNames<'_> = re.capture_names();
    assert_eq!(
        names.collect::<Vec<_>>(),
        [None, Some("a"), None, Some("c")]
    );
    assert_eq!(re.captures_len(), 4);
    assert_eq!(re.static_captures_len(), None);
    let fixed = Regex::new(r"(a)(b)").unwrap();
    assert_eq!(fixed.static_captures_len(), Some(3));
    let locations: CaptureLocations = re.capture_locations();
    assert_eq!(locations.len(), 4);
    let _ = (locations.clone(), format!("{locations:?}"));
    let mut names: CaptureNames<'_> = re.capture_names();
    assert_eq!(names.len(), 4);
    assert_eq!(names.size_hint(), (4, Some(4)));
    assert!(names.next().is_some());
    let _ = names.clone();
    let _ = format!("{names:?}");
    assert_traits(&names);
}

#[test]
fn captures() {
    fn assert_fused<I: FusedIterator>(_: &I) {}
    let re = Regex::new(r"(?P<year>\d{4})-(?P<month>\d{2})(-(?P<day>\d{2}))?").unwrap();
    let hay = "on 2024-05";
    let caps: Captures<'_> = re.captures(hay).unwrap();
    assert_eq!(caps.get(1).unwrap().as_str(), "2024");
    assert!(caps.get(3).is_none());
    assert_eq!(caps.get_match().range(), 3..10);
    assert_eq!(caps.name("month").unwrap().as_str(), "05");
    assert!(caps.name("day").is_none());
    assert_eq!(&caps["year"], "2024");
    assert_eq!(&caps[2], "05");
    assert_eq!(caps.len(), 5);
    let mut expanded = String::from(">");
    caps.expand(template::DATE, &mut expanded);
    assert_eq!(expanded, ">05/2024");
    let sub: SubCaptureMatches<'_, '_> = caps.iter();
    assert_eq!(sub.flatten().count(), 3);
    let sub: SubCaptureMatches<'_, '_> = caps.iter();
    assert_eq!(sub.len(), 5);
    assert_eq!(sub.size_hint(), (5, Some(5)));
    let _ = (sub.clone(), format!("{sub:?}"));
    assert_fused(&sub);
    let _ = format!("{caps:?}");
    let simple: Captures<'_> = Regex::new(r"(\w)(\d)").unwrap().captures("a1").unwrap();
    let (whole, [letter, digit]) = simple.extract();
    assert_eq!((whole, letter, digit), ("a1", "a", "1"));
}

#[test]
fn matches() {
    fn assert_copy_eq<T: Copy + Eq>(_: &T) {}
    let hay = "xx abc";
    let found: Match<'_> = Regex::new("abc").unwrap().find(hay).unwrap();
    assert_eq!((found.start(), found.end(), found.len()), (3, 6, 3));
    assert!(!found.is_empty());
    assert_eq!(found.range(), 3..6);
    assert_eq!(found.as_str(), "abc");
    let copied = found;
    assert_copy_eq(&found);
    assert_eq!(copied, found);
    let _ = format!("{found:?}");
    let as_str: &str = found.into();
    let as_range: std::ops::Range<usize> = found.into();
    assert_eq!((as_str, as_range), ("abc", 3..6));
    let empty = Regex::new("").unwrap().find(hay).unwrap();
    assert!(empty.is_empty());
}

/// A replacer that implements all of the trait's methods.
#[derive(Debug)]
struct Custom(&'static str);

impl Replacer for Custom {
    fn replace_append(&mut self, _caps: &Captures<'_>, dst: &mut String) {
        dst.push_str(self.0);
    }

    fn no_expansion(&mut self) -> Option<Cow<'_, str>> {
        Some(Cow::Borrowed(self.0))
    }
}

#[test]
fn replacers() {
    let wrap = template::WRAP;
    let re = Regex::new(r"(\d)").unwrap();
    let hay = "a1b2";
    let owned = String::from(wrap);
    let cow: Cow<'_, str> = Cow::Borrowed(wrap);
    assert_eq!(re.replace_all(hay, wrap), "a<1>b<2>");
    assert_eq!(re.replace_all(hay, &owned), "a<1>b<2>");
    assert_eq!(re.replace_all(hay, owned), "a<1>b<2>");
    assert_eq!(re.replace_all(hay, cow.clone()), "a<1>b<2>");
    assert_eq!(re.replace_all(hay, &cow), "a<1>b<2>");
    assert_eq!(
        re.replace_all(hay, |caps: &Captures<'_>| format!("<{}>", &caps[1])),
        "a<1>b<2>"
    );
    assert_eq!(re.replace_all(hay, |_: &Captures<'_>| "x"), "axbx");
    assert_eq!(re.replace_all(hay, NoExpand("$1")), "a$1b$1");
    let no_expand = NoExpand("$1");
    assert_eq!(no_expand.0, "$1");
    let _ = format!("{no_expand:?}");
    assert_eq!(re.replace_all(hay, Custom("c")), "acbc");
    let mut custom = Custom("c");
    assert!(custom.no_expansion().is_some());
    let mut plain = "x";
    assert!(plain.no_expansion().is_some());
    let mut group = template::GROUP;
    assert!(group.no_expansion().is_none());
    let mut dst = String::new();
    let caps = re.captures(hay).unwrap();
    plain.replace_append(&caps, &mut dst);
    assert_eq!(dst, "x");
    let by_ref: ReplacerRef<'_, Custom> = custom.by_ref();
    let _ = format!("{by_ref:?}");
    assert_eq!(re.replace_all(hay, custom.by_ref()), "acbc");
    let mut by_ref_again = custom.by_ref();
    assert!(by_ref_again.no_expansion().is_some());
    by_ref_again.replace_append(&caps, &mut dst);
    assert_eq!(dst, "xc");
}

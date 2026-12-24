// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Check whether a difference in capture spans is expected.
//!
//! First compare with Go, supplementing byte searches with empty matches
//! that RE2 finds inside UTF-8 characters. Then check the documented
//! differences against the selected RE2 pattern. The rule for repetitions
//! that can match the empty string applies only when Go cannot run the search.

use std::ops::Range;

use super::{cut, iterate, matches_on_boundaries, on_boundaries, re2_matches, step, truncate};
use crate::api::Spans;
use crate::differences;
use crate::go::Go;
use crate::input::{self, Options};
use crate::oracle::re2_anchor;
use crate::unicode::Unicode16;
use re2_oracle::{Anchor as Re2Anchor, Regex};

/// Inputs and reference matchers for a single comparison.
#[derive(Clone, Copy)]
pub struct Subject<'a> {
    pub pattern: &'a str,
    pub text: &'a [u8],
    pub options: &'a Options,
    /// Whether the spans came from the `&str` type.
    pub string: bool,
    /// The Unicode 16 oracle, for `pattern` with `options`.
    pub unicode: &'a Unicode16<'a>,
    /// Go's `regexp` for the same pattern and options. Its answers are also
    /// accepted.
    pub go: &'a Go<'a>,
}

/// The RE2 matcher selected after any Unicode substitutions.
#[derive(Clone, Copy)]
pub struct Reference<'r> {
    pub regex: &'r Regex,
    /// Whether `regex` is a rewrite and not RE2's regex for the original
    /// pattern. If so, ru-re2 must give its answers for every operation that
    /// is compared.
    pub rewritten: bool,
}

impl Subject<'_> {
    /// Returns the regex that ru-re2 must answer as, nullable loops aside.
    /// `re2` is RE2's regex for the pattern, possibly already rewritten.
    ///
    /// # Panics
    ///
    /// Panics if the rewriter reports a rule but its rewrite is the original
    /// pattern. Only a capture name that RE2 rejects does that, and ru-re2
    /// compiled the pattern, so it accepts no name that RE2 rejects.
    #[must_use]
    pub fn reference<'r>(&'r self, re2: &'r Regex) -> Reference<'r> {
        let rules = self.unicode.rules();
        if !differences::unassigned_c(rules) && !differences::unicode_version(rules) {
            return Reference {
                regex: re2,
                rewritten: false,
            };
        }
        let regex = self.unicode.regex().unwrap_or_else(|| {
            panic!(
                "re2-unicode16 reports {rules:?} for a pattern it does not rewrite\tpattern={:?}",
                self.unicode.pattern(),
            )
        });
        Reference {
            regex,
            rewritten: true,
        }
    }

    /// Whether this subject's type may report `spans`, which are the
    /// reference's. The `&str` type never reports a position inside a
    /// character. Where the spans have one, only the `str_char_boundary`
    /// prediction can explain its answer.
    pub(crate) fn may_report<'s>(
        &self,
        spans: impl IntoIterator<Item = &'s Option<Range<usize>>>,
    ) -> bool {
        !self.string || !differences::inside_character(self.text, spans)
    }

    /// Checks a single search against Go and the selected RE2 matcher.
    /// Allow for UTF-8 boundaries and, when Go abstains, the priority of
    /// repetitions that can match the empty string.
    #[must_use]
    pub fn explains(
        &self,
        re2: &Regex,
        (range, anchor): (Range<usize>, input::Anchor),
        width: usize,
        found: Option<&Spans>,
    ) -> bool {
        let go = self.go_search(re2, &range, anchor);
        if let Some(go) = &go {
            let same = match (go, found) {
                (Some(go), Some(found)) => self.same_match(go, found, width),
                (go, found) => go.is_none() && found.is_none(),
            };
            if same {
                return true;
            }
        }
        let reference = self.reference(re2);
        let regex = reference.regex;
        let expected = regex.match_spans(self.text, range.start, range.end, re2_anchor(anchor));
        let inside = !self.may_report(expected.iter().flatten());
        let predicted = if inside {
            on_boundaries(regex, self.text, range.clone())
        } else {
            expected
        };
        if (reference.rewritten || inside)
            && truncate(predicted.as_deref(), width) == found.map(Vec::as_slice)
        {
            return true;
        }
        let Some(found) = found else { return false };
        let end = at(found).end;
        if go.is_some() || end > range.end || (anchor == input::Anchor::Both && end != range.end) {
            return false;
        }
        predicted
            .is_some_and(|m| m.len().min(width) == found.len() && at(&m).start == at(found).start)
            && self.valid_span(regex, self.text, found)
            && self.loop_matches(range, anchor, found)
    }

    /// Returns `Some(None)` for no match, `Some(Some(spans))` for a match,
    /// or `None` if Go cannot serve as a reference.
    ///
    /// A truncated search is valid only when the pattern cannot inspect
    /// the omitted suffix. Go starts searches on character boundaries.
    /// For the byte API, check whether RE2 finds an earlier empty match
    /// inside a character. With `never_capture`, compare only group 0.
    #[must_use]
    pub fn go_search(
        &self,
        re2: &Regex,
        range: &Range<usize>,
        anchor: input::Anchor,
    ) -> Option<Option<Spans>> {
        // Go's full match always truncates at endpos. It cannot judge
        // assertions that may need the next byte of the original input.
        let text = if range.end < self.text.len() {
            if !self.options.literal && differences::looks_ahead(self.pattern) {
                return None;
            }
            &self.text[..range.end]
        } else {
            self.text
        };
        let found = self.go.search(text, range.clone(), anchor)?;
        if self.string || anchor != input::Anchor::Unanchored {
            return Some(found);
        }
        let before = found.as_ref().map_or(range.end, |spans| at(spans).start);
        let inside = self.inside(re2, range.start..before).next();
        Some(inside.or(found))
    }

    /// Returns the Go match sequence, or `None` if Go abstains. For byte
    /// searches, add any empty matches RE2 finds inside UTF-8 characters
    /// between consecutive Go matches.
    pub(crate) fn go_matches(&self, re2: &Regex) -> Option<Vec<Spans>> {
        let matches = self.go.matches(self.text)?;
        if self.string {
            return Some(matches);
        }
        let (mut all, mut from) = (Vec::new(), 0);
        for spans in matches {
            all.extend(self.inside(re2, from..at(&spans).start));
            // If the pattern matches at the end of this match too, the search
            // finds that empty match and steps over the next character.
            let end = at(&spans).end;
            let anchor = Re2Anchor::Start;
            let again = re2.match_submatches(self.text, end, self.text.len(), anchor, 0);
            from = match again {
                Some(_) => end + differences::rune_len(&self.text[end..]),
                None => end,
            };
            all.push(spans);
        }
        all.extend(self.inside(re2, from..self.text.len()));
        Some(all)
    }

    /// Finds empty matches between the bytes of a UTF-8 character. A match
    /// starting there cannot consume a character, so only assertions matter.
    fn inside(&self, re2: &Regex, range: Range<usize>) -> impl Iterator<Item = Spans> {
        let text = self.text;
        range
            .filter(|&at| differences::inside_character(text, &[Some(at..at)]))
            .filter_map(|at| re2.match_spans(text, at, text.len(), Re2Anchor::Start))
    }

    /// Compares the first `width` spans. For empty matches inside a
    /// character, Go provides no captures. Check any differing group
    /// assignments against the nullable loop rule.
    fn same_match(&self, go: &Spans, found: &Spans, width: usize) -> bool {
        go[..width.min(go.len())] == found[..]
            || (differences::inside_character(self.text, &go[..1])
                && found.first() == go.first()
                && found.iter().flatten().all(|span| span == at(go))
                && self.loop_matches(at(go).start..self.text.len(), input::Anchor::Start, found))
    }

    fn loop_matches(&self, range: Range<usize>, anchor: input::Anchor, found: &Spans) -> bool {
        differences::nullable_loop_priority(self.pattern, self.options, anchor)
            .and_then(|mut witness| witness.search(self.text, range, self.string))
            .is_some_and(|(spans, looped)| looped && spans == *found)
    }

    /// Priority can change which match wins. RE2 must still accept the
    /// whole span with the same surrounding context, and every capture
    /// must lie inside it.
    fn valid_span(&self, re2: &Regex, text: &[u8], spans: &Spans) -> bool {
        let whole = at(spans);
        whole.end <= text.len()
            && self.may_report(spans)
            && spans
                .iter()
                .flatten()
                .all(|s| whole.start <= s.start && s.start <= s.end && s.end <= whole.end)
            && re2
                .match_submatches(text, whole.start, whole.end, Re2Anchor::Both, 0)
                .is_some()
    }

    /// Checks the entire match sequence, comparing up to `width` spans
    /// per match. If Go abstains, check each disputed span against RE2.
    #[must_use]
    pub fn explains_iter(&self, re2: &Regex, width: usize, found: &[Spans]) -> bool {
        let go = self.go_matches(re2);
        if let Some(go) = &go
            && go.len() == found.len()
            && (go.iter().zip(found)).all(|(go, found)| self.same_match(go, found, width))
        {
            return true;
        }
        let reference = self.reference(re2);
        let predicted = if self.string {
            matches_on_boundaries(reference.regex, self.text)
        } else {
            re2_matches(reference.regex, self.text, self.options.latin1)
        };
        if cut(predicted, width) == found {
            if reference.rewritten {
                return true;
            }
            let expected = re2_matches(reference.regex, self.text, self.options.latin1);
            return !self.may_report(expected.iter().flatten());
        }
        go.is_none() && self.nullable_loop_iter(reference.regex, width, found)
    }

    /// Replay every search, including empty matches the iterator discards.
    /// Only a search that actually ran a nullable loop can differ from RE2.
    fn nullable_loop_iter(&self, re2: &Regex, width: usize, found: &[Spans]) -> bool {
        let text = self.text;
        let anchor = input::Anchor::Unanchored;
        let Some(mut witness) =
            differences::nullable_loop_priority(self.pattern, self.options, anchor)
        else {
            return false;
        };
        let mut valid = true;
        let search = |pos| {
            let expected = if self.string {
                on_boundaries(re2, text, pos..text.len())
            } else {
                re2.match_spans(text, pos, text.len(), Re2Anchor::Unanchored)
            };
            let Some((spans, looped)) = witness.search(text, pos..text.len(), self.string) else {
                valid = expected.is_none();
                return None;
            };
            if truncate(expected.as_deref(), width) != Some(&spans)
                && !(looped
                    && expected.is_some_and(|m| at(&m).start == at(&spans).start)
                    && self.valid_span(re2, text, &spans))
            {
                valid = false;
                return None;
            }
            Some(spans)
        };
        iterate(text, search, step(self.options.latin1)) == found && valid
    }

    /// Checks one disputed pattern in a set against Go, the Unicode
    /// rewrite and the string boundary rule. The nullable loop rule
    /// can change capture spans but cannot change set membership.
    #[must_use]
    pub fn explains_match(&self, re2: &Regex, anchor: input::Anchor, matched: bool) -> bool {
        let text = self.text;
        let go = self.go_search(re2, &(0..text.len()), anchor);
        if go.is_some_and(|spans| spans.is_some() == matched) {
            return true;
        }
        let reference = self.reference(re2);
        let regex = reference.regex;
        let expected = regex.match_submatches(text, 0, text.len(), re2_anchor(anchor), 1);
        let predicted = || on_boundaries(regex, text, 0..text.len()).is_some();
        (reference.rewritten
            && self.may_report(expected.iter().flatten())
            && expected.is_some() == matched)
            || differences::str_char_boundary(
                self.string,
                text,
                expected.iter().flatten(),
                &matched,
                predicted,
            )
    }
}

/// Returns the whole-match span of a match. It is always set.
fn at(spans: &Spans) -> &Range<usize> {
    spans[0].as_ref().expect("group 0 is set on a match")
}

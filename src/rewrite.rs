// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Translate RE2 replacement templates for the Rust regex engine.

use alloc::borrow::Cow;
use alloc::vec::Vec;

/// A literal can go straight to `NoExpand`, even if it contains dollars.
pub(crate) enum Replacement<'a> {
    Literal(Cow<'a, [u8]>),
    Expand(Vec<u8>),
}

/// Returns whether `template` refers to a group, or `None` if it has an
/// invalid escape or a group above `groups`.
fn has_references(template: &[u8], groups: usize) -> Option<bool> {
    let mut found = false;
    let mut bytes = template.iter();
    while let Some(&byte) = bytes.next() {
        if byte != b'\\' {
            continue;
        }
        match bytes.next()? {
            b'\\' => {}
            digit @ b'0'..=b'9' if usize::from(digit - b'0') <= groups => found = true,
            _ => return None,
        }
    }
    Some(found)
}

/// Returns `None` where RE2's `CheckRewriteString` rejects `template`.
pub(crate) fn translate(
    template: &(impl AsRef<[u8]> + ?Sized),
    groups: usize,
) -> Option<Replacement<'_>> {
    let template = template.as_ref();
    if !template.contains(&b'\\') {
        return Some(Replacement::Literal(Cow::Borrowed(template)));
    }
    let expand = has_references(template, groups)?;
    let mut out = Vec::with_capacity(template.len());
    let mut bytes = template.iter().copied();
    while let Some(byte) = bytes.next() {
        match byte {
            b'\\' => match bytes.next().expect("validated escape") {
                b'\\' => out.push(b'\\'),
                // Braces keep a following digit or letter out of the reference.
                digit => out.extend_from_slice(&[b'$', b'{', digit, b'}']),
            },
            b'$' if expand => out.extend_from_slice(b"$$"),
            _ => out.push(byte),
        }
    }
    Some(if expand {
        Replacement::Expand(out)
    } else {
        Replacement::Literal(Cow::Owned(out))
    })
}

macro_rules! template_methods {
    () => {
        fn template(&self) -> Option<&Text> {
            Some(self.as_ref())
        }

        fn replace_append(&mut self, caps: &Captures<'_>, dst: &mut Buffer) {
            caps.expand(self.as_ref(), dst);
        }

        fn no_expansion(&mut self) -> Option<Cow<'_, Text>> {
            let template = self.template()?;
            match $crate::rewrite::translate(template, usize::MAX)? {
                $crate::rewrite::Replacement::Literal(text) => Some(literal(text)),
                $crate::rewrite::Replacement::Expand(_) => None,
            }
        }
    };
}

pub(crate) use template_methods;

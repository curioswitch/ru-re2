// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Parse Python replacement templates and expand capture references.
//!
//! `\1` through `\99`, `\g<1>` and `\g<name>` refer to groups. Three octal
//! digits form an octal escape. Python decodes the remaining escapes.

use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyInt, PyList, PyString};
use ru_re2::__re2::SlotBuf;
use ru_re2::bytes::regex;

use crate::regexp::Regexp;
use crate::text::{as_bytes, slice};

pub enum Piece {
    Literal(Py<PyAny>),
    Group(usize),
}

/// Split the template into literals and capture references. Keep a final
/// literal, even if empty, so joining incompatible types still fails.
pub fn parse(template: &Bound<'_, PyAny>, regexp: &Regexp) -> PyResult<Vec<Piece>> {
    let py = template.py();
    let bytes = as_bytes(template)?;
    if !bytes.contains(&b'\\') {
        return Ok(vec![Piece::Literal(template.clone().unbind())]);
    }
    let is_str = template.is_instance_of::<PyString>();
    let part = |bytes: &[u8]| {
        Ok::<_, PyErr>(if is_str {
            PyString::from_bytes(py, bytes)?.into_any()
        } else {
            PyBytes::new(py, bytes).into_any()
        })
    };
    let decode = py.import("codecs")?.getattr(if is_str {
        "unicode_escape_decode"
    } else {
        "escape_decode"
    })?;
    let token_regex = regex!(
        r"(?s)\\(?:[0-7]{3}|([1-9][0-9]?)|g<(\w+)>|[0-7]{1,2}|x[[:xdigit:]]{2}|u[[:xdigit:]]{4}|U[[:xdigit:]]{8}|N\{[\w -]*\}|.|)"
    );
    let mut pieces = Vec::new();
    let mut end = 0;
    for captures in token_regex.captures_iter(bytes) {
        let mut token = captures.get_match().range();
        // A lone `\` is followed by the end of the template or, in bytes, by
        // a byte that `.` does not match because it is not valid UTF-8.
        if token.len() == 1 && token.end < bytes.len() {
            token.end += 1;
        }
        if end < token.start {
            pieces.push(Piece::Literal(part(&bytes[end..token.start])?.unbind()));
        }
        end = token.end;
        pieces.push(if let Some(key) = captures.get(1).or(captures.get(2)) {
            let key = part(&bytes[key.range()])?;
            let number = py.get_type::<PyInt>().call1((&key,));
            Piece::Group(regexp.index(&number.unwrap_or(key))?)
        } else {
            let escape = part(&bytes[token.clone()])?;
            let decoded = decode.call1((&escape,))?;
            // The decoders read a non-ASCII character as the Latin-1 text of
            // its UTF-8 bytes. ru-re2 keeps the original text
            // instead, but the decoder still ran, so it warns as it does in
            // google-re2.
            let ascii = bytes[token].is_ascii();
            Piece::Literal(if ascii { decoded.get_item(0)? } else { escape }.unbind())
        });
    }
    pieces.push(Piece::Literal(part(&bytes[end..])?.unbind()));
    Ok(pieces)
}

/// Appends the expansion of `template` to `output`, for a match of `text`
/// whose group offsets are `slots`.
pub fn expand(
    template: &[Piece],
    text: &Bound<'_, PyAny>,
    slots: &SlotBuf,
    output: &Bound<'_, PyList>,
) -> PyResult<()> {
    for piece in template {
        match piece {
            Piece::Literal(literal) => output.append(literal)?,
            Piece::Group(index) => {
                // Skip empty groups. The text may not be the same type as the
                // template, and slicing it would then fail.
                if let Some((start, end)) = slots.group(*index)
                    && start != end
                {
                    output.append(slice(text, start..end)?)?;
                }
            }
        }
    }
    Ok(())
}

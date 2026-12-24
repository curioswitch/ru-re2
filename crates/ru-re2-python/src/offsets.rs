// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Convert between UTF-8 byte offsets, which the matcher uses, and character
//! offsets, which Python uses for a `str`.

/// A character boundary in a `str`, as a byte offset and a character offset.
pub struct Position {
    pub byte: usize,
    pub index: usize,
}

impl Position {
    /// Moves to the byte offset `byte` and returns its character offset,
    /// counting only the characters in between.
    ///
    /// In Latin-1 a match end or a group offset can be inside a character.
    /// Such an offset moves to the character's end.
    pub fn seek(&mut self, utf8: &str, byte: usize) -> usize {
        let byte = utf8.ceil_char_boundary(byte);
        if byte >= self.byte {
            self.index += utf8[self.byte..byte].chars().count();
        } else {
            self.index -= utf8[byte..self.byte].chars().count();
        }
        self.byte = byte;
        self.index
    }
}

/// Returns the byte offset of character `index`.
pub fn byte_offset(utf8: &str, index: usize) -> usize {
    let mut chars = utf8.chars();
    if let Some(last) = index.checked_sub(1) {
        chars.nth(last);
    }
    utf8.len() - chars.as_str().len()
}

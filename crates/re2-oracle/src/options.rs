// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

use std::ffi::c_int;

use crate::ffi::RawOptions;

/// Compilation options with RE2 defaults. The wrapper always disables error logging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "mirrors RE2::Options")]
pub struct Options {
    pub case_sensitive: bool,
    pub dot_nl: bool,
    pub never_nl: bool,
    pub never_capture: bool,
    pub literal: bool,
    /// `encoding = EncodingLatin1`: the pattern and text are Latin-1 bytes.
    pub latin1: bool,
    pub posix_syntax: bool,
    pub longest_match: bool,
    /// This and the next two have an effect only with `posix_syntax`.
    pub perl_classes: bool,
    pub word_boundary: bool,
    pub one_line: bool,
    /// `None` for RE2's default budget.
    pub max_mem: Option<i64>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            case_sensitive: true,
            dot_nl: false,
            never_nl: false,
            never_capture: false,
            literal: false,
            latin1: false,
            posix_syntax: false,
            longest_match: false,
            perl_classes: false,
            word_boundary: false,
            one_line: false,
            max_mem: None,
        }
    }
}

impl Options {
    pub(crate) fn to_raw(self) -> RawOptions {
        let flag = c_int::from;
        RawOptions {
            case_sensitive: flag(self.case_sensitive),
            dot_nl: flag(self.dot_nl),
            never_nl: flag(self.never_nl),
            never_capture: flag(self.never_capture),
            literal: flag(self.literal),
            latin1: flag(self.latin1),
            posix_syntax: flag(self.posix_syntax),
            longest_match: flag(self.longest_match),
            perl_classes: flag(self.perl_classes),
            word_boundary: flag(self.word_boundary),
            one_line: flag(self.one_line),
            has_max_mem: flag(self.max_mem.is_some()),
            max_mem: self.max_mem.unwrap_or(0),
        }
    }
}

/// `RE2::Anchor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Unanchored,
    Start,
    Both,
}

impl Anchor {
    pub(crate) fn to_raw(self) -> c_int {
        match self {
            Self::Unanchored => 0,
            Self::Start => 1,
            Self::Both => 2,
        }
    }
}

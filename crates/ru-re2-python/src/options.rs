// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Python options and the subset of re flags accepted by `ru_re2`.

use pyo3::prelude::*;
use pyo3::types::{IntoPyDict, PyDict, PyInt, PyTuple, PyType};
use ru_re2::__re2;

use crate::PatternError;
use crate::hints::{OptionNames, REOptions};

const IGNORECASE: u32 = 2;
const MULTILINE: u32 = 8;
const DOTALL: u32 = 16;
pub const UNICODE: u32 = 32;

/// Configure a pattern or set using the same defaults as google-re2.
///
/// `max_mem` defaults to 8 MiB and `encoding` to `UTF8`. `log_errors` and
/// `case_sensitive` default to `True` and all other options to `False`.
///
/// Args:
///     max_mem: The approximate memory limit in bytes for each compiled program
///         and its search caches.
///     encoding: The encoding of patterns and text. `str` patterns passed to
///         `compile` require `UTF8`.
///     posix_syntax: Accept only POSIX egrep syntax. `^` and `$` then match at
///         line boundaries unless `one_line` is set.
///     longest_match: Find the leftmost-longest match instead of the
///         leftmost-first one.
///     log_errors: Accepted for compatibility with google-re2. It has no effect.
///     literal: Treat the entire pattern as literal text.
///     never_nl: Prevent matches from including a newline, even when the pattern
///         contains one.
///     dot_nl: Allow `.` to match a newline. `never_nl` takes precedence.
///     never_capture: Make all groups non-capturing, including named groups.
///     case_sensitive: Match case-sensitively.
///     perl_classes: Allow Perl character classes, such as digits and word
///         characters, with `posix_syntax`. The default syntax always allows them.
///     word_boundary: Allow word boundary assertions with `posix_syntax`. The
///         default syntax always allows them.
///     one_line: Make `^` and `$` match only at the start and end of the text with
///         `posix_syntax`. It has no effect in the default syntax.
#[pyclass(module = "ru_re2._ru_re2", get_all, set_all, from_py_object)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
#[expect(clippy::struct_excessive_bools, reason = "RE2's options")]
pub struct Options {
    max_mem: i64,
    encoding: Encoding,
    posix_syntax: bool,
    longest_match: bool,
    log_errors: bool,
    literal: bool,
    never_nl: bool,
    dot_nl: bool,
    never_capture: bool,
    case_sensitive: bool,
    perl_classes: bool,
    word_boundary: bool,
    one_line: bool,
}

const NAMES: [&str; 13] = [
    "max_mem",
    "encoding",
    "posix_syntax",
    "longest_match",
    "log_errors",
    "literal",
    "never_nl",
    "dot_nl",
    "never_capture",
    "case_sensitive",
    "perl_classes",
    "word_boundary",
    "one_line",
];

#[pymethods]
impl Options {
    #[classattr]
    #[pyo3(name = "Encoding")]
    fn encoding_type(py: Python<'_>) -> Bound<'_, PyType> {
        py.get_type::<Encoding>()
    }

    #[classattr]
    #[pyo3(name = "NAMES")]
    fn names(py: Python<'_>) -> PyResult<OptionNames<'_>> {
        PyTuple::new(py, NAMES).map(OptionNames)
    }

    #[new]
    #[pyo3(signature = (
        *,
        max_mem=Self::DEFAULT.max_mem,
        encoding=Self::DEFAULT.encoding,
        posix_syntax=Self::DEFAULT.posix_syntax,
        longest_match=Self::DEFAULT.longest_match,
        log_errors=Self::DEFAULT.log_errors,
        literal=Self::DEFAULT.literal,
        never_nl=Self::DEFAULT.never_nl,
        dot_nl=Self::DEFAULT.dot_nl,
        never_capture=Self::DEFAULT.never_capture,
        case_sensitive=Self::DEFAULT.case_sensitive,
        perl_classes=Self::DEFAULT.perl_classes,
        word_boundary=Self::DEFAULT.word_boundary,
        one_line=Self::DEFAULT.one_line,
    ))]
    #[expect(
        clippy::too_many_arguments,
        clippy::fn_params_excessive_bools,
        reason = "RE2's keyword-only options"
    )]
    fn new(
        max_mem: i64,
        encoding: Encoding,
        posix_syntax: bool,
        longest_match: bool,
        log_errors: bool,
        literal: bool,
        never_nl: bool,
        dot_nl: bool,
        never_capture: bool,
        case_sensitive: bool,
        perl_classes: bool,
        word_boundary: bool,
        one_line: bool,
    ) -> Self {
        Self {
            max_mem,
            encoding,
            posix_syntax,
            longest_match,
            log_errors,
            literal,
            never_nl,
            dot_nl,
            never_capture,
            case_sensitive,
            perl_classes,
            word_boundary,
            one_line,
        }
    }

    fn __getnewargs_ex__<'py>(
        slf: &Bound<'py, Self>,
    ) -> PyResult<(Bound<'py, PyTuple>, Bound<'py, PyDict>)> {
        let kwargs = PyDict::new(slf.py());
        for name in NAMES {
            kwargs.set_item(name, slf.getattr(name)?)?;
        }
        Ok((PyTuple::empty(slf.py()), kwargs))
    }
}

impl Options {
    const DEFAULT: Self = Self {
        max_mem: 8 << 20,
        encoding: Encoding::Utf8,
        posix_syntax: false,
        longest_match: false,
        log_errors: true,
        literal: false,
        never_nl: false,
        dot_nl: false,
        never_capture: false,
        case_sensitive: true,
        perl_classes: false,
        word_boundary: false,
        one_line: false,
    };

    pub fn re2(self, flags: u32) -> __re2::Options {
        __re2::Options {
            max_mem: self.max_mem,
            encoding: match self.encoding {
                Encoding::Utf8 => __re2::Encoding::Utf8,
                Encoding::Latin1 => __re2::Encoding::Latin1,
            },
            posix_syntax: self.posix_syntax,
            longest_match: self.longest_match,
            literal: self.literal,
            never_nl: self.never_nl,
            dot_nl: self.dot_nl,
            never_capture: self.never_capture,
            case_sensitive: self.case_sensitive,
            perl_classes: self.perl_classes,
            word_boundary: self.word_boundary,
            one_line: self.one_line,
            multi_line: flags & MULTILINE != 0,
        }
    }
}

/// Character encoding for patterns and sets.
#[pyclass(
    module = "ru_re2._ru_re2",
    name = "_Encoding",
    rename_all = "UPPERCASE",
    frozen,
    eq,
    hash,
    from_py_object
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Encoding {
    Utf8 = 1,
    Latin1 = 2,
}

#[pymethods]
impl Encoding {
    // RE2's OptionsTest enumerates the available encodings.
    #[classattr]
    fn __members__(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
        [("UTF8", Self::Utf8), ("LATIN1", Self::Latin1)].into_py_dict(py)
    }

    // PyO3 returns the class constants, so pickle can refer to them by name.
    fn __reduce__(slf: &Bound<'_, Self>) -> &'static str {
        match slf.get() {
            Self::Utf8 => "Options.Encoding.UTF8",
            Self::Latin1 => "Options.Encoding.LATIN1",
        }
    }
}

/// Resolve the effective options and retain the flags for `regexp.flags` and multiline matching.
pub fn merge(
    py: Python<'_>,
    options: Option<REOptions<'_, '_>>,
    flags: i64,
    unicode: bool,
) -> PyResult<(Options, u32)> {
    let (options, positional) = match options {
        Some(REOptions(value)) if value.is_instance_of::<PyInt>() => {
            (None, value.extract::<i64>()?)
        }
        Some(REOptions(value)) => (Some(value.extract::<Options>()?), 0),
        None => (None, 0),
    };
    if flags != 0 && (options.is_some() || positional != 0) {
        return Err(PatternError::new_err(
            "options and flags may not both be specified",
        ));
    }
    let flags = flags | positional;
    let accepted = IGNORECASE | MULTILINE | DOTALL | if unicode { UNICODE } else { 0 };
    let rejected = flags & !i64::from(accepted);
    if rejected != 0 {
        let repr = py
            .import("re")?
            .call_method1("RegexFlag", (rejected,))?
            .repr()?;
        return Err(PatternError::new_err(format!("unsupported flags: {repr}")));
    }
    let flags = u32::try_from(flags)?;
    let options = options.unwrap_or(Options {
        case_sensitive: flags & IGNORECASE == 0,
        dot_nl: flags & DOTALL != 0,
        ..Options::DEFAULT
    });
    Ok((options, flags))
}

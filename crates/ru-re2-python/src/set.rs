// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Python pattern sets and their shared compiled matcher.

use std::sync::{Mutex, OnceLock};

use pyo3::prelude::*;
use ru_re2::__re2::{self, RegexSet};
use ru_re2::bytes::{RegexSetBuilder, SetMatches};

use crate::PatternError;
use crate::hints::REOptions;
use crate::options;
use crate::text::{SearchText, as_bytes, pattern_snapshot};

/// Matches several patterns in a single search.
///
/// Call `add` for each pattern, then `compile` once before calling `match`.
#[pyclass(frozen, module = "ru_re2._ru_re2")]
pub struct Set {
    builder: Mutex<Option<RegexSetBuilder>>,
    compiled: OnceLock<RegexSet>,
}

impl Set {
    // Not a Python constructor: google-re2's takes a private enum, so only
    // the factories below are shared.
    fn new(
        py: Python<'_>,
        anchor: __re2::Anchor,
        options: Option<REOptions<'_, '_>>,
        flags: i64,
    ) -> PyResult<Self> {
        let (options, flags) = options::merge(py, options, flags, true)?;
        let settings = options.re2(flags);
        let builder = __re2::set_builder(&settings, anchor);
        Ok(Self {
            builder: Mutex::new(Some(builder)),
            compiled: OnceLock::new(),
        })
    }
}

#[pymethods]
impl Set {
    /// Create a set whose patterns match anywhere in the input.
    ///
    /// Args:
    ///     options: An `Options` object or `re` flags.
    ///     flags: The `re` flags. Cannot be combined with `options`.
    ///
    /// Returns:
    ///     An empty set.
    ///
    /// Raises:
    ///     ru_re2.PatternError: If the options are invalid.
    #[staticmethod]
    #[pyo3(name = "searchset", signature = (options=None, flags=0))]
    fn search_set(
        py: Python<'_>,
        options: Option<REOptions<'_, '_>>,
        flags: i64,
    ) -> PyResult<Self> {
        Self::new(py, __re2::Anchor::Unanchored, options, flags)
    }

    /// Create a set whose patterns match at the start of the input.
    ///
    /// Args:
    ///     options: An `Options` object or `re` flags.
    ///     flags: The `re` flags. Cannot be combined with `options`.
    ///
    /// Returns:
    ///     An empty set.
    ///
    /// Raises:
    ///     ru_re2.PatternError: If the options are invalid.
    #[staticmethod]
    #[pyo3(name = "matchset", signature = (options=None, flags=0))]
    fn match_set(py: Python<'_>, options: Option<REOptions<'_, '_>>, flags: i64) -> PyResult<Self> {
        Self::new(py, __re2::Anchor::Start, options, flags)
    }

    /// Create a set whose patterns match the entire input.
    ///
    /// Args:
    ///     options: An `Options` object or `re` flags.
    ///     flags: The `re` flags. Cannot be combined with `options`.
    ///
    /// Returns:
    ///     An empty set.
    ///
    /// Raises:
    ///     ru_re2.PatternError: If the options are invalid.
    #[staticmethod]
    #[pyo3(name = "fullmatchset", signature = (options=None, flags=0))]
    fn full_match_set(
        py: Python<'_>,
        options: Option<REOptions<'_, '_>>,
        flags: i64,
    ) -> PyResult<Self> {
        Self::new(py, __re2::Anchor::Both, options, flags)
    }

    /// Adds a pattern and returns its index.
    ///
    /// Args:
    ///     pattern: The `str` or `bytes` pattern to add.
    ///
    /// Returns:
    ///     The index that `match` returns for the pattern.
    ///
    /// Raises:
    ///     ru_re2.PatternError: If the pattern is invalid or `compile` was already called.
    #[pyo3(name = "add", signature = (pattern: "str | bytes"))]
    fn add(&self, pattern: &Bound<'_, PyAny>) -> PyResult<usize> {
        let source = pattern_snapshot(pattern)?;
        let bytes = as_bytes(&source)?;
        let added = (self.builder.lock().ok())
            .and_then(|mut builder| __re2::add(builder.as_mut()?, bytes).ok());
        added.map_or_else(
            || {
                let pattern = pattern.repr()?;
                Err(PatternError::new_err(format!(
                    "failed to add {pattern} to Set"
                )))
            },
            Ok,
        )
    }

    /// Compiles the set and consumes the builder, even on failure.
    ///
    /// Further calls to `add` or `compile` raise `ru_re2.PatternError`.
    ///
    /// Raises:
    ///     ru_re2.PatternError: If the set requires more than `max_mem` or `compile` was
    ///         already called.
    fn compile(&self) -> PyResult<()> {
        // Compiling consumes the builder even on failure, as in RE2.
        let builder = self.builder.lock().ok().and_then(|mut slot| slot.take());
        let compiled = builder
            .and_then(|builder| __re2::build(&builder).ok())
            .ok_or_else(|| PatternError::new_err("failed to compile Set"))?;
        self.compiled
            .set(compiled)
            .map_err(|_| PatternError::new_err("failed to compile Set"))
    }

    /// Returns matching indices in ascending order, or `None` for no match.
    ///
    /// Thread safety:
    ///     The text must not be concurrently mutated during this operation.
    ///
    /// Args:
    ///     text: The `str`, `bytes` or byte buffer to search.
    ///
    /// Returns:
    ///     The indices of the matching patterns, or `None` if no pattern matches or
    ///     `compile` has not succeeded.
    ///
    /// Raises:
    ///     BufferError: If `text` is a buffer but not a one-dimensional sequence of
    ///         bytes.
    #[pyo3(name = "match", signature = (text: "str | bytes"))]
    fn matches(&self, text: &Bound<'_, PyAny>) -> PyResult<Option<Vec<usize>>> {
        let source = SearchText::new(text)?;
        let matches = source.with_haystack(text.py(), true, |haystack| {
            let set = self.compiled.get()?;
            Some(set.matches(haystack.as_bytes()))
        })?;
        let Some(found) = matches.filter(SetMatches::matched_any) else {
            return Ok(None);
        };
        // The iterator's size hint counts the remaining patterns. Grow the
        // output only as matches arrive, even if the first pattern matches.
        let mut indexes = Vec::new();
        for index in &found {
            indexes.push(index);
        }
        Ok(Some(indexes))
    }

    // The names in google-re2. `examples/finish_stub.rs` marks them as
    // deprecated for type checkers. They do not warn when called.

    /// Deprecated: Use `searchset` instead.
    #[staticmethod]
    #[pyo3(name = "SearchSet", signature = (options=None, flags=0))]
    fn deprecated_search_set(
        py: Python<'_>,
        options: Option<REOptions<'_, '_>>,
        flags: i64,
    ) -> PyResult<Self> {
        Self::search_set(py, options, flags)
    }

    /// Deprecated: Use `matchset` instead.
    #[staticmethod]
    #[pyo3(name = "MatchSet", signature = (options=None, flags=0))]
    fn deprecated_match_set(
        py: Python<'_>,
        options: Option<REOptions<'_, '_>>,
        flags: i64,
    ) -> PyResult<Self> {
        Self::match_set(py, options, flags)
    }

    /// Deprecated: Use `fullmatchset` instead.
    #[staticmethod]
    #[pyo3(name = "FullMatchSet", signature = (options=None, flags=0))]
    fn deprecated_full_match_set(
        py: Python<'_>,
        options: Option<REOptions<'_, '_>>,
        flags: i64,
    ) -> PyResult<Self> {
        Self::full_match_set(py, options, flags)
    }

    /// Deprecated: Use `add` instead.
    #[pyo3(name = "Add", signature = (pattern: "str | bytes"))]
    fn deprecated_add(&self, pattern: &Bound<'_, PyAny>) -> PyResult<usize> {
        self.add(pattern)
    }

    /// Deprecated: Use `compile` instead.
    #[pyo3(name = "Compile")]
    fn deprecated_compile(&self) -> PyResult<()> {
        self.compile()
    }

    /// Deprecated: Use `match` instead.
    #[pyo3(name = "Match", signature = (text: "str | bytes"))]
    fn deprecated_match(&self, text: &Bound<'_, PyAny>) -> PyResult<Option<Vec<usize>>> {
        self.matches(text)
    }
}

// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Native implementation of the `ru_re2` Python package.

#[cfg(Py_GIL_DISABLED)]
mod alloc;
mod cache;
mod hints;
mod offsets;
mod options;
mod regexp;
mod scanner;
mod search;
mod set;
mod template;
mod text;

use pyo3::exceptions::PyNotImplementedError;
use pyo3::prelude::*;
use pyo3::types::PyBytes;

pyo3::import_exception!(ru_re2._error, error);
use error as Error;

/// Preserve the byte-valued exception argument expected by google-re2.
fn compile_error(py: Python<'_>, message: impl AsRef<[u8]>) -> PyErr {
    Error::new_err(PyBytes::new(py, message.as_ref()).unbind())
}

fn unsupported() -> PyErr {
    PyNotImplementedError::new_err(
        "Filter, possiblematchrange, programfanout and reverseprogramfanout are not supported: see DIFFERENCES.md",
    )
}

/// Search with RE2 patterns using the google-re2 API.
///
/// Pass re.I, re.S and re.M as flags or in place of options.
/// String patterns and sets also accept re.U.
///
/// Do not mutate search text while a search or finditer iterator is active.
/// This includes writes through other views or threads. Concurrent writes
/// can crash the interpreter.
#[pymodule]
pub mod _ru_re2 {
    use pyo3::IntoPyObjectExt;
    use pyo3::prelude::*;
    use pyo3::types::{PyList, PyString};

    use crate::hints::{
        AnyStr, AnyStrResult, FindIterResult, MatchResult, REOptions, REPattern, Replacement,
    };
    use crate::options::{self, UNICODE};

    #[pymodule_export]
    use crate::options::{Encoding, Options};
    #[pymodule_export]
    use crate::regexp::{Match, Regexp};
    #[pymodule_export]
    use crate::set::Set;

    /// Compile an RE2 pattern for repeated searches.
    ///
    /// Pass an Options object or re flags. Invalid patterns and unsupported
    /// options raise `ru_re2.error`.
    #[pyfunction]
    #[pyo3(signature = (pattern, options=None, flags=0))]
    fn compile<'py>(
        pattern: REPattern<'_, 'py>,
        options: Option<REOptions<'_, 'py>>,
        flags: i64,
    ) -> PyResult<Bound<'py, Regexp>> {
        let pattern = pattern.0;
        let py = pattern.py();
        let (merged, flags) = options::merge(
            py,
            options,
            flags,
            pattern.is_instance_of::<PyString>() || pattern.is_instance_of::<Regexp>(),
        )?;
        if let Ok(regexp) = pattern.cast::<Regexp>() {
            if flags != 0 || options.is_some_and(|o| o.0.is_instance_of::<Options>()) {
                return Err(crate::Error::new_err(
                    "pattern is already compiled, so options may not be specified",
                ));
            }
            return Ok(regexp.to_owned());
        }

        // String patterns always have re.UNICODE. Keep it out of the cache key.
        crate::cache::compile(pattern, merged, flags & !UNICODE)
    }

    /// Return the first match anywhere in text, or None.
    ///
    /// Do not mutate text during the search.
    #[pyfunction]
    #[pyo3(signature = (pattern, text, options=None, flags=0))]
    fn search<'py>(
        pattern: REPattern<'_, 'py>,
        text: AnyStr<'_, 'py>,
        options: Option<REOptions<'_, 'py>>,
        flags: i64,
    ) -> PyResult<Option<MatchResult<'py>>> {
        Regexp::search(&compile(pattern, options, flags)?, text, None, None)
    }

    /// Return a match at the start of text, or None.
    ///
    /// Do not mutate text during the search.
    #[pyfunction]
    #[pyo3(signature = (pattern, text, options=None, flags=0))]
    fn r#match<'py>(
        pattern: REPattern<'_, 'py>,
        text: AnyStr<'_, 'py>,
        options: Option<REOptions<'_, 'py>>,
        flags: i64,
    ) -> PyResult<Option<MatchResult<'py>>> {
        Regexp::r#match(&compile(pattern, options, flags)?, text, None, None)
    }

    /// Return a match covering all of text, or None.
    ///
    /// Do not mutate text during the search.
    #[pyfunction]
    #[pyo3(signature = (pattern, text, options=None, flags=0))]
    fn fullmatch<'py>(
        pattern: REPattern<'_, 'py>,
        text: AnyStr<'_, 'py>,
        options: Option<REOptions<'_, 'py>>,
        flags: i64,
    ) -> PyResult<Option<MatchResult<'py>>> {
        Regexp::fullmatch(&compile(pattern, options, flags)?, text, None, None)
    }

    /// Yield non-overlapping matches in order, including empty matches.
    ///
    /// Do not mutate text while the iterator is active.
    #[pyfunction]
    #[pyo3(signature = (pattern, text, options=None, flags=0))]
    fn finditer<'py>(
        pattern: REPattern<'_, 'py>,
        text: AnyStr<'_, 'py>,
        options: Option<REOptions<'_, 'py>>,
        flags: i64,
    ) -> PyResult<FindIterResult> {
        Regexp::finditer(&compile(pattern, options, flags)?, text, None, None)
    }

    /// Return the matched text or captures for each non-overlapping match.
    ///
    /// Do not mutate text during the search.
    #[pyfunction]
    #[pyo3(signature = (pattern, text, options=None, flags=0) -> "list[Any]")]
    fn findall<'py>(
        pattern: REPattern<'_, 'py>,
        text: AnyStr<'_, 'py>,
        options: Option<REOptions<'_, 'py>>,
        flags: i64,
    ) -> PyResult<Bound<'py, PyList>> {
        Regexp::findall(&compile(pattern, options, flags)?, text, None, None)
    }

    /// Split text at matches, including captured separators in the result.
    ///
    /// Do not mutate text during the search.
    #[pyfunction]
    #[pyo3(signature = (pattern, text, maxsplit=0, options=None, flags=0) -> "list[AnyStr | Any]")]
    fn split<'py>(
        pattern: REPattern<'_, 'py>,
        text: AnyStr<'_, 'py>,
        maxsplit: isize,
        options: Option<REOptions<'_, 'py>>,
        flags: i64,
    ) -> PyResult<Bound<'py, PyList>> {
        Regexp::split(&compile(pattern, options, flags)?, text, maxsplit)
    }

    /// Replace up to count matches using a template or callback. Zero means all matches.
    ///
    /// Do not mutate text during the search.
    #[pyfunction]
    #[pyo3(signature = (pattern, repl, text, count=0, options=None, flags=0))]
    fn sub<'py>(
        pattern: REPattern<'_, 'py>,
        repl: Replacement<'_, 'py>,
        text: AnyStr<'_, 'py>,
        count: isize,
        options: Option<REOptions<'_, 'py>>,
        flags: i64,
    ) -> PyResult<AnyStrResult<'py>> {
        Regexp::sub(&compile(pattern, options, flags)?, repl, text, count)
    }

    /// Return the result of `sub()` and the number of replacements as a pair.
    ///
    /// Do not mutate text during the search.
    #[pyfunction]
    #[pyo3(signature = (pattern, repl, text, count=0, options=None, flags=0))]
    fn subn<'py>(
        pattern: REPattern<'_, 'py>,
        repl: Replacement<'_, 'py>,
        text: AnyStr<'_, 'py>,
        count: isize,
        options: Option<REOptions<'_, 'py>>,
        flags: i64,
    ) -> PyResult<(AnyStrResult<'py>, usize)> {
        Regexp::subn(&compile(pattern, options, flags)?, repl, text, count)
    }

    /// Escape a string or byte sequence for use as literal text in an RE2 pattern.
    #[pyfunction]
    fn escape<'py>(pattern: AnyStr<'_, 'py>) -> PyResult<AnyStrResult<'py>> {
        let pattern = pattern.0;
        let py = pattern.py();
        if let Ok(text) = pattern.cast::<PyString>() {
            return ru_re2::escape(text.to_str()?)
                .into_bound_py_any(py)
                .map(AnyStrResult);
        }
        // Latin-1 maps each byte to a single character. QuoteMeta leaves
        // characters above 0x7f alone.
        let text = py.get_type::<PyString>().call1((pattern, "latin-1"))?;
        ru_re2::escape(text.cast::<PyString>()?.to_str()?)
            .into_pyobject(py)?
            .call_method1("encode", ("latin-1",))
            .map(AnyStrResult)
    }

    /// Clear the pattern cache.
    #[pyfunction]
    fn purge(py: Python<'_>) {
        crate::cache::purge(py);
    }

    /// Creating a Filter raises `NotImplementedError`.
    #[pyclass(module = "ru_re2._ru_re2")]
    struct Filter;

    #[pymethods]
    impl Filter {
        #[new]
        fn new() -> PyResult<Self> {
            Err(crate::unsupported())
        }
    }
}

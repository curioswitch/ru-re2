// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Shared LRU of compiled patterns. Keys hash and compare the immutable
//! contents of Python strings and bytes in Rust without copying them.

use std::num::NonZeroUsize;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use lru::LruCache;
use pyo3::Borrowed;
use pyo3::prelude::*;
use pyo3::pybacked::{PyBackedBytes, PyBackedStr};
use pyo3::sync::MutexExt;
use pyo3::types::{PyBytes, PyString};

use crate::options::Options;
use crate::regexp::Regexp;

#[derive(PartialEq, Eq, Hash)]
enum Source {
    Text(PyBackedStr),
    Bytes(PyBackedBytes),
}

type Cache = LruCache<(Source, Options, u32), Py<Regexp>>;

fn cache(py: Python<'_>) -> MutexGuard<'static, Cache> {
    static CACHE: LazyLock<Mutex<Cache>> =
        LazyLock::new(|| Mutex::new(LruCache::new(NonZeroUsize::new(128).unwrap())));
    CACHE
        .lock_py_attached(py)
        .unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn compile<'py>(
    pattern: Borrowed<'_, 'py, PyAny>,
    options: Options,
    flags: u32,
) -> PyResult<Bound<'py, Regexp>> {
    let py = pattern.py();
    let source = if pattern.is_exact_instance_of::<PyString>() {
        Source::Text(pattern.extract()?)
    } else if pattern.is_exact_instance_of::<PyBytes>() {
        Source::Bytes(pattern.extract()?)
    } else {
        return Bound::new(py, Regexp::new(&pattern, options, flags)?);
    };
    let key = (source, options, flags);
    if let Some(hit) = cache(py).get(&key) {
        return Ok(hit.bind(py).clone());
    }

    // Compile outside the lock. Another thread may have filled this entry.
    let compiled = Py::new(py, Regexp::new(&pattern, options, flags)?)?;
    Ok(cache(py).get_or_insert(key, || compiled).bind(py).clone())
}

pub(crate) fn purge(py: Python<'_>) {
    cache(py).clear();
}

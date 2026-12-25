// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Borrow and slice the Python objects that hold patterns and texts.
//!
//! Keep contiguous buffers exported and borrow their bytes only while matching.
//! A search does not lock a buffer. The caller must not write to it meanwhile.

use std::ffi::CStr;
use std::ops::Range;

use pyo3::buffer::{Element, PyBuffer};
use pyo3::exceptions::PyBufferError;
use pyo3::ffi;
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PySlice, PyString};

/// Minimum search length in bytes for releasing the GIL. For shorter
/// searches, releasing and reacquiring it can dominate the search time.
pub const DETACH: usize = 16 * 1024;

/// The text of a search, kept alive and, for a buffer, pinned.
pub enum SearchText {
    Str(Py<PyString>),
    Bytes(Py<PyBytes>),
    /// A contiguous buffer and the object that exports it.
    Export(Py<PyAny>, PyBuffer<Byte>),
    /// Any other buffer and a copy of its contents.
    Snapshot(Py<PyAny>, Py<PyBytes>),
}

/// The contents of a [`SearchText`] during a search.
#[derive(Clone, Copy)]
pub enum Haystack<'a> {
    Str(&'a str),
    Bytes(&'a [u8]),
}

impl<'a> Haystack<'a> {
    pub fn as_bytes(self) -> &'a [u8] {
        match self {
            Self::Str(text) => text.as_bytes(),
            Self::Bytes(bytes) => bytes,
        }
    }
}

impl SearchText {
    pub fn new(text: &Bound<'_, PyAny>) -> PyResult<Self> {
        if let Ok(text) = text.cast::<PyString>() {
            return Ok(Self::Str(text.clone().unbind()));
        }
        if let Ok(bytes) = text.cast::<PyBytes>() {
            return Ok(Self::Bytes(bytes.clone().unbind()));
        }
        let py = text.py();
        let original = text.clone().unbind();
        let buffer = byte_buffer(text)?;
        // A forwarded export can hold a different Python object, which
        // we cannot retrieve from PyBuffer during GC traversal.
        if buffer.is_c_contiguous() && buffer.obj(py).is_some_and(|owner| owner.is(text)) {
            Ok(Self::Export(original, buffer))
        } else {
            Ok(Self::Snapshot(original, snapshot(py, &buffer)?.unbind()))
        }
    }

    /// The object passed by the caller.
    pub fn original(&self) -> &Py<PyAny> {
        match self {
            Self::Str(text) => text.as_any(),
            Self::Bytes(bytes) => bytes.as_any(),
            Self::Export(original, _) | Self::Snapshot(original, _) => original,
        }
    }

    pub fn traverse(&self, visit: PyVisit<'_>) -> Result<(), pyo3::PyTraverseError> {
        visit.call(self.original())?;
        if let Self::Export(original, _) = self {
            // The buffer owns a second reference to the original object.
            visit.call(original)?;
        }
        Ok(())
    }

    /// The length in characters for `str` and in bytes otherwise. Subclasses
    /// can override `__len__`, so read the underlying length.
    pub fn len(&self, py: Python<'_>) -> PyResult<usize> {
        match self {
            Self::Str(text) => text.bind(py).code_point_len(),
            Self::Bytes(bytes) | Self::Snapshot(_, bytes) => Ok(bytes.as_bytes(py).len()),
            Self::Export(_, buffer) => Ok(buffer.len_bytes()),
        }
    }

    /// Run only the native matcher here. The haystack must not escape into a
    /// callback or across a yield from finditer.
    ///
    /// `allow_detach` permits releasing the GIL if the text is also long.
    pub fn with_haystack<T: Send>(
        &self,
        py: Python<'_>,
        allow_detach: bool,
        search: impl FnOnce(Haystack<'_>) -> T + Send,
    ) -> PyResult<T> {
        let haystack = match self {
            Self::Str(text) => Haystack::Str(text.to_str(py)?),
            Self::Bytes(bytes) | Self::Snapshot(_, bytes) => Haystack::Bytes(bytes.as_bytes(py)),
            Self::Export(_, buffer) => {
                Haystack::Bytes(buffer.as_slice_ptr().map_or(&[][..], |ptr| {
                    // SAFETY: The export pins a contiguous sequence of
                    // one-byte items while `self` is borrowed. The caller
                    // must not write to them during the search.
                    unsafe { std::slice::from_raw_parts(ptr.cast::<u8>().as_ptr(), ptr.len()) }
                }))
            }
        };
        Ok(if allow_detach && haystack.as_bytes().len() >= DETACH {
            py.detach(|| search(haystack))
        } else {
            search(haystack)
        })
    }
}

/// An item of a buffer of any one-byte format.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Byte(u8);

// SAFETY: Every bit pattern is valid for Byte. PyBuffer checks the element
// size and alignment separately, so the format (e.g. signedness) is immaterial.
unsafe impl Element for Byte {
    fn is_compatible_format(_: &CStr) -> bool {
        true
    }
}

/// Python slice indices must correspond to byte offsets.
fn byte_buffer(object: &Bound<'_, PyAny>) -> PyResult<PyBuffer<Byte>> {
    let buffer = PyBuffer::<Byte>::get(object)?;
    if buffer.dimensions() != 1 {
        return Err(PyBufferError::new_err("buffer is not a sequence of bytes"));
    }
    Ok(buffer)
}

fn snapshot<'py>(py: Python<'py>, buffer: &PyBuffer<Byte>) -> PyResult<Bound<'py, PyBytes>> {
    PyBytes::new_with(py, buffer.len_bytes(), |bytes| {
        // SAFETY: Byte is transparent over u8. Only the fresh destination
        // slice is reinterpreted. PyBuffer handles the source strides.
        let dst = unsafe { std::slice::from_raw_parts_mut(bytes.as_mut_ptr().cast(), bytes.len()) };
        buffer.copy_to_slice(py, dst)
    })
}

/// Returns `str` and `bytes` as they are and copies any other buffer.
pub fn pattern_snapshot<'py>(object: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    if object.is_instance_of::<PyString>() || object.is_instance_of::<PyBytes>() {
        return Ok(object.clone());
    }
    Ok(snapshot(object.py(), &byte_buffer(object)?)?.into_any())
}

/// Borrows the contents of a `str`, as UTF-8, or of `bytes`.
pub fn as_bytes<'a>(object: &'a Bound<'_, PyAny>) -> PyResult<&'a [u8]> {
    match object.cast::<PyString>() {
        Ok(text) => Ok(text.to_str()?.as_bytes()),
        Err(_) => Ok(object.cast::<PyBytes>()?.as_bytes()),
    }
}

/// Returns `object[range]`, ignoring any `__getitem__` of a `str` or `bytes`
/// subclass. A full slice of an exact `str` or `bytes` is the object itself.
pub fn slice<'py>(object: &Bound<'py, PyAny>, range: Range<usize>) -> PyResult<Bound<'py, PyAny>> {
    let py = object.py();
    let (start, end) = (range.start.cast_signed(), range.end.cast_signed());
    if object.is_instance_of::<PyString>() {
        // SAFETY: `object` is a str. The result is a new reference, or null
        // with an exception set.
        unsafe {
            let part = ffi::PyUnicode_Substring(object.as_ptr(), start, end);
            Bound::from_owned_ptr_or_err(py, part)
        }
    } else if let Ok(bytes) = object.cast::<PyBytes>() {
        let data = bytes.as_bytes();
        if range == (0..data.len()) && bytes.is_exact_instance_of::<PyBytes>() {
            return Ok(object.clone());
        }
        Ok(PyBytes::new(py, &data[range]).into_any())
    } else {
        // `PySlice::new` leaks its integers in PyO3 0.30.1.
        object.get_item(py.get_type::<PySlice>().call1((start, end))?)
    }
}

/// Returns `type(object)()`, the empty text of the same type, used to join
/// pieces of `object`.
pub fn empty<'py>(object: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    object.get_type().call0()
}

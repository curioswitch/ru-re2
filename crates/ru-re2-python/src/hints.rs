// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Type hints for `PyO3` introspection. Borrow the original objects so the
//! bindings can keep accepting buffers and defer parsing replacements.

use std::convert::Infallible;

use pyo3::inspect::{PyStaticConstant, PyStaticExpr};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyInt, PyString, PyTuple};
use pyo3::{Borrowed, PyTypeInfo, type_hint_identifier, type_hint_subscript, type_hint_union};

use crate::options::Options;
use crate::regexp::{Match, Regexp};
use crate::scanner::FindIter;

/// The original pattern retained by a compiled regexp.
pub(crate) struct Pattern<'a, 'py>(pub(crate) Borrowed<'a, 'py, PyAny>);

impl<'a, 'py> IntoPyObject<'py> for Pattern<'a, 'py> {
    type Target = PyAny;
    type Output = Borrowed<'a, 'py, PyAny>;
    type Error = Infallible;

    const OUTPUT_TYPE: PyStaticExpr = type_hint_union!(PyString::TYPE_HINT, PyBytes::TYPE_HINT);

    fn into_pyobject(self, _py: Python<'py>) -> Result<Self::Output, Self::Error> {
        Ok(self.0)
    }
}

/// A string, bytes or an already compiled pattern.
#[derive(Clone, Copy)]
pub(crate) struct REPattern<'a, 'py>(pub(crate) Borrowed<'a, 'py, PyAny>);

impl<'a, 'py> FromPyObject<'a, 'py> for REPattern<'a, 'py> {
    type Error = Infallible;

    const INPUT_TYPE: PyStaticExpr = type_hint_union!(Pattern::OUTPUT_TYPE, Regexp::TYPE_HINT);

    fn extract(obj: Borrowed<'a, 'py, PyAny>) -> Result<Self, Self::Error> {
        Ok(Self(obj))
    }
}

/// An options object or positional `re` flags.
#[derive(Clone, Copy)]
pub(crate) struct REOptions<'a, 'py>(pub(crate) Borrowed<'a, 'py, PyAny>);

impl<'a, 'py> FromPyObject<'a, 'py> for REOptions<'a, 'py> {
    type Error = Infallible;

    const INPUT_TYPE: PyStaticExpr = type_hint_union!(Options::TYPE_HINT, PyInt::TYPE_HINT);

    fn extract(obj: Borrowed<'a, 'py, PyAny>) -> Result<Self, Self::Error> {
        Ok(Self(obj))
    }
}

/// The names of the configurable options.
pub(crate) struct OptionNames<'py>(pub(crate) Bound<'py, PyTuple>);

impl<'py> IntoPyObject<'py> for OptionNames<'py> {
    type Target = PyTuple;
    type Output = Bound<'py, PyTuple>;
    type Error = Infallible;

    const OUTPUT_TYPE: PyStaticExpr = type_hint_subscript!(
        PyTuple::TYPE_HINT,
        PyString::TYPE_HINT,
        PyStaticExpr::Constant {
            value: PyStaticConstant::Ellipsis
        }
    );

    fn into_pyobject(self, _py: Python<'py>) -> Result<Self::Output, Self::Error> {
        Ok(self.0)
    }
}

/// A mapping from capture names to group numbers.
pub(crate) struct GroupIndex<'py>(pub(crate) Bound<'py, PyDict>);

impl<'py> IntoPyObject<'py> for GroupIndex<'py> {
    type Target = PyDict;
    type Output = Bound<'py, PyDict>;
    type Error = Infallible;

    const OUTPUT_TYPE: PyStaticExpr =
        type_hint_subscript!(PyDict::TYPE_HINT, PyAny::TYPE_HINT, PyInt::TYPE_HINT);

    fn into_pyobject(self, _py: Python<'py>) -> Result<Self::Output, Self::Error> {
        Ok(self.0)
    }
}

/// A capture group number or name.
#[derive(Clone, Copy)]
pub(crate) struct Group<'a, 'py>(pub(crate) Borrowed<'a, 'py, PyAny>);

impl<'a, 'py> FromPyObject<'a, 'py> for Group<'a, 'py> {
    type Error = Infallible;

    const INPUT_TYPE: PyStaticExpr =
        type_hint_union!(PyInt::TYPE_HINT, PyString::TYPE_HINT, PyBytes::TYPE_HINT);

    fn extract(obj: Borrowed<'a, 'py, PyAny>) -> Result<Self, Self::Error> {
        Ok(Self(obj))
    }
}

/// The input type determines whether matches and replacements contain str or bytes.
#[derive(Clone, Copy)]
pub(crate) struct AnyStr<'a, 'py>(pub(crate) Borrowed<'a, 'py, PyAny>);

impl<'a, 'py> FromPyObject<'a, 'py> for AnyStr<'a, 'py> {
    type Error = Infallible;

    const INPUT_TYPE: PyStaticExpr = type_hint_identifier!("typing", "AnyStr");

    fn extract(obj: Borrowed<'a, 'py, PyAny>) -> Result<Self, Self::Error> {
        Ok(Self(obj))
    }
}

/// A match parameterized by the type of the searched text.
pub(crate) struct MatchResult<'py>(pub(crate) Bound<'py, Match>);

impl<'py> IntoPyObject<'py> for MatchResult<'py> {
    type Target = Match;
    type Output = Bound<'py, Match>;
    type Error = Infallible;

    const OUTPUT_TYPE: PyStaticExpr = type_hint_subscript!(Match::TYPE_HINT, AnyStr::INPUT_TYPE);

    fn into_pyobject(self, _py: Python<'py>) -> Result<Self::Output, Self::Error> {
        Ok(self.0)
    }
}

/// An iterator yielding matches of the same text type.
pub(crate) struct FindIterResult(pub(crate) FindIter);

impl<'py> IntoPyObject<'py> for FindIterResult {
    type Target = FindIter;
    type Output = Bound<'py, FindIter>;
    type Error = PyErr;

    const OUTPUT_TYPE: PyStaticExpr = type_hint_subscript!(
        type_hint_identifier!("collections.abc", "Iterator"),
        MatchResult::OUTPUT_TYPE
    );

    fn into_pyobject(self, py: Python<'py>) -> PyResult<Self::Output> {
        self.0.into_pyobject(py)
    }
}

/// A template or a function from a match to replacement text.
#[derive(Clone, Copy)]
pub(crate) struct Replacement<'a, 'py>(pub(crate) Borrowed<'a, 'py, PyAny>);

impl<'a, 'py> FromPyObject<'a, 'py> for Replacement<'a, 'py> {
    type Error = Infallible;

    const INPUT_TYPE: PyStaticExpr = type_hint_union!(
        AnyStr::INPUT_TYPE,
        type_hint_subscript!(
            type_hint_identifier!("collections.abc", "Callable"),
            PyStaticExpr::List {
                elts: &[MatchResult::OUTPUT_TYPE],
            },
            AnyStr::INPUT_TYPE
        )
    );

    fn extract(obj: Borrowed<'a, 'py, PyAny>) -> Result<Self, Self::Error> {
        Ok(Self(obj))
    }
}

/// Text returned in the same type as the input.
pub(crate) struct AnyStrResult<'py>(pub(crate) Bound<'py, PyAny>);

impl<'py> IntoPyObject<'py> for AnyStrResult<'py> {
    type Target = PyAny;
    type Output = Bound<'py, PyAny>;
    type Error = Infallible;

    const OUTPUT_TYPE: PyStaticExpr = AnyStr::INPUT_TYPE;

    fn into_pyobject(self, _py: Python<'py>) -> Result<Self::Output, Self::Error> {
        Ok(self.0)
    }
}

/// Copy methods return an instance of the receiver's type.
pub(crate) struct SelfResult<T>(pub(crate) T);

impl<'py, T: IntoPyObject<'py>> IntoPyObject<'py> for SelfResult<T> {
    type Target = T::Target;
    type Output = T::Output;
    type Error = T::Error;

    const OUTPUT_TYPE: PyStaticExpr = type_hint_identifier!("typing", "Self");

    fn into_pyobject(self, py: Python<'py>) -> Result<Self::Output, Self::Error> {
        self.0.into_pyobject(py)
    }
}

/// Unsupported operations always raise an exception.
pub(crate) enum Never {}

impl<'py> IntoPyObject<'py> for Never {
    type Target = PyAny;
    type Output = Bound<'py, PyAny>;
    type Error = Infallible;

    const OUTPUT_TYPE: PyStaticExpr = type_hint_identifier!("typing", "Never");

    fn into_pyobject(self, _py: Python<'py>) -> Result<Self::Output, Self::Error> {
        match self {}
    }
}

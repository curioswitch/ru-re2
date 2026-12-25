// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Compiled Python patterns and match objects.

use pyo3::exceptions::PyIndexError;
use pyo3::gc::PyVisit;
use pyo3::intern;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyGenericAlias, PyInt, PyList, PyString, PyTuple, PyType};
use ru_re2::__re2::{self, Anchor, Engine, SlotBuf};

use crate::hints::{
    AnyStr, AnyStrResult, FindIterResult, Group, GroupIndex, MatchResult, Never, Pattern,
    Replacement, SelfResult,
};
use crate::options::{Options, UNICODE};
use crate::scanner::{FindIter, Scanner};
use crate::search::search;
use crate::template::{self, Piece};
use crate::text::{as_bytes, empty, pattern_snapshot, slice};
use crate::{compile_error, unsupported};

/// A compiled pattern.
///
/// Thread safety:
///     The text must not be mutated during a search or while a finditer iterator
///     is active.
#[pyclass(module = "ru_re2._ru_re2", frozen)]
pub struct Regexp {
    pattern: Py<PyAny>,
    /// The options used to compile the pattern.
    #[pyo3(get)]
    options: Options,
    /// The `re` flags. `re.UNICODE` is set for a str pattern.
    #[pyo3(get)]
    flags: u32,
    /// The number of capture groups.
    #[pyo3(get)]
    pub groups: usize,
    /// Group names in sorted order. Keys have the same type as the pattern.
    groupindex: Py<PyDict>,
    pub engine: Engine,
}

impl Regexp {
    /// Returns the index of a group given by number or by name.
    pub fn index(&self, group: &Bound<'_, PyAny>) -> PyResult<usize> {
        if group.is_instance_of::<PyInt>() {
            return group
                .extract()
                .ok()
                .filter(|index| *index <= self.groups)
                .ok_or_else(|| PyIndexError::new_err("bad group index"));
        }
        self.groupindex
            .bind(group.py())
            .get_item(group)?
            .ok_or_else(|| PyIndexError::new_err("bad group name"))?
            .extract()
    }

    /// Splits the input at up to `limit` matches. A zero limit allows
    /// unlimited matches. Returns the pieces, including those inserted by
    /// `each`, and the number of matches.
    fn split_with<'py>(
        slf: &Bound<'py, Self>,
        text: &Bound<'py, PyAny>,
        limit: isize,
        literal_replacement: bool,
        mut each: impl FnMut(&mut Scanner, &Bound<'py, PyList>) -> PyResult<()>,
    ) -> PyResult<(Bound<'py, PyList>, usize)> {
        let pieces = PyList::empty(slf.py());
        let Ok(limit) = usize::try_from(limit) else {
            pieces.append(text)?;
            return Ok((pieces, 0));
        };
        let mut scanner = Scanner::new(slf, text, None, None, Anchor::Unanchored)?;
        // A literal replacement only needs the gaps between matches.
        let groups = if literal_replacement {
            0
        } else {
            slf.get().groups
        };
        let (mut end, mut count) = (0, 0);
        while (limit == 0 || count < limit)
            && let Some((start, next)) = scanner.next_span(slf.py(), groups)?
        {
            if !literal_replacement || end < start {
                pieces.append(slice(text, end..start)?)?;
            }
            each(&mut scanner, &pieces)?;
            end = next;
            count += 1;
        }
        pieces.append(slice(text, end..scanner.endpos)?)?;
        Ok((pieces, count))
    }

    pub(crate) fn new(pattern: &Bound<'_, PyAny>, options: Options, flags: u32) -> PyResult<Self> {
        let py = pattern.py();
        let is_str = pattern.is_instance_of::<PyString>();
        let settings = options.re2(flags);
        if is_str && settings.encoding == __re2::Encoding::Latin1 {
            return Err(crate::PatternError::new_err(
                "string type of pattern is str, but encoding specified in options is LATIN1",
            ));
        }
        // Retain the same snapshot the engine sees, even if the buffer changes.
        let pattern = pattern_snapshot(pattern)?;
        let bytes = as_bytes(&pattern)?;
        let engine =
            __re2::compile(bytes, &settings).map_err(|error| compile_error(py, error.message()))?;
        let names = engine.group_names();
        let groups = names.len() - 1;
        let mut names = names
            .enumerate()
            .filter(|&(index, _)| engine.name_refers_to(index))
            .filter_map(|(index, name)| Some((name?, index)))
            .collect::<Vec<_>>();
        names.sort_unstable();
        let groupindex = PyDict::new(py);
        for (name, index) in names {
            if is_str {
                groupindex.set_item(name, index)?;
            } else {
                groupindex.set_item(PyBytes::new(py, name.as_bytes()), index)?;
            }
        }
        Ok(Self {
            pattern: pattern.unbind(),
            options,
            flags: if is_str { flags | UNICODE } else { flags },
            groups,
            groupindex: groupindex.unbind(),
            engine,
        })
    }
}

#[pymethods]
impl Regexp {
    /// Returns the first match between pos and endpos, or None.
    ///
    /// Thread safety:
    ///     The text must not be concurrently mutated during this operation.
    ///
    /// Args:
    ///     text: The `str`, `bytes` or byte buffer to search.
    ///     pos: The offset where the search starts. Defaults to the start of `text`.
    ///     endpos: The offset where the search ends. Defaults to the end of `text`.
    ///
    /// Returns:
    ///     The first match, or `None` if there is no match.
    ///
    /// Raises:
    ///     ru_re2.PatternError: If matching requires an additional matcher that exceeds
    ///         `max_mem`.
    ///     BufferError: If `text` is a buffer but not a one-dimensional sequence of
    ///         bytes.
    #[pyo3(signature = (text, pos: "int | None"=None, endpos: "int | None"=None))]
    pub(crate) fn search<'py>(
        slf: &Bound<'py, Self>,
        text: AnyStr<'_, '_>,
        pos: Option<isize>,
        endpos: Option<isize>,
    ) -> PyResult<Option<MatchResult<'py>>> {
        search(slf, &text.0, pos, endpos, Anchor::Unanchored)
    }

    /// Returns a match starting at pos, or None.
    ///
    /// Thread safety:
    ///     The text must not be concurrently mutated during this operation.
    ///
    /// Args:
    ///     text: The `str`, `bytes` or byte buffer to search.
    ///     pos: The offset where the search starts. Defaults to the start of `text`.
    ///     endpos: The offset where the search ends. Defaults to the end of `text`.
    ///
    /// Returns:
    ///     The match, or `None` if the text at `pos` does not match.
    ///
    /// Raises:
    ///     BufferError: If `text` is a buffer but not a one-dimensional sequence of
    ///         bytes.
    #[pyo3(signature = (text, pos: "int | None"=None, endpos: "int | None"=None))]
    pub(crate) fn r#match<'py>(
        slf: &Bound<'py, Self>,
        text: AnyStr<'_, '_>,
        pos: Option<isize>,
        endpos: Option<isize>,
    ) -> PyResult<Option<MatchResult<'py>>> {
        search(slf, &text.0, pos, endpos, Anchor::Start)
    }

    /// Returns a match covering the range from pos to endpos, or None.
    ///
    /// Thread safety:
    ///     The text must not be concurrently mutated during this operation.
    ///
    /// Args:
    ///     text: The `str`, `bytes` or byte buffer to search.
    ///     pos: The offset where the search starts. Defaults to the start of `text`.
    ///     endpos: The offset where the search ends. Defaults to the end of `text`.
    ///
    /// Returns:
    ///     The match, or `None` if the range as a whole does not match.
    ///
    /// Raises:
    ///     BufferError: If `text` is a buffer but not a one-dimensional sequence of
    ///         bytes.
    #[pyo3(signature = (text, pos: "int | None"=None, endpos: "int | None"=None))]
    pub(crate) fn fullmatch<'py>(
        slf: &Bound<'py, Self>,
        text: AnyStr<'_, '_>,
        pos: Option<isize>,
        endpos: Option<isize>,
    ) -> PyResult<Option<MatchResult<'py>>> {
        search(slf, &text.0, pos, endpos, Anchor::Both)
    }

    /// Yields non-overlapping matches between pos and endpos.
    ///
    /// Thread safety:
    ///     The text must not be mutated while the iterator is active.
    ///
    /// Args:
    ///     text: The `str`, `bytes` or byte buffer to search.
    ///     pos: The offset where the search starts. Defaults to the start of `text`.
    ///     endpos: The offset where the search ends. Defaults to the end of `text`.
    ///
    /// Returns:
    ///     An iterator over the matches.
    ///
    /// Raises:
    ///     ru_re2.PatternError: If matching requires an additional matcher that exceeds
    ///         `max_mem`.
    ///     BufferError: If `text` is a buffer but not a one-dimensional sequence of
    ///         bytes.
    #[pyo3(signature = (text, pos: "int | None"=None, endpos: "int | None"=None))]
    pub(crate) fn finditer(
        slf: &Bound<'_, Self>,
        text: AnyStr<'_, '_>,
        pos: Option<isize>,
        endpos: Option<isize>,
    ) -> PyResult<FindIterResult> {
        let scanner = Scanner::new(slf, &text.0, pos, endpos, Anchor::Unanchored)?;
        Ok(FindIterResult(FindIter(Some(scanner))))
    }

    /// Returns the matched text or capture values for each non-overlapping match.
    ///
    /// Thread safety:
    ///     The text must not be concurrently mutated during this operation.
    ///
    /// Args:
    ///     text: The `str`, `bytes` or byte buffer to search.
    ///     pos: The offset where the search starts. Defaults to the start of `text`.
    ///     endpos: The offset where the search ends. Defaults to the end of `text`.
    ///
    /// Returns:
    ///     A list with an item for each match. An item is the matched text if the
    ///     pattern has no groups, the capture if it has one, or a tuple of captures
    ///     if it has several. Groups that did not match are empty.
    ///
    /// Raises:
    ///     ru_re2.PatternError: If matching requires an additional matcher that exceeds
    ///         `max_mem`.
    ///     TypeError: If the type of `text` cannot be constructed without arguments,
    ///         such as `memoryview`.
    #[pyo3(signature = (text, pos: "int | None"=None, endpos: "int | None"=None) -> "list[Any]")]
    pub(crate) fn findall<'py>(
        slf: &Bound<'py, Self>,
        text: AnyStr<'_, 'py>,
        pos: Option<isize>,
        endpos: Option<isize>,
    ) -> PyResult<Bound<'py, PyList>> {
        let py = slf.py();
        let text = &text.0;
        let empty = empty(text)?;
        let items = PyList::empty(py);
        let mut scanner = Scanner::new(slf, text, pos, endpos, Anchor::Unanchored)?;
        let groups = slf.get().groups;
        while scanner.next_span(py, groups)?.is_some() {
            let item = |index| {
                Ok::<_, PyErr>(
                    group(text, scanner.slots.group(index))?.unwrap_or_else(|| empty.clone()),
                )
            };
            if groups <= 1 {
                items.append(item(groups)?)?;
            } else {
                let item = (1..=groups).map(item).collect::<PyResult<Vec<_>>>()?;
                items.append(PyTuple::new(py, item)?)?;
            }
        }
        Ok(items)
    }

    /// Splits the input at matches and includes captured separators.
    ///
    /// Thread safety:
    ///     The text must not be concurrently mutated during this operation.
    ///
    /// Args:
    ///     text: The `str`, `bytes` or byte buffer to split.
    ///     maxsplit: The maximum number of splits. Zero means no limit and a
    ///         negative value means no splits.
    ///
    /// Returns:
    ///     The pieces of `text` and any captures between them. Captures that did not
    ///     match are `None`.
    ///
    /// Raises:
    ///     ru_re2.PatternError: If matching requires an additional matcher that exceeds
    ///         `max_mem`.
    ///     BufferError: If `text` is a buffer but not a one-dimensional sequence of
    ///         bytes.
    #[pyo3(signature = (text, maxsplit=0) -> "list[AnyStr | Any]")]
    pub(crate) fn split<'py>(
        slf: &Bound<'py, Self>,
        text: AnyStr<'_, 'py>,
        maxsplit: isize,
    ) -> PyResult<Bound<'py, PyList>> {
        let text = &text.0;
        let each = |scanner: &mut Scanner, pieces: &Bound<'py, PyList>| {
            (scanner.slots.groups().skip(1)).try_for_each(|span| pieces.append(group(text, span)?))
        };
        Ok(Self::split_with(slf, text, maxsplit, false, each)?.0)
    }

    /// Returns the new text and the number of replacements.
    ///
    /// Thread safety:
    ///     The text must not be concurrently mutated during this operation.
    ///
    /// Args:
    ///     repl: A replacement template, or a callable that takes a match and
    ///         returns its replacement. A callable must not mutate `text`.
    ///     text: The `str`, `bytes` or byte buffer to search.
    ///     count: The maximum number of replacements. Zero means no limit and a
    ///         negative value means no replacements.
    ///
    /// Returns:
    ///     The text with matches replaced and the number of replacements.
    ///
    /// Raises:
    ///     ru_re2.PatternError: If matching requires an additional matcher that exceeds
    ///         `max_mem`.
    ///     IndexError: If the template refers to a group that does not exist.
    ///     ValueError: If the template contains an invalid escape.
    ///     TypeError: If the type of `text` cannot be constructed without arguments,
    ///         such as `memoryview`.
    #[pyo3(signature = (repl, text, count=0))]
    pub(crate) fn subn<'py>(
        slf: &Bound<'py, Self>,
        repl: Replacement<'_, 'py>,
        text: AnyStr<'_, 'py>,
        count: isize,
    ) -> PyResult<(AnyStrResult<'py>, usize)> {
        let py = slf.py();
        let (repl, text) = (&repl.0, &text.0);
        // Call this first, as google-re2 does with `type(text)()`. It raises
        // for a memoryview before anything else can.
        let empty = empty(text)?;
        // Only exact builtins can bypass the callable and template paths.
        // Leave type mismatches and encoding errors until the first hit.
        let literal = if (text.is_exact_instance_of::<PyString>()
            && repl.is_exact_instance_of::<PyString>())
            || (text.is_exact_instance_of::<PyBytes>() && repl.is_exact_instance_of::<PyBytes>())
        {
            as_bytes(repl).ok().filter(|s| !s.contains(&b'\\'))
        } else {
            None
        };
        // A template is parsed only if the pattern matches.
        let callable = repl.is_callable();
        let mut template: Option<Vec<Piece>> = None;
        let each = |scanner: &mut Scanner, pieces: &Bound<'py, PyList>| {
            if let Some(value) = literal {
                if !value.is_empty() {
                    pieces.append(repl)?;
                }
                return Ok(());
            }
            if callable {
                return pieces.append(repl.call1((scanner.match_object(py),))?);
            }
            let template = match template {
                Some(ref template) => template,
                None => template.insert(template::parse(repl, slf.get())?),
            };
            template::expand(template, text, &scanner.slots, pieces)
        };
        let (pieces, count) = Self::split_with(slf, text, count, literal.is_some(), each)?;
        let result = empty.call_method1(intern!(py, "join"), (pieces,))?;
        Ok((AnyStrResult(result), count))
    }

    /// Replaces matches using a template or callback.
    ///
    /// Thread safety:
    ///     The text must not be concurrently mutated during this operation.
    ///
    /// Args:
    ///     repl: A replacement template, or a callable that takes a match and
    ///         returns its replacement. A callable must not mutate `text`.
    ///     text: The `str`, `bytes` or byte buffer to search.
    ///     count: The maximum number of replacements. Zero means no limit and a
    ///         negative value means no replacements.
    ///
    /// Returns:
    ///     The text with matches replaced.
    ///
    /// Raises:
    ///     ru_re2.PatternError: If matching requires an additional matcher that exceeds
    ///         `max_mem`.
    ///     IndexError: If the template refers to a group that does not exist.
    ///     ValueError: If the template contains an invalid escape.
    ///     TypeError: If the type of `text` cannot be constructed without arguments,
    ///         such as `memoryview`.
    #[pyo3(signature = (repl, text, count=0))]
    pub(crate) fn sub<'py>(
        slf: &Bound<'py, Self>,
        repl: Replacement<'_, 'py>,
        text: AnyStr<'_, 'py>,
        count: isize,
    ) -> PyResult<AnyStrResult<'py>> {
        Ok(Self::subn(slf, repl, text, count)?.0)
    }

    /// There is no `__clear__` because a regexp never changes. Any reference
    /// cycle through it also contains an object that the GC can clear.
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), pyo3::PyTraverseError> {
        visit.call(&self.pattern)?;
        visit.call(&self.groupindex)
    }

    fn __reduce__<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyTuple>)> {
        // compile applies flags to defaults. Pass the original flags or the
        // explicit options so unpickling uses the same cache entry.
        let flags = self.flags & !UNICODE;
        let args = if flags == 0 {
            (&self.pattern, self.options).into_pyobject(py)?
        } else {
            (&self.pattern, flags).into_pyobject(py)?
        };
        Ok((py.import("ru_re2")?.getattr("compile")?, args))
    }

    #[pyo3(signature = (maxlen: "Any"))]
    fn possiblematchrange(_slf: &Bound<'_, Self>, maxlen: &Bound<'_, PyAny>) -> PyResult<Never> {
        let _ = maxlen;
        Err(unsupported())
    }

    #[getter]
    fn programfanout(_slf: &Bound<'_, Self>) -> PyResult<Never> {
        Err(unsupported())
    }

    #[getter]
    fn reverseprogramfanout(_slf: &Bound<'_, Self>) -> PyResult<Never> {
        Err(unsupported())
    }

    /// The pattern as given.
    #[getter]
    fn pattern<'a, 'py: 'a>(&'a self, py: Python<'py>) -> Pattern<'a, 'py> {
        Pattern(self.pattern.bind(py).as_borrowed())
    }

    /// Maps capture names to their group numbers.
    #[getter]
    fn groupindex<'py>(&self, py: Python<'py>) -> PyResult<GroupIndex<'py>> {
        self.groupindex.bind(py).copy().map(GroupIndex)
    }

    /// Estimates the instruction count for a forward search.
    #[getter]
    fn programsize(&self) -> usize {
        self.engine.program_size()
    }

    /// Estimates the instruction count for a reverse search.
    #[getter]
    fn reverseprogramsize(&self) -> usize {
        self.engine.reverse_program_size()
    }
}

/// The offsets of a group, or None if it did not take part in the match.
pub type Span = Option<(usize, usize)>;

/// A match and its capture offsets in the original input.
#[pyclass(module = "ru_re2._ru_re2", frozen)]
pub struct Match {
    /// The compiled pattern that produced the match.
    #[pyo3(get, name = "re")]
    pub regexp: Py<Regexp>,
    pub text: Py<PyAny>,
    /// The offset where the search started.
    #[pyo3(get)]
    pub pos: usize,
    /// The offset where the search ended.
    #[pyo3(get)]
    pub endpos: usize,
    /// The offsets of each group in the text, in characters for a `str`.
    pub slots: SlotBuf,
    /// Returns the group that ends furthest to the right.
    ///
    /// If groups end at the same offset, the lowest group number wins.
    #[pyo3(get)]
    pub lastindex: Option<usize>,
}

/// The text of a group, or None if it did not take part in the match.
fn group<'py>(text: &Bound<'py, PyAny>, span: Span) -> PyResult<Option<Bound<'py, PyAny>>> {
    span.map(|(start, end)| slice(text, start..end)).transpose()
}

#[pymethods]
impl Match {
    /// There is no `__clear__`, for the reason given on `Regexp`.
    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), pyo3::PyTraverseError> {
        visit.call(&self.regexp)?;
        visit.call(&self.text)
    }

    // `Match` is generic in the type of the text, like `re.Match`.
    #[classmethod]
    fn __class_getitem__<'py>(
        cls: &Bound<'py, PyType>,
        item: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyGenericAlias>> {
        PyGenericAlias::new(cls.py(), cls, item)
    }

    fn __copy__(slf: Py<Self>) -> SelfResult<Py<Self>> {
        SelfResult(slf)
    }

    fn __deepcopy__(slf: Py<Self>, _memo: &Bound<'_, PyAny>) -> SelfResult<Py<Self>> {
        SelfResult(slf)
    }

    /// The text passed to the search.
    #[getter]
    fn string<'py>(&self, py: Python<'py>) -> AnyStrResult<'py> {
        AnyStrResult(self.text.bind(py).clone())
    }

    fn __getitem__<'py>(&self, group: Group<'_, 'py>) -> PyResult<Option<AnyStrResult<'py>>> {
        let index = self.regexp.get().index(&group.0)?;
        Ok(self.capture(group.0.py(), index)?.map(AnyStrResult))
    }

    /// Returns the text of one or more groups.
    ///
    /// Args:
    ///     *groups: The numbers or names of the groups. Defaults to the whole match.
    ///
    /// Returns:
    ///     The text of a single group, or a tuple if several are given. Groups that
    ///     did not match are `None`.
    ///
    /// Raises:
    ///     IndexError: If a group does not exist.
    #[pyo3(signature = (*groups))]
    fn group<'py>(&self, groups: &Bound<'py, PyTuple>) -> PyResult<Bound<'py, PyAny>> {
        let py = groups.py();
        match groups.len() {
            0 => self.item(py, 0, None),
            1 => Ok(self
                .__getitem__(Group(groups.get_borrowed_item(0)?))?
                .into_pyobject(py)?),
            _ => {
                let items = groups
                    .iter_borrowed()
                    .map(|group| self.__getitem__(Group(group)));
                Ok(PyTuple::new(py, items.collect::<PyResult<Vec<_>>>()?)?.into_any())
            }
        }
    }

    /// Returns all captures as a tuple.
    ///
    /// Args:
    ///     default: The value for groups that did not match.
    ///
    /// Returns:
    ///     The text of each group, or `default` if it did not match.
    #[pyo3(signature = (default=None) -> "tuple[AnyStr | Any, ...]")]
    fn groups<'py>(
        &self,
        py: Python<'py>,
        default: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        let items = (1..=self.regexp.get().groups).map(|index| self.item(py, index, default));
        PyTuple::new(py, items.collect::<PyResult<Vec<_>>>()?)
    }

    /// Returns named captures as a dictionary.
    ///
    /// Args:
    ///     default: The value for groups that did not match.
    ///
    /// Returns:
    ///     A map from the name of each group to its text, or to `default` if it did
    ///     not match.
    #[pyo3(signature = (default=None) -> "dict[Any, AnyStr | Any]")]
    fn groupdict<'py>(
        &self,
        py: Python<'py>,
        default: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let groups = PyDict::new(py);
        for (name, index) in self.regexp.get().groupindex.bind(py) {
            groups.set_item(name, self.item(py, index.extract()?, default)?)?;
        }
        Ok(groups)
    }

    /// Returns the start and end offsets of a group.
    ///
    /// Args:
    ///     group: The group's number or name. Defaults to the whole match.
    ///
    /// Returns:
    ///     The start and end offsets, or `(-1, -1)` if the group did not match.
    ///
    /// Raises:
    ///     IndexError: If the group does not exist.
    #[pyo3(signature = (group=None))]
    fn span(&self, group: Option<Group<'_, '_>>) -> PyResult<(isize, isize)> {
        let index = match group {
            Some(group) => self.regexp.get().index(&group.0)?,
            None => 0,
        };
        Ok(self.slots.group(index).map_or((-1, -1), |(start, end)| {
            (start.cast_signed(), end.cast_signed())
        }))
    }

    /// Returns the start offset of a group.
    ///
    /// Args:
    ///     group: The group's number or name. Defaults to the whole match.
    ///
    /// Returns:
    ///     The start offset, or -1 if the group did not match.
    ///
    /// Raises:
    ///     IndexError: If the group does not exist.
    #[pyo3(signature = (group=None))]
    fn start(&self, group: Option<Group<'_, '_>>) -> PyResult<isize> {
        Ok(self.span(group)?.0)
    }

    /// Returns the offset just past the group.
    ///
    /// Args:
    ///     group: The group's number or name. Defaults to the whole match.
    ///
    /// Returns:
    ///     The end offset, or -1 if the group did not match.
    ///
    /// Raises:
    ///     IndexError: If the group does not exist.
    #[pyo3(signature = (group=None))]
    fn end(&self, group: Option<Group<'_, '_>>) -> PyResult<isize> {
        Ok(self.span(group)?.1)
    }

    /// Expands capture references in the replacement template using this match.
    ///
    /// Args:
    ///     template: The replacement template, as for `sub`.
    ///
    /// Returns:
    ///     The expanded template.
    ///
    /// Raises:
    ///     IndexError: If the template refers to a group that does not exist.
    ///     ValueError: If the template contains an invalid escape.
    fn expand<'py>(&self, template: AnyStr<'_, 'py>) -> PyResult<AnyStrResult<'py>> {
        let template = &template.0;
        let py = template.py();
        let pieces = PyList::empty(py);
        let template_pieces = template::parse(template, self.regexp.get())?;
        template::expand(&template_pieces, self.text.bind(py), &self.slots, &pieces)?;
        empty(template)?
            .call_method1(intern!(py, "join"), (pieces,))
            .map(AnyStrResult)
    }

    /// Returns the name of the group selected by lastindex, or None if unnamed or absent.
    // Like google-re2, a group with the name of an earlier group counts as unnamed.
    #[getter]
    fn lastgroup<'py>(&self, py: Python<'py>) -> Option<Bound<'py, PyAny>> {
        let regexp = self.regexp.get();
        if regexp.groupindex.bind(py).is_empty() {
            return None;
        }
        let index = self.lastindex?;
        if !regexp.engine.name_refers_to(index) {
            return None;
        }
        let name = regexp.engine.group_name(index)?;
        Some(if regexp.pattern.bind(py).is_instance_of::<PyString>() {
            PyString::new(py, name).into_any()
        } else {
            PyBytes::new(py, name.as_bytes()).into_any()
        })
    }
}

impl Match {
    fn capture<'py>(&self, py: Python<'py>, index: usize) -> PyResult<Option<Bound<'py, PyAny>>> {
        group(self.text.bind(py), self.slots.group(index))
    }

    /// The text of a group, or `default` (else None) if it did not take part
    /// in the match.
    fn item<'py>(
        &self,
        py: Python<'py>,
        index: usize,
        default: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let item = self.capture(py, index)?;
        Ok(item
            .or_else(|| default.cloned())
            .unwrap_or_else(|| py.None().into_bound(py)))
    }
}

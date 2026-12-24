// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Run the public Python APIs in one interpreter. Only Rust is instrumented.
//! Register our linked extension before importing `ru_re2` so a wheel or a
//! local maturin build cannot take its place.

#![no_main]

use std::sync::LazyLock;

use libfuzzer_sys::fuzz_target;
use pyo3::prelude::*;
use pyo3::types::PyBytes;
use ru_re2_fuzz::differences::{self, LoopWitness};
use ru_re2_fuzz::input::{Anchor, Input, Options, too_expensive};
use ru_re2_python::_ru_re2;

static HARNESS: LazyLock<Py<PyModule>> = LazyLock::new(|| {
    pyo3::append_to_inittab!(_ru_re2);
    Python::initialize();
    Python::attach(|py| {
        PyModule::from_code(
            py,
            pyo3::ffi::c_str!(include_str!("../python.py")),
            c"fuzz/python.py",
            c"fuzz_python",
        )
        .expect("load the Python harness")
        .unbind()
    })
});

fuzz_target!(|data: &[u8]| {
    let Some(mut input) = Input::decode(data) else {
        return;
    };
    let (raw, text) = (input.field(), input.field());
    if too_expensive(raw) {
        return;
    }
    let harness = LazyLock::force(&HARNESS);
    let Some(pattern) = input.options.pattern(raw) else {
        Python::attach(|py| {
            harness
                .bind(py)
                .call_method1("check_malformed", (raw, flags(input.options)))
                .unwrap();
        });
        return;
    };
    // Keep both modules on the same text, without the malformed
    // sequences that only RE2 matches. The native search target also checks
    // the original text.
    let masked = if input.options.latin1 {
        None
    } else {
        differences::mask_loose_utf8(text)
    };
    let text = masked.as_deref().unwrap_or(text);
    Python::attach(|py| {
        let harness = harness.bind(py);
        let bytes = check(harness, &input, &pattern, raw, text, text.len());
        let result = bytes.and_then(|()| match std::str::from_utf8(text) {
            Ok(s) => {
                let len = s.chars().count();
                if input.options.latin1 {
                    // A Latin-1 pattern must be bytes. Its input may be str.
                    check(harness, &input, &pattern, raw, s, len)
                } else {
                    check(harness, &input, &pattern, &*pattern, s, len)
                }
            }
            Err(_) => Ok(()),
        });
        if let Err(error) = result {
            error.print(py);
            panic!("pattern={pattern:?} text={text:?} input={input:?}");
        }
    });
});

/// The nullable loop replay of one search, in byte offsets. It returns the
/// groups only if a nullable loop took part.
#[pyclass(unsendable)]
struct Replay {
    witness: LoopWitness,
    text: Vec<u8>,
    /// Whether matches must start on a character boundary.
    string: bool,
}

#[pymethods]
impl Replay {
    fn __call__(&mut self, start: usize, end: usize) -> Option<Vec<(isize, isize)>> {
        let (spans, participated) = self.witness.search(&self.text, start..end, self.string)?;
        participated.then(|| {
            spans
                .into_iter()
                .map(|s| s.map_or((-1, -1), |s| (s.start.cast_signed(), s.end.cast_signed())))
                .collect()
        })
    }
}

/// The names in `python.py` of the options that are set. Latin-1 is separate,
/// because it is an encoding.
fn flags(opts: Options) -> Vec<&'static str> {
    [
        ("ignore_case", opts.case_insensitive),
        ("dot_nl", opts.dot_nl),
        ("never_nl", opts.never_nl),
        ("literal", opts.literal),
        ("never_capture", opts.never_capture),
        ("posix_syntax", opts.posix_syntax),
        ("longest_match", opts.longest_match),
        ("perl_classes", opts.perl_classes),
        ("word_boundary", opts.word_boundary),
        ("one_line", opts.one_line),
    ]
    .into_iter()
    .filter_map(|(name, set)| set.then_some(name))
    .collect()
}

fn check<'py>(
    harness: &Bound<'py, PyModule>,
    input: &Input<'_>,
    pattern: &str,
    pat: impl IntoPyObject<'py>,
    text: impl IntoPyObject<'py> + AsRef<[u8]>,
    len: usize,
) -> PyResult<()> {
    let opts = input.options;
    let pair = harness.call_method1("compile_pair", (pat, flags(opts), opts.latin1))?;
    if pair.is_none() {
        return Ok(());
    }
    let (google, ours) = pair.extract::<(Bound<'_, PyAny>, Bound<'_, PyAny>)>()?;
    if google.is_instance_of::<PyBytes>() || ours.is_instance_of::<PyBytes>() {
        let error = |obj: &Bound<'_, PyAny>| {
            obj.cast::<PyBytes>()
                .map(|b| String::from_utf8_lossy(b.as_bytes()).into_owned())
                .ok()
        };
        let (google, ours) = (error(&google), error(&ours));
        assert!(
            expected_rejection(pattern, opts, google.as_deref(), ours.as_deref()),
            "compile {pattern:?} {opts:?}: google-re2={google:?} ru_re2={ours:?}"
        );
        return Ok(());
    }

    let method = match input.anchor {
        Anchor::Unanchored => "search",
        Anchor::Start => "match",
        Anchor::Both => "fullmatch",
    };
    let range = input.range(len);
    // Go isn't linked into this target, so a nullable loop needs the replay.
    let replay =
        differences::nullable_loop_priority(pattern, &opts, input.anchor).map(|witness| Replay {
            witness,
            text: text.as_ref().to_vec(),
            string: text.as_ref().len() != len,
        });
    let rewritten = if opts.latin1 || text.as_ref().is_ascii() {
        None
    } else {
        let rewrite = re2_unicode16::rewrite(pattern, &opts.into()).expect("both engines compiled");
        (!rewrite.is_identity()).then_some(rewrite.pattern)
    };
    harness.call_method1(
        "compare",
        (
            google,
            ours,
            text,
            method,
            range.start,
            range.end,
            replay,
            rewritten,
        ),
    )?;
    Ok(())
}

/// Compare acceptance, leaving error wording to the syntax target.
fn expected_rejection(
    pattern: &str,
    opts: Options,
    google: Option<&str>,
    ours: Option<&str>,
) -> bool {
    let verdict = google.map_or(Ok(()), Err);
    differences::limits(verdict, ours.map_or(Ok(()), Err))
        || ours.is_some_and(|error| {
            differences::rejects_any_byte(pattern, &opts, verdict, error)
                || (differences::go_error_before(pattern, pattern.len())
                    && (error.starts_with("invalid named capture group:")
                        || error.starts_with("invalid repetition size:")))
        })
}

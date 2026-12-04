//! Compile a pattern in RE2 and ru-re2 with equivalent options.
//! Check unexpected compilation results against Go and the compatibility
//! rules before comparing matches.

use ru_re2_test::BuildPair;
use std::fmt;
use std::ops::Range;

use crate::api::{Api, BytesApi, Str};
use crate::compare::same_groups;
use crate::differences;
use crate::go::{Go, undocumented, verdict_accepted};
use crate::input::{Anchor, Options};
use crate::unicode::Unicode16;
use crate::{capi, configure, cpp};

/// Returns RE2's options for `options`. All other options keep RE2's
/// defaults.
#[must_use]
pub fn re2_options(options: &Options) -> re2_oracle::Options {
    re2_oracle::Options {
        case_sensitive: !options.case_insensitive,
        dot_nl: options.dot_nl,
        never_nl: options.never_nl,
        never_capture: options.never_capture,
        literal: options.literal,
        latin1: options.latin1,
        posix_syntax: options.posix_syntax,
        longest_match: options.longest_match,
        perl_classes: options.perl_classes,
        word_boundary: options.word_boundary,
        one_line: options.one_line,
        ..re2_oracle::Options::default()
    }
}

#[must_use]
pub fn re2_anchor(anchor: Anchor) -> re2_oracle::Anchor {
    match anchor {
        Anchor::Unanchored => re2_oracle::Anchor::Unanchored,
        Anchor::Start => re2_oracle::Anchor::Start,
        Anchor::Both => re2_oracle::Anchor::Both,
    }
}

/// Bytes that are printed as a Rust byte string literal.
pub struct Shown<'a>(pub &'a [u8]);

impl fmt::Debug for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "b\"{}\"", self.0.escape_ascii())
    }
}

/// What a target compared. A disagreement message prints it, and it holds
/// enough to write a fixture that reproduces the disagreement.
pub struct Context<'a> {
    pub target: &'static str,
    pub options: Options,
    pub anchor: Anchor,
    pub range: Range<usize>,
    pub patterns: &'a [&'a str],
    pub text: &'a [u8],
    pub rewrite: Option<&'a [u8]>,
}

impl fmt::Debug for Context<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "target={}\toptions={:?}\tanchor={:?}\trange={:?}\tpatterns={:?}\ttext={:?}",
            self.target,
            self.options,
            self.anchor,
            self.range,
            self.patterns,
            Shown(self.text),
        )?;
        if let Some(rewrite) = self.rewrite {
            write!(f, "\trewrite={:?}", Shown(rewrite))?;
        }
        Ok(())
    }
}

impl Context<'_> {
    /// Returns this context with `text` in place of its text. It is used for
    /// the masked text of row 16 (`loose_utf8`), which reproduces a
    /// disagreement found on that text.
    #[must_use]
    pub fn with_text<'b>(&'b self, text: &'b [u8]) -> Context<'b> {
        Context {
            target: self.target,
            options: self.options,
            anchor: self.anchor,
            range: self.range.clone(),
            patterns: self.patterns,
            text,
            rewrite: self.rewrite,
        }
    }

    /// Reports a disagreement.
    ///
    /// # Panics
    ///
    /// Always panics. The message has what disagreed, each side's result and
    /// the input.
    #[track_caller]
    pub fn disagree(&self, kind: &str, re2: &dyn fmt::Debug, ours: &dyn fmt::Debug) -> ! {
        panic!("{kind}\tre2={re2:?}\tours={ours:?}\t{self:?}");
    }
}

/// A pattern compiled by RE2 and by ru-re2.
pub struct Compiled {
    pub re2: re2_oracle::Regex,
    /// The `bytes` type, or `bytes::longest` under `longest_match`.
    pub bytes: Box<dyn BytesApi>,
    /// The C ABI's regex, which runs on the `bytes` type's engine.
    pub capi: capi::Regex,
    /// The C++ wrapper's regex, which calls the C ABI.
    pub cpp: cpp::Cpp,
    /// `None` under `latin1`, which only the `bytes` type has. It is also
    /// `None` if only the `bytes` type compiled the pattern, which happens
    /// when the pattern reaches one of `regex`'s limits (row 3) in the `&str`
    /// type's program only.
    pub string: Option<Box<dyn Api<Rewrite = String>>>,
}

/// Compiles the type over bytes that `options` select.
///
/// # Errors
///
/// Returns ru-re2's error if it rejects the pattern.
pub fn build_bytes(pattern: &str, options: &Options) -> Result<Box<dyn BytesApi>, ru_re2::Error> {
    let mut builder = ru_re2::bytes::RegexBuilder::new(pattern);
    configure!(&mut builder, options, latin1);
    Ok(if options.longest_match {
        Box::new(builder.build_longest_pair()?)
    } else {
        Box::new(builder.build_pair()?)
    })
}

/// Compiles the type over `&str` that `options` select.
fn build_string(
    pattern: &str,
    options: &Options,
) -> Result<Box<dyn Api<Rewrite = String>>, ru_re2::Error> {
    let mut builder = ru_re2::RegexBuilder::new(pattern);
    configure!(&mut builder, options);
    Ok(if options.longest_match {
        Box::new(Str(builder.build_longest()?))
    } else {
        Box::new(Str(builder.build()?))
    })
}

fn unit<T, E: ToString>(result: &Result<T, E>) -> Result<(), String> {
    result.as_ref().map(|_| ()).map_err(ToString::to_string)
}

fn borrow(result: &Result<(), String>) -> Result<(), &str> {
    result.as_ref().copied().map_err(String::as_str)
}

/// Compare a compilation or set addition. The filters can explain an
/// error, never two different successful results (notably set indexes).
#[must_use]
pub fn compatible<T: PartialEq>(
    pattern: &str,
    options: &Options,
    go: &Go<'_>,
    re2: Result<T, &str>,
    ours: Result<T, &str>,
) -> bool {
    if let (Ok(expected), Ok(found)) = (&re2, &ours) {
        return expected == found;
    }
    let (re2, ours) = (re2.map(drop), ours.map(drop));
    verdict_accepted((pattern, options), re2, ours, || go.verdict())
        || differences::limits(re2, ours)
        || ours.is_err_and(|message| {
            differences::rejects_any_byte(pattern, options, re2, message)
                || differences::latin1_paren_message(pattern, options, re2, message)
        })
}

/// Checks compilation through the Rust string and byte APIs and the C ABI.
/// Compare diagnostics against RE2, using [`verdict_accepted`] and the
/// documented compatibility rules for discrepancies. Also check the C error
/// code and compare group metadata with the byte matcher.
///
/// # Panics
///
/// Panics if the results or the group metadata disagree in a way that no
/// compatibility rule explains.
#[must_use]
pub fn compile(context: &Context<'_>, unicode: &Unicode16<'_>, go: &Go<'_>) -> Option<Compiled> {
    let (pattern, options) = (unicode.pattern(), unicode.options());
    let re2 = re2_compile(unicode);
    let bytes = build_bytes(pattern, options);
    // The `&str` type does not support Latin-1.
    let string = (!options.latin1).then(|| build_string(pattern, options));
    let re2_result = re2.as_ref().map(|_| ()).map_err(re2_oracle::Error::message);
    let bytes_result = unit(&bytes);
    let accepted = |ours: Result<(), &str>| compatible(pattern, options, go, re2_result, ours);
    if !accepted(borrow(&bytes_result)) {
        let go = go.verdict();
        let note = undocumented(borrow(&bytes_result), &go);
        let kind = format!("compile\tgo={go:?}{note}");
        context.disagree(&kind, &re2_result, &bytes_result);
    }
    if let Some(string) = &string {
        let string_result = unit(string);
        if string_result != bytes_result && !accepted(borrow(&string_result)) {
            let go = go.verdict();
            let note = undocumented(borrow(&string_result), &go);
            let kind = format!("compile str\tre2={re2_result:?}\tgo={go:?}{note}");
            context.disagree(&kind, &bytes_result, &string_result);
        }
    }
    let capi = capi::Regex::new(&options.re2_pattern(pattern), options);
    let capi_result = capi
        .as_ref()
        .map(|_| ())
        .map_err(|(_, message)| message.as_str());
    if capi_result != borrow(&bytes_result) && !accepted(capi_result) {
        let kind = format!("compile C ABI\tre2={re2_result:?}");
        context.disagree(&kind, &bytes_result, &capi_result);
    }
    if let (Err(re2), Err(capi)) = (&re2, &capi)
        && re2.message() == capi.1
        && re2.code() != capi.0
    {
        context.disagree("C ABI error code", re2, capi);
    }
    let (Ok(re2), Ok(bytes), Ok(capi)) = (re2, bytes, capi) else {
        return None;
    };
    // Check the layout once, even if the text never matches.
    let count = re2.number_of_capturing_groups();
    let Some(width) = same_groups(count, bytes.groups(), options) else {
        context.disagree("capture count", &count, &bytes.groups());
    };
    let group_names = re2.capturing_group_names();
    let mut names = vec![None; width];
    if !options.never_capture {
        for (name, index) in &group_names {
            names[*index] = Some(name.as_str());
        }
    }
    assert_eq!(bytes.names(), names, "bytes names {context:?}");
    assert!(
        bytes.engine().group_names().eq(names.iter().copied()),
        "byte range groups {context:?}"
    );
    // RE2's name-to-index map has the leftmost group of a duplicate name.
    let by_name = re2.named_capturing_groups();
    let refers = |name: &str, index| by_name.contains(&(name.to_owned(), index));
    let names_with_targets: Vec<_> = (names.iter().enumerate())
        .map(|(index, name)| name.map(|name| (name, refers(name, index))))
        .collect();
    assert_eq!(capi.names(), names_with_targets, "C ABI names {context:?}");
    if let Some(Ok(string)) = &string {
        assert_eq!(string.groups(), bytes.groups(), "str count {context:?}");
        assert_eq!(string.names(), names, "str names {context:?}");
    }
    let cpp = cpp::Cpp::new(pattern, options);
    assert_eq!(cpp.groups(), bytes.groups(), "C++ count {context:?}");
    Some(Compiled {
        re2,
        bytes,
        capi,
        cpp,
        string: string.and_then(Result::ok),
    })
}

/// Compiles RE2's regex for `unicode`'s pattern and options.
///
/// # Errors
///
/// Returns RE2's error if it rejects the pattern.
pub fn re2_compile(unicode: &Unicode16<'_>) -> Result<re2_oracle::Regex, re2_oracle::Error> {
    let pattern = unicode.options().re2_pattern(unicode.pattern());
    re2_oracle::Regex::with_options(&pattern, &re2_options(unicode.options()))
}

/// RE2's fuzzer guard on program sizes (`re2/fuzzing/re2_fuzzer.cc:160-167`).
/// Returns true if either program is unavailable or too large to fuzz quickly.
#[must_use]
pub fn too_large(re2: &re2_oracle::Regex) -> bool {
    !(0..=9999).contains(&re2.program_size()) || !(0..=9999).contains(&re2.reverse_program_size())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_must_return_the_exact_index() {
        let options = Options::default();
        let go = Go::new("b", &options);
        assert!(compatible("b", &options, &go, Ok(1), Ok(1)));
        assert!(!compatible("b", &options, &go, Ok(1), Ok(0)));
    }
}

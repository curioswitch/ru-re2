// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Binary input format shared by the search, iteration, replacement, set
//! and Python targets. Use [`encode`] or [`encode_set`] to create a seed.
//!
//! The first five bytes encode options and a search range. All 16-bit
//! integers use little-endian byte order.
//!
//! | Bytes | Meaning |
//! |---|---|
//! | 0 | Option bits 0–4, anchor bits 5–6, and a flag in bit 7 to search through the end of the input |
//! | 1–2 | Start offset in the low 13 bits and option bits 5–7 above it |
//! | 3–4 | End offset in the low 13 bits and option bits 8–10 above it |
//!
//! [`Options::from_bits`] lists the options in order.
//!
//! Offsets wrap modulo `len + 1`, where `len` is the input length in bytes.
//! The smaller offset becomes the start. Anchor values 0 and 3 allow a
//! match anywhere, 1 anchors the start and 2 requires a full match.
//!
//! Each field starts with a 16-bit byte count. A truncated field consumes
//! the remaining bytes. Missing fields are empty.
//!
//! - `search`, `python` and `iter` read a pattern and input.
//! - `replace` also reads a replacement template.
//! - `set` reads a count byte before the fields, then `count % 8 + 1`
//!   patterns followed by the input.

use std::borrow::Cow;
use std::ops::Range;

/// Sets `options` on any of ru-re2's four builders. Passing the literal token
/// `latin1` as a third argument also sets `latin1`, which only the builders
/// over `&[u8]` have. `longest_match` is not a builder option. It selects the
/// type to build.
#[macro_export]
macro_rules! configure {
    ($builder:expr, $options:expr) => {{
        let options: &$crate::input::Options = $options;
        $builder
            .case_insensitive(options.case_insensitive)
            .dot_matches_new_line(options.dot_nl)
            .never_nl(options.never_nl)
            .literal(options.literal)
            .never_capture(options.never_capture)
            .posix_syntax(options.posix_syntax)
            .perl_classes(options.perl_classes)
            .word_boundary(options.word_boundary)
            .one_line(options.one_line)
    }};
    ($builder:expr, $options:expr, latin1) => {{
        let options: &$crate::input::Options = $options;
        $crate::configure!($builder, options).latin1(options.latin1)
    }};
}

/// The largest input the targets look at. RE2's own fuzzer uses the same
/// limit (`re2/fuzzing/re2_fuzzer.cc:244`).
pub const MAX_INPUT: usize = 4096;

/// The most patterns encoded by a set input.
pub const MAX_PATTERNS: usize = 8;

/// The bytes before the fields.
const HEADER_LEN: usize = 5;

/// Header bit 7: the range ends at the end of the text.
const WHOLE_END: u8 = 1 << 7;

/// The bits of each position that hold an offset. They cover [`MAX_INPUT`],
/// which leaves three bits of each position for options.
const POSITION_BITS: u32 = 13;
const POSITION: u16 = (1 << POSITION_BITS) - 1;
const _: () = assert!(MAX_INPUT <= POSITION as usize);

/// The RE2 options that the targets vary. All other options keep RE2's
/// defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "mirrors RE2::Options")]
pub struct Options {
    /// RE2's `case_sensitive = false`, called `case_insensitive` in ru-re2.
    pub case_insensitive: bool,
    /// RE2's `dot_nl`, called `dot_matches_new_line` in ru-re2.
    pub dot_nl: bool,
    pub never_nl: bool,
    pub literal: bool,
    pub never_capture: bool,
    pub posix_syntax: bool,
    /// Selects ru-re2's `longest` types.
    pub longest_match: bool,
    /// RE2's `encoding = Latin1`, called `latin1` in ru-re2's `bytes`
    /// builders.
    pub latin1: bool,
    /// This option and the two after it have an effect only under
    /// `posix_syntax`.
    pub perl_classes: bool,
    pub word_boundary: bool,
    pub one_line: bool,
}

impl Options {
    /// Decodes option bits 0-10, in the order of the fields above.
    #[must_use]
    pub fn from_bits(bits: u16) -> Self {
        let bit = |n: u8| bits & (1 << n) != 0;
        Self {
            case_insensitive: bit(0),
            dot_nl: bit(1),
            never_nl: bit(2),
            literal: bit(3),
            never_capture: bit(4),
            posix_syntax: bit(5),
            longest_match: bit(6),
            latin1: bit(7),
            perl_classes: bit(8),
            word_boundary: bit(9),
            one_line: bit(10),
        }
    }

    /// Whether `^` and `$` match at line boundaries without a flag. The
    /// `(?m)` flag is not available then.
    #[must_use]
    pub fn multi_line(self) -> bool {
        self.posix_syntax && !self.one_line
    }

    /// Returns the pattern that ru-re2 reads from the bytes of a pattern
    /// field. Under `latin1`, each byte is one character, as RE2 reads a
    /// Latin-1 pattern. Otherwise the bytes are read as UTF-8, and the result
    /// is `None` if they are not valid UTF-8.
    #[must_use]
    pub fn pattern(self, bytes: &[u8]) -> Option<Cow<'_, str>> {
        if self.latin1 && !bytes.is_ascii() {
            return Some(bytes.iter().map(|&byte| char::from(byte)).collect());
        }
        std::str::from_utf8(bytes).ok().map(Cow::Borrowed)
    }

    /// Returns the bytes that RE2 reads for ru-re2's `pattern`. This is the
    /// inverse of [`pattern`](Self::pattern).
    ///
    /// # Panics
    ///
    /// Panics under `latin1` if `pattern` has a character above U+00FF.
    #[must_use]
    pub fn re2_pattern(self, pattern: &str) -> Cow<'_, [u8]> {
        if !self.latin1 || pattern.is_ascii() {
            return Cow::Borrowed(pattern.as_bytes());
        }
        let byte = |c: char| u8::try_from(c).expect("a Latin-1 character");
        Cow::Owned(pattern.chars().map(byte).collect())
    }

    /// Encodes the options as option bits. This is the inverse of
    /// [`from_bits`](Self::from_bits).
    #[must_use]
    pub fn bits(self) -> u16 {
        [
            self.case_insensitive,
            self.dot_nl,
            self.never_nl,
            self.literal,
            self.never_capture,
            self.posix_syntax,
            self.longest_match,
            self.latin1,
            self.perl_classes,
            self.word_boundary,
            self.one_line,
        ]
        .into_iter()
        .enumerate()
        .fold(0, |bits, (n, set)| bits | (u16::from(set) << n))
    }
}

#[cfg(any(feature = "libfuzzer", feature = "python"))]
impl From<Options> for re2_unicode16::Options {
    fn from(options: Options) -> Self {
        Self {
            case_insensitive: options.case_insensitive,
            dot_nl: options.dot_nl,
            never_nl: options.never_nl,
            never_capture: options.never_capture,
            literal: options.literal,
        }
    }
}

pub use ru_re2::__re2::Anchor;
pub const ANCHORS: [Anchor; 3] = [Anchor::Unanchored, Anchor::Start, Anchor::Both];

/// A decoded input. It holds the header, and the fields are read in order.
#[derive(Clone, Debug)]
pub struct Input<'a> {
    pub options: Options,
    pub anchor: Anchor,
    startpos: u16,
    endpos: u16,
    whole_end: bool,
    rest: &'a [u8],
}

impl<'a> Input<'a> {
    /// Decodes the header. Returns `None` for an input over [`MAX_INPUT`].
    /// A header that is too short is padded with zeros.
    #[must_use]
    pub fn decode(data: &'a [u8]) -> Option<Self> {
        if data.len() > MAX_INPUT {
            return None;
        }
        let mut header = [0u8; HEADER_LEN];
        let header_len = data.len().min(HEADER_LEN);
        header[..header_len].copy_from_slice(&data[..header_len]);
        let startpos = u16::from_le_bytes([header[1], header[2]]);
        let endpos = u16::from_le_bytes([header[3], header[4]]);
        let options = u16::from(header[0] & 0x1F)
            | (startpos >> POSITION_BITS << 5)
            | (endpos >> POSITION_BITS << 8);
        Some(Self {
            options: Options::from_bits(options),
            anchor: match (header[0] >> 5) & 3 {
                1 => Anchor::Start,
                2 => Anchor::Both,
                _ => Anchor::Unanchored,
            },
            startpos: startpos & POSITION,
            endpos: endpos & POSITION,
            whole_end: header[0] & WHOLE_END != 0,
            rest: &data[header_len..],
        })
    }

    /// Returns the next length-prefixed field.
    pub fn field(&mut self) -> &'a [u8] {
        let Some((length, rest)) = self.rest.split_first_chunk::<2>() else {
            self.rest = &[];
            return &[];
        };
        let length = usize::from(u16::from_le_bytes(*length)).min(rest.len());
        let (field, rest) = rest.split_at(length);
        self.rest = rest;
        field
    }

    /// Returns the next byte, or 0 if there is none.
    pub fn byte(&mut self) -> u8 {
        let Some((&byte, rest)) = self.rest.split_first() else {
            return 0;
        };
        self.rest = rest;
        byte
    }

    /// Returns the ordered search range for an input of `len` bytes.
    /// Both offsets wrap modulo `len + 1`. Header bit 7 sets the end to `len`.
    #[must_use]
    pub fn range(&self, len: usize) -> Range<usize> {
        let position = |pos: u16| usize::from(pos) % (len + 1);
        let start = position(self.startpos);
        let end = if self.whole_end {
            len
        } else {
            position(self.endpos)
        };
        start.min(end)..start.max(end)
    }
}

/// Encodes an input that [`Input::decode`] reads back. It writes the header
/// for `options`, `anchor` and `range` (`None` for the whole text), then
/// `fields` with their lengths. A position over 8,191 saturates.
///
/// # Panics
///
/// Panics if a field is longer than `u16::MAX`.
#[must_use]
pub fn encode(
    options: Options,
    anchor: Anchor,
    range: Option<Range<usize>>,
    fields: &[&[u8]],
) -> Vec<u8> {
    let mut data = header(options, anchor, range).to_vec();
    for field in fields {
        write_field(&mut data, field);
    }
    data
}

/// The first [`HEADER_LEN`] bytes of the input: the options, the anchor and
/// the range, saturated as [`encode`] describes.
fn header(options: Options, anchor: Anchor, range: Option<Range<usize>>) -> [u8; HEADER_LEN] {
    let options = options.bits();
    let position = |pos: usize, options: u16| {
        let pos = u16::try_from(pos).map_or(POSITION, |pos| pos.min(POSITION));
        (pos | (options & 7) << POSITION_BITS).to_le_bytes()
    };
    let (whole_end, range) = match range {
        Some(range) => (0, range),
        None => (WHOLE_END, 0..0),
    };
    let anchor: u8 = match anchor {
        Anchor::Unanchored => 0,
        Anchor::Start => 1,
        Anchor::Both => 2,
    };
    let first = options.to_le_bytes()[0] & 0x1F | (anchor << 5) | whole_end;
    let start = position(range.start, options >> 5);
    let end = position(range.end, options >> 8);
    [first, start[0], start[1], end[0], end[1]]
}

/// Appends `field` to `data` with its length.
///
/// # Panics
///
/// Panics if `field` is longer than `u16::MAX`.
fn write_field(data: &mut Vec<u8>, field: &[u8]) {
    let length = u16::try_from(field.len()).expect("a field fits in u16");
    data.extend(length.to_le_bytes());
    data.extend_from_slice(field);
}

/// Encodes an input for the `set` target from `patterns` (1 to 8), `text`
/// and `options`.
///
/// # Panics
///
/// Panics if there are no patterns or more than 8.
#[must_use]
pub fn encode_set(options: Options, patterns: &[&[u8]], text: &[u8]) -> Vec<u8> {
    let count = patterns.len().checked_sub(1).expect("a pattern");
    assert!(count < MAX_PATTERNS, "at most 8 patterns");
    let mut data = header(options, Anchor::Unanchored, None).to_vec();
    data.push(u8::try_from(count).expect("checked above"));
    for field in patterns.iter().copied().chain([text]) {
        write_field(&mut data, field);
    }
    data
}

/// RE2's fuzzer guard (`re2/fuzzing/re2_fuzzer.cc:102-134`). Returns true if
/// `pattern` has more than 9 class atoms or more than one `\p` or `\P`.
/// The class atoms are `.`, `\p`, `\P`, `\d`, `\D`, `\s`, `\S`, `\w`, `\W`,
/// and `k`, `K`, `s`, `S`, which fold to three characters. Such patterns
/// waste time without adding coverage.
#[must_use]
pub fn too_expensive(pattern: &[u8]) -> bool {
    let (mut classes, mut unicode) = (0, 0);
    let mut bytes = pattern.iter();
    while let Some(&byte) = bytes.next() {
        if b".kKsS".contains(&byte) {
            classes += 1;
        }
        if byte != b'\\' {
            continue;
        }
        let Some(&escaped) = bytes.next() else { break };
        if b"pPdDsSwW".contains(&escaped) {
            classes += 1;
        }
        if b"pP".contains(&escaped) {
            unicode += 1;
        }
    }
    classes > 9 || unicode > 1
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::{Anchor, Input, Options, encode, encode_set, too_expensive};

    #[test]
    fn round_trips() {
        let options = Options {
            case_insensitive: true,
            never_capture: true,
            latin1: true,
            one_line: true,
            ..Options::default()
        };
        let data = encode(
            options,
            Anchor::Both,
            Some(Range { start: 3, end: 1 }),
            &[b"a+", b"", b"xyz"],
        );
        let mut input = Input::decode(&data).expect("small");
        assert_eq!(input.options, options);
        assert_eq!(input.anchor, Anchor::Both);
        assert_eq!(input.field(), b"a+");
        assert_eq!(input.field(), b"");
        assert_eq!(input.field(), b"xyz");
        assert_eq!(input.field(), b"");
        assert_eq!(input.range(5), 1..3);
        assert_eq!(input.range(2), 0..1);

        let data = encode(Options::default(), Anchor::Start, None, &[b"a"]);
        let input = Input::decode(&data).expect("small");
        assert_eq!(input.range(4), 0..4);
    }

    #[test]
    fn round_trips_every_option() {
        for bits in 0..1 << 11 {
            let options = Options::from_bits(bits);
            assert_eq!(options.bits(), bits);
            for position in [0, 4096, 8191, 8192, 100_000] {
                let range = Some(position..position);
                let data = encode(options, Anchor::Start, range, &[b"a"]);
                let mut input = Input::decode(&data).expect("small");
                assert_eq!(input.options, options);
                assert_eq!(input.anchor, Anchor::Start);
                let position = position.min(8191);
                assert_eq!(input.range(8191), position..position);
                assert_eq!(input.field(), b"a");
            }
        }
    }

    #[test]
    fn encodes_sets() {
        let options = Options {
            case_insensitive: true,
            ..Options::default()
        };
        let data = encode_set(options, &[b"a", b"bc"], b"x");
        let expected = [
            encode(options, Anchor::Unanchored, None, &[]),
            vec![1],
            vec![1, 0, b'a', 2, 0, b'b', b'c', 1, 0, b'x'],
        ]
        .concat();
        assert_eq!(data, expected);
        // The decoder reads the count byte after the header, then the fields.
        let mut input = Input::decode(&data).expect("small");
        assert_eq!(input.options, options);
        assert_eq!(input.byte(), 1);
        assert_eq!(input.field(), b"a");
        assert_eq!(input.field(), b"bc");
        assert_eq!(input.field(), b"x");
    }

    #[test]
    fn decodes_anything() {
        let mut input = Input::decode(&[0xFF, 1]).expect("small");
        assert_eq!(input.anchor, Anchor::Unanchored);
        assert_eq!(input.options.bits(), 0x1F);
        assert_eq!(input.field(), b"");
        assert_eq!(input.byte(), 0);
        let mut input = Input::decode(&[0, 0, 0, 0, 0, 9, 0, b'a', b'b']).expect("small");
        assert_eq!(input.field(), b"ab");
        // The high bits of the two positions are options.
        let input = Input::decode(&[0, 3, 0xA0, 2, 0x40]).expect("small");
        let options = Options {
            latin1: true,
            posix_syntax: true,
            word_boundary: true,
            ..Options::default()
        };
        assert_eq!(input.options, options);
        assert_eq!(input.range(9), 2..3);
        assert!(Input::decode(&[0; 4097]).is_none());
    }

    #[test]
    fn reads_latin1_patterns() {
        let latin1 = Options {
            latin1: true,
            ..Options::default()
        };
        assert!(matches!(
            latin1.pattern(b"a"),
            Some(std::borrow::Cow::Borrowed("a"))
        ));
        assert!(matches!(
            latin1.re2_pattern("a"),
            std::borrow::Cow::Borrowed(b"a")
        ));
        assert_eq!(
            latin1.pattern("é".as_bytes()).as_deref(),
            Some("\u{C3}\u{A9}")
        );
        assert_eq!(latin1.pattern(b"a\xE9").as_deref(), Some("a\u{E9}"));
        assert_eq!(latin1.re2_pattern("a\u{E9}").as_ref(), b"a\xE9");
        assert_eq!(Options::default().pattern(b"a\xE9"), None);
        assert_eq!(Options::default().re2_pattern("é").as_ref(), "é".as_bytes());
    }

    #[test]
    fn guards_like_re2() {
        assert!(!too_expensive(br"\pL\d"));
        assert!(too_expensive(br"\pL\PL"));
        assert!(too_expensive(b".........."));
        assert!(!too_expensive(b"........."));
        assert!(too_expensive(br"\w\w\w\w\w\d\d\d\d\s"));
    }
}

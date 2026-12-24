// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Preserve the context and capture semantics of the translated pattern in
//! both regex backends. Keep the original for nesting checks and size estimates.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use regex_automata::util::syntax;
use regex_syntax::ast::{self, AssertionKind, Ast, Flag, Flags, RepetitionKind, RepetitionRange};
use regex_syntax::hir::{Hir, Look};

/// A guard on an assertion adds a concatenation, group and alternation.
/// Check the input at the requested limit before allowing these extra levels.
pub(crate) const EXTRA_NESTING: u32 = 3;

/// Whether [`lower`] could change a translated pattern, judging only by its
/// text. The translator writes the assertion as `\B`, and a class that may be
/// empty as a negation or an intersection.
pub(super) fn may_lower(pattern: &str) -> bool {
    pattern.contains(r"\B") || pattern.contains("[^") || pattern.contains("&&")
}

/// Only revisit syntax when the HIR has a potentially splitting assertion
/// or an empty class. Leave literal text, escaped tokens and class items alone.
pub(super) fn lower(
    pattern: &str,
    hir: &Hir,
    syntax: syntax::Config,
) -> Result<Option<String>, Box<regex_syntax::Error>> {
    let props = hir.properties();
    if props.minimum_len().is_some_and(|len| len > 0) {
        return Ok(None);
    }
    let guard = syntax.get_utf8() && props.look_set().contains(Look::WordAsciiNegate);
    if !guard && props.minimum_len().is_some() {
        return Ok(None);
    }
    let ast = ast::parse::ParserBuilder::new()
        .nest_limit(syntax.get_nest_limit())
        .build()
        .parse(pattern)
        .map_err(|e| Box::new(e.into()))?;
    ast::visit(
        &ast,
        Lower {
            pattern,
            syntax,
            guard,
            loops: 0,
            parents: Vec::new(),
            output: String::new(),
            copied: 0,
        },
    )
}

// Only the compiler's zero-or-more path chooses its loop based on minimum length.
fn zero_or_more(ast: &Ast) -> bool {
    let Ast::Repetition(rep) = ast else {
        return false;
    };
    matches!(
        rep.op.kind,
        RepetitionKind::ZeroOrMore | RepetitionKind::Range(RepetitionRange::AtLeast(0))
    )
}

struct Lower<'p> {
    pattern: &'p str,
    syntax: syntax::Config,
    guard: bool,
    loops: usize,
    parents: Vec<syntax::Config>,
    output: String,
    copied: usize,
}

impl Lower<'_> {
    fn flags(&mut self, flags: &Flags) {
        if let Some(fold) = flags.flag_state(Flag::CaseInsensitive) {
            self.syntax = self.syntax.case_insensitive(fold);
        }
        if let Some(unicode) = flags.flag_state(Flag::Unicode) {
            self.syntax = self.syntax.unicode(unicode);
        }
    }

    fn replace(&mut self, span: &ast::Span, replacement: &str) {
        self.output
            .push_str(&self.pattern[self.copied..span.start.offset]);
        self.output.push_str(replacement);
        self.copied = span.end.offset;
    }
}

impl ast::Visitor for Lower<'_> {
    type Output = Option<String>;
    type Err = Box<regex_syntax::Error>;

    fn visit_pre(&mut self, ast: &Ast) -> Result<(), Self::Err> {
        if zero_or_more(ast) {
            self.loops += 1;
        }
        match ast {
            Ast::Group(group) => {
                self.parents.push(self.syntax);
                if let Some(flags) = group.flags() {
                    self.flags(flags);
                }
            }
            Ast::Flags(set) => self.flags(&set.flags),
            // The translator encloses every ASCII \B in (?-u:...). At a
            // UTF-8 boundary exactly one Unicode word assertion succeeds.
            // Inside a code point neither does. Enforce that here so an
            // earliest search cannot stop inside a character (regex#1425).
            Ast::Assertion(a) if self.guard && a.kind == AssertionKind::NotWordBoundary => {
                self.replace(&a.span, r"\B(?u:\b|\B)");
            }
            // An empty class poisons the minimum length of every enclosing
            // expression. That can change the order of capture updates in
            // a nested loop (regex#1432). A byte after the absolute end is
            // equally impossible but retains a positive consuming width.
            Ast::ClassBracketed(class) if self.loops > 0 => {
                let span = &class.span;
                let text = &self.pattern[span.start.offset..span.end.offset];
                if syntax::parse_with(text, &self.syntax)
                    .map_err(Box::new)?
                    .properties()
                    .minimum_len()
                    .is_none()
                {
                    self.replace(span, r"(?:\z0)");
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn visit_post(&mut self, ast: &Ast) -> Result<(), Self::Err> {
        if zero_or_more(ast) {
            self.loops -= 1;
        }
        if matches!(ast, Ast::Group(_)) {
            self.syntax = self.parents.pop().expect("entered this group");
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Self::Output, Self::Err> {
        if self.copied == 0 {
            return Ok(None);
        }
        self.output.push_str(&self.pattern[self.copied..]);
        Ok(Some(self.output))
    }
}

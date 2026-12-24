// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! RE2 syntax and the Unicode groups accepted by its parser.

pub(crate) mod group_name;
pub(crate) mod translate;
mod unicode_groups;

#[cfg(test)]
mod tests;

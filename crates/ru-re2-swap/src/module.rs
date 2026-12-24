// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Edits to `MODULE.bazel`.

use std::path::Path;

use crate::Result;

const MARKER: &str = "# Added by ru-re2-swap.";

/// The override that replaces a module with a local directory.
pub fn local_override(module: &str, directory: &Path) -> Result<String> {
    let path = directory
        .canonicalize()
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    let path = path
        .to_str()
        .ok_or_else(|| format!("{} is not UTF-8", path.display()))?;
    let path = if cfg!(windows) {
        // Bazel doesn't accept the prefix that `canonicalize` adds.
        path.trim_start_matches(r"\\?\").replace('\\', "/")
    } else {
        path.replace('\\', r"\\")
    };
    let path = path.replace('"', "\\\"");
    Ok(format!(
        "local_path_override(module_name = \"{module}\", path = \"{path}\")"
    ))
}

/// Appends the overrides, unless they are there already. Returns whether it
/// changed the text.
pub fn add_overrides(text: &mut String, overrides: &[String]) -> Result<bool> {
    if overrides
        .iter()
        .all(|wanted| text.lines().any(|line| line == wanted))
    {
        return Ok(false);
    }
    if text.lines().any(|line| line == MARKER) {
        return Err("MODULE.bazel already has overrides for a different ru-re2 checkout".into());
    }
    text.push_str(&["", MARKER, &overrides.join("\n"), ""].join("\n"));
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_are_added_once() {
        let overrides = ["one()".to_string(), "two()".to_string()];
        // The last line has no newline.
        let mut text = "module(name = \"app\")".to_string();
        assert!(add_overrides(&mut text, &overrides).unwrap());
        assert_eq!(
            text,
            "module(name = \"app\")\n# Added by ru-re2-swap.\none()\ntwo()\n"
        );
        let swapped = text.clone();
        assert!(!add_overrides(&mut text, &overrides).unwrap());
        assert_eq!(text, swapped);
    }

    #[test]
    fn overrides_for_another_checkout_are_rejected() {
        let mut text = String::new();
        add_overrides(&mut text, &["one()".to_string()]).unwrap();
        let swapped = text.clone();
        assert!(add_overrides(&mut text, &["other()".to_string()]).is_err());
        assert_eq!(text, swapped);
    }

    #[test]
    fn override_path_is_absolute() {
        let line = local_override("ru-re2", Path::new("src")).unwrap();
        let path = line
            .strip_prefix("local_path_override(module_name = \"ru-re2\", path = \"")
            .and_then(|rest| rest.strip_suffix("\")"))
            .unwrap();
        assert!(Path::new(path).is_absolute(), "{path}");
        assert!(path.ends_with("/crates/ru-re2-swap/src"), "{path}");
        assert!(!path.contains('\\'), "{path}");
    }

    #[test]
    fn missing_directory_is_rejected() {
        let error = local_override("re2", Path::new("missing")).unwrap_err();
        assert!(error.to_string().starts_with("missing: "), "{error}");
    }
}

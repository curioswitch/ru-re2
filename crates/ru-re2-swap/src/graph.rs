// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! Checks on the output of `bazel mod graph --output=json --verbose`.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::Result;

/// Checks that ru-re2 has replaced RE2 everywhere, and that this did not
/// change the version of `rules_rust` that the workspace asks for.
pub fn check(graph: &Value) -> Result {
    let mut re2 = selected(graph, "re2");
    re2.extend(selected(graph, "ru-re2"));
    if re2.is_empty() {
        return Err("the workspace does not depend on re2".into());
    }
    if re2 != BTreeSet::from(["re2@_", "ru-re2@_"]) {
        return Err(format!("expected only re2@_ and ru-re2@_, found {re2:?}").into());
    }

    if let Some(rust) = direct(graph, "rules_rust") {
        let requested = rust["originalVersion"]
            .as_str()
            .or_else(|| rust["version"].as_str())
            .unwrap_or_default();
        let rust = selected(graph, "rules_rust");
        if rust != BTreeSet::from([format!("rules_rust@{requested}").as_str()]) {
            return Err(
                format!("the workspace asks for rules_rust@{requested}, found {rust:?}").into(),
            );
        }
    }
    Ok(())
}

/// The root module's own dependency on a module.
pub fn direct<'a>(graph: &'a Value, name: &str) -> Option<&'a Value> {
    graph["dependencies"]
        .as_array()?
        .iter()
        .find(|module| module["name"] == name)
}

/// Every version of a module in the graph, as `name@version`. The version of
/// an overridden module is `_`.
fn selected<'a>(graph: &'a Value, name: &str) -> BTreeSet<&'a str> {
    let mut keys = BTreeSet::new();
    let mut pending = vec![graph];
    while let Some(value) = pending.pop() {
        if value["name"] == name {
            keys.extend(value["key"].as_str());
        }
        match value {
            Value::Array(values) => pending.extend(values),
            Value::Object(fields) => pending.extend(fields.values()),
            _ => {}
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The graph of a workspace that depends on re2 and on `other`.
    fn graph(re2: &str, other: &Value) -> Value {
        json!({
            "key": "<root>",
            "name": "app",
            "dependencies": [
                {
                    "key": re2,
                    "name": "re2",
                    "dependencies": [{
                        "key": "ru-re2@_",
                        "name": "ru-re2",
                        "dependencies": [{"key": "rules_rust@0.69.0", "name": "rules_rust"}],
                    }],
                },
                other,
            ],
        })
    }

    fn error(graph: &Value) -> String {
        check(graph).unwrap_err().to_string()
    }

    #[test]
    fn swapped_workspace_passes() {
        check(&graph("re2@_", &json!({"key": "zlib@1.3", "name": "zlib"}))).unwrap();
        let rust = json!({"key": "rules_rust@0.69.0", "name": "rules_rust", "version": "0.69.0"});
        check(&graph("re2@_", &rust)).unwrap();
    }

    #[test]
    fn remaining_re2_is_rejected() {
        let nested = json!({
            "key": "grpc@1.70.0",
            "name": "grpc",
            "indirectDependencies": [{"key": "re2@2024-07-02", "name": "re2"}],
        });
        assert!(error(&graph("re2@_", &nested)).contains("re2@2024-07-02"));
    }

    #[test]
    fn workspace_without_re2_is_rejected() {
        let graph = json!({"key": "<root>", "name": "app", "dependencies": []});
        assert_eq!(error(&graph), "the workspace does not depend on re2");
    }

    #[test]
    fn changed_rules_rust_is_rejected() {
        let rust = json!({
            "key": "rules_rust@0.69.0",
            "name": "rules_rust",
            "version": "0.69.0",
            "originalVersion": "0.60.0",
        });
        assert!(error(&graph("re2@_", &rust)).contains("asks for rules_rust@0.60.0"));
    }

    #[test]
    fn direct_ignores_indirect_dependencies() {
        let graph = graph("re2@_", &json!({"key": "zlib@1.3", "name": "zlib"}));
        assert!(direct(&graph, "re2").is_some());
        assert!(direct(&graph, "ru-re2").is_none());
    }
}

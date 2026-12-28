//! Checks the fixture against the engine it was copied from, when that is checked out beside this
//! repository.

use std::fs;
use std::path::Path;

use cogs_cli::contract::Contract;
use serde_json::Value;

#[test]
fn the_fixture_has_the_shape_of_the_engines_own_contract() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_folder = repository.join("../cogs-engine");
    let engine_file = engine_folder.join("cli.json");
    if !engine_file.exists() {
        return;
    }
    Contract::load(&engine_folder).unwrap();
    assert_eq!(
        shape_of(&repository.join("tests/fixtures/cli.json")),
        shape_of(&engine_file),
        "copy the engine's cli.json to tests/fixtures and check src/contract.rs still fits it"
    );
}

/// Every key in the file with the kind of value it holds, eg `cli.minimum: text`.
fn shape_of(file: &Path) -> Vec<String> {
    let document: Value = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    let mut shape = Vec::new();
    add_shape("", &document, &mut shape);
    shape.sort();
    shape.dedup();
    shape
}

fn add_shape(path: &str, value: &Value, shape: &mut Vec<String>) {
    let kind = match value {
        Value::Object(members) => {
            for (key, member) in members {
                add_shape(&format!("{path}.{key}"), member, shape);
            }
            "object"
        }
        Value::Array(items) => {
            for item in items {
                add_shape(&format!("{path}[]"), item, shape);
            }
            "list"
        }
        Value::String(_) => "text",
        Value::Number(_) => "number",
        Value::Bool(_) => "true or false",
        Value::Null => "null",
    };
    shape.push(format!("{path}: {kind}"));
}

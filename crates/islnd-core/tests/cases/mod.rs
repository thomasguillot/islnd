use serde_json::Value;

/// A list from addresses.json, which the TypeScript tests read too.
pub fn cases(list: &str) -> Vec<Value> {
    let all: Value = serde_json::from_str(include_str!("../addresses.json")).unwrap();
    all[list].as_array().unwrap().clone()
}

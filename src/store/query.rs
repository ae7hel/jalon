//! Small helpers over the Relate values: bound parameters and row cells.

use std::collections::BTreeMap;

use relate::Value;

pub type Params = BTreeMap<String, Value>;

pub fn params() -> Params {
    BTreeMap::new()
}

pub fn put_str(p: &mut Params, key: &str, value: &str) {
    p.insert(key.to_string(), Value::String(value.into()));
}

pub fn put_int(p: &mut Params, key: &str, value: i64) {
    p.insert(key.to_string(), Value::Int(value));
}

pub fn put_bool(p: &mut Params, key: &str, value: bool) {
    p.insert(key.to_string(), Value::Bool(value));
}

pub fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.to_string(),
        Value::Null => String::new(),
        Value::Int(i) => i.to_string(),
        Value::Bool(b) => b.to_string(),
        other => format!("{other:?}"),
    }
}

pub fn int(v: &Value) -> i64 {
    match v {
        Value::Int(i) => *i,
        Value::Float(f) => *f as i64,
        _ => 0,
    }
}

pub fn opt_int(v: &Value) -> Option<i64> {
    match v {
        Value::Null => None,
        other => Some(int(other)),
    }
}

pub fn boolean(v: &Value) -> bool {
    matches!(v, Value::Bool(true))
}

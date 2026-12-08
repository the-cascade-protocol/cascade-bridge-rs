use crate::term::{self, Term};
use serde_json::Value;
use serde_json_path::JsonPath;

const XSD: &str = "http://www.w3.org/2001/XMLSchema#";

/// Where a row reads, from the record's resource: a JSONPath (RFC 9535).
pub struct Path(JsonPath);

impl Path {
    pub fn parse(text: &str) -> Result<Path, String> {
        JsonPath::parse(text)
            .map(Path)
            .map_err(|error| format!("{text} is no JSONPath: {error}"))
    }

    /// Calls `found` with each value the path reaches from `from`, and its JSON Pointer from there.
    pub fn walk<'v>(&self, from: &'v Value, found: &mut dyn FnMut(&'v Value, &str)) {
        for located in self.0.query_located(from) {
            found(located.node(), &located.location().to_json_pointer());
        }
    }
}

/// A JSON string, whole number or boolean as the literal it is written as. An array, an object,
/// null and a number with a fraction give none.
pub fn literal(value: &Value) -> Option<Term> {
    match value {
        Value::String(written) => Some(term::text(written.as_str())),
        Value::Bool(truth) => Some(term::typed(truth.to_string(), format!("{XSD}boolean"))),
        Value::Number(number) if number.is_i64() || number.is_u64() => {
            Some(term::typed(number.to_string(), format!("{XSD}integer")))
        }
        _ => None,
    }
}

use crate::term::{self, Term};
use serde_json::Value;
use serde_json_path::JsonPath;

/// Where a row reads, from the record's resource: a JSONPath (RFC 9535), or, for an XML source,
/// a path written with slashes, which begins with no `$`.
pub struct Path(JsonPath);

impl Path {
    pub fn parse(text: &str) -> Result<Path, String> {
        let slashed = (!text.starts_with('$')).then(|| crate::xml::slashed(text));
        JsonPath::parse(slashed.as_deref().unwrap_or(text))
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

/// A JSON string, number or boolean as the text it is written as. An array, an object and null
/// give none.
pub fn literal(value: &Value) -> Option<Term> {
    match value {
        Value::String(written) => Some(term::text(written.as_str())),
        Value::Number(number) => Some(term::text(number.to_string())),
        Value::Bool(truth) => Some(term::text(truth.to_string())),
        _ => None,
    }
}

/// A member's name as a step of a JSON Pointer (RFC 6901): `~` written `~0` and `/` written `~1`.
pub(crate) fn pointer_step(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}

//! Checking a source document against the schema its format publishes. A caller asks for the
//! check; a conversion not asked for it does none of this, and an adapter made without its
//! schema's files holds nothing of it.
//!
//! What a document breaks is a finding at the place that breaks it, holding what the library
//! that checked it says of it. Every such finding has the one gap, `bridge:schemaRuleUnnamed`:
//! the rule is in the words, not in a name.

/// The gap of every finding of a source schema's check.
pub const RULE_BROKEN: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#schemaRuleUnnamed";

/// Something of the schema that a value breaks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broken {
    /// Where the value stands, a JSON Pointer from what was checked.
    pub at: String,
    /// What the library that checked it says.
    pub message: String,
}

#[cfg(feature = "json-schema")]
pub use json::JsonSchema;
#[cfg(feature = "xsd")]
pub use xsd::Xsd;

#[cfg(feature = "xsd")]
mod xsd;

#[cfg(feature = "json-schema")]
mod json {
    use super::{Broken, RULE_BROKEN};
    use crate::rule::{Finding, Record};
    use crate::term;
    use jsonschema::{Draft, Retrieve, Uri, Validator};
    use serde_json::Value;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    /// What the schema's one file is read as.
    const LOCATION: &str = "urn:cascade:source-schema";

    struct Read(Arc<Value>);

    impl Retrieve for Read {
        fn retrieve(
            &self,
            uri: &Uri<String>,
        ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
            if uri.as_str() == LOCATION {
                Ok((*self.0).clone())
            } else {
                Err(format!("{uri}: the schema is one file, and this is not in it").into())
            }
        }
    }

    /// A JSON Schema written in draft-06, in one file. `format` is not asserted. What a value
    /// breaks is reported as the `jsonschema` crate reports it: its message, at the value.
    pub struct JsonSchema {
        schema: Arc<Value>,
        /// The validator of each definition asked for so far, and of the whole schema under
        /// the empty name. One is made the first time a value is checked against it.
        validators: Mutex<HashMap<String, Arc<Validator>>>,
    }

    impl JsonSchema {
        pub fn read(text: &str) -> Result<JsonSchema, String> {
            let schema: Value = serde_json::from_str(text)
                .map_err(|error| format!("the source schema is not JSON: {error}"))?;
            let draft = schema.get("$schema").and_then(Value::as_str);
            if draft.is_some_and(|draft| !draft.contains("draft-06")) {
                return Err(format!(
                    "the source schema is written in {}; this converter checks against draft-06 \
                     of JSON Schema alone",
                    draft.unwrap_or_default()
                ));
            }
            Ok(JsonSchema {
                schema: Arc::new(schema),
                validators: Mutex::default(),
            })
        }

        /// Whether the schema defines something under this name.
        pub fn defines(&self, definition: &str) -> bool {
            self.schema
                .get("definitions")
                .and_then(|definitions| definitions.get(definition))
                .is_some()
        }

        fn validator(&self, definition: Option<&str>) -> Result<Arc<Validator>, String> {
            let name = definition.unwrap_or_default();
            let mut validators = self
                .validators
                .lock()
                .map_err(|_| "the source schema's validators are not to be had".to_owned())?;
            if let Some(validator) = validators.get(name) {
                return Ok(Arc::clone(validator));
            }
            let named = match definition {
                Some(definition) => format!(
                    "{LOCATION}#/definitions/{}",
                    definition.replace('~', "~0").replace('/', "~1")
                ),
                None => LOCATION.to_owned(),
            };
            let validator = jsonschema::options()
                .with_draft(Draft::Draft6)
                .should_validate_formats(false)
                .with_retriever(Read(Arc::clone(&self.schema)))
                .build(&serde_json::json!({ "$ref": named }))
                .map_err(|error| format!("the source schema, at {named}: {error}"))?;
            let validator = Arc::new(validator);
            validators.insert(name.to_owned(), Arc::clone(&validator));
            Ok(validator)
        }

        /// What a value breaks of the definition named, or of the whole schema where none is.
        pub fn broken(
            &self,
            definition: Option<&str>,
            value: &Value,
        ) -> Result<Vec<Broken>, String> {
            let validator = self.validator(definition)?;
            Ok(validator
                .iter_errors(value)
                .map(|error| Broken {
                    at: error.instance_path().as_str().to_owned(),
                    message: error.to_string(),
                })
                .collect())
        }
    }

    impl JsonSchema {
        /// The rules each record's resource breaks, as findings at the record: a resource is
        /// held to the definition named by its member `named_by` where the schema has one of
        /// that name, else to the whole schema.
        pub fn findings(&self, records: &[Record], named_by: &str) -> Result<Vec<Finding>, String> {
            let mut findings = Vec::new();
            for record in records {
                let definition = record
                    .resource
                    .get(named_by)
                    .and_then(Value::as_str)
                    .filter(|name| self.defines(name));
                for broken in self.broken(definition, record.resource)? {
                    findings.push(Finding {
                        gap: RULE_BROKEN.to_owned(),
                        record: record.selector.clone(),
                        at: format!("{}{}", record.step, broken.at),
                        value: Some(term::text(broken.message)),
                    });
                }
            }
            Ok(findings)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use serde_json::json;

        const SCHEMA: &str = r##"{
            "$schema": "http://json-schema.org/draft-06/schema#",
            "oneOf": [{ "$ref": "#/definitions/Item" }],
            "definitions": {
                "Item": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "parts": { "type": "array", "items": { "$ref": "#/definitions/Part" } }
                    },
                    "required": ["name"],
                    "additionalProperties": false
                },
                "Part": { "type": "object", "properties": { "size": { "minimum": 1 } } }
            }
        }"##;

        /// Where a value breaks the schema, each place once.
        fn places(definition: Option<&str>, value: Value) -> Vec<String> {
            let schema = JsonSchema::read(SCHEMA).expect("a schema");
            let broken = schema.broken(definition, &value).expect("a check");
            assert!(broken.iter().all(|broken| !broken.message.is_empty()));
            let mut places: Vec<String> = broken.into_iter().map(|broken| broken.at).collect();
            places.dedup();
            places
        }

        #[test]
        fn a_value_that_breaks_nothing_has_no_finding() {
            assert_eq!(places(Some("Item"), json!({ "name": "a" })), [""; 0]);
        }

        #[test]
        fn a_missing_member_is_reported_at_what_lacks_it() {
            assert_eq!(places(Some("Item"), json!({})), [""]);
        }

        #[test]
        fn a_value_of_the_wrong_type_is_reported_where_it_stands() {
            assert_eq!(places(Some("Item"), json!({ "name": 1 })), ["/name"]);
        }

        #[test]
        fn what_a_definition_referred_to_says_is_reported_at_the_value_it_is_about() {
            let value = json!({ "name": "a", "parts": [{ "size": 0 }] });
            assert_eq!(places(Some("Item"), value), ["/parts/0/size"]);
        }

        #[test]
        fn with_no_definition_named_the_whole_schema_is_what_a_value_is_held_to() {
            assert_eq!(places(None, json!({})), [""]);
        }

        #[test]
        fn a_schema_in_another_draft_is_refused() {
            let later = r#"{ "$schema": "http://json-schema.org/draft-07/schema#" }"#;
            assert!(JsonSchema::read(later).is_err());
        }
    }
}

// Draft-06 only, every validation keyword but `format`, which is not asserted. A
// keyword that applies subschemas is no finding of its own: the keyword that fails
// inside is, except that `anyOf`, `oneOf`, `not` and `contains` fail as themselves,
// and one whose subschema is `false` fails as itself where it stands. The
// `jsonschema` crate validates; this file reads the schema's files for it and
// names what it reports.
use super::{Schema, SchemaFinding};
use crate::error::{Error, Result};
use crate::json::{self, Node, Value};
use crate::resolver::Resolver;
use crate::terms::BRIDGE_SCHEMA_RULE_UNNAMED;
use jsonschema::error::ValidationErrorKind;
use jsonschema::{Draft, Retrieve, Uri, ValidationError, Validator};
use oxiri::Iri;
use std::collections::HashMap;

const DRAFT_06: &str = "http://json-schema.org/draft-06/schema";

const VALIDATION: &str =
    "https://datatracker.ietf.org/doc/html/draft-wright-json-schema-validation-01";

pub(crate) fn names_a_rule(body: &str) -> bool {
    body.starts_with(VALIDATION)
}

/// In the order of their sections, 6.1 onwards.
const KEYWORDS: [&str; 29] = [
    "multipleOf",
    "maximum",
    "exclusiveMaximum",
    "minimum",
    "exclusiveMinimum",
    "maxLength",
    "minLength",
    "pattern",
    "items",
    "additionalItems",
    "maxItems",
    "minItems",
    "uniqueItems",
    "contains",
    "maxProperties",
    "minProperties",
    "required",
    "properties",
    "patternProperties",
    "additionalProperties",
    "dependencies",
    "propertyNames",
    "enum",
    "const",
    "type",
    "allOf",
    "anyOf",
    "oneOf",
    "not",
];

/// Keywords that apply a subschema to a child of the instance they stand at.
const TO_A_CHILD: [&str; 6] = [
    "properties",
    "patternProperties",
    "additionalProperties",
    "items",
    "additionalItems",
    "propertyNames",
];

pub(crate) struct JsonSchema {
    /// By the IRI each was read at and by each `$id` in it, with the base that
    /// `$id` resolves against.
    documents: HashMap<String, (String, Node)>,
    root: String,
    validator: Validator,
}

struct Read(HashMap<String, serde_json::Value>);

impl Retrieve for Read {
    fn retrieve(
        &self,
        uri: &Uri<String>,
    ) -> std::result::Result<serde_json::Value, Box<dyn std::error::Error + Send + Sync>> {
        self.0
            .get(uri.as_str())
            .cloned()
            .ok_or_else(|| format!("{uri}: not in the package").into())
    }
}

fn body(keyword: Option<&str>) -> String {
    match keyword.and_then(|keyword| KEYWORDS.iter().position(|named| *named == keyword)) {
        Some(index) => format!("{VALIDATION}#section-6.{}", index + 1),
        None => BRIDGE_SCHEMA_RULE_UNNAMED.to_owned(),
    }
}

fn member<'a>(node: &'a Node, name: &str) -> Option<&'a Node> {
    match &node.value {
        Value::Object(members) => members
            .iter()
            .find(|(named, _)| named == name)
            .map(|(_, member)| member),
        _ => None,
    }
}

fn text(node: &Node) -> Option<&str> {
    match &node.value {
        Value::String(text) => Some(text),
        _ => None,
    }
}

fn without_fragment(iri: &str) -> &str {
    iri.split('#').next().unwrap_or(iri)
}

fn resolved(base: &str, reference: &str) -> Result<String> {
    let base = Iri::parse(base).map_err(|e| Error::adapter(format!("{base}: {e}")))?;
    Ok(base
        .resolve(reference)
        .map_err(|e| Error::adapter(format!("{base} names {reference}: {e}")))?
        .into_inner())
}

/// A subschema's `$id`, unless a `$ref` beside it has every other member ignored.
fn own_id(node: &Node) -> Option<&str> {
    if member(node, "$ref").is_some() {
        return None;
    }
    member(node, "$id").and_then(text)
}

/// Every object in the document, with the base its own `$id` and `$ref` resolve against.
fn objects<'a>(node: &'a Node, outer: String, into: &mut Vec<(String, &'a Node)>) -> Result<()> {
    let inner = match own_id(node) {
        Some(id) => without_fragment(&resolved(&outer, id)?).to_owned(),
        None => outer.clone(),
    };
    if matches!(node.value, Value::Object(_)) {
        into.push((outer, node));
    }
    for (_, child) in node.children() {
        objects(child, inner.clone(), into)?;
    }
    Ok(())
}

pub(crate) fn compile(iri: &str, resolver: &dyn Resolver) -> Result<JsonSchema> {
    let mut documents: HashMap<String, (String, Node)> = HashMap::new();
    let mut read = HashMap::new();
    let mut pending = vec![without_fragment(iri).to_owned()];
    while let Some(location) = pending.pop() {
        if documents.contains_key(&location) {
            continue;
        }
        let bytes = resolver.read(&location).map_err(|e| {
            e.reworded(|said| format!("{iri} names a schema this Bridge did not read: {said}"))
        })?;
        let node = json::decode(&bytes)
            .and_then(json::parse)
            .map_err(|e| Error::adapter(format!("{location}: {e}")))?;
        if let Some(draft) = member(&node, "$schema").and_then(text) {
            if without_fragment(draft) != DRAFT_06 {
                return Err(Error::adapter(format!(
                    "{location} is written in {draft}; this Bridge validates against draft-06 \
                     of JSON Schema alone"
                )));
            }
        }
        read.insert(
            location.clone(),
            serde_json::from_slice(&bytes)
                .map_err(|e| Error::adapter(format!("{location}: {e}")))?,
        );
        let mut scoped = Vec::new();
        objects(&node, location.clone(), &mut scoped)?;
        documents.insert(location.clone(), (location.clone(), node.clone()));
        for (outer, object) in scoped {
            if let Some(id) = own_id(object) {
                let identified = resolved(&outer, id)?;
                documents
                    .entry(without_fragment(&identified).to_owned())
                    .or_insert_with(|| (outer.clone(), object.clone()));
                if let Some((_, name)) = identified.split_once('#') {
                    if !name.is_empty() && !name.starts_with('/') {
                        documents.insert(identified.clone(), (outer.clone(), object.clone()));
                    }
                }
            }
            if let Some(reference) = member(object, "$ref").and_then(text) {
                pending.push(without_fragment(&resolved(&outer, reference)?).to_owned());
            }
        }
    }
    let validator = jsonschema::options()
        .with_draft(Draft::Draft6)
        .should_validate_formats(false)
        .with_retriever(Read(read))
        .build(&serde_json::json!({ "$ref": iri }))
        .map_err(|e| Error::adapter(format!("the source schema {iri}: {e}")))?;
    Ok(JsonSchema {
        documents,
        root: iri.to_owned(),
        validator,
    })
}

/// The keyword a failure is named by, and the JSON Pointer of the node it is reported at.
fn reported(error: &ValidationError<'_>) -> (Option<&'static str>, String) {
    let at = error.instance_path().as_str();
    if !matches!(error.kind(), ValidationErrorKind::FalseSchema) {
        let keyword = error.kind().keyword();
        return (
            KEYWORDS.iter().copied().find(|named| *named == keyword),
            at.to_owned(),
        );
    }
    let applicator = error
        .schema_path()
        .as_str()
        .rsplit('/')
        .find_map(|step| KEYWORDS.iter().copied().find(|named| *named == step));
    match applicator {
        Some(keyword) if TO_A_CHILD.contains(&keyword) => (
            Some(keyword),
            at.rsplit_once('/')
                .map_or(String::new(), |(parent, _)| parent.to_owned()),
        ),
        other => (other, at.to_owned()),
    }
}

impl JsonSchema {
    /// The IRI the schema was named by, and the document it names.
    pub(crate) fn named(&self) -> (&str, Option<&Node>) {
        let document = self
            .documents
            .get(without_fragment(&self.root))
            .map(|(_, document)| document);
        (&self.root, document)
    }
}

impl Schema for JsonSchema {
    fn errors(&self, text: &str) -> Result<Vec<SchemaFinding>> {
        let instance: serde_json::Value =
            serde_json::from_str(text).map_err(|e| Error::document(e.to_string()))?;
        let mut failures: Vec<(String, Option<&'static str>, String)> = self
            .validator
            .iter_errors(&instance)
            .map(|error| {
                let (keyword, at) = reported(&error);
                (at, keyword, error.schema_path().as_str().to_owned())
            })
            .collect();
        failures.sort();
        failures.dedup();
        Ok(failures
            .into_iter()
            .map(|(at, keyword, _)| SchemaFinding {
                body: body(keyword),
                within: (!at.is_empty()).then_some(at),
            })
            .collect())
    }

    fn json(&self) -> Option<&JsonSchema> {
        Some(self)
    }
}

#[cfg(test)]
mod tests;

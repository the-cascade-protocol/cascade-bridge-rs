use crate::json::{Node, Value};
use std::collections::HashMap;

/// Each type of a source schema by its name, read for its members and their types without
/// validating anything: of a JSON Schema, each key under `definitions`.
pub(crate) struct SchemaTypes {
    root: Defined,
    types: HashMap<String, Defined>,
    /// By type, each type derived from it.
    derived: HashMap<String, Vec<String>>,
    /// Whether the schema fixes the ids nodes state (a JSON Schema's `const`); an XML Schema
    /// does not.
    pub(crate) ids_in_schema: bool,
}

#[derive(Default)]
pub(crate) struct Defined {
    /// In the schema's order, each with the `definitions` key its `$ref` or its `items`' `$ref`
    /// reaches, else the JSON type it is written as.
    pub(crate) members: Vec<(String, Option<String>)>,
    fixed: Vec<(String, String)>,
    /// The `definitions` keys a `oneOf` chooses between.
    branches: Vec<String>,
    /// The type an XML Schema type is derived from.
    pub(crate) base: Option<String>,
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

fn text<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    match &member(node, name)?.value {
        Value::String(text) => Some(text),
        _ => None,
    }
}

fn defined_by(reference: &str) -> Option<&str> {
    let (_, fragment) = reference.split_once('#')?;
    fragment
        .strip_prefix("/definitions/")
        .filter(|key| !key.contains('/'))
}

fn reached(schema: &Node) -> Option<String> {
    let items = member(schema, "items");
    let reference = text(schema, "$ref").or_else(|| items.and_then(|items| text(items, "$ref")));
    if let Some(key) = reference.and_then(defined_by) {
        return Some(key.to_owned());
    }
    match text(schema, "type") {
        Some("array") => items.and_then(|items| text(items, "type")),
        written => written,
    }
    .map(str::to_owned)
}

fn defined(schema: &Node) -> Defined {
    let mut type_of = Defined::default();
    if let Some(Value::Object(properties)) = member(schema, "properties").map(|p| &p.value) {
        for (name, property) in properties {
            type_of.members.push((name.clone(), reached(property)));
            if let Some(fixed) = text(property, "const") {
                type_of.fixed.push((name.clone(), fixed.to_owned()));
            }
        }
    }
    if let Some(Value::Array(branches)) = member(schema, "oneOf").map(|o| &o.value) {
        type_of.branches = branches
            .iter()
            .filter_map(|branch| text(branch, "$ref").and_then(defined_by))
            .map(str::to_owned)
            .collect();
    }
    type_of
}

impl SchemaTypes {
    /// Types with no root and nothing fixed or chosen between, each perhaps derived from another:
    /// an XML Schema's.
    pub(crate) fn named(types: HashMap<String, Defined>) -> Self {
        let mut derived: HashMap<String, Vec<String>> = HashMap::new();
        for (key, defined) in &types {
            let mut base = defined.base.as_deref();
            let mut seen = Vec::new();
            while let Some(named) = base.filter(|named| !seen.contains(named)) {
                seen.push(named);
                derived
                    .entry(named.to_owned())
                    .or_default()
                    .push(key.clone());
                base = types.get(named).and_then(|defined| defined.base.as_deref());
            }
        }
        for keys in derived.values_mut() {
            keys.sort_unstable();
        }
        Self {
            root: Defined::default(),
            types,
            derived,
            ids_in_schema: false,
        }
    }

    /// The schema document named by `iri`, whose fragment, where it has one, names the root.
    pub(crate) fn of(iri: &str, document: &Node) -> Self {
        let mut types = HashMap::new();
        if let Some(Value::Object(definitions)) = member(document, "definitions").map(|d| &d.value)
        {
            for (key, schema) in definitions {
                types.insert(key.clone(), defined(schema));
            }
        }
        let root = match defined_by(iri).or_else(|| text(document, "$ref").and_then(defined_by)) {
            Some(key) => Defined {
                branches: vec![key.to_owned()],
                ..Defined::default()
            },
            None => defined(document),
        };
        Self {
            root,
            types,
            derived: HashMap::new(),
            ids_in_schema: true,
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Defined> {
        self.types.get(key)
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = (&str, &Defined)> {
        self.types
            .iter()
            .map(|(key, defined)| (key.as_str(), defined))
    }

    /// Each type derived from `of`, directly or through others.
    pub(crate) fn derived_from(&self, of: &str) -> &[String] {
        self.derived.get(of).map_or(&[], Vec::as_slice)
    }

    /// The type of the member `name` of a node of type `of`.
    pub(crate) fn member(&self, of: &str, name: &str) -> Option<&str> {
        self.types.get(of)?.member(name)
    }

    /// The type of a document's root.
    pub(crate) fn root(&self, node: &Node) -> Option<&str> {
        self.root.chosen(&self.types, node)
    }

    /// The type a node of type `of` is: `of`, or for a choice the branch whose fixed members the
    /// node holds.
    pub(crate) fn chosen<'a>(&'a self, of: &'a str, node: &Node) -> Option<&'a str> {
        match self.types.get(of) {
            Some(defined) if !defined.branches.is_empty() => defined.chosen(&self.types, node),
            _ => Some(of),
        }
    }
}

impl Defined {
    pub(crate) fn member(&self, name: &str) -> Option<&str> {
        self.members
            .iter()
            .find(|(named, _)| named == name)
            .and_then(|(_, type_of)| type_of.as_deref())
    }

    pub(crate) fn fixed(&self, name: &str) -> Option<&str> {
        self.fixed
            .iter()
            .find(|(named, _)| named == name)
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn branches(&self) -> &[String] {
        &self.branches
    }

    fn chosen<'a>(&'a self, types: &'a HashMap<String, Defined>, node: &Node) -> Option<&'a str> {
        if let [only] = self.branches.as_slice() {
            return Some(only);
        }
        self.branches
            .iter()
            .find(|branch| {
                types.get(branch.as_str()).is_some_and(|defined| {
                    !defined.fixed.is_empty()
                        && defined
                            .fixed
                            .iter()
                            .all(|(name, value)| text(node, name) == Some(value.as_str()))
                })
            })
            .map(String::as_str)
    }
}

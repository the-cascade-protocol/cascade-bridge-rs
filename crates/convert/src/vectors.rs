//! Runs a rule's vectors. A vector is one row, a small resource it reads, and exactly what the
//! row must write and refuse there. A second implementation of a rule is right when it passes
//! the rule's vectors.
//!
//! What is written is given one statement a line, as N-Triples with `record`, `version`,
//! `version#node` and `arrival` for what the converter names, and prefixed names for IRIs.

use crate::codes::CodeSystems;
use crate::convert::Names;
use crate::facts::{Facts, Supplied};
use crate::rule::{Ctx, Held, Index, Out, Record, Source};
use crate::table::{Make, RowFile};
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The name of the document every vector's resource is in.
const DOCUMENT: &str = "ni:///sha-256;document";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Vector {
    name: String,
    row: RowFile,
    /// The resource the row reads. Written as a string, it is JSON, for a number whose digits matter.
    given: Value,
    /// What the record stands in, where the rule asks: a Bundle entry.
    #[serde(default)]
    envelope: Value,
    /// What else the document holds, where the rule asks.
    #[serde(default)]
    held: Vec<HeldFile>,
    /// What the caller says of the document, as Turtle, where the rule asks.
    facts: Option<String>,
    #[serde(default)]
    writes: Vec<String>,
    #[serde(default)]
    findings: Vec<FindingFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HeldFile {
    at: String,
    #[serde(rename = "type")]
    resource_type: String,
    id: Option<String>,
    url: Option<String>,
    /// The resource held there, where the rule reads it.
    resource: Option<Value>,
}

#[derive(Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
struct FindingFile {
    at: String,
    gap: String,
    holding: Option<String>,
}

/// IRIs as prefixed names, and the converter's own names without their brackets.
fn compact(text: &str, prefixes: &[(&str, &str)]) -> String {
    let named = Regex::new(r"<(record|version(#[^>]*)?)>").expect("a regular expression");
    let mut text = named.replace_all(text, "$1").into_owned();
    for (prefix, namespace) in prefixes {
        let within = Regex::new(&format!("<{}([^>]*)>", regex::escape(namespace)))
            .expect("a regular expression");
        text = within
            .replace_all(&text, format!("{prefix}:$1"))
            .into_owned();
    }
    text
}

/// Runs each vector of a file. Gives how many there are and, for each that fails, what differs.
pub fn run(
    yaml: &str,
    prefixes: &[(&str, &str)],
    rule: &dyn Fn(&str) -> Option<Make>,
    codes: &CodeSystems,
) -> Result<(usize, Vec<String>), String> {
    let vectors: Vec<Vector> = serde_saphyr::from_str(yaml).map_err(|error| error.to_string())?;
    let mut failures = Vec::new();
    for vector in &vectors {
        let given = match &vector.given {
            Value::String(json) => crate::numbers::parse(json.as_bytes())
                .map_err(|error| format!("{}: {error}", vector.name))?,
            given => given.clone(),
        };
        let row = vector
            .row
            .made(&vector.name, &BTreeMap::new(), prefixes, rule)?;
        let record = Record {
            table: 0,
            name: "record".to_owned(),
            selector: "/entry/0".to_owned(),
            step: "/resource".to_owned(),
            envelope: &vector.envelope,
            resource: &given,
            place: "/entry/0".to_owned(),
            address: None,
        };
        let facts = Facts::read(
            vector.facts.as_deref().map(|turtle| Supplied {
                iri: "urn:example:facts",
                turtle,
            }),
            DOCUMENT,
        )?;
        let source = Source {
            name: DOCUMENT,
            facts: &facts,
        };
        let mut index = Index::default();
        for held in &vector.held {
            index.hold(Held {
                selector: held.at.clone(),
                resource_type: &held.resource_type,
                id: held.id.as_deref(),
                url: held.url.as_deref(),
                resource: held.resource.as_ref(),
            });
        }
        let ctx = Ctx {
            record: &record,
            index: &index,
            codes,
            source: &source,
        };
        let (mut statements, mut refused, mut not_built) =
            (Vec::new(), Vec::new(), BTreeMap::new());
        let mut out = Out {
            statements: &mut statements,
            findings: &mut refused,
            not_built: &mut not_built,
            record: &record,
            on: row.on,
            carried: &mut Vec::new(),
        };
        row.read(&given, &mut |value, pointer| {
            row.rule.apply(value, pointer, &ctx, &mut out)
        });

        let names = Names {
            record: "record",
            version: "version",
            arrival: "arrival",
            document: "document",
            place: "",
        };
        let written: BTreeSet<String> = statements
            .iter()
            .map(|statement| {
                let mut line = String::new();
                statement.write(&names, &mut line);
                compact(line.trim_end_matches(" .\n"), prefixes)
            })
            .collect();
        let expected: BTreeSet<String> = vector.writes.iter().cloned().collect();
        if written != expected {
            failures.push(format!(
                "{}: wrote {written:#?}, and the vector says {expected:#?}",
                vector.name
            ));
        }
        let mut found: Vec<FindingFile> = refused
            .iter()
            .map(|finding| FindingFile {
                at: finding.at.trim_start_matches("/resource").to_owned(),
                gap: compact(&format!("<{}>", finding.gap), prefixes),
                holding: finding
                    .value
                    .as_ref()
                    .map(|value| compact(&value.to_string(), prefixes)),
            })
            .collect();
        found.sort();
        let mut expected: Vec<&FindingFile> = vector.findings.iter().collect();
        expected.sort();
        if found.iter().collect::<Vec<_>>() != expected {
            failures.push(format!(
                "{}: refused {found:#?}, and the vector says {expected:#?}",
                vector.name
            ));
        }
        for what in not_built.keys() {
            failures.push(format!(
                "{}: asked for what is not built: {what}",
                vector.name
            ));
        }
    }
    Ok((vectors.len(), failures))
}

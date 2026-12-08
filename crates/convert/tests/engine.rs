//! What the converter does for every adapter, shown on a small one: a document is
//! `{ "items": [...] }`, each item a record of the kind its `kind` names, named
//! `urn:example:record:<place>` and standing at `/items/<place>`.

use cascade_convert::rules::shared;
use cascade_convert::{convert, ni_name, Adapter, CodeSystems, Index, Record, Table};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const PREFIXES: [(&str, &str); 1] = [("ex", "urn:example#")];
const SPECIALIZATION_OF: &str = "<http://www.w3.org/ns/prov#specializationOf>";

struct Small {
    tables: Vec<Table>,
    codes: CodeSystems,
}

impl Small {
    fn of(tables: &[&str]) -> Small {
        let files: Vec<String> = tables.iter().map(|table| (*table).to_owned()).collect();
        Small {
            tables: Table::load(&files, &PREFIXES, &shared).unwrap(),
            codes: CodeSystems::default(),
        }
    }
}

impl Adapter for Small {
    fn accepts(&self, document: &Value) -> bool {
        document.get("items").is_some()
    }

    fn records<'d>(
        &self,
        document: &'d Value,
        _: &str,
        _: &mut BTreeMap<String, usize>,
    ) -> (Vec<Record<'d>>, Index<'d>) {
        let items = document["items"].as_array().unwrap();
        let records = items.iter().enumerate().filter_map(|(place, item)| {
            let kind = item["kind"].as_str()?;
            let table = self
                .tables
                .iter()
                .position(|table| table.resource_type.as_deref() == Some(kind))?;
            Some(Record {
                table,
                name: format!("urn:example:record:{place}"),
                selector: format!("/items/{place}"),
                step: String::new(),
                envelope: item,
                resource: item,
            })
        });
        (records.collect(), Index::default())
    }

    fn tables(&self) -> &[Table] {
        &self.tables
    }

    fn codes(&self) -> &CodeSystems {
        &self.codes
    }
}

const THING: &str = "
kind: Thing
from: { resourceType: thing }
becomes: ex:Thing
rows:
  - { path: $.name, predicate: ex:name, rule: text }
  - { path: \"$.tags[*]\", predicate: ex:tag, rule: text }
  - { path: [$.first, $.second], predicate: ex:either, rule: text }
";

const ALL: &str = "
kind: all
from: {}
rows:
  - { path: $.id, predicate: ex:id, rule: text, on: record }
";

const REPORTED: &str = "
kind: Reported
from: { resourceType: reported }
rows:
  - { path: $.name, rule: not-carried, gap: ex:notARecord }
";

/// The graph of one document's items, its lines in order.
fn lines(adapter: &Small, items: Value) -> (String, Vec<String>) {
    let document = json!({ "items": items }).to_string();
    let converted = convert(document.as_bytes(), adapter).unwrap();
    let mut lines: Vec<String> = converted.graph.lines().map(str::to_owned).collect();
    lines.sort();
    (ni_name(document.as_bytes()), lines)
}

/// The name of a version whose content is these lines, the version written as a placeholder.
fn version_of(content: &[&str]) -> String {
    ni_name(
        content
            .iter()
            .map(|line| format!("{line}\n"))
            .collect::<String>()
            .as_bytes(),
    )
}

#[test]
fn a_version_is_named_by_its_content_its_lines_in_order_and_each_once() {
    let adapter = Small::of(&[THING]);
    let (_, graph) = lines(
        &adapter,
        json!([{ "kind": "thing", "name": "n", "tags": ["b", "a", "b"] }]),
    );
    let version = version_of(&[
        "<urn:cascade:this-version> <http://www.w3.org/ns/prov#specializationOf> <urn:example:record:0> .",
        "<urn:cascade:this-version> <urn:example#name> \"n\" .",
        "<urn:cascade:this-version> <urn:example#tag> \"a\" .",
        "<urn:cascade:this-version> <urn:example#tag> \"b\" .",
    ]);
    let about_the_version: Vec<&String> = graph
        .iter()
        .filter(|line| line.starts_with("<ni:"))
        .collect();
    assert_eq!(
        about_the_version,
        [
            &format!("<{version}> {SPECIALIZATION_OF} <urn:example:record:0> ."),
            &format!("<{version}> <urn:example#name> \"n\" ."),
            &format!("<{version}> <urn:example#tag> \"a\" ."),
            &format!("<{version}> <urn:example#tag> \"b\" ."),
        ]
    );
}

#[test]
fn every_record_is_given_its_class_and_how_its_version_arrived() {
    let adapter = Small::of(&[THING]);
    let (document, graph) = lines(&adapter, json!([{ "kind": "thing" }]));
    let version = version_of(&[
        "<urn:cascade:this-version> <http://www.w3.org/ns/prov#specializationOf> <urn:example:record:0> .",
    ]);
    let mut expected = vec![
        format!("<{version}> {SPECIALIZATION_OF} <urn:example:record:0> ."),
        "<urn:example:record:0> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <urn:example#Thing> .".to_owned(),
        format!("_:arrival0 <https://ns.cascadeprotocol.org/bridge/v1-draft#arrivedAs> <{version}> ."),
        format!("_:arrival0 <http://www.w3.org/ns/oa#hasSource> <{document}> ."),
        format!("_:arrival0 <http://www.w3.org/ns/prov#wasDerivedFrom> <{document}> ."),
        "_:arrival0 <http://www.w3.org/ns/prov#wasGeneratedBy> _:conversion .".to_owned(),
        "_:arrival0 <http://www.w3.org/ns/oa#hasSelector> _:selector0 .".to_owned(),
        "_:selector0 <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://www.w3.org/ns/oa#FragmentSelector> .".to_owned(),
        "_:selector0 <http://purl.org/dc/terms/conformsTo> <https://www.rfc-editor.org/rfc/rfc6901> .".to_owned(),
        "_:selector0 <http://www.w3.org/1999/02/22-rdf-syntax-ns#value> \"/items/0\" .".to_owned(),
    ];
    expected.sort();
    assert_eq!(graph, expected);
}

#[test]
fn the_rows_of_the_table_all_are_read_for_every_kind_of_record() {
    let other = THING.replace("Thing", "Other").replace("thing", "other");
    let adapter = Small::of(&[ALL, THING, &other]);
    let (_, graph) = lines(
        &adapter,
        json!([{ "kind": "thing", "id": "t" }, { "kind": "other", "id": "o" }]),
    );
    let ids: Vec<&String> = graph
        .iter()
        .filter(|line| line.contains("<urn:example#id>"))
        .collect();
    assert_eq!(
        ids,
        [
            "<urn:example:record:0> <urn:example#id> \"t\" .",
            "<urn:example:record:1> <urn:example#id> \"o\" ."
        ]
    );
}

#[test]
fn of_several_paths_only_the_first_that_reaches_a_value_is_read() {
    let adapter = Small::of(&[THING]);
    let (_, graph) = lines(
        &adapter,
        json!([{ "kind": "thing", "second": "2" }, { "kind": "thing", "first": "1", "second": "2" }]),
    );
    let read: Vec<&str> = graph
        .iter()
        .filter(|line| line.contains("<urn:example#either>"))
        .map(|line| line.rsplit_once("<urn:example#either> ").unwrap().1)
        .collect();
    assert_eq!(read.len(), 2);
    assert!(read.contains(&"\"2\" ."));
    assert!(read.contains(&"\"1\" ."));
}

#[test]
fn a_kind_with_no_class_is_no_record_and_its_rows_only_report() {
    let adapter = Small::of(&[ALL, REPORTED]);
    let document = json!({ "items": [{ "kind": "reported", "id": "r", "name": "n" }] }).to_string();
    let converted = convert(document.as_bytes(), &adapter).unwrap();
    assert_eq!(converted.graph, "");
    assert_eq!(converted.records, 0);
    let reported: Vec<(&str, &str, &str)> = converted
        .findings
        .iter()
        .map(|finding| {
            (
                finding.gap.as_str(),
                finding.record.as_str(),
                finding.at.as_str(),
            )
        })
        .collect();
    assert_eq!(reported, [("urn:example#notARecord", "/items/0", "/name")]);
}

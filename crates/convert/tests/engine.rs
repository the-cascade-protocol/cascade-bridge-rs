//! What the converter does for every adapter, shown on a small one: a document is
//! `{ "items": [...] }`, each item a record of the kind its `kind` names, standing at
//! `/items/<place>` and named `urn:example:record:<place>`, or by its `named` where it has one.

use cascade_convert::rules::shared;
use cascade_convert::{
    convert, convert_asking, ni_name, Adapter, Asked, CodeSystems, Index, NotCarried, Record,
    Release, Source, Supplied, Table,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const PREFIXES: [(&str, &str); 1] = [("ex", "urn:example#")];
const RDF_TYPE: &str = "<http://www.w3.org/1999/02/22-rdf-syntax-ns#type>";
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
        _: &Source,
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
                name: match item["named"].as_str() {
                    Some(named) => format!("urn:example:record:{named}"),
                    None => format!("urn:example:record:{place}"),
                },
                selector: format!("/items/{place}"),
                step: String::new(),
                envelope: item,
                resource: item,
                place: format!("/items/{place}"),
                address: item["served"].as_str().map(str::to_owned),
            })
        });
        (records.collect(), Index::default())
    }

    fn reads(&self) -> &[&str] {
        &["kind", "served", "named"]
    }

    fn called_by(&self) -> &[(&str, &str)] {
        &[("extra", "url")]
    }

    fn tables(&self) -> &[Table] {
        &self.tables
    }

    fn codes(&self) -> &CodeSystems {
        &self.codes
    }

    fn release(&self) -> Release {
        Release {
            label: "small".to_owned(),
            version: "1.2.3".to_owned(),
        }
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

/// The graph of one document's items, its lines in order, with each blank node the converter
/// makes written by what it is: `_:arrival`, `_:selector`, `_:import`, `_:association`, `_:plan`
/// and `_:agent`. For a document of one record.
fn lines(adapter: &Small, items: Value, facts: Option<&str>) -> (String, Vec<String>) {
    let document = json!({ "items": items }).to_string();
    let facts = facts.map(|turtle| Supplied {
        iri: "urn:example:facts",
        turtle,
    });
    let mut graph = convert(document.as_bytes(), adapter, facts).unwrap().graph;
    let object_of = |graph: &str, predicate: &str| {
        graph
            .lines()
            .find_map(|line| line.split_once(predicate))
            .map(|(_, object)| object.trim().trim_end_matches(" .").to_owned())
    };
    for (role, predicate) in [
        ("selector", "<http://www.w3.org/ns/oa#hasSelector>"),
        ("import", "<http://www.w3.org/ns/prov#wasGeneratedBy>"),
        (
            "association",
            "<http://www.w3.org/ns/prov#qualifiedAssociation>",
        ),
        ("plan", "<http://www.w3.org/ns/prov#hadPlan>"),
        ("agent", "<http://www.w3.org/ns/prov#agent>"),
    ] {
        if let Some(node) = object_of(&graph, predicate) {
            graph = graph.replace(&node, &format!("_:{role}"));
        }
    }
    let arrival = graph
        .lines()
        .find(|line| line.contains("#arrivedAs>"))
        .map(|line| line.split(' ').next().unwrap().to_owned());
    if let Some(arrival) = arrival {
        graph = graph.replace(&arrival, "_:arrival");
    }
    let mut lines: Vec<String> = graph.lines().map(str::to_owned).collect();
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

/// The lines about the record, its version and its arrival: not those about the document.
fn of_the_record(graph: Vec<String>) -> Vec<String> {
    let about = [
        "_:arrival ",
        "_:selector ",
        "<ni:///sha-256;",
        "<urn:example:record:",
    ];
    graph
        .into_iter()
        .filter(|line| {
            about.iter().any(|subject| line.starts_with(subject)) && !line.contains("#Entity>")
        })
        .collect()
}

#[test]
fn a_version_is_named_by_its_content_its_lines_in_order_and_each_once() {
    let adapter = Small::of(&[THING]);
    let (_, graph) = lines(
        &adapter,
        json!([{ "kind": "thing", "name": "n", "tags": ["b", "a", "b"] }]),
        None,
    );
    let version = version_of(&[
        "<urn:cascade:this-version> <http://www.w3.org/ns/prov#specializationOf> <urn:example:record:0> .",
        "<urn:cascade:this-version> <urn:example#name> \"n\" .",
        "<urn:cascade:this-version> <urn:example#tag> \"a\" .",
        "<urn:cascade:this-version> <urn:example#tag> \"b\" .",
    ]);
    let about_the_version: Vec<&String> = graph
        .iter()
        .filter(|line| line.starts_with(&format!("<{version}>")))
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
    let (document, graph) = lines(&adapter, json!([{ "kind": "thing" }]), None);
    let version = version_of(&[
        "<urn:cascade:this-version> <http://www.w3.org/ns/prov#specializationOf> <urn:example:record:0> .",
    ]);
    let mut expected = vec![
        format!("<{version}> {SPECIALIZATION_OF} <urn:example:record:0> ."),
        format!("<urn:example:record:0> {RDF_TYPE} <urn:example#Thing> ."),
        format!("_:arrival <https://ns.cascadeprotocol.org/bridge/v1-draft#arrivedAs> <{version}> ."),
        format!("_:arrival <http://www.w3.org/ns/oa#hasSource> <{document}> ."),
        format!("_:arrival <http://www.w3.org/ns/prov#wasDerivedFrom> <{document}> ."),
        "_:arrival <http://www.w3.org/ns/prov#wasGeneratedBy> _:import .".to_owned(),
        "_:arrival <http://www.w3.org/ns/oa#hasSelector> _:selector .".to_owned(),
        format!("_:selector {RDF_TYPE} <http://www.w3.org/ns/oa#FragmentSelector> ."),
        "_:selector <http://purl.org/dc/terms/conformsTo> <https://www.rfc-editor.org/rfc/rfc6901> ."
            .to_owned(),
        "_:selector <http://www.w3.org/1999/02/22-rdf-syntax-ns#value> \"/items/0\" .".to_owned(),
    ];
    expected.sort();
    assert_eq!(of_the_record(graph), expected);
}

#[test]
fn a_record_the_source_serves_is_given_its_address() {
    let adapter = Small::of(&[THING]);
    let (_, graph) = lines(
        &adapter,
        json!([{ "kind": "thing", "served": "https://example.org/things/1" }]),
        None,
    );
    assert!(graph.contains(
        &"<urn:example:record:0> <https://ns.cascadeprotocol.org/cascade#sourceUrl> <https://example.org/things/1> ."
            .to_owned()
    ));
}

#[test]
fn the_document_is_an_entity_the_conversion_used_under_the_adapters_release_and_this_software() {
    let adapter = Small::of(&[THING]);
    let (document, graph) = lines(&adapter, json!([{ "kind": "thing" }]), None);
    let about_the_document: Vec<String> = graph
        .into_iter()
        .filter(|line| {
            ["_:import ", "_:association ", "_:plan ", "_:agent "]
                .iter()
                .any(|subject| line.starts_with(subject))
                || line.contains("#Entity>")
        })
        .collect();
    let version = env!("CARGO_PKG_VERSION");
    let mut expected = vec![
        format!("<{document}> {RDF_TYPE} <http://www.w3.org/ns/prov#Entity> ."),
        format!("_:import {RDF_TYPE} <http://www.w3.org/ns/prov#Activity> ."),
        format!("_:import <http://www.w3.org/ns/prov#used> <{document}> ."),
        "_:import <http://www.w3.org/ns/prov#qualifiedAssociation> _:association .".to_owned(),
        "_:association <http://www.w3.org/ns/prov#hadPlan> _:plan .".to_owned(),
        "_:association <http://www.w3.org/ns/prov#agent> _:agent .".to_owned(),
        format!("_:plan {RDF_TYPE} <http://www.w3.org/ns/prov#Plan> ."),
        "_:plan <http://www.w3.org/2000/01/rdf-schema#label> \"small\" .".to_owned(),
        "_:plan <http://purl.org/pav/version> \"1.2.3\" .".to_owned(),
        format!("_:agent {RDF_TYPE} <http://www.w3.org/ns/prov#SoftwareAgent> ."),
        "_:agent <http://www.w3.org/2000/01/rdf-schema#label> \"Cascade Convert\" .".to_owned(),
        format!("_:agent <http://purl.org/pav/version> \"{version}\" ."),
    ];
    expected.sort();
    assert_eq!(about_the_document, expected);
}

#[test]
fn what_the_caller_says_of_the_document_and_the_import_is_written_about_them() {
    let adapter = Small::of(&[THING]);
    let facts = "
@prefix bridge: <https://ns.cascadeprotocol.org/bridge/v1-draft#> .
@prefix cascade: <https://ns.cascadeprotocol.org/cascade#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
bridge:thisDocument cascade:serverBaseUrl \"HTTPS://Shop.Example:443/r4/\" .
bridge:thisImport rdfs:label \"an export\" .
";
    let (document, graph) = lines(&adapter, json!([{ "kind": "thing" }]), Some(facts));
    assert!(graph.contains(&format!(
        "<{document}> <https://ns.cascadeprotocol.org/cascade#serverBaseUrl> \"https://shop.example/r4\" ."
    )));
    assert!(graph.contains(
        &"_:import <http://www.w3.org/2000/01/rdf-schema#label> \"an export\" .".to_owned()
    ));
}

#[test]
fn a_document_is_written_alike_byte_for_byte_every_time() {
    let adapter = Small::of(&[THING]);
    let document =
        json!({ "items": [{ "kind": "thing", "name": "n" }, { "kind": "thing" }] }).to_string();
    let once = convert(document.as_bytes(), &adapter, None).unwrap().graph;
    let again = convert(document.as_bytes(), &adapter, None).unwrap().graph;
    assert_eq!(once, again);
    assert!(once.contains("_:"));
}

#[test]
fn the_rows_of_the_table_all_are_read_for_every_kind_of_record() {
    let other = THING.replace("Thing", "Other").replace("thing", "other");
    let adapter = Small::of(&[ALL, THING, &other]);
    let document =
        json!({ "items": [{ "kind": "thing", "id": "t" }, { "kind": "other", "id": "o" }] })
            .to_string();
    let graph = convert(document.as_bytes(), &adapter, None).unwrap().graph;
    let mut ids: Vec<&str> = graph
        .lines()
        .filter(|line| line.contains("<urn:example#id>"))
        .collect();
    ids.sort_unstable();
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
    let document = json!({ "items": [
        { "kind": "thing", "second": "2" },
        { "kind": "thing", "first": "1", "second": "2" },
    ] })
    .to_string();
    let graph = convert(document.as_bytes(), &adapter, None).unwrap().graph;
    let mut read: Vec<&str> = graph
        .lines()
        .filter_map(|line| line.rsplit_once("<urn:example#either> "))
        .map(|(_, value)| value)
        .collect();
    read.sort_unstable();
    assert_eq!(read, ["\"1\" .", "\"2\" ."]);
}

#[test]
fn a_kind_with_no_class_is_no_record_and_its_rows_only_report() {
    let adapter = Small::of(&[ALL, REPORTED]);
    let document = json!({ "items": [{ "kind": "reported", "id": "r", "name": "n" }] }).to_string();
    let converted = convert(document.as_bytes(), &adapter, None).unwrap();
    assert_eq!(converted.records, 0);
    assert!(!converted.graph.contains("#arrivedAs>"));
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

const LABELLED: &str = "
kind: Labelled
from: { resourceType: labelled }
becomes: ex:Labelled
rows:
  - { path: $.what, predicate: ex:label, rule: label }
";

/// The places of a document's items no row carries.
fn not_carried(adapter: &Small, items: Value) -> Vec<(String, usize, String)> {
    let document = json!({ "items": items }).to_string();
    let asked = Asked {
        not_carried: true,
        ..Asked::default()
    };
    convert_asking(document.as_bytes(), adapter, None, asked)
        .unwrap()
        .not_carried
        .into_iter()
        .map(
            |NotCarried {
                 place,
                 count,
                 first,
             }| (place, count, first),
        )
        .collect()
}

#[test]
fn a_member_no_row_reads_is_not_carried_by_its_kind_and_member_names() {
    let adapter = Small::of(&[THING, ALL]);
    let items = json!([{ "kind": "thing", "id": "1", "name": "A", "colour": "red" }]);
    assert_eq!(
        not_carried(&adapter, items),
        [("thing/colour".to_owned(), 1, "/items/0/colour".to_owned())]
    );
}

#[test]
fn a_list_no_row_reads_counts_each_of_its_values_and_is_addressed_by_its_first() {
    let adapter = Small::of(&[THING, ALL]);
    let items = json!([{ "kind": "thing", "parts": [{ "size": 1 }, { "size": 2 }] }]);
    assert_eq!(
        not_carried(&adapter, items),
        [("thing/parts".to_owned(), 2, "/items/0/parts/0".to_owned())]
    );
}

#[test]
fn a_place_in_several_records_is_one_row_counting_them_all_addressed_by_the_first() {
    let adapter = Small::of(&[THING, ALL]);
    let items = json!([
        { "kind": "thing", "name": "A" },
        { "kind": "thing", "colour": "red" },
        { "kind": "thing", "colour": "blue" },
    ]);
    assert_eq!(
        not_carried(&adapter, items),
        [("thing/colour".to_owned(), 2, "/items/1/colour".to_owned())]
    );
}

#[test]
fn a_rule_that_names_what_it_reads_leaves_the_rest_of_its_value_not_carried() {
    let adapter = Small::of(&[LABELLED]);
    let what = json!({ "text": "A", "coding": [
        { "display": "a" },
        { "display": "b", "version": "2" },
    ] });
    assert_eq!(
        not_carried(&adapter, json!([{ "kind": "labelled", "what": what }])),
        [(
            "labelled/what/coding/version".to_owned(),
            1,
            "/items/0/what/coding/1/version".to_owned()
        )]
    );
}

#[test]
fn a_row_that_names_a_gap_and_no_predicate_carries_nothing() {
    let adapter = Small::of(&[REPORTED]);
    assert_eq!(
        not_carried(&adapter, json!([{ "kind": "reported", "name": "A" }])),
        [("reported/name".to_owned(), 1, "/items/0/name".to_owned())]
    );
}

#[test]
fn what_tells_a_kind_is_carried_and_the_rest_beside_it_is_not() {
    let told = "
kind: Told
from: { resourceType: told }
becomes: ex:Told
told_by: [shape/code]
rows: []
";
    let adapter = Small::of(&[told]);
    let shape = json!({ "code": "round", "label": "Round" });
    assert_eq!(
        not_carried(&adapter, json!([{ "kind": "told", "shape": shape }])),
        [(
            "told/shape/label".to_owned(),
            1,
            "/items/0/shape/label".to_owned()
        )]
    );
}

#[test]
fn an_item_of_a_list_the_adapter_names_is_called_by_its_own_text_where_it_has_it() {
    let adapter = Small::of(&[THING]);
    let extra = json!([{ "url": "urn:example:extra", "value": 1 }, { "value": 2 }]);
    assert_eq!(
        not_carried(&adapter, json!([{ "kind": "thing", "extra": extra }])),
        [
            ("thing/extra".to_owned(), 1, "/items/0/extra/1".to_owned()),
            (
                "urn:example:extra".to_owned(),
                1,
                "/items/0/extra/0".to_owned()
            ),
        ]
    );
}

#[test]
fn what_no_row_carries_is_worked_out_only_where_it_is_asked() {
    let adapter = Small::of(&[THING, ALL]);
    let document = json!({ "items": [{ "kind": "thing", "colour": "red" }] }).to_string();
    let converted = convert(document.as_bytes(), &adapter, None).unwrap();
    assert_eq!(converted.not_carried, []);
}

/// The versions a document's graph holds, and where it says a version was not kept, with the
/// version kept in its place.
fn versions(adapter: &Small, items: Value) -> (Vec<String>, Vec<(String, String)>) {
    let document = json!({ "items": items }).to_string();
    let converted = convert(document.as_bytes(), adapter, None).unwrap();
    let versions = converted
        .graph
        .lines()
        .filter_map(|line| line.split_once(&format!(" {SPECIALIZATION_OF} ")))
        .map(|(version, _)| version.trim_matches(['<', '>']).to_owned())
        .collect();
    let not_kept = converted
        .findings
        .into_iter()
        .filter(|finding| finding.gap.ends_with("#versionNotKept"))
        .map(|finding| {
            let kept = finding.value.expect("the kept version").to_string();
            (finding.record, kept.trim_matches(['<', '>']).to_owned())
        })
        .collect();
    (versions, not_kept)
}

#[test]
fn of_two_records_with_one_name_the_version_named_least_is_kept_and_the_other_reported_at_its_record(
) {
    let adapter = Small::of(&[THING]);
    let item = |name: &str| json!({ "kind": "thing", "named": "same", "name": name });
    let alone = |name: &str| versions(&adapter, json!([item(name)])).0.remove(0);
    let (one, other) = (alone("one"), alone("other"));
    let (least, dropped_at) = if one < other {
        (one, "/items/1")
    } else {
        (other, "/items/0")
    };
    let (kept, not_kept) = versions(&adapter, json!([item("one"), item("other")]));
    assert_eq!(kept, vec![least.clone()]);
    assert_eq!(not_kept, [(dropped_at.to_owned(), least.clone())]);
    // Whichever comes first in the document.
    let (kept, _) = versions(&adapter, json!([item("other"), item("one")]));
    assert_eq!(kept, [least]);
}

#[test]
fn of_two_records_with_one_name_and_one_version_the_first_is_kept() {
    let adapter = Small::of(&[THING]);
    let item = json!({ "kind": "thing", "named": "same", "name": "one" });
    let (kept, not_kept) = versions(&adapter, json!([item.clone(), item]));
    assert_eq!(kept.len(), 1);
    assert_eq!(not_kept, [("/items/1".to_owned(), kept[0].clone())]);
}

#[test]
fn a_record_whose_version_is_not_kept_leaves_the_records_after_it_as_they_were() {
    let adapter = Small::of(&[THING]);
    let item = |named: &str, name: &str| json!({ "kind": "thing", "named": named, "name": name });
    let with = versions(
        &adapter,
        json!([
            item("same", "one"),
            item("last", "x"),
            item("same", "other")
        ]),
    );
    let last = versions(&adapter, json!([item("last", "x")])).0.remove(0);
    assert_eq!(with.0.len(), 2);
    assert!(with.0.contains(&last));
    assert_eq!(with.1.len(), 1);
}

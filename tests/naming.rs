//! `ni_name` and `record_name`, on the vocabulary's own naming vectors (cascade-vocabulary,
//! tests/vectors/naming/manifest.ttl).

use cascade_convert::{
    convert, ni_name, record_name, Adapter, CodeSystems, Converted, Ctx, Index, Make, Merged,
    Object, Out, Params, Record, Release, Rule, Source, Subject, Table,
};
use oxrdf::{NamedOrBlankNode, Term, Triple};
use oxttl::TurtleParser;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const FROM_DOCUMENT: &str = "https://ns.cascadeprotocol.org/cascade#RecordFromDocumentNamingRule";
const CONTAINED: &str = "https://ns.cascadeprotocol.org/cascade#ContainedRecordNamingRule";
const DOCUMENT: &str = "ni:///sha-256;K96dQ7NMCx_qaokgjdYAocBi7_dSJVtKQmYSfWR4rRc";
const CONTAINER: &str = "urn:uuid:7435b3b8-2d93-8912-9d48-940c5870dc81";

#[test]
fn octets_are_named_by_their_sha_256_in_base64url_without_padding() {
    // The SHA-256 of "abc" is the first test vector of FIPS 180-2.
    assert_eq!(
        ni_name(b"abc"),
        "ni:///sha-256;ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0"
    );
}

#[test]
fn a_record_from_a_document_is_named_by_the_document_and_its_selector() {
    assert_eq!(
        record_name(FROM_DOCUMENT, &[DOCUMENT, "/entry/3"]),
        "urn:uuid:4404ca96-5724-8b33-a5b8-9ee8c40c53d1"
    );
}

#[test]
fn a_bar_in_an_input_is_escaped_so_two_splits_of_one_text_differ() {
    assert_eq!(
        record_name(FROM_DOCUMENT, &[DOCUMENT, "a|b"]),
        "urn:uuid:e4781240-2d1f-8eb6-94c0-0127fe578fef"
    );
    assert_eq!(
        record_name(FROM_DOCUMENT, &[&format!("{DOCUMENT}|a"), "b"]),
        "urn:uuid:608215e3-c82f-8360-be03-a82af1668f5a"
    );
}

#[test]
fn a_percent_is_escaped_first_so_a_written_escape_differs_from_a_bar() {
    assert_eq!(
        record_name(FROM_DOCUMENT, &[DOCUMENT, "a%7Cb"]),
        "urn:uuid:ddbdfd9c-e3d2-8fcb-a70e-3017c6bcba28"
    );
}

#[test]
fn a_contained_record_is_named_by_its_container_the_containers_version_and_its_id() {
    assert_eq!(
        record_name(CONTAINED, &[CONTAINER, "3", "r1"]),
        "urn:uuid:69f0ceda-f508-84a6-a393-9a2e67d62b11"
    );
    assert_eq!(
        record_name(CONTAINED, &[CONTAINER, "", "r1"]),
        "urn:uuid:8c53f9d3-783c-8a5b-a8a7-c303c43ffa40"
    );
    assert_eq!(
        record_name(CONTAINED, &[CONTAINER, "3", "r|1%"]),
        "urn:uuid:d113c40a-3c47-891f-8772-ba63a909ae6c"
    );
}

/// Every file of `folder`, by its path from `folder`.
fn files_of(folder: &Path, from: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_of(folder, &path, found);
        } else {
            found.push(path.strip_prefix(folder).unwrap().to_owned());
        }
    }
}

/// The vectors in `tests/naming/` are copies of the vocabulary's `tests/vectors/naming/` at the
/// commit `vocabulary-rev` names. CI checks that commit out and sets `CASCADE_VOCABULARY` to it;
/// a copy that differs from it fails here. Where the variable is not set, the check is not run.
#[test]
fn the_copies_of_the_vocabularys_naming_vectors_are_the_vocabularys_at_the_named_commit() {
    let ours = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/naming");
    let rev = std::fs::read_to_string(ours.join("vocabulary-rev")).unwrap();
    let rev = rev.trim();
    assert_eq!(rev.len(), 40, "vocabulary-rev holds a full commit hash");
    let Some(vocabulary) = std::env::var_os("CASCADE_VOCABULARY") else {
        eprintln!("CASCADE_VOCABULARY is not set: the copies were not compared with {rev}");
        return;
    };
    let theirs = Path::new(&vocabulary).join("tests/vectors/naming");
    let mut copies = Vec::new();
    files_of(&ours, &ours, &mut copies);
    copies.retain(|path| path != Path::new("vocabulary-rev"));
    assert!(!copies.is_empty());
    let drifted: Vec<String> = copies
        .iter()
        .filter(|path| {
            std::fs::read(ours.join(path)).unwrap()
                != std::fs::read(theirs.join(path)).unwrap_or_default()
        })
        .map(|path| path.display().to_string())
        .collect();
    assert!(
        drifted.is_empty(),
        "tests/naming differs from the vocabulary's tests/vectors/naming at {rev}: {}",
        drifted.join(", ")
    );
}

const RECORD: &str = "urn:uuid:7d3b2c1a-5e4f-8a60-9b7c-2f1e0d9c8b7a";
const THIS_VERSION: &str = "urn:cascade:this-version";
const SPECIALIZATION_OF: &str = "http://www.w3.org/ns/prov#specializationOf";
const NESTED_NODE_RULE: &str = "https://ns.cascadeprotocol.org/cascade#NestedNodeNamingRule";
const BRIDGE: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#";
const MANIFEST: &str = "http://www.w3.org/2001/sw/DataAccess/tests/test-manifest#";

/// A rule of this file's own: its value is the N-Triples of a version, written as an adapter
/// hands it over: the version `urn:cascade:this-version`, each node a blank node whose label is
/// a key local to the arrival. The rule writes each as the converter is given it.
struct Replay;

impl Replay {
    fn make(_: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(Replay))
    }
}

impl Rule for Replay {
    fn apply<'t>(&'t self, value: &Value, _: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let text = value.as_str().expect("the version's N-Triples");
        for triple in TurtleParser::new().for_slice(text) {
            let triple = triple.expect("N-Triples");
            let subject = match &triple.subject {
                NamedOrBlankNode::NamedNode(node) if node.as_str() == THIS_VERSION => {
                    Subject::Version
                }
                NamedOrBlankNode::BlankNode(node) => Subject::Node(node.as_str().to_owned()),
                other => panic!("{other} is no version and no node"),
            };
            if matches!(subject, Subject::Version) && triple.predicate.as_str() == SPECIALIZATION_OF
            {
                continue;
            }
            let predicate: &'static str =
                Box::leak(triple.predicate.into_string().into_boxed_str());
            let object = match triple.object {
                Term::BlankNode(node) => Object::Node(node.as_str().to_owned()),
                term => Object::Term(term),
            };
            out.write_on(subject, predicate, object);
        }
    }
}

fn rules(name: &str) -> Option<Make> {
    match name {
        "replay" => Some(Replay::make as Make),
        shared => cascade_convert::rules::shared(shared),
    }
}

const VERSION: &str = "
kind: Version
from: { type: version }
becomes: ex:Version
rows:
  - { path: $.nt, rule: replay }
";

struct Replayed {
    tables: Vec<Table>,
    codes: CodeSystems,
}

impl Adapter for Replayed {
    fn accepts(&self, document: &Value) -> bool {
        document.get("items").is_some()
    }

    fn records<'d>(&self, document: &'d Value, _: &Source) -> (Vec<Record<'d>>, Index<'d>) {
        let record = Record {
            table: 0,
            name: RECORD.to_owned(),
            selector: "/items/0".to_owned(),
            step: String::new(),
            envelope: &document["items"][0],
            resource: &document["items"][0],
            place: "/items/0".to_owned(),
            address: None,
        };
        (vec![record], Index::default())
    }

    fn tables(&self) -> &[Table] {
        &self.tables
    }

    fn codes(&self) -> &CodeSystems {
        &self.codes
    }

    fn release(&self) -> Release {
        Release {
            label: "replayed".to_owned(),
            version: "1".to_owned(),
        }
    }
}

/// The version of one record, given as N-Triples, converted.
fn converted(nt: &str) -> Result<Converted, String> {
    let adapter = Replayed {
        tables: Table::load(&[VERSION.to_owned()], &[("ex", "urn:example#")], &rules).unwrap(),
        codes: CodeSystems::default(),
    };
    let document = json!({ "items": [{ "kind": "version", "nt": nt }] }).to_string();
    convert(document.as_bytes(), &adapter, None)
}

/// The version's name, and the lines of the graph about it and the nodes under it, the version
/// written `urn:cascade:this-version` and in code point order, as the vocabulary's `.nq` files
/// hold them.
fn version_of(graph: &str) -> (String, Vec<String>) {
    let said = format!("> <{SPECIALIZATION_OF}> <{RECORD}> .");
    let version = graph
        .lines()
        .find_map(|line| line.strip_suffix(said.as_str())?.strip_prefix('<'))
        .expect("the graph holds one version of the record");
    let (whole, node) = (format!("<{version}>"), format!("<{version}#"));
    let mut lines: Vec<String> = graph
        .lines()
        .filter(|line| line.starts_with(&whole) || line.starts_with(&node))
        .map(|line| line.replace(version, THIS_VERSION))
        .collect();
    lines.sort_unstable();
    (version.to_owned(), lines)
}

/// One of the vocabulary's vectors of `cascade:NestedNodeNamingRule`.
struct Vector {
    name: String,
    input: String,
    name_of_version: String,
    canonical: String,
}

fn node_vectors() -> Vec<Vector> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/naming");
    let manifest = std::fs::read_to_string(folder.join("manifest.ttl")).unwrap();
    let triples: Vec<Triple> = TurtleParser::new()
        .with_base_iri("file:///")
        .unwrap()
        .for_slice(&manifest)
        .map(|triple| triple.unwrap())
        .collect();
    let one = |subject: &NamedOrBlankNode, predicate: &str| -> Term {
        let mut found = triples
            .iter()
            .filter(|triple| triple.subject == *subject && triple.predicate.as_str() == predicate)
            .map(|triple| triple.object.clone());
        let term = found
            .next()
            .unwrap_or_else(|| panic!("{subject} has no {predicate}"));
        assert!(found.next().is_none(), "{subject} has two {predicate}");
        term
    };
    let inside = |term: Term| match term {
        Term::BlankNode(node) => NamedOrBlankNode::BlankNode(node),
        other => panic!("{other} is no node"),
    };
    let text_of = |folder: &Path, term: Term| match term {
        Term::NamedNode(iri) => {
            std::fs::read_to_string(folder.join(iri.as_str().strip_prefix("file:///").unwrap()))
                .unwrap()
        }
        other => panic!("{other} is no file"),
    };
    let rule = format!("<{NESTED_NODE_RULE}>");
    let mut vectors = Vec::new();
    for triple in &triples {
        let named = triple.predicate.as_str() == format!("{BRIDGE}namingRule");
        if !named || triple.object.to_string() != rule {
            continue;
        }
        let entry = &triple.subject;
        let action = inside(one(entry, &format!("{MANIFEST}action")));
        let result = inside(one(entry, &format!("{MANIFEST}result")));
        let Term::NamedNode(expected) = one(&result, &format!("{BRIDGE}expectedName")) else {
            panic!("an expected name is an IRI");
        };
        let Term::Literal(name) = one(entry, &format!("{MANIFEST}name")) else {
            panic!("a name is a literal");
        };
        vectors.push(Vector {
            name: name.value().to_owned(),
            input: text_of(&folder, one(&action, &format!("{BRIDGE}input"))),
            name_of_version: expected.into_string(),
            canonical: text_of(&folder, one(&result, &format!("{BRIDGE}canonicalContent"))),
        });
    }
    vectors.sort_by(|one, other| one.name.cmp(&other.name));
    vectors
}

fn named(vector: &str) -> (String, Vec<String>) {
    let vector = node_vectors()
        .into_iter()
        .find(|known| known.name == vector)
        .unwrap_or_else(|| panic!("the vocabulary has no vector {vector}"));
    version_of(&converted(&vector.input).unwrap().graph)
}

#[test]
fn each_node_vector_of_the_vocabulary_gives_its_version_and_every_node_its_name() {
    let vectors = node_vectors();
    assert_eq!(vectors.len(), 8);
    let mut failures = Vec::new();
    for vector in &vectors {
        let (version, lines) = version_of(&converted(&vector.input).unwrap().graph);
        let mut expected: Vec<String> = vector.canonical.lines().map(str::to_owned).collect();
        expected.sort_unstable();
        if version != vector.name_of_version {
            failures.push(format!(
                "{}: the version is {version}, not {}",
                vector.name, vector.name_of_version
            ));
        }
        if lines != expected {
            failures.push(format!(
                "{}: wrote\n{}\nnot\n{}",
                vector.name,
                lines.join("\n"),
                expected.join("\n")
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn a_taper_listed_in_either_order_is_one_version() {
    let (first, _) = named("node-reordered-pair-in-order");
    let (second, _) = named("node-reordered-pair-reversed");
    assert_eq!(first, second);
}

#[test]
fn identical_siblings_are_one_node() {
    let (version, lines) = named("node-identical-siblings");
    let (alone, one_only) = named("node-one-dosage");
    assert_eq!(version, alone);
    assert_eq!(lines, one_only);
}

#[test]
fn equal_children_under_two_parents_are_two_nodes_of_two_names() {
    let (_, lines) = named("node-equal-children-under-two-parents");
    let quantities = lines.iter().filter(|line| line.contains("#decimalValue"));
    assert_eq!(quantities.count(), 2);
}

const CASCADE: &str = "https://ns.cascadeprotocol.org/cascade#";

/// A line of N-Triples of a version's: `subject` and `object` as they are written there.
fn line(subject: &str, predicate: &str, object: &str) -> String {
    format!("{subject} <{CASCADE}{predicate}> {object} .\n")
}

/// A dosage under the key `key` and a dose quantity of one tablet under it, with `extra` lines.
fn dosage(key: &str, per_day: u32) -> String {
    let quantity = format!("_:{key}Quantity");
    [
        line(THIS_VERSION_NODE, "structuredDosage", &format!("_:{key}")),
        line(
            &format!("_:{key}"),
            "dosageRepeatFrequency",
            &format!("\"{per_day}\"^^<http://www.w3.org/2001/XMLSchema#integer>"),
        ),
        line(&format!("_:{key}"), "dosageDoseQuantity", &quantity),
        line(&quantity, "unitText", "\"tablet\""),
    ]
    .concat()
}

const THIS_VERSION_NODE: &str = "<urn:cascade:this-version>";

fn names_of(graph: &str) -> Vec<String> {
    let (version, lines) = version_of(graph);
    let node = format!("{THIS_VERSION}#");
    let mut names: Vec<String> = lines
        .iter()
        .flat_map(|line| line.split(['<', '>']))
        .filter_map(|part| part.strip_prefix(node.as_str()))
        .map(|name| name.to_owned())
        .collect();
    names.sort_unstable();
    names.dedup();
    assert!(version.starts_with("ni:///sha-256;"));
    names
}

#[test]
fn identical_siblings_are_reported_as_merged_by_the_keys_the_adapter_gave_and_not_again_for_their_quantity(
) {
    let converted = converted(&[dosage("first", 1), dosage("second", 1)].concat()).unwrap();
    assert_eq!(
        converted.merged,
        [Merged {
            record: "/items/0".to_owned(),
            link: format!("{CASCADE}structuredDosage"),
            merged: "second".to_owned(),
            kept: "first".to_owned(),
        }]
    );
}

#[test]
fn the_sibling_listed_first_is_the_one_kept_whatever_its_key() {
    let converted = converted(&[dosage("z", 1), dosage("a", 1)].concat()).unwrap();
    assert_eq!(converted.merged.len(), 1);
    assert_eq!(
        (&*converted.merged[0].merged, &*converted.merged[0].kept),
        ("a", "z")
    );
}

#[test]
fn three_identical_siblings_are_two_merges_into_the_first() {
    let all = [dosage("a", 1), dosage("b", 1), dosage("c", 1)].concat();
    let converted = converted(&all).unwrap();
    let merges: Vec<(&str, &str)> = converted
        .merged
        .iter()
        .map(|merge| (&*merge.merged, &*merge.kept))
        .collect();
    assert_eq!(merges, [("b", "a"), ("c", "a")]);
    assert_eq!(names_of(&converted.graph).len(), 2);
}

#[test]
fn siblings_that_differ_are_no_merge_and_a_node_written_twice_under_one_key_is_no_merge() {
    let differ = converted(&[dosage("a", 1), dosage("b", 2)].concat()).unwrap();
    assert!(differ.merged.is_empty());
    let twice = converted(&[dosage("a", 1), dosage("a", 1)].concat()).unwrap();
    assert!(twice.merged.is_empty());
    assert_eq!(names_of(&twice.graph).len(), 2);
}

#[test]
fn a_node_with_nothing_said_of_it_is_named_by_the_hash_of_no_lines() {
    let converted = converted(&line(THIS_VERSION_NODE, "structuredDosage", "_:empty")).unwrap();
    // The first 16 characters of the base64url SHA-256 of the empty text.
    assert_eq!(
        names_of(&converted.graph),
        ["structured-dosage-47DEQpj8HBSa-_TI"]
    );
}

#[test]
fn a_links_name_is_in_kebab_case_by_the_letters_a_to_z_alone() {
    let nt = line(THIS_VERSION_NODE, "fooÉBarURL", "_:empty");
    let names = names_of(&converted(&nt).unwrap().graph);
    assert_eq!(names.len(), 1);
    assert!(names[0].starts_with("fooÉ-bar-u-r-l-"), "{}", names[0]);
}

#[test]
fn a_padded_time_is_named_by_its_property_under_a_version_and_under_a_node() {
    let property = format!("<{CASCADE}dosageBoundsPeriodStart>");
    let padded = |parent: &str, key: &str| {
        [
            line(parent, "paddedDateTime", &format!("_:{key}")),
            line(&format!("_:{key}"), "paddedDateTimeProperty", &property),
            line(&format!("_:{key}"), "timeAsWritten", "\"2026030614\""),
        ]
        .concat()
    };
    let nt = [
        dosage("first", 1),
        padded("_:first", "under"),
        padded(THIS_VERSION_NODE, "above"),
    ]
    .concat();
    let names = names_of(&converted(&nt).unwrap().graph);
    assert!(
        names.contains(&"padded-dosageBoundsPeriodStart".to_owned()),
        "{names:?}"
    );
    assert!(names
        .iter()
        .any(|name| name.starts_with("structured-dosage-")
            && name.ends_with("-padded-dosageBoundsPeriodStart")));
}

#[test]
fn a_value_absent_for_a_reason_under_a_node_is_named_by_its_property() {
    let nt = [
        dosage("first", 1),
        line("_:first", "valueAbsentForReason", "_:absent"),
        line(
            "_:absent",
            "absentValueProperty",
            &format!("<{CASCADE}dosageBoundsPeriodStart>"),
        ),
        line("_:absent", "absentReasonCode", "<urn:example:unknown>"),
    ]
    .concat();
    let names = names_of(&converted(&nt).unwrap().graph);
    assert!(
        names
            .iter()
            .any(|name| name.ends_with("-absent-dosageBoundsPeriodStart")),
        "{names:?}"
    );
}

#[test]
fn a_node_that_names_no_one_property_or_two_is_refused() {
    let padded = |properties: &[&str]| {
        let mut nt = line(THIS_VERSION_NODE, "paddedDateTime", "_:p");
        for property in properties {
            nt += &line(
                "_:p",
                "paddedDateTimeProperty",
                &format!("<{CASCADE}{property}>"),
            );
        }
        nt
    };
    assert!(converted(&padded(&[])).is_err());
    assert!(converted(&padded(&["a", "b"])).is_err());
    assert!(converted(&padded(&["a"])).is_ok());
}

#[test]
fn two_padded_times_of_one_property_that_say_different_texts_are_refused() {
    let padded = |key: &str, written: &str| {
        [
            line(THIS_VERSION_NODE, "paddedDateTime", &format!("_:{key}")),
            line(
                &format!("_:{key}"),
                "paddedDateTimeProperty",
                &format!("<{CASCADE}a>"),
            ),
            line(
                &format!("_:{key}"),
                "timeAsWritten",
                &format!("\"{written}\""),
            ),
        ]
        .concat()
    };
    assert!(converted(&[padded("x", "2026030614"), padded("y", "2026030614")].concat()).is_ok());
    let refused = converted(&[padded("x", "2026030614"), padded("y", "2026030615")].concat());
    assert!(refused.is_err_and(|why| why.contains("differ")));
}

#[test]
fn a_node_linked_from_two_places_or_from_none_is_refused() {
    let two = [
        dosage("a", 1),
        line("_:a", "dosageDoseQuantity", "_:aQuantity"),
        line(THIS_VERSION_NODE, "structuredDosage", "_:aQuantity"),
    ]
    .concat();
    assert!(converted(&two).is_err_and(|why| why.contains("two places")));
    let none = [dosage("a", 1), line("_:lost", "unitText", "\"x\"")].concat();
    assert!(converted(&none).is_err_and(|why| why.contains("no version")));
    let ring = [
        line("_:x", "structuredDosage", "_:y"),
        line("_:y", "structuredDosage", "_:x"),
    ]
    .concat();
    assert!(converted(&ring).is_err());
}

#[test]
fn a_chain_of_150_nodes_is_named_by_every_step_above_it() {
    let mut nt = line(THIS_VERSION_NODE, "structuredDosage", "_:n0");
    for at in 0..149 {
        nt += &line(&format!("_:n{at}"), "doseRange", &format!("_:n{}", at + 1));
    }
    nt += &line("_:n149", "unitText", "\"tablet\"");
    let names = names_of(&converted(&nt).unwrap().graph);
    assert_eq!(names.len(), 150);
    let deepest = names.iter().map(String::len).max().unwrap();
    assert!(deepest > 150 * 20, "{deepest}");
}

#[test]
fn of_nodes_merged_into_one_another_only_the_outermost_is_reported() {
    let twin_quantities = |key: &str| {
        [
            dosage(key, 1),
            line(
                &format!("_:{key}"),
                "dosageDoseQuantity",
                &format!("_:{key}Other"),
            ),
            line(&format!("_:{key}Other"), "unitText", "\"tablet\""),
        ]
        .concat()
    };
    let converted = converted(&[twin_quantities("a"), twin_quantities("b")].concat()).unwrap();
    let merges: Vec<(&str, &str, &str)> = converted
        .merged
        .iter()
        .map(|merge| (local(&merge.link), &*merge.merged, &*merge.kept))
        .collect();
    assert_eq!(
        merges,
        [
            ("dosageDoseQuantity", "aOther", "aQuantity"),
            ("structuredDosage", "b", "a")
        ]
    );
}

fn local(iri: &str) -> &str {
    iri.rsplit(['#', '/']).next().unwrap()
}

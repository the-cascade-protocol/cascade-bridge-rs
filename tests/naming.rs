//! `ni_name` and `record_name`, on the vocabulary's own naming vectors (cascade-vocabulary,
//! tests/vectors/naming/manifest.ttl).

use cascade_convert::{
    convert, ni_name, record_name, Adapter, CodeSystems, Converted, Ctx, Index, Make, Object, Out,
    Params, Record, Release, Rule, Source, Subject, Table,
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
    assert_eq!(vectors.len(), 7);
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

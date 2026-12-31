//! `ni_name` and `record_name`, on the vocabulary's own naming vectors (cascade-vocabulary,
//! tests/vectors/naming/manifest.ttl).

use cascade_convert::{
    convert, ni_name, record_name, Adapter, CodeSystems, Converted, Ctx, Index, Make, Merged,
    Object, Out, Params, Record, Release, Rule, Source, Subject, Table,
};
use cascade_convert::{term, write};
use oxrdf::{NamedOrBlankNode, Term, Triple};
use oxttl::TurtleParser;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const FROM_DOCUMENT: &str = "https://ns.cascadeprotocol.org/cascade#RecordFromDocumentNamingRule";
const CONTAINED: &str = "https://ns.cascadeprotocol.org/cascade#ContainedRecordNamingRule";

#[test]
fn octets_are_named_by_their_sha_256_in_base64url_without_padding() {
    // The SHA-256 of "abc" is the first test vector of FIPS 180-2.
    assert_eq!(
        ni_name(b"abc"),
        "ni:///sha-256;ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0"
    );
}

#[test]
fn each_record_name_vector_of_the_vocabulary_gives_its_name() {
    let triples = manifest();
    let mut failures = Vec::new();
    let mut checked = 0;
    for rule in [FROM_DOCUMENT, CONTAINED] {
        for entry in entries(&triples, rule) {
            let action = inside(one(&triples, &entry, &format!("{MANIFEST}action")));
            let result = inside(one(&triples, &entry, &format!("{MANIFEST}result")));
            let mut inputs = Vec::new();
            let mut at = one(&triples, &action, &format!("{BRIDGE}nameInputs"));
            while at.to_string() != format!("<{RDF}nil>") {
                let cell = inside(at);
                let Term::Literal(input) = one(&triples, &cell, &format!("{RDF}first")) else {
                    panic!("a name input is a literal");
                };
                inputs.push(input.value().to_owned());
                at = one(&triples, &cell, &format!("{RDF}rest"));
            }
            let Term::NamedNode(expected) =
                one(&triples, &result, &format!("{BRIDGE}expectedName"))
            else {
                panic!("an expected name is an IRI");
            };
            let inputs: Vec<&str> = inputs.iter().map(String::as_str).collect();
            let name = record_name(rule, &inputs);
            if name != expected.as_str() {
                failures.push(format!("{entry}: {name}, not {expected}"));
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 8, "the vocabulary's record name vectors");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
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
/// commit `vocabulary-rev` names, and the vocabulary's `main` has the same. CI checks both out and
/// sets `CASCADE_VOCABULARY` to the commit and `CASCADE_VOCABULARY_MAIN` to main; a copy that
/// differs from either fails here. The second check is red until the vocabulary's main holds
/// the commit's vectors. Where a variable is not set, its check is not run, unless `CI` is set:
/// then a missing variable fails, so a renamed variable cannot turn the check off unseen.
#[test]
fn the_copies_of_the_vocabularys_naming_vectors_are_the_vocabularys_at_the_named_commit() {
    let expected = std::env::var_os("CI").is_some();
    drift_from(
        "CASCADE_VOCABULARY",
        expected,
        "at the commit vocabulary-rev names",
    );
}

#[test]
fn the_copies_of_the_vocabularys_naming_vectors_are_the_vocabularys_on_its_main() {
    let nightly = std::env::var_os("GITHUB_EVENT_NAME")
        .is_some_and(|event| event == "schedule" || event == "workflow_dispatch");
    drift_from("CASCADE_VOCABULARY_MAIN", nightly, "on its main");
}

fn drift_from(variable: &str, expected: bool, said: &str) {
    let ours = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/naming");
    let rev = std::fs::read_to_string(ours.join("vocabulary-rev")).unwrap();
    let rev = rev.trim();
    assert_eq!(rev.len(), 40, "vocabulary-rev holds a full commit hash");
    let Some(vocabulary) = std::env::var_os(variable).filter(|folder| !folder.is_empty()) else {
        assert!(
            !expected,
            "this run expects {variable} and it is not set: the copies would be compared with nothing"
        );
        eprintln!("{variable} is not set: the copies were not compared {said}");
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
        "tests/naming ({rev}) differs from the vocabulary's tests/vectors/naming {said}: {}",
        drifted.join(", ")
    );
}

const RECORD: &str = "urn:uuid:7d3b2c1a-5e4f-8a60-9b7c-2f1e0d9c8b7a";
const THIS_VERSION: &str = "urn:cascade:this-version";
const THIS_DOCUMENT: &str = "urn:cascade:this-document";
const CREATED: &str = "http://purl.org/dc/terms/created";
const SPECIALIZATION_OF: &str = "http://www.w3.org/ns/prov#specializationOf";
const NESTED_NODE_RULE: &str = "https://ns.cascadeprotocol.org/cascade#NestedNodeNamingRule";
const BRIDGE: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#";
const MANIFEST: &str = "http://www.w3.org/2001/sw/DataAccess/tests/test-manifest#";
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const VERSION_RULE: &str = "https://ns.cascadeprotocol.org/cascade#VersionNamingRule";

/// A rule of this file's own: its value is the N-Triples of a version, written as an adapter
/// hands it over: the version `urn:cascade:this-version`, each node a blank node whose label is
/// a key local to the arrival. The rule writes each as the converter is given it.
struct Replay;

/// The key of a node written as a fragment of the version, as the vocabulary's version vectors
/// write theirs.
fn fragment(iri: &str) -> Option<&str> {
    iri.strip_prefix("urn:cascade:this-version#")
}

/// The same of a node of the document.
fn document_fragment(iri: &str) -> Option<&str> {
    iri.strip_prefix("urn:cascade:this-document#")
}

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
                NamedOrBlankNode::NamedNode(node) if fragment(node.as_str()).is_some() => {
                    Subject::Node(fragment(node.as_str()).unwrap().to_owned())
                }
                NamedOrBlankNode::NamedNode(node) if node.as_str() == THIS_DOCUMENT => {
                    Subject::Document
                }
                NamedOrBlankNode::NamedNode(node) if document_fragment(node.as_str()).is_some() => {
                    Subject::DocumentNode(document_fragment(node.as_str()).unwrap().to_owned())
                }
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
                Term::NamedNode(node) if fragment(node.as_str()).is_some() => {
                    Object::Node(fragment(node.as_str()).unwrap().to_owned())
                }
                Term::NamedNode(node) if document_fragment(node.as_str()).is_some() => {
                    Object::DocumentNode(document_fragment(node.as_str()).unwrap().to_owned())
                }
                term => Object::Term(term),
            };
            out.write_on(subject, predicate, object);
        }
    }
}

/// A rule of this file's own: the value is the time a document was created, as its source wrote
/// it; it is written on the document as an `xsd:dateTime` of the second, with the time as
/// written beside it, as an adapter that pads a time does.
struct Created;

impl Created {
    fn make(_: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(Created))
    }
}

impl Rule for Created {
    fn apply<'t>(&'t self, value: &Value, _: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let written = value.as_str().expect("the time as written");
        out.write_on(
            Subject::Document,
            CREATED,
            term::typed(
                "2013-08-15T10:30:00-08:00",
                "http://www.w3.org/2001/XMLSchema#dateTime",
            ),
        );
        write::document_padded_time(CREATED, written, out);
    }
}

/// A rule of this file's own: the value is `document:` or `version:` and then texts of one time,
/// joined by `;`, as a source wrote them; each is written as a padded time of `dct:created`, on
/// the document or on the version.
struct Times;

impl Times {
    fn make(_: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(Times))
    }
}

impl Rule for Times {
    fn apply<'t>(&'t self, value: &Value, _: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let value = value.as_str().expect("the texts");
        let (on, texts) = value.split_once(':').expect("where, and the texts");
        for written in texts.split(';') {
            match on {
                "document" => write::document_padded_time(CREATED, written, out),
                _ => write::padded_time(CREATED, written, out),
            }
        }
    }
}

fn rules(name: &str) -> Option<Make> {
    match name {
        "replay" => Some(Replay::make as Make),
        "created" => Some(Created::make as Make),
        "times" => Some(Times::make as Make),
        shared => cascade_convert::rules::shared(shared),
    }
}

const VERSION: &str = "
kind: Version
from: { type: version }
becomes: ex:Version
rows:
  - { path: $.nt, rule: replay }
  - { path: $.created, rule: created }
  - { path: $.times, rule: times }
";

struct Replayed {
    record: String,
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
            name: self.record.clone(),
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
    converted_of(RECORD, nt)
}

/// The same, of the record `record`.
fn converted_of(record: &str, nt: &str) -> Result<Converted, String> {
    converted_document(record, json!({ "kind": "version", "nt": nt }))
}

/// The same, of an item that says more than its N-Triples.
fn converted_document(record: &str, item: Value) -> Result<Converted, String> {
    let adapter = Replayed {
        record: record.to_owned(),
        tables: Table::load(&[VERSION.to_owned()], &[("ex", "urn:example#")], &rules).unwrap(),
        codes: CodeSystems::default(),
    };
    let document = json!({ "items": [item] }).to_string();
    convert(document.as_bytes(), &adapter, None)
}

/// The version's name, and the lines of the graph about it and the nodes under it, the version
/// written `urn:cascade:this-version` and in code point order, as the vocabulary's `.nq` files
/// hold them.
fn version_of(graph: &str) -> (String, Vec<String>) {
    version_of_record(graph, RECORD)
}

fn version_of_record(graph: &str, record: &str) -> (String, Vec<String>) {
    let said = format!("> <{SPECIALIZATION_OF}> <{record}> .");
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

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/naming")
}

/// The triples of the copied manifest.
fn manifest() -> Vec<Triple> {
    let manifest = std::fs::read_to_string(folder().join("manifest.ttl")).unwrap();
    TurtleParser::new()
        .with_base_iri("file:///")
        .unwrap()
        .for_slice(&manifest)
        .map(|triple| triple.unwrap())
        .collect()
}

/// The one object of `subject`'s `predicate`.
fn one(triples: &[Triple], subject: &NamedOrBlankNode, predicate: &str) -> Term {
    let mut found = triples
        .iter()
        .filter(|triple| triple.subject == *subject && triple.predicate.as_str() == predicate)
        .map(|triple| triple.object.clone());
    let term = found
        .next()
        .unwrap_or_else(|| panic!("{subject} has no {predicate}"));
    assert!(found.next().is_none(), "{subject} has two {predicate}");
    term
}

fn inside(term: Term) -> NamedOrBlankNode {
    match term {
        Term::BlankNode(node) => NamedOrBlankNode::BlankNode(node),
        Term::NamedNode(node) => NamedOrBlankNode::NamedNode(node),
        other => panic!("{other} is no node"),
    }
}

/// The entries of the manifest named by `rule`, in file order.
fn entries(triples: &[Triple], rule: &str) -> Vec<NamedOrBlankNode> {
    let rule = format!("<{rule}>");
    let predicate = format!("{BRIDGE}namingRule");
    triples
        .iter()
        .filter(|triple| {
            triple.predicate.as_str() == predicate && triple.object.to_string() == rule
        })
        .map(|triple| triple.subject.clone())
        .collect()
}

fn text_of(term: Term) -> String {
    match term {
        Term::NamedNode(iri) => {
            std::fs::read_to_string(folder().join(iri.as_str().strip_prefix("file:///").unwrap()))
                .unwrap()
        }
        other => panic!("{other} is no file"),
    }
}

fn literal_of(term: Term) -> String {
    match term {
        Term::Literal(name) => name.value().to_owned(),
        other => panic!("{other} is no literal"),
    }
}

fn node_vectors() -> Vec<Vector> {
    let triples = manifest();
    let mut vectors = Vec::new();
    for entry in entries(&triples, NESTED_NODE_RULE) {
        let action = inside(one(&triples, &entry, &format!("{MANIFEST}action")));
        let result = inside(one(&triples, &entry, &format!("{MANIFEST}result")));
        let Term::NamedNode(expected) = one(&triples, &result, &format!("{BRIDGE}expectedName"))
        else {
            panic!("an expected name is an IRI");
        };
        vectors.push(Vector {
            name: literal_of(one(&triples, &entry, &format!("{MANIFEST}name"))),
            input: text_of(one(&triples, &action, &format!("{BRIDGE}input"))),
            name_of_version: expected.into_string(),
            canonical: text_of(one(&triples, &result, &format!("{BRIDGE}canonicalContent"))),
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
    assert_eq!(vectors.len(), 37);
    let mut failures = Vec::new();
    for vector in &vectors {
        let record = TurtleParser::new()
            .for_slice(&vector.input)
            .map(|triple| triple.unwrap())
            .find(|triple| triple.predicate.as_str() == SPECIALIZATION_OF)
            .map(|triple| triple.object.to_string())
            .expect("a version is of a record");
        let record = record.trim_matches(['<', '>']);
        let (version, lines) =
            version_of_record(&converted_of(record, &vector.input).unwrap().graph, record);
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

/// The vocabulary's vectors of `cascade:VersionNamingRule`: each version's name, from the version's
/// own N-Triples, the record it is of taken from them.
#[test]
fn each_version_vector_of_the_vocabulary_gives_its_version_its_name() {
    let triples = manifest();
    let mut failures = Vec::new();
    let mut checked = 0;
    for entry in entries(&triples, VERSION_RULE) {
        let name = literal_of(one(&triples, &entry, &format!("{MANIFEST}name")));
        // Its node names are pre-named by design (`#identifier-1`, not N3's form, which this
        // converter gives every node it is handed), so it names the version rule alone.
        if name == "version-nested-identifiers" {
            continue;
        }
        let action = inside(one(&triples, &entry, &format!("{MANIFEST}action")));
        let result = inside(one(&triples, &entry, &format!("{MANIFEST}result")));
        let Term::NamedNode(expected) = one(&triples, &result, &format!("{BRIDGE}expectedName"))
        else {
            panic!("an expected name is an IRI");
        };
        let input = text_of(one(&triples, &action, &format!("{BRIDGE}input")));
        let record = TurtleParser::new()
            .for_slice(&input)
            .map(|triple| triple.unwrap())
            .find(|triple| triple.predicate.as_str() == SPECIALIZATION_OF)
            .map(|triple| triple.object.to_string())
            .expect("a version is of a record");
        let record = record.trim_matches(['<', '>']);
        let (version, _) = version_of_record(&converted_of(record, &input).unwrap().graph, record);
        if version != expected.as_str() {
            failures.push(format!("{name}: {version}, not {expected}"));
        }
        checked += 1;
    }
    assert_eq!(checked, 6, "the vocabulary's version vectors, but one");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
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
            table: "version".to_owned(),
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
fn a_padded_time_of_the_document_is_named_by_its_property_under_the_document_and_is_no_part_of_a_version(
) {
    let nt = dosage("a", 1);
    let item = json!({ "kind": "version", "nt": nt, "created": "201308151030-0800" });
    let with = converted_document(RECORD, item).unwrap();
    let without = converted(&nt).unwrap();
    assert_eq!(version_of(&with.graph).0, version_of(&without.graph).0);
    let document = document_name(&with.graph);
    let node = format!("<{document}#padded-created>");
    let said: Vec<&str> = with.graph.lines().collect();
    for line in [
        format!("<{document}> <{CASCADE}paddedDateTime> {node} ."),
        format!("{node} <{CASCADE}paddedDateTimeProperty> <{CREATED}> ."),
        format!("{node} <{CASCADE}timeAsWritten> \"201308151030-0800\" ."),
    ] {
        assert!(said.contains(&line.as_str()), "{line}");
    }
    assert_eq!(
        said.iter().filter(|line| line.starts_with(&node)).count(),
        2
    );
}

#[test]
fn a_node_of_the_document_is_named_by_its_link_and_content_as_a_node_of_a_version_is() {
    let participant = |parent: &str, node: &str| {
        [
            format!("{parent} <{CASCADE}legalAuthenticator> {node} .\n"),
            format!("{node} <{CASCADE}participantOrganizationName> \"Lind Clinic\" .\n"),
        ]
        .concat()
    };
    let of_version = converted(&participant(THIS_VERSION_NODE, "_:who")).unwrap();
    let step = names_of(&of_version.graph).remove(0);
    assert!(step.starts_with("legal-authenticator-"), "{step}");

    let of_document = converted(&participant(
        &format!("<{THIS_DOCUMENT}>"),
        &format!("<{THIS_DOCUMENT}#who>"),
    ))
    .unwrap();
    let document = document_name(&of_document.graph);
    let link = format!("<{document}> <{CASCADE}legalAuthenticator> <{document}#{step}> .");
    assert!(of_document.graph.lines().any(|line| line == link), "{link}");
}

/// The document's name: the subject of the line that says it is an entity.
fn document_name(graph: &str) -> String {
    let said =
        " <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://www.w3.org/ns/prov#Entity> .";
    graph
        .lines()
        .find_map(|line| {
            line.strip_suffix(said)?
                .strip_prefix('<')?
                .strip_suffix('>')
        })
        .expect("the graph says what the document is")
        .to_owned()
}

#[test]
fn what_hangs_from_the_document_is_linked_from_it_and_a_padded_time_there_is_of_one_property() {
    let node = |key: &str| format!("<{THIS_DOCUMENT}#{key}>");
    let padded = |key: &str, property: &str, written: &str| {
        [
            format!(
                "<{THIS_DOCUMENT}> <{CASCADE}paddedDateTime> {} .\n",
                node(key)
            ),
            format!(
                "{} <{CASCADE}paddedDateTimeProperty> <{property}> .\n",
                node(key)
            ),
            format!("{} <{CASCADE}timeAsWritten> \"{written}\" .\n", node(key)),
        ]
        .concat()
    };
    let one = padded("x", CREATED, "201308151030-0800");
    assert!(converted(&one).is_ok());
    let twin = padded("y", CREATED, "201308151030-0800");
    assert!(converted(&[one.clone(), twin].concat()).is_ok());
    let other = padded("y", CREATED, "201308151031-0800");
    assert!(converted(&[one.clone(), other].concat()).is_err_and(|why| why.contains("differ")));
    let unnamed = format!(
        "<{THIS_DOCUMENT}> <{CASCADE}paddedDateTime> {} .\n",
        node("x")
    );
    assert!(converted(&unnamed).is_err_and(|why| why.contains("no one property")));
    let two = [one.clone(), padded("x", "urn:example:other", "2013")].concat();
    assert!(converted(&two).is_err_and(|why| why.contains("no one property")));
    let lost = format!("{} <{CASCADE}timeAsWritten> \"2013\" .\n", node("x"));
    assert!(converted(&lost).is_err_and(|why| why.contains("no document")));
    let by_a_version = format!(
        "{THIS_VERSION_NODE} <{CASCADE}paddedDateTime> {} .\n",
        node("x")
    );
    assert!(converted(&by_a_version).is_err_and(|why| why.contains("no document")));
    let by_a_blank_node = format!("<{THIS_DOCUMENT}> <{CASCADE}paddedDateTime> _:x .\n");
    assert!(converted(&by_a_blank_node).is_err_and(|why| why.contains("no version")));
}

#[test]
fn a_padded_time_of_one_property_in_two_texts_is_refused_on_the_document_and_on_a_version_and_in_one_text_is_one_line(
) {
    let times = |times: &str| {
        converted_document(
            RECORD,
            json!({ "kind": "version", "nt": "", "times": times }),
        )
    };
    for on in ["document", "version"] {
        assert!(times(&format!("{on}:201308151030-0800")).is_ok());
        assert!(times(&format!("{on}:201308151030-0800;201308151030-0800")).is_ok());
        let two = format!("{on}:201308151030-0800;201308151031-0800");
        assert!(
            times(&two).is_err_and(|why| why.contains("padded-created") && why.contains("texts")),
            "two texts of one padded time on the {on} are refused"
        );
    }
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

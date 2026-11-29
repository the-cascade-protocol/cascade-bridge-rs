#![allow(dead_code)]

use cascade_bridge::oxrdf::dataset::{CanonicalizationAlgorithm, CanonicalizationHashAlgorithm};
use cascade_bridge::oxrdf::{self, Dataset, NamedOrBlankNode, Quad, Term};
use cascade_bridge::oxrdfio::{RdfFormat, RdfParser};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const EARL: &str = "http://www.w3.org/ns/earl#";
const DCT_TITLE: &str = "http://purl.org/dc/terms/title";

/// Every IRI a graph written with no base names is absolute, so the base only
/// has to be one.
pub const BASE: &str = "urn:example:base";

/// The constraint component the checkout's shapes draw on the tiny adapter's
/// produced graph, which nothing else in a run writes.
pub const MAX_LENGTH: &str = "http://www.w3.org/ns/shacl#MaxLengthConstraintComponent";

pub fn tiny() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../bridge/tests/tiny-adapter")
}

pub fn vocabularies() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../bridge/tests/tiny-vocabularies")
}

/// A directory no earlier run wrote to, so a file left behind cannot stand in for one.
pub fn scratch() -> TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a scratch directory")
}

const SURVEYED_ONE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<catalog><item id="1"><title>One</title><novelty>a</novelty><novelty>b</novelty></item></catalog>"#;
const SURVEYED_TWO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<catalog><item id="2" internal="x"><title>Two</title><note>n</note></item></catalog>"#;
const SURVEYED_THREE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<catalog><item id="3"><title>Three</title><note>m</note><novelty>c</novelty></item></catalog>"#;

/// Three documents for the tiny adapter, two holding a path no entry names (`novelty`, three
/// times between them), two a path whose entry says `noHome` (`note`), one a path whose entry says
/// `ignored` (`@internal`), and a file that is no document.
pub fn a_folder_of_three_documents() -> TempDir {
    let folder = scratch();
    for (name, text) in [
        ("one.xml", SURVEYED_ONE),
        ("two.xml", SURVEYED_TWO),
        ("three.xml", SURVEYED_THREE),
        ("broken.xml", "not a document"),
    ] {
        std::fs::write(folder.path().join(name), text).expect("a document");
    }
    folder
}

const LISTING_CRATE: &str = r#"{
  "@context": [
    "https://w3id.org/ro/crate/1.2/context",
    {
      "bridge": "https://ns.cascadeprotocol.org/bridge/v1-draft#",
      "bridge:sourceMediaType": "bridge:sourceMediaType",
      "bridge:sourceSchema": "bridge:sourceSchema",
      "bridge:mapping": "bridge:mapping",
      "bridge:carriedFields": "bridge:carriedFields",
      "bridge:pathOfTypeIdBelowNode": "bridge:pathOfTypeIdBelowNode"
    }
  ],
  "@graph": [
    {"@id": "ro-crate-metadata.json", "@type": "CreativeWork", "about": {"@id": "./"}},
    {
      "@id": "./",
      "@type": ["Dataset", "bridge:Adapter"],
      "bridge:sourceMediaType": "application/fhir+json",
      "bridge:sourceSchema": {"@id": "schema.json"},
      "bridge:mapping": [{"@id": "mapping.rq"}],
      "bridge:carriedFields": {"@id": "carried.txt"},
      "bridge:pathOfTypeIdBelowNode": ["*/resourceType", "Extension/url"]
    }
  ]
}"#;

const LISTING_SCHEMA: &str = r##"{
  "$schema": "http://json-schema.org/draft-06/schema#",
  "oneOf": [{"$ref": "#/definitions/AllergyIntolerance"}, {"$ref": "#/definitions/Encounter"}],
  "definitions": {
    "AllergyIntolerance": {"properties": {
      "resourceType": {"const": "AllergyIntolerance"},
      "onsetString": {"type": "string"},
      "_onsetString": {"$ref": "#/definitions/Element"},
      "code": {"$ref": "#/definitions/CodeableConcept"},
      "substance": {"$ref": "#/definitions/CodeableConcept"},
      "note": {"type": "array", "items": {"$ref": "#/definitions/Annotation"}},
      "extension": {"type": "array", "items": {"$ref": "#/definitions/Extension"}}
    }},
    "CodeableConcept": {"properties": {
      "text": {"type": "string"},
      "coding": {"type": "array", "items": {"$ref": "#/definitions/Coding"}}
    }},
    "Coding": {"properties": {"code": {"type": "string"}}},
    "Annotation": {"properties": {"text": {"type": "string"}, "time": {"type": "string"}}},
    "Encounter": {"properties": {"resourceType": {"const": "Encounter"}}},
    "Element": {"properties": {"extension": {"type": "array", "items": {"$ref": "#/definitions/Extension"}}}},
    "Extension": {"properties": {"url": {"type": "string"}, "valueString": {"type": "string"}}}
  }
}"##;

/// An adapter whose list of carried fields leaves out a field, a whole structure, a field of a
/// data type it names and a type a node can state, and names a field its schema does not define.
pub fn an_adapter_with_a_list(to: &Path) {
    for (name, text) in [
        ("ro-crate-metadata.json", LISTING_CRATE),
        ("schema.json", LISTING_SCHEMA),
        ("mapping.rq", "CONSTRUCT {} WHERE {}\n"),
        (
            "carried.txt",
            "AllergyIntolerance/code/**\nAllergyIntolerance/note\nAnnotation/text\nAllergyIntolerance/reaction\n",
        ),
    ] {
        std::fs::write(to.join(name), text).expect("a file of the adapter");
    }
}

/// A document of `an_adapter_with_a_list` whose `code` is carried and whose `onsetString` is not,
/// with an `_onsetString` beside it.
pub const A_DOCUMENT_THE_LIST_LEAVES_SOME_OF: &str = r#"{"resourceType": "AllergyIntolerance", "code": {"text": "Penicillin"}, "onsetString": "since childhood", "_onsetString": {"extension": []}}"#;

/// The rows `convert --not-carried` writes of `A_DOCUMENT_THE_LIST_LEAVES_SOME_OF`.
pub const NOT_CARRIED_OF_A_DOCUMENT: &str =
    "?place\t?count\t?first\nAllergyIntolerance/onsetString\t1\t/onsetString\n";

/// What `coverage` prints of `an_adapter_with_a_list`.
pub const COVERAGE_OF_AN_ADAPTER_WITH_A_LIST: &str = "?list\t?place\t?schemaType\t?fieldsBelow
not-carried\tAllergyIntolerance/onsetString\tstring\t
not-carried\tAllergyIntolerance/substance\tCodeableConcept\t2
not-carried\tAnnotation/time\tstring\t
type-not-named\tEncounter\tEncounter\t1
not-in-schema\tAllergyIntolerance/reaction\t\t
";

const XML_LISTING_SCHEMA: &str = r#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"
    xmlns="urn:hl7-org:v3" targetNamespace="urn:hl7-org:v3" elementFormDefault="qualified">
  <xs:element name="section" type="POCD_MT000040.Section"/>
  <xs:complexType name="II">
    <xs:attribute name="root" type="xs:string"/><xs:attribute name="extension" type="xs:string"/>
  </xs:complexType>
  <xs:complexType name="ANY" abstract="true"/>
  <xs:complexType name="CD"><xs:complexContent><xs:extension base="ANY">
    <xs:attribute name="code" type="xs:string"/><xs:attribute name="codeSystem" type="xs:string"/>
  </xs:extension></xs:complexContent></xs:complexType>
  <xs:complexType name="POCD_MT000040.Section"><xs:sequence>
    <xs:element name="templateId" type="II" minOccurs="0" maxOccurs="unbounded"/>
    <xs:element name="code" type="CD" minOccurs="0"/>
    <xs:element name="title" type="xs:string" minOccurs="0"/>
    <xs:element name="entry" type="POCD_MT000040.Entry" minOccurs="0" maxOccurs="unbounded"/>
  </xs:sequence></xs:complexType>
  <xs:complexType name="POCD_MT000040.Entry"><xs:sequence>
    <xs:element name="act" type="POCD_MT000040.Act"/>
  </xs:sequence><xs:attribute name="typeCode" type="xs:string"/></xs:complexType>
  <xs:complexType name="POCD_MT000040.Act"><xs:sequence>
    <xs:element name="templateId" type="II" minOccurs="0" maxOccurs="unbounded"/>
    <xs:element name="code" type="CD"/>
    <xs:element name="value" type="ANY" minOccurs="0"/>
  </xs:sequence><xs:attribute name="moodCode" type="xs:string"/></xs:complexType>
</xs:schema>"#;

/// An XML adapter whose list names two templates by their ids, one whose lines fit two schema
/// types, leaves out fields of the types it reads, reaches a field of a type derived from the one
/// declared, has no line of a type a node can state, and names a field its schema does not define.
pub fn an_xml_adapter_with_a_list(to: &Path) {
    let crate_text = LISTING_CRATE
        .replace(
            r#""bridge:sourceMediaType": "application/fhir+json","#,
            r#""bridge:sourceMediaType": "application/xml", "bridge:elementNameOfEachRecord": "section","#,
        )
        .replace(
            r#""bridge:sourceSchema": "bridge:sourceSchema","#,
            r#""bridge:sourceSchema": "bridge:sourceSchema", "bridge:elementNameOfEachRecord": "bridge:elementNameOfEachRecord","#,
        )
        .replace("schema.json", "schema.xsd")
        .replace(
            r#"["*/resourceType", "Extension/url"]"#,
            r#""*/templateId/@root""#,
        );
    for (name, text) in [
        ("ro-crate-metadata.json", crate_text.as_str()),
        ("schema.xsd", XML_LISTING_SCHEMA),
        ("mapping.rq", "CONSTRUCT {} WHERE {}\n"),
        (
            "carried.txt",
            "ConcernAct = 1.2.3
Note = 4.5.6
*/templateId/@extension
*/@xsi:type
POCD_MT000040.Section/code/@code
POCD_MT000040.Section/entry
ConcernAct/code/@code
ConcernAct/@moodCode
ConcernAct/value/@code
ConcernAct/statusCode
Note/code/@code
",
        ),
    ] {
        std::fs::write(to.join(name), text).expect("a file of the adapter");
    }
}

/// What `coverage` prints of `an_xml_adapter_with_a_list`.
pub const COVERAGE_OF_AN_XML_ADAPTER_WITH_A_LIST: &str = "?list\t?place\t?schemaType\t?fieldsBelow
not-carried\tConcernAct/code/@codeSystem\tstring\t
not-carried\tNote/code/@codeSystem\tstring\t
not-carried\tPOCD_MT000040.Section/code/@codeSystem\tstring\t
not-carried\tPOCD_MT000040.Section/entry/@typeCode\tstring\t
not-carried\tPOCD_MT000040.Section/entry/act\tPOCD_MT000040.Act\t5
not-carried\tPOCD_MT000040.Section/title\tstring\t
type-not-named\tPOCD_MT000040.Act\tPOCD_MT000040.Act\t5
not-in-schema\tConcernAct/statusCode\t\t
";

/// A document of `an_xml_adapter_with_a_list` holding a template the list names.
pub const AN_XML_DOCUMENT_THE_LIST_LEAVES_SOME_OF: &str = r#"<section xmlns="urn:hl7-org:v3"><code code="1" codeSystem="2"/><title>Allergies</title><entry typeCode="DRIV"><act moodCode="EVN"><templateId root="1.2.3"/><code code="x" codeSystem="y"/></act></entry></section>"#;

/// The rows `convert --not-carried` writes of `AN_XML_DOCUMENT_THE_LIST_LEAVES_SOME_OF`.
pub const NOT_CARRIED_OF_AN_XML_DOCUMENT: &str = "?place\t?count\t?first
ConcernAct/code/@codeSystem\t1\t/*[local-name()='section' and namespace-uri()='urn:hl7-org:v3']/*[local-name()='entry' and namespace-uri()='urn:hl7-org:v3'][1]/*[local-name()='act' and namespace-uri()='urn:hl7-org:v3'][1]/*[local-name()='code' and namespace-uri()='urn:hl7-org:v3'][1]/@codeSystem
POCD_MT000040.Section/code/@codeSystem\t1\t/*[local-name()='section' and namespace-uri()='urn:hl7-org:v3']/*[local-name()='code' and namespace-uri()='urn:hl7-org:v3'][1]/@codeSystem
POCD_MT000040.Section/entry/@typeCode\t1\t/*[local-name()='section' and namespace-uri()='urn:hl7-org:v3']/*[local-name()='entry' and namespace-uri()='urn:hl7-org:v3'][1]/@typeCode
POCD_MT000040.Section/title\t1\t/*[local-name()='section' and namespace-uri()='urn:hl7-org:v3']/*[local-name()='title' and namespace-uri()='urn:hl7-org:v3'][1]
";

/// The tiny adapter copied to `to` with the accounting struck out of its crate.
pub fn tiny_without_accounting(to: &Path) {
    copied_to(&tiny(), to);
    let crate_file = to.join("ro-crate-metadata.json");
    let text = std::fs::read_to_string(&crate_file).expect("the crate");
    let kept: Vec<&str> = text
        .lines()
        .filter(|line| !line.contains("bridge:sourceAccounting"))
        .collect();
    std::fs::write(&crate_file, kept.join("\n")).expect("the crate without its accounting");
}

pub fn quads(bytes: &[u8], format: RdfFormat, base: &str) -> Vec<Quad> {
    RdfParser::from_format(format)
        .with_base_iri(base)
        .expect("base")
        .for_slice(bytes)
        .map(|quad| quad.expect("a parsed graph"))
        .collect()
}

/// A graph canonicalised, so two are compared as graphs: a finding produced
/// twice is two annotations and still counts twice, though a triple written
/// twice counts once.
pub fn canonical(bytes: &[u8], format: RdfFormat, base: &str) -> BTreeSet<String> {
    canonical_lines(quads(bytes, format, base))
}

pub fn canonical_lines(quads: impl IntoIterator<Item = Quad>) -> BTreeSet<String> {
    let mut dataset = Dataset::new();
    for quad in quads {
        dataset.insert(&quad);
    }
    dataset.canonicalize(CanonicalizationAlgorithm::Rdfc10 {
        hash_algorithm: CanonicalizationHashAlgorithm::Sha256,
    });
    dataset.iter().map(|quad| quad.to_string()).collect()
}

pub fn read_at_its_own_iri(path: &Path, format: RdfFormat) -> Vec<Quad> {
    quads(
        &std::fs::read(path).expect("the written file"),
        format,
        &cascade_bridge_cli::file_iri(path).expect("the file's IRI"),
    )
}

pub fn names(quads: &[Quad], iri: &str) -> bool {
    quads
        .iter()
        .any(|quad| matches!(&quad.object, oxrdf::Term::NamedNode(n) if n.as_str() == iri))
}

pub fn copied_to(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the copy's directory");
    for entry in std::fs::read_dir(from).expect("the directory to copy") {
        let entry = entry.expect("an entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("a file type").is_dir() {
            copied_to(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("a copied file");
        }
    }
}

/// The tiny adapter copied to `to`, each item a record whose version arrives with its id
/// and holds no title, which its accounting says is carried as the item's `ex:title`.
pub fn owing_a_title(to: &Path) {
    copied_to(&tiny(), to);
    std::fs::write(
        to.join("mapping/item.rq"),
        "PREFIX fx:     <http://sparql.xyz/facade-x/ns/>
PREFIX xyz:    <http://sparql.xyz/facade-x/data/>
PREFIX prov:   <http://www.w3.org/ns/prov#>
PREFIX pav:    <http://purl.org/pav/>
PREFIX bridge: <https://ns.cascadeprotocol.org/bridge/v1-draft#>
PREFIX ex:     <urn:example:catalog#>
CONSTRUCT {
  ?s a ex:Item .
  ?v prov:specializationOf ?s .
  [] bridge:arrivedAs ?v ; pav:version ?id .
}
WHERE {
  ?item a fx:root, xyz:item ; xyz:id ?id .
  BIND(IRI(CONCAT(\"urn:example:item:\", ?id)) AS ?s)
  BIND(IRI(CONCAT(\"urn:example:draft:\", ?id)) AS ?v)
}
",
    )
    .expect("the mapping");
    let accounting = to.join("vocab/catalog-accounting.ttl");
    let text = std::fs::read_to_string(&accounting).expect("the accounting");
    let entry = "bridge:sourcePath \"/item/title\" ;\n   bridge:verdict bridge:carried .";
    assert_eq!(text.matches(entry).count(), 1, "the entry for /item/title");
    std::fs::write(
        &accounting,
        text.replace(
            entry,
            "bridge:sourcePath \"/item/title\" ;\n   bridge:verdict bridge:carried ;\n   \
             bridge:carriedAs [ bridge:inRecordClass ex:Item ; bridge:asProperty ex:title ] .",
        ),
    )
    .expect("the accounting");
}

pub fn outcomes(report: &Path) -> BTreeMap<String, String> {
    let quads: Vec<_> = RdfParser::from_format(RdfFormat::Turtle)
        .for_slice(&std::fs::read(report).expect("the written report"))
        .map(|quad| quad.expect("a parsed report"))
        .collect();
    let object = |subject: &NamedOrBlankNode, predicate: &str| -> Option<Term> {
        quads
            .iter()
            .find(|q| &q.subject == subject && q.predicate.as_str() == predicate)
            .map(|q| q.object.clone())
    };
    let as_subject = |term: Term| match term {
        Term::NamedNode(n) => Some(NamedOrBlankNode::from(n)),
        Term::BlankNode(b) => Some(NamedOrBlankNode::from(b)),
        _ => None,
    };
    quads
        .iter()
        .filter(|q| q.predicate.as_str() == format!("{EARL}test"))
        .map(|q| {
            let test = match &q.object {
                Term::NamedNode(n) => n.as_str().to_owned(),
                other => match object(&as_subject(other.clone()).expect("a node"), DCT_TITLE) {
                    Some(Term::Literal(title)) => title.value().to_owned(),
                    _ => panic!("an anonymous test with no title"),
                },
            };
            let result = object(&q.subject, &format!("{EARL}result"))
                .and_then(as_subject)
                .expect("a result");
            let outcome = match object(&result, &format!("{EARL}outcome")) {
                Some(Term::NamedNode(n)) => n.as_str().to_owned(),
                _ => panic!("a result with no outcome"),
            };
            (test, outcome)
        })
        .collect()
}

pub fn files_under(
    root: &Path,
    directory: &Path,
    into: &mut serde_json::Map<String, serde_json::Value>,
) {
    for entry in std::fs::read_dir(directory).expect("a directory") {
        let path = entry.expect("an entry").path();
        let key = path
            .strip_prefix(root)
            .expect("under the root")
            .to_string_lossy()
            .replace('\\', "/");
        if path.is_dir() {
            files_under(root, &path, into);
        } else {
            into.insert(key, serde_json::json!(path.to_string_lossy()));
        }
    }
}

pub fn map_of(directory: &Path, iri: &str, withheld: &[&str]) -> serde_json::Value {
    let mut files = serde_json::Map::new();
    files_under(directory, directory, &mut files);
    files.retain(|key, _| !withheld.iter().any(|left| key.starts_with(left)));
    serde_json::json!({ "iri": iri, "files": files })
}

/// The answers, kinds and graphs a results directory holds, each graph canonicalised.
pub fn results(directory: &Path) -> BTreeMap<String, String> {
    let mut held = BTreeMap::new();
    for case in std::fs::read_dir(directory).expect("the results") {
        let case = case.expect("a case").path();
        for written in std::fs::read_dir(&case).expect("a case's results") {
            let written = written.expect("a result").path();
            let name = format!(
                "{}/{}",
                case.file_name().expect("a case name").to_string_lossy(),
                written.file_name().expect("a file name").to_string_lossy()
            );
            let bytes = std::fs::read(&written).expect("a result");
            let said = match written.extension().and_then(|e| e.to_str()) {
                Some("json") => {
                    let mut answer: serde_json::Value =
                        serde_json::from_slice(&bytes).expect("a JSON result");
                    if let Some(failure) = answer.get_mut("failure") {
                        failure
                            .as_object_mut()
                            .expect("a failure")
                            .remove("message");
                    }
                    answer.to_string()
                }
                Some("report") => format!("{:?}", outcomes(&written)),
                _ => format!(
                    "{:?}",
                    canonical(&bytes, RdfFormat::Turtle, "https://example.org/base")
                ),
            };
            held.insert(name, said);
        }
    }
    held
}

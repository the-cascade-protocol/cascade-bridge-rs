use super::json_types::SchemaTypes;
use super::Carried;
use crate::error::{Error, Result};
use crate::json;
use crate::resolver::Resolver;
use crate::validate::json_schema::compile;
use crate::validate::xsd;
use std::collections::HashMap;

const ROOT: &str = "file:///adapter/";

const STATING: [&str; 2] = ["*/resourceType", "Extension/url"];

/// FHIR's names and shapes, cut down to what the examples of engine/carried.md hold.
const SCHEMA: &str = r##"{
  "$schema": "http://json-schema.org/draft-06/schema#",
  "oneOf": [
    {"$ref": "#/definitions/AllergyIntolerance"}, {"$ref": "#/definitions/Bundle"},
    {"$ref": "#/definitions/ClaimResponse"}, {"$ref": "#/definitions/Encounter"},
    {"$ref": "#/definitions/Patient"}
  ],
  "definitions": {
    "ResourceList": {"oneOf": [
      {"$ref": "#/definitions/AllergyIntolerance"}, {"$ref": "#/definitions/Bundle"},
      {"$ref": "#/definitions/ClaimResponse"}, {"$ref": "#/definitions/Encounter"},
      {"$ref": "#/definitions/Patient"}
    ]},
    "AllergyIntolerance": {"properties": {
      "resourceType": {"const": "AllergyIntolerance"},
      "patient": {"$ref": "#/definitions/Reference"},
      "criticality": {"enum": ["low", "high"]},
      "code": {"$ref": "#/definitions/CodeableConcept"},
      "onsetString": {"type": "string"},
      "reaction": {"type": "array", "items": {"$ref": "#/definitions/AllergyIntolerance_Reaction"}}
    }},
    "AllergyIntolerance_Reaction": {"properties": {
      "substance": {"$ref": "#/definitions/CodeableConcept"},
      "manifestation": {"type": "array", "items": {"$ref": "#/definitions/CodeableConcept"}},
      "note": {"type": "array", "items": {"$ref": "#/definitions/Annotation"}}
    }},
    "Annotation": {"properties": {
      "authorString": {"type": "string"}, "time": {"type": "string"}, "text": {"type": "string"}
    }},
    "CodeableConcept": {"properties": {"text": {"type": "string"}}},
    "Reference": {"properties": {"reference": {"type": "string"}}},
    "Bundle": {"properties": {
      "resourceType": {"const": "Bundle"},
      "entry": {"type": "array", "items": {"$ref": "#/definitions/Bundle_Entry"}}
    }},
    "Bundle_Entry": {"properties": {
      "fullUrl": {"type": "string"},
      "request": {"$ref": "#/definitions/Bundle_Entry_Request"},
      "resource": {"$ref": "#/definitions/ResourceList"}
    }},
    "Bundle_Entry_Request": {"properties": {"method": {"type": "string"}}},
    "ClaimResponse": {"properties": {
      "resourceType": {"const": "ClaimResponse"},
      "outcome": {"type": "string"},
      "request": {"$ref": "#/definitions/Reference"}
    }},
    "Encounter": {"properties": {
      "resourceType": {"const": "Encounter"}, "status": {"type": "string"}
    }},
    "Patient": {"properties": {
      "resourceType": {"const": "Patient"},
      "extension": {"type": "array", "items": {"$ref": "#/definitions/Extension"}},
      "_birthDate": {"$ref": "#/definitions/Element"}
    }},
    "Element": {"properties": {
      "extension": {"type": "array", "items": {"$ref": "#/definitions/Extension"}}
    }},
    "Extension": {"properties": {
      "url": {"type": "string"},
      "extension": {"type": "array", "items": {"$ref": "#/definitions/Extension"}},
      "valueString": {"type": "string"},
      "valueCode": {"type": "string"}
    }}
  }
}"##;

struct Files(HashMap<String, String>);

impl Resolver for Files {
    fn root(&self) -> &str {
        ROOT
    }

    fn read(&self, iri: &str) -> Result<Vec<u8>> {
        self.0
            .get(iri)
            .map(|text| text.clone().into_bytes())
            .ok_or_else(|| Error::adapter(format!("{iri}: not in the package")))
    }
}

fn read(list: &str) -> Result<Carried> {
    let files = Files(HashMap::from([
        (format!("{ROOT}schema.json"), SCHEMA.to_owned()),
        (format!("{ROOT}carried.txt"), list.to_owned()),
    ]));
    let schema = compile(&format!("{ROOT}schema.json"), &files).expect("the schema");
    let stating = STATING.map(str::to_owned);
    Carried::read(
        &files,
        &format!("{ROOT}carried.txt"),
        &stating,
        Some(&schema),
    )
}

/// Each place of the document the list does not carry, with its count and its first node.
fn counted(list: &str, document: &str) -> Vec<(String, usize, String)> {
    let carried = read(list).expect("the list");
    let document = json::parse(document).expect("the document");
    carried
        .not_carried(&document)
        .into_iter()
        .map(|row| (row.place, row.count, row.first))
        .collect()
}

/// C-CDA's names and shapes, cut down to what the tests of an XML document hold.
const XML_SCHEMA: &str = r###"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"
    xmlns="urn:hl7-org:v3" targetNamespace="urn:hl7-org:v3" elementFormDefault="qualified">
  <xs:element name="section" type="POCD_MT000040.Section"/>
  <xs:complexType name="ANY" abstract="true">
    <xs:attribute name="nullFlavor" type="xs:string"/>
  </xs:complexType>
  <xs:complexType name="II"><xs:complexContent><xs:extension base="ANY">
    <xs:attribute name="root" type="xs:string"/><xs:attribute name="extension" type="xs:string"/>
  </xs:extension></xs:complexContent></xs:complexType>
  <xs:complexType name="CD"><xs:complexContent><xs:extension base="ANY">
    <xs:attribute name="code" type="xs:string"/><xs:attribute name="codeSystem" type="xs:string"/>
  </xs:extension></xs:complexContent></xs:complexType>
  <xs:complexType name="PQ"><xs:complexContent><xs:extension base="ANY">
    <xs:attribute name="value" type="xs:string"/><xs:attribute name="unit" type="xs:string"/>
  </xs:extension></xs:complexContent></xs:complexType>
  <xs:complexType name="POCD_MT000040.Section"><xs:sequence>
    <xs:element name="templateId" type="II" minOccurs="0" maxOccurs="unbounded"/>
    <xs:element name="code" type="CD" minOccurs="0"/>
    <xs:element name="title" type="xs:string" minOccurs="0"/>
    <xs:element name="entry" type="POCD_MT000040.Entry" minOccurs="0" maxOccurs="unbounded"/>
    <xs:any namespace="##other" processContents="lax" minOccurs="0" maxOccurs="unbounded"/>
  </xs:sequence></xs:complexType>
  <xs:complexType name="POCD_MT000040.Entry"><xs:choice>
    <xs:element name="act" type="POCD_MT000040.Act"/>
    <xs:element name="observation" type="POCD_MT000040.Observation"/>
    <xs:element name="organizer" type="POCD_MT000040.Organizer"/>
    <xs:element name="substanceAdministration" type="POCD_MT000040.SubstanceAdministration"/>
  </xs:choice><xs:attribute name="typeCode" type="xs:string"/></xs:complexType>
  <xs:complexType name="POCD_MT000040.Act"><xs:sequence>
    <xs:element name="templateId" type="II" minOccurs="0" maxOccurs="unbounded"/>
    <xs:element name="code" type="CD"/>
    <xs:element name="statusCode" type="CD" minOccurs="0"/>
  </xs:sequence><xs:attribute name="classCode" type="xs:string"/></xs:complexType>
  <xs:complexType name="POCD_MT000040.Observation"><xs:sequence>
    <xs:element name="code" type="CD"/>
    <xs:element name="value" type="ANY" minOccurs="0"/>
  </xs:sequence><xs:attribute name="classCode" type="xs:string"/></xs:complexType>
  <xs:complexType name="POCD_MT000040.Organizer"><xs:sequence>
    <xs:element name="templateId" type="II" minOccurs="0" maxOccurs="unbounded"/>
    <xs:element name="code" type="CD" minOccurs="0"/>
  </xs:sequence></xs:complexType>
  <xs:complexType name="POCD_MT000040.SubstanceAdministration"><xs:sequence>
    <xs:element name="templateId" type="II" minOccurs="0" maxOccurs="unbounded"/>
    <xs:element name="statusCode" type="CD" minOccurs="0"/>
  </xs:sequence><xs:attribute name="moodCode" type="xs:string"/></xs:complexType>
</xs:schema>"###;

/// Each place of the XML document `XML_SCHEMA` types that the list does not carry.
fn counted_xml(list: &str, document: &str) -> Vec<(String, usize, String)> {
    let files = Files(HashMap::from([
        (format!("{ROOT}schema.xsd"), XML_SCHEMA.to_owned()),
        (format!("{ROOT}carried.txt"), list.to_owned()),
    ]));
    let schema = xsd::compile(&format!("{ROOT}schema.xsd"), &files).expect("the schema");
    let stating = ["*/templateId/@root".to_owned()];
    let carried =
        Carried::read(&files, &format!("{ROOT}carried.txt"), &stating, None).expect("the list");
    carried
        .not_carried_xml(&schema, document)
        .expect("a well-formed document")
        .into_iter()
        .map(|row| (row.place, row.count, row.first))
        .collect()
}

/// A section of `XML_SCHEMA` holding `inside`.
fn section(inside: &str) -> String {
    format!(
        r#"<section xmlns="urn:hl7-org:v3" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
  xsi:schemaLocation="urn:hl7-org:v3 schema.xsd">{inside}</section>"#
    )
}

fn rows(expected: &[(&str, usize, &str)]) -> Vec<(String, usize, String)> {
    expected
        .iter()
        .map(|(place, count, first)| ((*place).to_owned(), *count, (*first).to_owned()))
        .collect()
}

/// `rows` for an XML document, each address written as its steps with an index only where it is not
/// 1: `/section/entry[2]/@typeCode` stands for the address the count gives, each step spelled out
/// in `urn:hl7-org:v3` (an attribute `@xsi:type` in the `xsi` namespace).
fn xml_rows(expected: &[(&str, usize, &str)]) -> Vec<(String, usize, String)> {
    const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
    let selecting = |local: &str, namespace: &str| {
        format!("*[local-name()='{local}' and namespace-uri()='{namespace}']")
    };
    let written = |depth: usize, step: &str| match step.strip_prefix('@') {
        Some("xsi:type") => format!("/@{}", selecting("type", XSI)),
        Some(attribute) => format!("/@{attribute}"),
        None => {
            let (local, index) = match step.split_once('[') {
                Some((local, index)) => (local, index.trim_end_matches(']')),
                None => (step, "1"),
            };
            let named = selecting(local, "urn:hl7-org:v3");
            match depth {
                0 => format!("/{named}"),
                _ => format!("/{named}[{index}]"),
            }
        }
    };
    expected
        .iter()
        .map(|(place, count, first)| {
            let address = first
                .trim_start_matches('/')
                .split('/')
                .enumerate()
                .map(|(depth, step)| written(depth, step))
                .collect();
            ((*place).to_owned(), *count, address)
        })
        .collect()
}

const BUNDLE: &str = r#"{
  "resourceType": "Bundle",
  "entry": [
    {
      "fullUrl": "urn:uuid:1",
      "request": {"method": "POST"},
      "resource": {"resourceType": "ClaimResponse", "outcome": "complete", "request": {"reference": "Claim/1"}}
    },
    {"fullUrl": "urn:uuid:2", "resource": {"resourceType": "Encounter", "status": "finished"}}
  ]
}"#;

const ALLERGY: &str = r#"{
  "resourceType": "AllergyIntolerance",
  "patient": {"reference": "Patient/example"},
  "criticality": "high",
  "code": {"text": "Penicillin"},
  "onsetString": "since childhood",
  "reaction": [
    {
      "substance": {"text": "Penicillin V"},
      "manifestation": [{"text": "Hives"}],
      "note": [
        {"authorString": "Dr. Lee", "text": "Hives within an hour of the first dose."},
        {"authorString": "Dr. Shah", "text": "No reaction to amoxicillin since."}
      ]
    }
  ]
}"#;

const ALLERGY_LIST: &str = "AllergyIntolerance/criticality
AllergyIntolerance/code/**
AllergyIntolerance/reaction/note/text
Annotation/text
";

/// What engine/carried.md says the allergy document counts, read with `ALLERGY_LIST`.
fn allergy_rows() -> Vec<(String, usize, String)> {
    rows(&[
        ("AllergyIntolerance/onsetString", 1, "/onsetString"),
        ("AllergyIntolerance/patient", 1, "/patient"),
        (
            "AllergyIntolerance/reaction/manifestation",
            1,
            "/reaction/0/manifestation/0",
        ),
        (
            "AllergyIntolerance/reaction/substance",
            1,
            "/reaction/0/substance",
        ),
        (
            "Annotation/authorString",
            2,
            "/reaction/0/note/0/authorString",
        ),
    ])
}

/// Reading a document against the list of carried fields
///
/// Each node of a document is carried, passed through on the way to a carried one, or not carried
/// and counted once at its place, by the rules of engine/carried.md, each test here its example.
mod reading_a_document_against_the_list {
    use super::*;

    #[test]
    fn types_a_member_by_the_definitions_key_its_ref_or_its_items_ref_reaches() {
        let files = Files(HashMap::from([(
            format!("{ROOT}schema.json"),
            SCHEMA.to_owned(),
        )]));
        let schema = compile(&format!("{ROOT}schema.json"), &files).expect("the schema");
        let (iri, document) = schema.named();
        let types = SchemaTypes::of(iri, document.expect("the document"));
        assert_eq!(
            types.member("AllergyIntolerance", "patient"),
            Some("Reference")
        );
        assert_eq!(
            types.member("AllergyIntolerance_Reaction", "note"),
            Some("Annotation")
        );
        let claim = json::parse(r#"{"resourceType": "ClaimResponse"}"#).expect("a node");
        assert_eq!(types.chosen("ResourceList", &claim), Some("ClaimResponse"));
        assert_eq!(types.root(&claim), Some("ClaimResponse"));
    }

    #[test]
    fn reads_a_node_that_states_what_it_is_by_its_own_lines_and_one_with_none_as_one_row() {
        assert_eq!(
            counted("Bundle/entry/**\nClaimResponse/outcome\n", BUNDLE),
            rows(&[
                ("ClaimResponse/request", 1, "/entry/0/resource/request"),
                ("Encounter", 1, "/entry/1/resource"),
            ])
        );
    }

    #[test]
    fn names_a_field_of_an_unnamed_type_from_the_named_node_above_it() {
        assert_eq!(
            counted("Bundle/entry/fullUrl\nClaimResponse/outcome\n", BUNDLE),
            rows(&[
                ("Bundle/entry/request", 1, "/entry/0/request"),
                ("ClaimResponse/request", 1, "/entry/0/resource/request"),
                ("Encounter", 1, "/entry/1/resource"),
            ])
        );
    }

    #[test]
    fn counts_each_field_no_line_carries_or_passes_through_once_and_a_note_s_from_annotation() {
        assert_eq!(counted(ALLERGY_LIST, ALLERGY), allergy_rows());
    }

    #[test]
    fn counts_the_author_and_the_time_of_a_note_whose_text_is_carried() {
        let note = r#"{"resourceType": "AllergyIntolerance", "criticality": "low",
            "reaction": [{"note": [{"authorString": "Dr. Lee", "time": "2026-01-01", "text": "Hives"}]}]}"#;
        assert_eq!(
            counted(ALLERGY_LIST, note),
            rows(&[
                (
                    "Annotation/authorString",
                    1,
                    "/reaction/0/note/0/authorString"
                ),
                ("Annotation/time", 1, "/reaction/0/note/0/time"),
            ])
        );
    }

    #[test]
    fn reads_a_data_type_s_lines_inside_a_field_the_list_reaches_and_nowhere_else() {
        let unreached =
            "AllergyIntolerance/criticality\nAllergyIntolerance/code/**\nAnnotation/text\n";
        let counted = counted(unreached, ALLERGY);
        assert!(counted
            .iter()
            .any(|(place, count, _)| place == "AllergyIntolerance/reaction" && *count == 1));
        assert!(
            !counted
                .iter()
                .any(|(place, _, _)| place.starts_with("Annotation")),
            "{counted:?}"
        );
    }

    #[test]
    fn matches_what_is_inside_a_field_carried_without_stars_in_its_own_right() {
        let list = format!("{ALLERGY_LIST}AllergyIntolerance/patient\n");
        let counted = counted(&list, ALLERGY);
        assert!(counted.contains(&(
            "AllergyIntolerance/patient/reference".to_owned(),
            1,
            "/patient/reference".to_owned()
        )));
        assert!(!counted
            .iter()
            .any(|(place, _, _)| place == "AllergyIntolerance/patient"));
    }

    #[test]
    fn takes_nothing_away_with_a_line_that_adds_nothing() {
        let list = format!("{ALLERGY_LIST}AllergyIntolerance/code/text\n");
        assert_eq!(counted(&list, ALLERGY), allergy_rows());
    }

    #[test]
    fn reads_an_extension_by_the_name_the_list_gives_its_url_and_one_unnamed_as_its_url() {
        let patient = r#"{
          "resourceType": "Patient",
          "extension": [
            {
              "url": "http://hl7.org/fhir/us/core/StructureDefinition/us-core-race",
              "extension": [
                {"url": "ombCategory", "valueCoding": {"code": "2028-9"}},
                {"url": "text", "valueString": "Asian"}
              ]
            },
            {"url": "http://hl7.org/fhir/us/core/StructureDefinition/us-core-ethnicity", "valueString": "Not Hispanic"}
          ],
          "_birthDate": {
            "extension": [{"url": "http://hl7.org/fhir/StructureDefinition/data-absent-reason", "valueCode": "unknown"}]
          }
        }"#;
        let list = "Patient/_birthDate/extension
UsCoreRace = http://hl7.org/fhir/us/core/StructureDefinition/us-core-race
UsCoreRace/text/**
DataAbsentReason = http://hl7.org/fhir/StructureDefinition/data-absent-reason
DataAbsentReason/valueCode
";
        assert_eq!(
            counted(list, patient),
            rows(&[
                ("UsCoreRace/ombCategory", 1, "/extension/0/extension/0"),
                (
                    "http://hl7.org/fhir/us/core/StructureDefinition/us-core-ethnicity",
                    1,
                    "/extension/1"
                ),
            ])
        );
    }

    #[test]
    fn counts_a_whole_document_as_one_row_with_an_empty_list() {
        assert_eq!(counted("", ALLERGY), rows(&[("AllergyIntolerance", 1, "")]));
    }

    #[test]
    fn counts_nothing_of_a_document_that_states_no_type_and_has_none_from_the_schema() {
        for document in ["[]", "{}", r#"{"onsetString": "x"}"#, "1"] {
            assert_eq!(counted(ALLERGY_LIST, document), rows(&[]), "{document}");
        }
    }

    #[test]
    fn refuses_a_line_it_cannot_read_naming_its_number() {
        for unreadable in [
            "AllergyIntolerance/ code",
            "AllergyIntolerance//code",
            "/code",
            "AllergyIntolerance/**/code",
            "AllergyIntolerance/*",
            "Race = ",
            "Race/x = http://example.org/race",
            "CCD=2.16.840.1.113883.10.20.22.1.2",
        ] {
            let refused = read(&format!("AllergyIntolerance/criticality\n\n{unreadable}\n"))
                .err()
                .expect("refused")
                .to_string();
            assert!(
                refused.contains(&format!("line 3: {unreadable} is neither a place")),
                "{refused}"
            );
        }
    }

    #[test]
    fn skips_a_comment_line_one_of_spaces_and_a_comment_and_a_comment_after_a_line() {
        let list = "# what the list carries
AllergyIntolerance/criticality  # the code is read, not the display
   # an indented comment

AllergyIntolerance/code/**\t# a tab before it
Annotation/text #no space after
";
        assert_eq!(
            counted(list, ALLERGY),
            counted(
                "AllergyIntolerance/criticality
AllergyIntolerance/code/**
Annotation/text
",
                ALLERGY
            )
        );
    }

    #[test]
    fn ends_a_line_at_its_first_tab_and_ignores_the_cells_after_it() {
        let list =
            "AllergyIntolerance/criticality\tAllergyIntolerance.criticality\tthe level, as written
AllergyIntolerance/code/**   \tCondition.code
Annotation/text  # a comment\tand a cell
CCD = 2.16.840.1.113883.10.20.22.1.2\tthe summary template
";
        assert_eq!(
            counted(list, ALLERGY),
            counted(
                "AllergyIntolerance/criticality
AllergyIntolerance/code/**
Annotation/text
CCD = 2.16.840.1.113883.10.20.22.1.2
",
                ALLERGY
            )
        );
        let refused = read("AllergyIntolerance//code\tits target\n")
            .err()
            .expect("refused")
            .to_string();
        assert!(
            refused.contains("line 1: AllergyIntolerance//code is neither a place"),
            "{refused}"
        );
    }

    #[test]
    fn keeps_a_hash_with_no_space_before_it_as_part_of_a_line() {
        let patient = r#"{
          "resourceType": "Patient",
          "extension": [{"url": "http://example.org/StructureDefinition/race#v2", "valueString": "x"}]
        }"#;
        let list =
            "Race = http://example.org/StructureDefinition/race#v2  # the fragment is the id's
Race/valueString
Patient/gender
";
        assert_eq!(counted(list, patient), rows(&[]));
    }

    #[test]
    fn counts_the_lines_of_comments_and_blanks_in_the_number_of_a_refusal() {
        let refused = read("# one\n\nAllergyIntolerance/criticality # three\n  # four\nAllergyIntolerance//code # five\n")
            .err()
            .expect("refused")
            .to_string();
        assert!(
            refused.contains("line 5: AllergyIntolerance//code is neither a place"),
            "{refused}"
        );
    }

    #[test]
    fn refuses_a_name_that_gives_an_id_a_second_name_naming_its_line() {
        let refused = read(
            "CCD = 2.16.840.1.113883.10.20.22.1.2\nUSRealm = 2.16.840.1.113883.10.20.22.1.2\n",
        )
        .err()
        .expect("refused")
        .to_string();
        assert!(
            refused.contains("line 2: USRealm = 2.16.840.1.113883.10.20.22.1.2"),
            "{refused}"
        );
        assert!(read(
            "CCD = 2.16.840.1.113883.10.20.22.1.2\nCCD = 2.16.840.1.113883.10.20.22.1.2\n"
        )
        .is_ok());
    }

    #[test]
    fn counts_no_row_for_the_underscore_member_of_a_field_no_line_carries() {
        let patient = r#"{
          "resourceType": "Patient",
          "birthDate": "1970-01-01",
          "_birthDate": {"extension": [{"url": "http://hl7.org/fhir/StructureDefinition/data-absent-reason", "valueCode": "unknown"}]}
        }"#;
        assert_eq!(
            counted("Patient/gender\n", patient),
            rows(&[("Patient/birthDate", 1, "/birthDate")])
        );
        let without_the_field = patient.replace("\"birthDate\": \"1970-01-01\",", "");
        assert_eq!(
            counted("Patient/gender\n", &without_the_field),
            rows(&[("Patient/_birthDate", 1, "/_birthDate")])
        );
        assert_eq!(
            counted("Patient/gender\nPatient/birthDate\n", patient),
            rows(&[("Patient/_birthDate", 1, "/_birthDate")])
        );
        let declined = r#"{
          "resourceType": "Patient",
          "_multipleBirthBoolean": {"extension": [{"url": "http://hl7.org/fhir/StructureDefinition/data-absent-reason", "valueCode": "asked-declined"}]}
        }"#;
        assert_eq!(
            counted("Patient/gender\n", declined),
            rows(&[("Patient/_multipleBirthBoolean", 1, "/_multipleBirthBoolean")])
        );
    }

    /// given an XML document
    mod given_an_xml_document {
        use super::*;
        use crate::fixtures::files;
        use crate::library::Named;
        use crate::resolver::Maps;

        #[test]
        fn reads_an_element_by_the_type_its_xsi_type_states_and_counts_no_namespace_declaration_or_other_xsi_attribute(
        ) {
            let document = section(
                r#"<entry><observation classCode="OBS"><code code="1"/>
                <value xsi:type="PQ" value="5" unit="mg"/></observation></entry>"#,
            );
            let list = "POCD_MT000040.Section/entry/observation/value\nPQ/@value\n";
            assert_eq!(
                counted_xml(list, &document),
                xml_rows(&[
                    (
                        "POCD_MT000040.Section/entry/observation/@classCode",
                        1,
                        "/section/entry/observation/@classCode"
                    ),
                    (
                        "POCD_MT000040.Section/entry/observation/code",
                        1,
                        "/section/entry/observation/code"
                    ),
                    ("PQ/@unit", 1, "/section/entry/observation/value/@unit"),
                    (
                        "PQ/@xsi:type",
                        1,
                        "/section/entry/observation/value/@xsi:type"
                    ),
                ])
            );
            let with_types = format!("{list}*/@xsi:type\n");
            assert!(!counted_xml(&with_types, &document)
                .iter()
                .any(|(place, _, _)| place.contains("xsi")));
        }

        #[test]
        fn reads_an_element_by_its_type_in_hl7_s_example_ccd() {
            let mut cda = files("cda");
            cda.insert(
                "carried.txt".to_owned(),
                b"POCD_MT000040.ClinicalDocument/component/structuredBody/component
POCD_MT000040.Section/entry
POCD_MT000040.Act/entryRelationship
POCD_MT000040.Observation/entryRelationship
POCD_MT000040.Observation/value
CD/@code
*/templateId/@extension
*/@xsi:type
"
                .to_vec(),
            );
            let root = "https://example.org/cda/";
            let maps = Maps {
                adapter: Named {
                    iri: root,
                    files: &cda,
                },
                vocabulary: None,
            };
            let schema = xsd::compile(
                &format!("{root}schema/infrastructure/cda/CDA_SDTC.xsd"),
                &maps,
            )
            .expect("HL7's CDA schema compiles");
            let stating = ["*/templateId/@root".to_owned()];
            let carried = Carried::read(&maps, &format!("{root}carried.txt"), &stating, None)
                .expect("the list");
            let document =
                String::from_utf8(cda["hl7-examples/ccd-1.xml"].clone()).expect("the CCD");
            let counted = carried
                .not_carried_xml(&schema, &document)
                .expect("the counted CCD");
            let typed: Vec<(&str, usize)> = counted
                .iter()
                .filter(|row| row.place.starts_with("CD/"))
                .map(|row| (row.place.as_str(), row.count))
                .collect();
            assert_eq!(
                typed,
                [
                    ("CD/@codeSystem", 14),
                    ("CD/@codeSystemName", 7),
                    ("CD/@displayName", 14),
                    ("CD/qualifier", 1),
                ]
            );
            assert!(!counted
                .iter()
                .any(|row| row.place.contains("xsi") || row.place.contains("xmlns")));
        }

        #[test]
        fn types_an_element_the_schema_rejects_by_its_xsi_type_else_by_its_parent_s_type() {
            let document = section(
                r#"<title>Allergies</title><code code="1" codeSystem="2"/>
                <entry><observation classCode="OBS"><value xsi:type="PQ" value="5" unit="mg"/>
                <code code="1"/></observation></entry>"#,
            );
            assert_eq!(
                counted_xml(
                    "POCD_MT000040.Section/title
POCD_MT000040.Section/code
POCD_MT000040.Section/entry/observation/value
POCD_MT000040.Section/entry/observation/code
CD/@code
PQ/@value
",
                    &document
                ),
                xml_rows(&[
                    ("CD/@codeSystem", 1, "/section/code/@codeSystem"),
                    (
                        "POCD_MT000040.Section/entry/observation/@classCode",
                        1,
                        "/section/entry/observation/@classCode"
                    ),
                    ("PQ/@unit", 1, "/section/entry/observation/value/@unit"),
                    (
                        "PQ/@xsi:type",
                        1,
                        "/section/entry/observation/value/@xsi:type"
                    ),
                ])
            );
        }

        #[test]
        fn counts_an_attribute_as_at_its_name_under_the_type_whose_line_reaches_it() {
            assert_eq!(
                counted_xml(
                    "POCD_MT000040.Section/code\nPOCD_MT000040.Section/title\nCD/@code\n",
                    &section(r#"<code code="1" codeSystem="2"/><title>Allergies</title>"#)
                ),
                xml_rows(&[("CD/@codeSystem", 1, "/section/code/@codeSystem")])
            );
        }

        #[test]
        fn addresses_the_first_of_two_sibling_elements_by_its_position_so_that_it_selects_one_node()
        {
            let document = section(
                r#"<entry typeCode="A"><observation classCode="OBS"><code code="1"/></observation></entry>
                <entry typeCode="B"><observation classCode="OBS"><code code="2"/></observation></entry>"#,
            );
            let section = "/*[local-name()='section' and namespace-uri()='urn:hl7-org:v3']";
            let entry = "/*[local-name()='entry' and namespace-uri()='urn:hl7-org:v3'][1]";
            let counted = counted_xml("POCD_MT000040.Section/entry/observation/code\n", &document);
            let typed: Vec<_> = counted
                .iter()
                .filter(|(place, _, _)| place == "POCD_MT000040.Section/entry/@typeCode")
                .collect();
            assert_eq!(
                typed,
                [&(
                    "POCD_MT000040.Section/entry/@typeCode".to_owned(),
                    2,
                    format!("{section}{entry}/@typeCode")
                )]
            );
        }

        #[test]
        fn addresses_an_element_in_another_namespace_where_no_prefix_is_bound() {
            let document = section(r#"<x:thing xmlns:x="urn:example:other"/>"#);
            let counted = counted_xml("POCD_MT000040.Section/title\n", &document);
            let other: Vec<_> = counted
                .iter()
                .filter(|(place, _, _)| place.ends_with("thing"))
                .map(|(_, _, first)| first.as_str())
                .collect();
            assert_eq!(
                other,
                [
                    "/*[local-name()='section' and namespace-uri()='urn:hl7-org:v3']\
                  /*[local-name()='thing' and namespace-uri()='urn:example:other'][1]"
                ]
            );
        }

        #[test]
        fn names_a_node_with_two_ids_from_the_first_the_list_names_in_document_order() {
            let document = section(
                r#"<templateId root="1.1"/><templateId root="1.2" extension="2015-08-01"/>
                <code code="1"/><title>Summary</title>"#,
            );
            let lines = "Second/code/@code\n*/templateId/@extension\n";
            assert_eq!(
                counted_xml(&format!("First = 1.1\nSecond = 1.2\n{lines}"), &document),
                xml_rows(&[("First/title", 1, "/section/title")])
            );
            assert_eq!(
                counted_xml(&format!("Second = 1.2\n{lines}"), &document),
                xml_rows(&[("Second/title", 1, "/section/title")])
            );
        }

        #[test]
        fn reads_an_element_stating_no_id_by_the_lines_above_it_and_one_stating_an_id_by_its_own() {
            let document = section(
                r#"<templateId root="2.6.1"/>
                <entry><act classCode="ACT"><code code="1"/><statusCode code="active"/></act></entry>
                <entry><act classCode="ACT"><templateId root="4.30"/><code code="1"/>
                <statusCode code="active"/></act></entry>"#,
            );
            assert_eq!(
                counted_xml(
                    "AllergiesSection = 2.6.1
AllergyConcernAct = 4.30
AllergiesSection/entry/act/code/@code
AllergyConcernAct/statusCode/@code
*/templateId/@extension
",
                    &document
                ),
                xml_rows(&[
                    (
                        "AllergiesSection/entry/act/@classCode",
                        1,
                        "/section/entry/act/@classCode"
                    ),
                    (
                        "AllergiesSection/entry/act/statusCode",
                        1,
                        "/section/entry/act/statusCode"
                    ),
                    (
                        "AllergyConcernAct/@classCode",
                        1,
                        "/section/entry[2]/act/@classCode"
                    ),
                    ("AllergyConcernAct/code", 1, "/section/entry[2]/act/code"),
                ])
            );
        }

        #[test]
        fn reads_a_node_whose_ids_the_list_names_none_of_by_its_schema_type_s_lines_else_counts_it_as_its_first_id(
        ) {
            let document = section(
                r#"<templateId root="2.16.840.1.113883.10.20.22.2.15"/>
                <code code="10157-6" codeSystem="2.16.840.1.113883.6.1"/><title>Family History</title>
                <entry><organizer><templateId root="2.16.840.1.113883.10.20.22.4.45"/>
                <code code="x"/></organizer></entry>"#,
            );
            assert_eq!(
                counted_xml(
                    "POCD_MT000040.Section/code/@code
POCD_MT000040.Section/title
POCD_MT000040.Section/entry
*/templateId/@extension
",
                    &document
                ),
                xml_rows(&[
                    (
                        "2.16.840.1.113883.10.20.22.2.15/code/@codeSystem",
                        1,
                        "/section/code/@codeSystem"
                    ),
                    (
                        "2.16.840.1.113883.10.20.22.4.45",
                        1,
                        "/section/entry/organizer"
                    ),
                ])
            );
            assert_eq!(
                counted_xml("*/templateId/@extension\n", &document),
                xml_rows(&[("2.16.840.1.113883.10.20.22.2.15", 1, "/section")])
            );
        }

        #[test]
        fn reads_an_unnamed_section_by_its_schema_type_and_a_named_template_inside_it_by_its_own_lines(
        ) {
            let document = section(
                r#"<templateId root="2.16.840.1.113883.10.20.22.2.1"/>
                <code code="10160-0"/><title>Medications</title>
                <entry typeCode="DRIV"><substanceAdministration moodCode="EVN">
                <templateId root="2.16.840.1.113883.10.20.22.4.16"/><statusCode code="completed"/>
                </substanceAdministration></entry>"#,
            );
            assert_eq!(
                counted_xml(
                    "MedicationActivity = 2.16.840.1.113883.10.20.22.4.16
POCD_MT000040.Section/code/@code
POCD_MT000040.Section/title
POCD_MT000040.Section/entry
MedicationActivity/statusCode/@code
MedicationActivity/@moodCode
*/templateId/@extension
",
                    &document
                ),
                xml_rows(&[(
                    "2.16.840.1.113883.10.20.22.2.1/entry/@typeCode",
                    1,
                    "/section/entry/@typeCode"
                )])
            );
        }
    }
}

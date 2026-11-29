use super::json_types::JsonTypes;
use super::Carried;
use crate::error::{Error, Result};
use crate::json;
use crate::resolver::Resolver;
use crate::validate::json_schema::compile;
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

fn rows(expected: &[(&str, usize, &str)]) -> Vec<(String, usize, String)> {
    expected
        .iter()
        .map(|(place, count, first)| ((*place).to_owned(), *count, (*first).to_owned()))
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
        let types = JsonTypes::of(iri, document.expect("the document"));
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
    fn refuses_a_line_it_cannot_read_naming_its_number() {
        for unreadable in [
            "AllergyIntolerance/ code",
            "AllergyIntolerance//code",
            "/code",
            "AllergyIntolerance/**/code",
            "AllergyIntolerance/*",
            "Race = ",
            "Race/x = http://example.org/race",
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
}

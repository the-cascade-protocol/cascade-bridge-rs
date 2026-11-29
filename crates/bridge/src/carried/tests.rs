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
}

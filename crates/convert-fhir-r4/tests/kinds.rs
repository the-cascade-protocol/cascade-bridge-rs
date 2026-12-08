//! Which Observations are lab results.
//!
//! A category of laboratory makes a lab result; another category makes none. With no category, a
//! LOINC code makes one unless a LOINC code it carries is a vital sign's. An Observation with
//! members is a panel, and no panel is a lab result. One that is none is no record, and is
//! reported.

use cascade_convert::convert;
use cascade_convert_fhir_r4::FhirR4;
use serde_json::{json, Value};
use std::path::Path;

const CATEGORIES: &str = "http://terminology.hl7.org/CodeSystem/observation-category";

fn category(code: &str) -> Value {
    json!([{ "coding": [{ "system": CATEGORIES, "code": code }] }])
}

fn loinc(code: &str) -> Value {
    json!({ "coding": [{ "system": "http://loinc.org", "code": code }] })
}

/// Whether the one Observation of a Bundle became a record, and how often it was reported.
fn converted(observation: Value) -> (usize, usize) {
    let adapter = FhirR4::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tables")).unwrap();
    let bundle = json!({ "resourceType": "Bundle", "entry": [{ "resource": observation }] });
    let result = convert(bundle.to_string().as_bytes(), &adapter).unwrap();
    (result.records, result.findings.len())
}

#[test]
fn a_category_of_laboratory_makes_a_lab_result() {
    let observation = json!({ "resourceType": "Observation", "category": category("laboratory") });
    assert_eq!(converted(observation), (1, 0));
}

#[test]
fn another_category_makes_none_even_with_a_loinc_code() {
    let observation = json!({ "resourceType": "Observation", "category": category("survey"), "code": loinc("718-7") });
    assert_eq!(converted(observation), (0, 1));
}

#[test]
fn with_no_category_a_loinc_code_makes_a_lab_result() {
    let observation = json!({ "resourceType": "Observation", "code": loinc("718-7") });
    assert_eq!(converted(observation), (1, 0));
}

#[test]
fn with_no_category_a_vital_sign_is_no_lab_result() {
    let observation = json!({ "resourceType": "Observation", "code": loinc("8867-4") });
    assert_eq!(converted(observation), (0, 1));
}

#[test]
fn with_no_category_and_no_loinc_code_it_is_no_lab_result() {
    let observation = json!({ "resourceType": "Observation", "code": { "text": "Mood" } });
    assert_eq!(converted(observation), (0, 1));
}

#[test]
fn a_panel_is_no_lab_result() {
    let observation = json!({
        "resourceType": "Observation",
        "category": category("laboratory"),
        "hasMember": [{ "reference": "Observation/a" }],
    });
    assert_eq!(converted(observation), (0, 1));
}

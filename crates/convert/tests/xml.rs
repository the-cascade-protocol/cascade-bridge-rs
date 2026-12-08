use cascade_convert::xml::{parse, slashed, xpath, xpath_within, Namespaces};
use serde_json::json;

const NAMESPACES: &Namespaces = &[("urn:hl7-org:v3", ""), ("urn:hl7-org:sdtc", "sdtc")];
const DOCUMENT: &str = r#"<ClinicalDocument xmlns="urn:hl7-org:v3" xmlns:sdtc="urn:hl7-org:sdtc" xmlns:other="urn:other">
  <id root="1.2"/>
  <id root="1.3" other:kind="x"/>
  <patient><name>Ada <given>B</given></name><sdtc:deceasedInd value="false"/></patient>
</ClinicalDocument>"#;

#[test]
fn an_element_is_its_attributes_its_children_by_name_and_its_text() {
    assert_eq!(
        parse(DOCUMENT.as_bytes(), NAMESPACES).unwrap(),
        json!({ "ClinicalDocument": [{
            "id": [{ "@root": "1.2" }, { "@root": "1.3", "@{urn:other}kind": "x" }],
            "patient": [{
                "name": [{ "given": [{ "#text": "B" }], "#text": "Ada " }],
                "sdtc:deceasedInd": [{ "@value": "false" }],
            }],
        }] })
    );
}

#[test]
fn a_document_that_is_not_well_formed_is_refused() {
    assert!(parse(b"<a><b></a>", NAMESPACES).is_err());
}

#[test]
fn a_place_is_xpath_by_local_name_namespace_and_position_from_one() {
    assert_eq!(xpath("", NAMESPACES), "");
    assert_eq!(
        xpath("/ClinicalDocument/0/id/1/@root", NAMESPACES),
        concat!(
            "/*[local-name()='ClinicalDocument' and namespace-uri()='urn:hl7-org:v3']",
            "/*[local-name()='id' and namespace-uri()='urn:hl7-org:v3'][2]/@root"
        )
    );
}

#[test]
fn a_place_within_an_element_has_no_slash_first_and_every_step_its_position() {
    assert_eq!(xpath_within("", NAMESPACES), "");
    assert_eq!(
        xpath_within("/sdtc:deceasedInd/0/#text", NAMESPACES),
        "*[local-name()='deceasedInd' and namespace-uri()='urn:hl7-org:sdtc'][1]/text()"
    );
}

#[test]
fn a_path_written_with_slashes_reaches_every_element_of_each_name() {
    assert_eq!(
        slashed("patient/sdtc:deceasedInd/@value"),
        "$['patient'][*]['sdtc:deceasedInd'][*]['@value']"
    );
    assert_eq!(slashed("name/text()"), "$['name'][*]['#text']");
}

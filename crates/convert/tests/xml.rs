use cascade_convert::xml::{lines, parse, runs, slashed, xpath, xpath_within, Namespaces};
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
        parse(DOCUMENT.as_bytes(), NAMESPACES, &[]).unwrap(),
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
    assert!(parse(b"<a><b></a>", NAMESPACES, &[]).is_err());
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

const PROSE: &str = r#"<section xmlns="urn:hl7-org:v3"><title>Problems</title><text>Seen
  <content ID="a">mild  <b>asthma</b></content> <content>today</content><br/>and <list><item>one</item><item> two </item></list></text></section>"#;

#[test]
fn an_element_of_prose_keeps_the_order_of_what_it_holds_and_one_outside_it_does_not() {
    let tree = parse(PROSE.as_bytes(), NAMESPACES, &["text"]).unwrap();
    let section = &tree["section"][0];
    assert_eq!(section.get("#runs"), None);
    assert_eq!(
        section["text"][0]["#runs"],
        json!([
            "Seen\n  ",
            ["content", 0],
            " ",
            ["content", 1],
            ["br", 0],
            "and ",
            ["list", 0]
        ])
    );
    assert_eq!(
        section["text"][0]["content"][0]["#runs"],
        json!(["mild  ", ["b", 0]])
    );
}

#[test]
fn prose_is_read_as_lines_broken_at_the_elements_named_each_lines_white_space_one_space() {
    let tree = parse(PROSE.as_bytes(), NAMESPACES, &["text"]).unwrap();
    let text = &tree["section"][0]["text"][0];
    assert_eq!(
        lines(text, &["br", "list", "item"]),
        "Seen mild asthma today\nand\none\ntwo"
    );
    assert_eq!(lines(&text["content"][0], &["br"]), "mild asthma");
    assert_eq!(lines(&tree["section"][0]["title"][0], &["br"]), "Problems");
}

#[test]
fn the_runs_of_text_directly_inside_an_element_are_read_in_order() {
    let tree = parse(PROSE.as_bytes(), NAMESPACES, &["text"]).unwrap();
    let text = &tree["section"][0]["text"][0];
    assert_eq!(runs(text), ["Seen\n  ", " ", "and "]);
    assert_eq!(runs(&tree["section"][0]["title"][0]), ["Problems"]);
}

use crate::error::Result;
use crate::fixtures::{address, annotations, says, tiny, Variant, BRIDGE, OA, SH};
use crate::load::load_adapter;
use crate::query::Profile;
use crate::resolver::Resolver;
use crate::run::{convert_with, prepare, Asked, Conversion, Source};
use oxrdf::Quad;

const SUMMARY_LOSES_ITS_MARKUP: &str = "urn:example:catalog#summaryLosesItsMarkup";

/// The tiny adapter, its item mapping's text replaced by this CONSTRUCT and WHERE.
fn mapping(construct_where: &str) -> Variant {
    Variant::of(tiny()).with(
        "mapping/item.rq",
        format!(
            r#"
PREFIX rdf:    <http://www.w3.org/1999/02/22-rdf-syntax-ns#>
PREFIX sh:     <http://www.w3.org/ns/shacl#>
PREFIX fx:     <http://sparql.xyz/facade-x/ns/>
PREFIX xyz:    <http://sparql.xyz/facade-x/data/>
PREFIX bridge: <https://ns.cascadeprotocol.org/bridge/v1-draft#>
PREFIX ex:     <urn:example:catalog#>
{construct_where}
"#
        ),
    )
}

/// Each item's title refused rather than carried.
fn refusing_titles() -> Variant {
    mapping(
        r#"
CONSTRUCT {
  ?s a ex:Item .
  ?refusal bridge:gap ex:summaryLosesItsMarkup ; bridge:at "title[1]" ; sh:value ?title .
}
WHERE {
  ?item a fx:root, xyz:item ; xyz:id ?id .
  BIND(IRI(CONCAT("urn:example:item:", ?id)) AS ?s)
  OPTIONAL { ?item ?slot ?t . ?t a xyz:title ; rdf:_1 ?title . }
  BIND(IF(BOUND(?title), BNODE(), 1/0) AS ?refusal)
}
"#,
    )
}

fn converted(resolver: Variant, asked: Asked) -> Result<Conversion> {
    let adapter = load_adapter(&resolver).expect("adapter");
    let prepared = prepare(&adapter, &resolver).expect("prepared");
    let iri = format!("{}fixtures/in/two.xml", resolver.root());
    let xml = resolver.read(&iri).expect("input");
    let source = Source {
        iri: &iri,
        envelope: None,
        bytes: &xml,
        facts: None,
    };
    convert_with(&prepared, source, &Profile::default(), asked)
}

/// Each refusal's record, its place in the record and its value.
fn refused(findings: &[Quad]) -> Vec<[String; 3]> {
    annotations(findings)
        .iter()
        .filter(|a| says(findings, a, &format!("{OA}hasBody")) == SUMMARY_LOSES_ITS_MARKUP)
        .map(|a| {
            let (record, within) = address(findings, a);
            [record, within, says(findings, a, &format!("{SH}value"))]
        })
        .collect()
}

/// Every triple of the graph naming a refusal's term or its refused value.
fn refusal_triples(conversion: &Conversion) -> Vec<String> {
    let refusal_terms = [format!("{BRIDGE}gap"), format!("{BRIDGE}at")];
    conversion
        .quads
        .iter()
        .filter(|q| {
            refusal_terms
                .iter()
                .any(|term| q.predicate.as_str() == term)
                || q.object.to_string() == "\"First\""
        })
        .map(|q| q.to_string())
        .collect()
}

mod tests {
    use super::*;

    /// A mapping's refusals · Conversion::findings()
    mod a_mapping_s_refusals {
        use super::*;

        #[test]
        fn a_refused_value_is_reported_as_a_finding_at_its_place() {
            let conversion = converted(refusing_titles(), Asked::ALL).expect("conversion");
            assert_eq!(
                refused(&conversion.findings),
                [["/catalog/item[1]", "title[1]", "First"]]
            );
        }

        #[test]
        fn a_refusal_is_never_in_the_pod() {
            let conversion = converted(refusing_titles(), Asked::ALL).expect("conversion");
            assert_eq!(refusal_triples(&conversion), Vec::<String>::new());
        }

        #[test]
        fn a_mapping_that_refuses_on_a_record_s_own_node_stops_the_conversion() {
            let on_the_record = mapping(
                r#"
CONSTRUCT { ?s a ex:Item ; bridge:gap ex:summaryLosesItsMarkup . }
WHERE {
  ?item a fx:root, xyz:item ; xyz:id ?id .
  BIND(IRI(CONCAT("urn:example:item:", ?id)) AS ?s)
}
"#,
            );
            let error = converted(on_the_record, Asked::ALL)
                .err()
                .map(|error| error.to_string())
                .unwrap_or_default();
            assert!(error.contains("mapping/item.rq"), "{error}");
        }
    }
}

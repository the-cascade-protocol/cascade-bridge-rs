use crate::fixtures::{objects, tiny, Variant, CRATE};
use crate::load::load_adapter;
use crate::query::Profile;
use crate::resolver::Resolver;
use crate::run::{convert_with, prepare, Asked, Conversion, Source};
use oxrdf::Term;

const EX: &str = "urn:example:catalog#";
const PREFIXES: &str = "PREFIX rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#>
PREFIX fx: <http://sparql.xyz/facade-x/ns/>
PREFIX xyz: <http://sparql.xyz/facade-x/data/>
PREFIX ex: <urn:example:catalog#>
";

/// The tiny adapter with a record table query constructing `rows` from each item, and its item
/// mapping writing `construct` where it matches `matching`.
fn with_a_record_table(rows: &str, construct: &str, matching: &str) -> Variant {
    Variant::of(tiny())
        .with(
            "mapping/record-table.rq",
            format!(
                "{PREFIXES}CONSTRUCT {{ {rows} }}
WHERE {{ ?item a fx:root, xyz:item ; xyz:id ?id . OPTIONAL {{ ?item ?slot ?t . ?t a xyz:title }} }}"
            ),
        )
        .with(
            "mapping/item.rq",
            format!(
                "{PREFIXES}CONSTRUCT {{ {construct} }}
WHERE {{
  ?item a fx:root, xyz:item ; xyz:id ?id .
  BIND(IRI(CONCAT(\"urn:example:item:\", ?id)) AS ?s)
  {matching}
}}"
            ),
        )
        .replacing(
            CRATE,
            "\"bridge:detectQuery\": \"bridge:detectQuery\",",
            "\"bridge:detectQuery\": \"bridge:detectQuery\",\n      \"bridge:recordTableQuery\": \"bridge:recordTableQuery\",",
        )
        .replacing(
            CRATE,
            "\"bridge:detectQuery\": { \"@id\": \"mapping/detect.rq\" },",
            "\"bridge:detectQuery\": { \"@id\": \"mapping/detect.rq\" },\n      \"bridge:recordTableQuery\": { \"@id\": \"mapping/record-table.rq\" },",
        )
}

fn converted(resolver: &Variant) -> Conversion {
    let adapter = load_adapter(resolver).expect("adapter");
    let prepared = prepare(&adapter, resolver).expect("prepared");
    let iri = format!("{}fixtures/in/two.xml", resolver.root());
    let xml = resolver.read(&iri).expect("input");
    let source = Source {
        iri: &iri,
        envelope: None,
        bytes: &xml,
        facts: None,
    };
    let conversion = convert_with(&prepared, source, &Profile::default(), Asked::ALL);
    conversion.expect("conversion")
}

fn titles(conversion: &Conversion, item: &str) -> Vec<String> {
    objects(&conversion.quads, item, &format!("{EX}title"))
        .into_iter()
        .map(|title| match title {
            Term::Literal(literal) => literal.value().to_owned(),
            other => other.to_string(),
        })
        .collect()
}

mod tests {
    use super::*;

    /// Converting a document · Loaded::accepts(), Loaded::convert(), Conversion
    mod converting_a_document {
        use super::*;

        #[test]
        fn a_mapping_reads_a_row_its_record_s_table_wrote_about_a_node_of_the_document() {
            let conversion = converted(&with_a_record_table(
                "?item ex:titleElement ?t",
                "?s ex:title ?title .",
                "?item ex:titleElement ?t . ?t rdf:_1 ?title .",
            ));
            assert_eq!(titles(&conversion, "<urn:example:item:1>"), ["First"]);
        }

        #[test]
        fn a_record_table_s_rows_never_reach_the_pod() {
            let conversion = converted(&with_a_record_table(
                "?item ex:titleElement ?t",
                "?s ex:title ?title .",
                "?item ex:titleElement ?t . ?t rdf:_1 ?title .",
            ));
            let row = format!("{EX}titleElement");
            let rows: Vec<String> = conversion
                .quads
                .iter()
                .chain(&conversion.findings)
                .filter(|quad| quad.predicate.as_str() == row)
                .map(|quad| quad.to_string())
                .collect();
            assert_eq!(rows, Vec::<String>::new());
        }

        #[test]
        fn one_record_does_not_see_another_record_s_rows() {
            let conversion = converted(&with_a_record_table(
                "[] ex:holds ?id",
                "?s ex:title ?held .",
                "?holder ex:holds ?held .",
            ));
            assert_eq!(titles(&conversion, "<urn:example:item:1>"), ["1"]);
            assert_eq!(titles(&conversion, "<urn:example:item:2>"), ["2"]);
        }
    }
}

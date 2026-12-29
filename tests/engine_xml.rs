//! What the converter does for an adapter of an XML source, shown on a small one: a document
//! is `<list>` of `<item>` elements, each item a record.

use cascade_convert::xml::Namespaces;
use cascade_convert::{
    accepts, convert_asking, literal, Adapter, Asked, CodeSystems, Ctx, Finding, Index, Make,
    Merged, Object, Out, Params, Record, Release, Rule, Source, Subject, Table,
};
use serde_json::Value;

const NAMESPACES: &Namespaces = &[("urn:example:list", "")];
const ITEM: &str = "
kind: Item
from: { type: item }
becomes: ex:Item
rows:
  - { path: name/text(), predicate: ex:name, rule: text }
  - { path: '@code', rule: not-carried, gap: ex:codeNotCarried }
  - { path: name/text(), predicate: ex:part, rule: twin }
";
const DOCUMENT: &str = r#"<list xmlns="urn:example:list">
  <item code="c"><name>one</name><extra>x</extra></item>
  <item><name>two</name></item>
</list>"#;
/// The first item and the second, as XPath from the document's top.
const FIRST: &str = "/*[local-name()='list' and namespace-uri()='urn:example:list']/*[local-name()='item' and namespace-uri()='urn:example:list'][1]";
const SECOND: &str = "/*[local-name()='list' and namespace-uri()='urn:example:list']/*[local-name()='item' and namespace-uri()='urn:example:list'][2]";

/// A rule of this file's own: it writes its value as two nodes that say the same.
struct Twin {
    predicate: String,
}

impl Twin {
    fn make(row: &mut Params) -> Result<Box<dyn Rule>, String> {
        Ok(Box::new(Twin {
            predicate: row.predicate()?,
        }))
    }
}

impl Rule for Twin {
    fn apply<'t>(&'t self, value: &Value, _: &str, _: &Ctx, out: &mut Out<'_, 't>) {
        let Some(written) = literal(value) else {
            return;
        };
        for key in ["one", "two"] {
            out.write_on(
                Subject::Version,
                &self.predicate,
                Object::Node(key.to_owned()),
            );
            out.write_on(
                Subject::Node(key.to_owned()),
                "urn:example#partName",
                written.clone(),
            );
        }
    }
}

fn shared(name: &str) -> Option<Make> {
    match name {
        "twin" => Some(Twin::make as Make),
        other => cascade_convert::rules::shared(other),
    }
}

struct Listed {
    tables: Vec<Table>,
    codes: CodeSystems,
}

fn adapter() -> Listed {
    Listed {
        tables: Table::load(&[ITEM.to_owned()], &[("ex", "urn:example#")], &shared).unwrap(),
        codes: CodeSystems::default(),
    }
}

impl Adapter for Listed {
    fn accepts(&self, document: &Value) -> bool {
        document.get("list").is_some()
    }

    fn records<'d>(&self, document: &'d Value, _: &Source) -> (Vec<Record<'d>>, Index<'d>) {
        let items = document["list"][0]["item"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let records = items.iter().enumerate().map(|(place, item)| Record {
            table: 0,
            name: format!("urn:example:record:{place}"),
            selector: format!("/list/0/item/{place}"),
            step: String::new(),
            envelope: item,
            resource: item,
            place: format!("/list/0/item/{place}"),
            address: None,
        });
        (records.collect(), Index::default())
    }

    fn xml(&self) -> Option<&'static Namespaces> {
        Some(NAMESPACES)
    }

    fn tables(&self) -> &[Table] {
        &self.tables
    }

    fn codes(&self) -> &CodeSystems {
        &self.codes
    }

    fn release(&self) -> Release {
        Release {
            label: "listed".to_owned(),
            version: "1".to_owned(),
        }
    }

    fn merged(&self, merge: &Merged) -> Option<Finding> {
        Some(Finding {
            gap: "urn:example#twinsMerged".to_owned(),
            record: merge.record.clone(),
            at: "/name/0".to_owned(),
            value: None,
        })
    }
}

fn converted(asked: Asked) -> cascade_convert::Converted {
    convert_asking(DOCUMENT.as_bytes(), &adapter(), None, asked).unwrap()
}

#[test]
fn a_document_is_accepted_where_it_is_xml_of_the_adapters_format() {
    let adapter = adapter();
    assert!(accepts(DOCUMENT.as_bytes(), &adapter));
    assert!(!accepts(b"<other/>", &adapter));
    assert!(!accepts(b"<list", &adapter));
}

#[test]
fn a_document_that_is_not_xml_is_refused_as_that() {
    let refused = convert_asking(b"<list", &adapter(), None, Asked::default());
    assert!(refused.is_err_and(|why| why.starts_with("the document is not XML: ")));
}

#[test]
fn a_row_reads_by_a_path_written_with_slashes() {
    let graph = converted(Asked::default()).graph;
    let mut names: Vec<&str> = graph
        .lines()
        .filter_map(|line| line.split_once(" <urn:example#name> "))
        .map(|(_, name)| name)
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["\"one\" .", "\"two\" ."]);
}

#[test]
fn a_record_is_selected_in_the_document_by_xpath() {
    let graph = converted(Asked::default()).graph;
    let selected: Vec<&str> = graph
        .lines()
        .filter_map(|line| line.split_once(" <http://www.w3.org/1999/02/22-rdf-syntax-ns#value> "))
        .map(|(_, place)| place)
        .collect();
    assert_eq!(
        selected,
        [format!("\"{FIRST}\" ."), format!("\"{SECOND}\" .")]
    );
    assert_eq!(
        graph
            .matches("<http://www.w3.org/ns/oa#XPathSelector>")
            .count(),
        2
    );
    assert!(!graph.contains("rfc6901"));
}

#[test]
fn a_node_merged_into_its_twin_is_reported_at_its_record_by_xpath() {
    let merged = converted(Asked::default()).merged;
    let at: Vec<(&str, &str, &str)> = merged
        .iter()
        .map(|merge| (&*merge.record, &*merge.merged, &*merge.kept))
        .collect();
    assert_eq!(at, [(FIRST, "two", "one"), (SECOND, "two", "one")]);
}

#[test]
fn the_triples_counted_are_the_lines_written() {
    let converted = converted(Asked::default());
    assert_eq!(converted.triples, converted.graph.lines().count());
}

#[test]
fn a_finding_is_at_its_record_by_xpath_and_from_there_by_xpath_with_no_slash_first() {
    let findings: Vec<(String, String, String)> = converted(Asked::default())
        .findings
        .into_iter()
        .filter(|finding| finding.gap != "urn:example#twinsMerged")
        .map(|finding| (finding.gap, finding.record, finding.at))
        .collect();
    assert_eq!(
        findings,
        [(
            "urn:example#codeNotCarried".to_owned(),
            FIRST.to_owned(),
            "@code".to_owned()
        )]
    );
}

#[test]
fn what_the_adapter_says_of_a_merge_is_a_finding_at_its_record_by_xpath() {
    let name = "*[local-name()='name' and namespace-uri()='urn:example:list'][1]";
    let findings: Vec<(String, String, String)> = converted(Asked::default())
        .findings
        .into_iter()
        .filter(|finding| finding.gap == "urn:example#twinsMerged")
        .map(|finding| (finding.gap, finding.record, finding.at))
        .collect();
    let gap = "urn:example#twinsMerged".to_owned();
    assert_eq!(
        findings,
        [
            (gap.clone(), FIRST.to_owned(), name.to_owned()),
            (gap, SECOND.to_owned(), name.to_owned())
        ]
    );
}

#[test]
fn a_place_no_row_carries_is_addressed_by_xpath() {
    let asked = Asked {
        not_carried: true,
        ..Asked::default()
    };
    let left: Vec<(String, usize, String)> = converted(asked)
        .not_carried
        .into_iter()
        .map(|left| (left.place, left.count, left.first))
        .collect();
    let extra = "*[local-name()='extra' and namespace-uri()='urn:example:list'][1]";
    assert_eq!(
        left,
        [
            ("item/@code".to_owned(), 1, format!("{FIRST}/@code")),
            ("item/extra".to_owned(), 1, format!("{FIRST}/{extra}")),
        ]
    );
}

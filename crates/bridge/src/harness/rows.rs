use crate::fixtures::{tiny_with_vocabularies, Variant};
use crate::harness::{run_manifest, EntryResult, Outcome, RunOptions};
use crate::load::load_adapter;

const MANIFEST: &str = "fixtures/manifest.ttl";
const ENTRIES: &str = "mf:entries ( <#pass> <#graph-fail> <#findings-fail> <#findings-repeated> <#census> <#shapes> <#input-only> <#dataset> )";
const CATALOG: &str = "urn:example:catalog#";
const SHACL: &str = "http://www.w3.org/ns/shacl#";
const CENSUS: &str = "https://ns.cascadeprotocol.org/cascade#SourcePathNotAccounted";
const UNDECLARED: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#predicateNotDeclared";
const SCHEMA_RULE: &str = "https://www.w3.org/TR/xmlschema-1/#cvc-complex-type";

/// A conversion test of the tiny adapter that names `result` beside its graph, and `on_the_test`
/// on itself, with the files it reads.
struct Case {
    input: &'static str,
    graph: Option<&'static str>,
    facts: bool,
    on_the_test: String,
    result: String,
    files: Vec<(&'static str, String)>,
    note_query: Vec<(&'static str, String)>,
}

/// What the note query ends with, where a rewrite adds to the finding it constructs.
const NOTE_FINDING_ENDS: &str = "sh:resultSeverity sh:Info .\n}";

impl Case {
    fn of(input: &'static str, graph: &'static str) -> Self {
        Self {
            input,
            graph: Some(graph),
            facts: false,
            on_the_test: String::new(),
            result: String::new(),
            files: Vec::new(),
            note_query: Vec::new(),
        }
    }

    /// The finding the note query constructs also says `more`, as `sh:value` or another
    /// predicate would be said in its template.
    fn the_note_finding_also(mut self, more: &str) -> Self {
        self.note_query.push((
            NOTE_FINDING_ENDS,
            format!("sh:resultSeverity sh:Info ;\n    {more} .\n}}"),
        ));
        self
    }

    /// The note query constructs its finding at `severity`.
    fn the_note_finding_at(mut self, severity: &str) -> Self {
        self.note_query.push((
            NOTE_FINDING_ENDS,
            format!("sh:resultSeverity sh:{severity} .\n}}"),
        ));
        self
    }

    fn without_the_graph(mut self) -> Self {
        self.graph = None;
        self
    }

    fn with_the_facts(mut self) -> Self {
        self.facts = true;
        self
    }

    fn naming(mut self, property: &str) -> Self {
        self.on_the_test.push_str(property);
        self
    }

    fn rows(mut self, rows: &[&str]) -> Self {
        self.result = "bridge:expectedFindingRows <findings/subject.tsv>".to_owned();
        self.files.push((
            "fixtures/findings/subject.tsv",
            format!("?body\t?record\t?at\t?value\n{}", lines(rows)),
        ));
        self
    }

    fn counted_rows(mut self, rows: &[&str]) -> Self {
        self.result = "bridge:expectedFindingRows <findings/subject.tsv>".to_owned();
        self.files.push((
            "fixtures/findings/subject.tsv",
            format!("?body\t?record\t?at\t?value\t?count\n{}", lines(rows)),
        ));
        self
    }

    fn and_the_findings_file(mut self) -> Self {
        self.result
            .push_str(" ; bridge:expectedFindings <findings/two.ttl>");
        self
    }

    fn file(mut self, text: &str) -> Self {
        self.result = "bridge:expectedFindingRows <findings/subject.tsv>".to_owned();
        self.files
            .push(("fixtures/findings/subject.tsv", text.to_owned()));
        self
    }

    fn judged(self) -> EntryResult {
        let facts = if self.facts {
            " ; bridge:facts <facts/catalog.ttl>"
        } else {
            ""
        };
        let named: Vec<String> = self
            .graph
            .map(|graph| format!("bridge:expectedGraph <expected/{graph}>"))
            .into_iter()
            .chain(Some(self.result.clone()).filter(|result| !result.is_empty()))
            .collect();
        let result = if named.is_empty() {
            String::new()
        } else {
            format!(" ;\n  mf:result [ {} ]", named.join(" ; "))
        };
        let entry = format!(
            "<#subject> a bridge:IsomorphicConversionTest ;\n  mf:name \"subject\" ;\n  {} mf:action [ bridge:input <in/{}> ; bridge:envelope <../ro-crate-metadata.json#envelope-catalog>{facts} ]{result} .\n",
            self.on_the_test, self.input
        );
        let mut resolver = Variant::of(tiny_with_vocabularies())
            .replacing_exactly(MANIFEST, ENTRIES, "mf:entries ( <#subject> )", 1)
            .replacing_exactly(
                MANIFEST,
                "<#dataset> a bridge:DatasetCompletionTest",
                format!("{entry}\n<#dataset> a bridge:DatasetCompletionTest"),
                1,
            );
        for (from, to) in self.note_query {
            resolver = resolver.replacing_exactly("mapping/item-note-findings.rq", from, to, 1);
        }
        for (file, text) in self.files {
            resolver = resolver.with(file, text);
        }
        let adapter = load_adapter(&resolver).expect("adapter");
        run_manifest(&adapter, &resolver, RunOptions::default())
            .expect("manifest")
            .into_iter()
            .find(|result| result.name == "subject")
            .expect("the subject entry")
    }
}

fn lines(rows: &[&str]) -> String {
    rows.iter().map(|row| format!("{row}\n")).collect()
}

fn row(body: &str, record: &str, at: &str, value: &str) -> String {
    let cell = |text: &str| {
        if text.is_empty() {
            String::new()
        } else {
            format!("{text:?}")
        }
    };
    format!("<{body}>\t{record:?}\t{}\t{}", cell(at), cell(value))
}

fn two() -> Case {
    Case::of("two.xml", "two.ttl").with_the_facts()
}

fn the_rows_of_two() -> Vec<String> {
    vec![
        row(
            &format!("{CATALOG}itemHasNoTitle"),
            "/catalog/item[2]",
            "",
            "",
        ),
        row(
            &format!("{CATALOG}noteHasNoTerm"),
            "/catalog/item[1]",
            "note[1]",
            "",
        ),
        row(
            &format!("{CATALOG}noteHasNoTerm"),
            "/catalog/item[1]",
            "note[1]",
            "/item/note",
        ),
    ]
}

fn borrowed(rows: &[String]) -> Vec<&str> {
    rows.iter().map(String::as_str).collect()
}

fn said(result: &EntryResult) -> &str {
    &result.description
}

mod tests {
    use super::*;

    /// Running an adapter's test manifest · test(), TestOptions, TestReport
    mod running_an_adapter_s_test_manifest {
        use super::*;

        /// `test(adapter, vocabulary, options)`
        mod test {
            use super::*;

            #[test]
            fn passes_a_conversion_test_whose_rows_are_the_findings_the_conversion_writes() {
                let result = two().rows(&borrowed(&the_rows_of_two())).judged();
                assert_eq!(result.outcome, Outcome::Passed, "{}", said(&result));
                assert!(said(&result).contains("findings match the rows (3 row(s))"));
            }

            #[test]
            fn fails_naming_the_row_the_findings_lack_and_what_they_hold_at_that_record_and_body() {
                let mut rows = the_rows_of_two();
                rows[2] = row(
                    &format!("{CATALOG}noteHasNoTerm"),
                    "/catalog/item[1]",
                    "note[1]",
                    "/item/other",
                );
                let result = two().rows(&borrowed(&rows)).judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                let said = said(&result);
                assert!(
                    said.contains(&format!("missing row <{CATALOG}noteHasNoTerm> at record \"/catalog/item[1]\", within \"note[1]\", value \"/item/other\"")),
                    "{said}"
                );
                assert!(
                    said.contains("the output has at that record and body: within \"note[1]\", value \"/item/note\""),
                    "{said}"
                );
            }

            #[test]
            fn fails_naming_the_row_the_rows_lack() {
                let rows = the_rows_of_two();
                let result = two().rows(&borrowed(&rows[1..])).judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(
                    said(&result).contains(&format!(
                        "extra row <{CATALOG}itemHasNoTitle> at record \"/catalog/item[2]\""
                    )),
                    "{}",
                    said(&result)
                );
            }

            #[test]
            fn counts_a_row_listed_twice_as_two_rows() {
                let once = row(
                    &format!("{CATALOG}noteHasNoTerm"),
                    "/catalog/item[2]",
                    "note[1]",
                    "",
                );
                let rows = [
                    row(
                        &format!("{CATALOG}itemHasNoTitle"),
                        "/catalog/item[1]",
                        "",
                        "",
                    ) + "\t",
                    row(
                        &format!("{CATALOG}noteHasNoTerm"),
                        "/catalog/item[1]",
                        "note[1]",
                        "",
                    ) + "\t",
                    row(
                        &format!("{CATALOG}noteHasNoTerm"),
                        "/catalog/item[1]",
                        "note[1]",
                        "/item/note",
                    ) + "\t2",
                    row(
                        &format!("{CATALOG}noteHasNoTerm"),
                        "/catalog/item[1]",
                        "note[2]",
                        "",
                    ) + "\t",
                    once.clone() + "\t",
                    row(
                        &format!("{CATALOG}noteHasNoTerm"),
                        "/catalog/item[2]",
                        "note[1]",
                        "/item/note",
                    ) + "\t",
                ];
                let result = Case::of("order.xml", "order.ttl")
                    .counted_rows(&borrowed(&rows))
                    .judged();
                assert_eq!(result.outcome, Outcome::Passed, "{}", said(&result));

                let mut once_too_few = rows.to_vec();
                once_too_few.remove(4);
                let result = Case::of("order.xml", "order.ttl")
                    .counted_rows(&borrowed(&once_too_few))
                    .judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(said(&result).contains("extra row"), "{}", said(&result));

                let mut twice = rows.to_vec();
                twice.push(once + "\t");
                let result = Case::of("order.xml", "order.ttl")
                    .counted_rows(&borrowed(&twice))
                    .judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(
                    said(&result).contains("(the rows list it 2 time(s), the output writes it 1)"),
                    "{}",
                    said(&result)
                );
            }

            #[test]
            fn fails_a_row_whose_count_differs_naming_both() {
                let rows = [
                    row(
                        &format!("{CATALOG}itemHasNoTitle"),
                        "/catalog/item[1]",
                        "",
                        "",
                    ) + "\t",
                    row(
                        &format!("{CATALOG}noteHasNoTerm"),
                        "/catalog/item[1]",
                        "note[1]",
                        "",
                    ) + "\t",
                    row(
                        &format!("{CATALOG}noteHasNoTerm"),
                        "/catalog/item[1]",
                        "note[1]",
                        "/item/note",
                    ) + "\t3",
                    row(
                        &format!("{CATALOG}noteHasNoTerm"),
                        "/catalog/item[1]",
                        "note[2]",
                        "",
                    ) + "\t",
                    row(
                        &format!("{CATALOG}noteHasNoTerm"),
                        "/catalog/item[2]",
                        "note[1]",
                        "",
                    ) + "\t",
                    row(
                        &format!("{CATALOG}noteHasNoTerm"),
                        "/catalog/item[2]",
                        "note[1]",
                        "/item/note",
                    ) + "\t",
                ];
                let result = Case::of("order.xml", "order.ttl")
                    .counted_rows(&borrowed(&rows))
                    .judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(said(&result).contains("missing row"), "{}", said(&result));
                assert!(said(&result).contains("count 3"), "{}", said(&result));
                assert!(said(&result).contains("count 2"), "{}", said(&result));
            }

            #[test]
            fn reads_a_record_and_a_place_in_it_however_the_address_is_spelled() {
                let mut rows = the_rows_of_two();
                rows[0] = row(
                    &format!("{CATALOG}itemHasNoTitle"),
                    "/catalog/item[position()=2]",
                    "",
                    "",
                );
                rows[1] = row(
                    &format!("{CATALOG}noteHasNoTerm"),
                    "//item[1]",
                    "./note",
                    "",
                );
                rows[2] = row(
                    &format!("{CATALOG}noteHasNoTerm"),
                    "/catalog/item[1]",
                    "note",
                    "/item/note",
                );
                let result = two().rows(&borrowed(&rows)).judged();
                assert_eq!(result.outcome, Outcome::Passed, "{}", said(&result));
                rows[0] = row(&format!("{CATALOG}itemHasNoTitle"), "//item[1]", "", "");
                let result = two().rows(&borrowed(&rows)).judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
            }

            const NPI: &str = "\"1234567893\"^^<http://hl7.org/fhir/sid/us-npi>";
            const INTEGER: &str = "\"6\"^^<http://www.w3.org/2001/XMLSchema#integer>";
            const FRENCH: &str = "\"bonjour\"@fr";
            const AN_IRI: &str = "<urn:example:somewhere>";

            /// The rows of two, where the query's finding says `value` as its sh:value and the
            /// row for it holds the cell `cell`.
            fn two_saying(value: &str, cell: &str) -> EntryResult {
                let mut rows = the_rows_of_two();
                rows[1] = format!("{}\t{cell}", rows[1].trim_end_matches('\t'));
                two()
                    .the_note_finding_also(&format!("sh:value {value}"))
                    .rows(&borrowed(&rows))
                    .judged()
            }

            #[test]
            fn passes_a_value_written_as_the_term_the_finding_holds() {
                for (value, cell) in [
                    ("\"1234567893\"^^<http://hl7.org/fhir/sid/us-npi>", NPI),
                    ("6", INTEGER),
                    ("\"bonjour\"@fr", FRENCH),
                    ("<urn:example:somewhere>", AN_IRI),
                    ("\"plain\"", "\"plain\""),
                ] {
                    let result = two_saying(value, cell);
                    assert_eq!(result.outcome, Outcome::Passed, "{cell}: {}", said(&result));
                }
            }

            #[test]
            fn fails_a_value_whose_type_is_not_the_one_the_finding_holds_naming_the_row() {
                for (value, cell) in [
                    (
                        "\"1234567893\"^^<http://hl7.org/fhir/sid/us-npi>",
                        "\"1234567893\"",
                    ),
                    (
                        "\"1234567893\"^^<http://hl7.org/fhir/sid/us-npi>",
                        "\"1234567893\"^^<urn:oid:2.16.840.1.113883.4.6>",
                    ),
                    (
                        "\"1234567893\"^^<http://hl7.org/fhir/sid/us-npi>",
                        "<urn:example:1234567893>",
                    ),
                    ("6", "\"6\""),
                    ("\"6\"", INTEGER),
                    ("\"bonjour\"@fr", "\"bonjour\""),
                    ("\"bonjour\"@fr", "\"bonjour\"@en"),
                    ("<urn:example:somewhere>", "\"urn:example:somewhere\""),
                ] {
                    let result = two_saying(value, cell);
                    assert_eq!(
                        result.outcome,
                        Outcome::Failed,
                        "{value} against {cell}: {}",
                        said(&result)
                    );
                    assert!(
                        said(&result).contains(&format!("missing row <{CATALOG}noteHasNoTerm> at record \"/catalog/item[1]\", within \"note[1]\", value ")),
                        "{value} against {cell}: {}",
                        said(&result)
                    );
                }
            }

            #[test]
            fn reads_a_count_cell_of_one_as_no_count() {
                let rows: Vec<String> = the_rows_of_two()
                    .into_iter()
                    .zip(["\t", "\t1", "\t"])
                    .map(|(row, count)| format!("{row}{count}"))
                    .collect();
                let result = two().counted_rows(&borrowed(&rows)).judged();
                assert_eq!(result.outcome, Outcome::Passed, "{}", said(&result));
            }

            #[test]
            fn compares_no_findings_where_the_test_names_no_rows_and_no_findings_file() {
                for case in [two(), Case::of("order.xml", "order.ttl")] {
                    let result = case.judged();
                    assert_eq!(result.outcome, Outcome::Passed, "{}", said(&result));
                    assert!(
                        said(&result).contains("findings not compared: the entry names no bridge:expectedFindingRows or bridge:expectedFindings"),
                        "{}",
                        said(&result)
                    );
                }
            }

            #[test]
            fn compares_no_graph_where_the_test_names_none() {
                for case in [
                    two().without_the_graph(),
                    Case::of("order.xml", "order.ttl").without_the_graph(),
                ] {
                    let result = case.judged();
                    assert_eq!(result.outcome, Outcome::Passed, "{}", said(&result));
                    assert!(
                        said(&result).contains(
                            "graph not compared: the entry names no bridge:expectedGraph"
                        ),
                        "{}",
                        said(&result)
                    );
                }
            }

            #[test]
            fn still_compares_the_rows_of_a_test_that_names_no_graph() {
                let rows = the_rows_of_two();
                let result = two()
                    .without_the_graph()
                    .rows(&borrowed(&rows[..2]))
                    .judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(result.notes_failed, "{}", said(&result));
            }

            #[test]
            fn refuses_to_compare_a_finding_that_carries_a_predicate_a_row_cannot_hold() {
                let result = two()
                    .the_note_finding_also("sh:resultMessage \"worse than it was\"")
                    .rows(&borrowed(&the_rows_of_two()))
                    .judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                for named in [
                    "findings not compared",
                    &format!("<{CATALOG}noteHasNoTerm>"),
                    &format!("<{SHACL}resultMessage>"),
                    "a row cannot hold",
                ] {
                    assert!(said(&result).contains(named), "{named}: {}", said(&result));
                }
            }

            #[test]
            fn refuses_to_compare_a_finding_at_a_severity_other_than_the_one_its_body_declares() {
                let result = two()
                    .the_note_finding_at("Warning")
                    .rows(&borrowed(&the_rows_of_two()))
                    .judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                for named in [
                    "findings not compared",
                    &format!("<{CATALOG}noteHasNoTerm>"),
                    &format!("<{SHACL}Warning>"),
                    &format!("<{SHACL}Info>"),
                    "a row cannot hold",
                ] {
                    assert!(said(&result).contains(named), "{named}: {}", said(&result));
                }
            }

            #[test]
            fn refuses_a_test_that_names_both_a_findings_file_and_a_rows_file() {
                let result = two()
                    .rows(&borrowed(&the_rows_of_two()))
                    .and_the_findings_file()
                    .judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(
                    said(&result).contains(
                        "names both bridge:expectedFindings and bridge:expectedFindingRows"
                    ),
                    "{}",
                    said(&result)
                );
            }

            #[test]
            fn fails_a_rows_file_that_is_not_in_the_form_naming_the_line() {
                let result = two().file("?body\t?record\n").judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(said(&result).contains("line 1"), "{}", said(&result));
                let bad = format!(
                    "?body\t?record\t?at\t?value\n<{CATALOG}itemHasNoTitle>\t/catalog/item[2]\t\t\n"
                );
                let result = two().file(&bad).judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(said(&result).contains("line 2"), "{}", said(&result));
            }

            #[test]
            fn fails_an_unnamed_census_path_whether_or_not_the_test_names_rows() {
                let result = Case::of("unaccounted-child.xml", "unaccounted-child.ttl").judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(
                    said(&result).contains("draws cascade:SourcePathNotAccounted at /item/novelty, which the test does not name"),
                    "{}",
                    said(&result)
                );
                let listed = row(CENSUS, "/catalog/item[1]", "novelty[1]", "/item/novelty");
                let result = Case::of("unaccounted-child.xml", "unaccounted-child.ttl")
                    .rows(&[&listed])
                    .judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(
                    said(&result).contains("which the test does not name"),
                    "{}",
                    said(&result)
                );
            }

            #[test]
            fn passes_a_census_path_the_test_names_and_fails_one_it_names_that_draws_none() {
                let named = r#"bridge:testsUnaccountedSourcePath "/item/novelty" ;"#;
                let result = Case::of("unaccounted-child.xml", "unaccounted-child.ttl")
                    .naming(named)
                    .judged();
                assert_eq!(result.outcome, Outcome::Passed, "{}", said(&result));
                let result = two()
                    .naming(r#"bridge:testsUnaccountedSourcePath "/item/novelty" ;"#)
                    .judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(
                    said(&result).contains("names /item/novelty by bridge:testsUnaccountedSourcePath, and the conversion draws no cascade:SourcePathNotAccounted at it"),
                    "{}",
                    said(&result)
                );
            }

            #[test]
            fn fails_a_finding_of_the_outputs_validation_at_violation_unless_the_rows_list_it() {
                let case =
                    || Case::of("output-fails-two-shapes.xml", "output-fails-two-shapes.ttl");
                let result = case().judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(
                    said(&result).contains(&format!("the output breaks the vocabulary's shapes at sh:Violation: <{SHACL}MinCountConstraintComponent> at record \"/catalog/item[1]\"")),
                    "{}",
                    said(&result)
                );
                assert!(
                    !said(&result).contains("MaxLength"),
                    "a warning is a note: {}",
                    said(&result)
                );
                let rows = [
                    row(
                        &format!("{SHACL}MaxLengthConstraintComponent"),
                        "/catalog/item[1]",
                        "",
                        "",
                    ),
                    row(
                        &format!("{SHACL}MinCountConstraintComponent"),
                        "/catalog/item[1]",
                        "",
                        "",
                    ),
                ];
                let result = case().rows(&borrowed(&rows)).judged();
                assert_eq!(result.outcome, Outcome::Passed, "{}", said(&result));
            }

            #[test]
            fn fails_a_predicate_no_vocabulary_declares_unless_the_rows_list_it() {
                let case = || {
                    Case::of(
                        "a-predicate-no-ontology-declares.xml",
                        "a-predicate-no-ontology-declares.ttl",
                    )
                };
                let result = case().judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(
                    said(&result).contains(&format!("<{UNDECLARED}> at record \"/catalog/item[1]\", sh:resultPath urn:example:catalog#colour")),
                    "{}",
                    said(&result)
                );
                let rows = [row(UNDECLARED, "/catalog/item[1]", "", "")];
                let result = case().rows(&borrowed(&rows)).judged();
                assert_eq!(result.outcome, Outcome::Passed, "{}", said(&result));
            }

            #[test]
            fn fails_an_input_that_breaks_its_source_schema_unless_the_rows_list_the_violations() {
                let result = Case::of("invalid.xml", "invalid.ttl").judged();
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(&result));
                assert!(
                    said(&result).contains(&format!("the input breaks its source schema: <{SCHEMA_RULE}> at record \"/catalog\", within \"item[2]\"")),
                    "{}",
                    said(&result)
                );
                let rows = [
                    row(SCHEMA_RULE, "/catalog", "item[2]", ""),
                    row(SCHEMA_RULE, "/catalog/item[2]", "", ""),
                ];
                let result = Case::of("invalid.xml", "invalid.ttl")
                    .rows(&borrowed(&rows))
                    .judged();
                assert_eq!(result.outcome, Outcome::Passed, "{}", said(&result));
            }
        }

        /// given a conversion whose findings are other than the notes its test names
        mod given_a_conversion_whose_findings_are_other_than_the_notes_its_test_names {
            use super::*;

            const NOTES_CHECK: &str =
                "https://ns.cascadeprotocol.org/bridge/v1-draft#findingsAreWhatTheTestNames";
            const ACCOUNTING_CHECK: &str =
                "https://ns.cascadeprotocol.org/bridge/v1-draft#conversionWritesWhatTheAccountingCarries";

            fn failed_by(result: &EntryResult) -> Vec<&'static str> {
                assert_eq!(result.outcome, Outcome::Failed, "{}", said(result));
                result.failed_checks()
            }

            #[test]
            fn fails_an_entry_whose_rows_differ_from_its_findings_by_the_findings_check() {
                let rows = the_rows_of_two();
                let result = two().rows(&borrowed(&rows[1..])).judged();
                assert_eq!(failed_by(&result), [NOTES_CHECK], "{}", said(&result));
            }

            #[test]
            fn fails_an_entry_whose_turtle_notes_differ_from_its_findings_by_the_findings_check() {
                let mut case = Case::of("order.xml", "order.ttl");
                case.result = "bridge:expectedFindings <findings/order-missing-a-note-finding.ttl>"
                    .to_owned();
                let result = case.judged();
                assert_eq!(failed_by(&result), [NOTES_CHECK], "{}", said(&result));
            }

            #[test]
            fn fails_an_entry_with_a_standing_problem_by_the_findings_check() {
                let result = Case::of("invalid.xml", "invalid.ttl").judged();
                assert_eq!(failed_by(&result), [NOTES_CHECK], "{}", said(&result));
            }

            #[test]
            fn fails_an_entry_whose_rows_file_the_reader_refuses_by_the_findings_check_naming_the_line(
            ) {
                let bad = format!(
                    "?body\t?record\t?at\t?value\n<{CATALOG}itemHasNoTitle>\t/catalog/item[2]\t\t\n"
                );
                let result = two().file(&bad).judged();
                assert_eq!(failed_by(&result), [NOTES_CHECK], "{}", said(&result));
                assert!(said(&result).contains("line 2"), "{}", said(&result));
            }

            #[test]
            fn fails_an_entry_whose_turtle_notes_cannot_be_read_by_the_findings_check() {
                let mut case = Case::of("order.xml", "order.ttl");
                case.result = "bridge:expectedFindings <findings/unreadable.ttl>".to_owned();
                case.files.push((
                    "fixtures/findings/unreadable.ttl",
                    "not turtle {".to_owned(),
                ));
                let result = case.judged();
                assert_eq!(failed_by(&result), [NOTES_CHECK], "{}", said(&result));
                assert!(
                    said(&result).contains("unreadable.ttl"),
                    "{}",
                    said(&result)
                );
            }

            #[test]
            fn names_no_check_for_a_graph_that_differs_where_the_notes_are_the_findings() {
                let rows = the_rows_of_two();
                let result = Case::of("two.xml", "two-wrong.ttl")
                    .with_the_facts()
                    .rows(&borrowed(&rows))
                    .judged();
                assert!(
                    said(&result).contains("findings match the rows"),
                    "{}",
                    said(&result)
                );
                assert!(failed_by(&result).is_empty(), "{}", said(&result));
            }

            #[test]
            fn names_no_check_for_a_passed_entry() {
                let rows = the_rows_of_two();
                let result = two().rows(&borrowed(&rows)).judged();
                assert_eq!(result.outcome, Outcome::Passed, "{}", said(&result));
                assert!(result.failed_checks().is_empty());
            }

            #[test]
            fn names_both_checks_where_an_entry_fails_both() {
                let result = EntryResult {
                    entry: oxigraph::model::NamedNode::new_unchecked("urn:example:entry").into(),
                    name: "both".to_owned(),
                    outcome: Outcome::Failed,
                    description: String::new(),
                    unmet: vec!["/item/title".to_owned()],
                    notes_failed: true,
                    elapsed: std::time::Duration::ZERO,
                };
                assert_eq!(result.failed_checks(), [ACCOUNTING_CHECK, NOTES_CHECK]);
            }
        }
    }
}

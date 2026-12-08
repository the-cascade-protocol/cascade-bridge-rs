//! What a table must say to load, shown on the shared rules `text` and `not-carried`.

use cascade_convert::rules::shared;
use cascade_convert::{convert, Adapter, CodeSystems, Index, Record, Release, Source, Table};
use serde_json::{json, Value};

const PREFIXES: [(&str, &str); 1] = [("ex", "urn:example#")];

fn loaded(tables: &[&str]) -> Result<Vec<Table>, String> {
    let files: Vec<String> = tables.iter().map(|table| (*table).to_owned()).collect();
    Table::load(&files, &PREFIXES, &shared)
}

/// A table of the kind Thing with one row, written as the row's members.
fn thing(row: &str) -> String {
    format!("kind: Thing\nfrom: {{ type: thing }}\nbecomes: ex:Thing\nrows:\n  - {{ {row} }}\n")
}

/// Why a table of one row does not load.
fn refused(row: &str) -> String {
    loaded(&[&thing(row)]).err().expect("the table loads")
}

#[test]
fn a_row_whose_rule_writes_and_refuses_nothing_loads_with_a_path_a_predicate_and_the_rule() {
    assert!(loaded(&[&thing("path: $.name, predicate: ex:name, rule: text")]).is_ok());
}

#[test]
fn a_rule_no_one_made_is_refused_by_its_kind_and_path() {
    assert_eq!(
        refused("path: $.name, predicate: ex:name, rule: nope"),
        "Thing, the row at `$.name`: nope is no rule"
    );
}

#[test]
fn a_rule_that_writes_needs_a_predicate() {
    assert_eq!(
        refused("path: $.name, rule: text"),
        "Thing, the row at `$.name`: the rule text writes, and the row names no predicate"
    );
}

#[test]
fn a_predicate_on_a_rule_that_writes_nothing_is_refused() {
    assert_eq!(
        refused("path: $.name, predicate: ex:name, rule: not-carried, gap: ex:gap"),
        "Thing, the row at `$.name`: the rule not-carried writes nothing, and the row names a predicate"
    );
}

#[test]
fn a_gap_on_a_rule_that_refuses_nothing_is_refused() {
    assert_eq!(
        refused("path: $.name, predicate: ex:name, rule: text, gap: ex:gap"),
        "Thing, the row at `$.name`: the rule text refuses nothing, and the row names a gap"
    );
}

#[test]
fn a_rule_that_can_refuse_needs_a_gap_from_the_row_or_the_tables() {
    assert_eq!(
        refused("path: $.name, rule: not-carried"),
        "Thing, the row at `$.name`: the rule not-carried can refuse a value, and neither the row nor the tables name its gap"
    );
}

#[test]
fn a_parameter_the_rule_does_not_take_is_refused() {
    assert_eq!(
        refused("path: $.name, predicate: ex:name, rule: text, with: { holding: code }"),
        "Thing, the row at `$.name`: the rule text takes no `holding`"
    );
}

#[test]
fn a_path_that_is_no_jsonpath_is_refused() {
    assert!(refused("path: '$[', predicate: ex:name, rule: text")
        .starts_with("Thing, the row at `$[`: $[ is no JSONPath"));
}

#[test]
fn a_member_of_a_row_the_format_does_not_have_is_refused() {
    assert!(
        refused("path: $.name, predicate: ex:name, rule: text, colour: red").contains("colour")
    );
}

#[test]
fn a_member_of_a_table_the_format_does_not_have_is_refused() {
    let table = format!(
        "{}colour: red\n",
        thing("path: $.name, predicate: ex:name, rule: text")
    );
    assert!(loaded(&[&table])
        .err()
        .expect("the table loads")
        .contains("colour"));
}

#[test]
fn a_member_of_from_the_format_does_not_have_is_refused() {
    let table = "kind: Thing\nfrom: { resourcetype: thing }\nrows: []\n";
    assert!(loaded(&[table])
        .err()
        .expect("the table loads")
        .contains("resourcetype"));
}

#[test]
fn a_file_that_names_several_sources_is_one_table_of_its_rows_for_each() {
    let table = "kind: Thing\nfrom: [{ type: thing, when: big }, { type: thing, when: small, at: things, with: { colour: red } }]\nkey: [name]\nrows:\n  - { path: $.name, predicate: ex:name, rule: text }\n";
    let tables = loaded(&[table]).unwrap();
    let said: Vec<_> = tables
        .iter()
        .map(|table| (table.when.as_deref(), table.at.as_deref(), &table.key))
        .collect();
    assert_eq!(
        tables[1].with.get("colour").map(String::as_str),
        Some("red")
    );
    let key = vec!["name".to_owned()];
    assert_eq!(
        said,
        [
            (Some("big"), None, &key),
            (Some("small"), Some("things"), &key)
        ]
    );
}

#[test]
fn a_table_says_each_value_its_rows_read_a_rule_that_reads_nothing_none() {
    let table = thing("path: $.name, predicate: ex:name, rule: text }\n  - { path: $.code, rule: not-carried, gap: ex:gap");
    let tables = loaded(&[&table]).unwrap();
    let resource = serde_json::json!({ "name": "A", "code": "B", "other": "C" });
    assert_eq!(tables[0].read(&resource), [&serde_json::json!("A")]);
}

/// A rule that reads the first value's `text` alone of what its row gives it.
struct FirstText;

impl cascade_convert::Rule for FirstText {
    fn reads(&self) -> cascade_convert::Reads<'_> {
        cascade_convert::Reads::Members(&["value/0/text"])
    }

    fn apply<'t>(
        &'t self,
        _: &Value,
        _: &str,
        _: &cascade_convert::Ctx,
        _: &mut cascade_convert::Out<'_, 't>,
    ) {
    }
}

fn first_text(_: &mut cascade_convert::Params) -> Result<Box<dyn cascade_convert::Rule>, String> {
    Ok(Box::new(FirstText))
}

#[test]
fn a_member_a_rule_reads_at_a_place_in_a_list_is_that_items_alone() {
    let rule = |name: &str| (name == "first-text").then_some(first_text as cascade_convert::Make);
    let tables = Table::load(&[thing("rule: first-text")], &PREFIXES, &rule).unwrap();
    let resource = json!({ "value": [{ "text": "A" }, { "text": "B" }] });
    assert_eq!(tables[0].read(&resource), [&json!("A")]);
}

#[test]
fn a_source_of_a_file_may_have_only_the_tables_own_rows() {
    let table = "kind: Thing\nfrom: [{ type: thing, when: big }, { type: thing, when: small, alone: true }]\nrows: []\n";
    let alone: Vec<bool> = loaded(&[table])
        .unwrap()
        .iter()
        .map(|table| table.alone)
        .collect();
    assert_eq!(alone, [false, true]);
}

struct Small(Vec<Table>, CodeSystems);

impl Adapter for Small {
    fn accepts(&self, _: &Value) -> bool {
        true
    }

    fn records<'d>(&self, document: &'d Value, _: &Source) -> (Vec<Record<'d>>, Index<'d>) {
        let table = self.0.iter().position(|table| table.kind != "all").unwrap();
        let record = Record {
            table,
            name: "urn:example:record".to_owned(),
            selector: String::new(),
            step: String::new(),
            envelope: document,
            resource: document,
            place: String::new(),
            address: None,
        };
        (vec![record], Index::default())
    }

    fn tables(&self) -> &[Table] {
        &self.0
    }

    fn codes(&self) -> &CodeSystems {
        &self.1
    }

    fn release(&self) -> Release {
        Release {
            label: "small".to_owned(),
            version: "1".to_owned(),
        }
    }
}

#[test]
fn a_row_that_names_no_gap_reports_under_the_gap_any_table_gives_its_rule() {
    let gaps = "kind: all\ngaps: { not-carried: ex:fromTheTables }\nrows: []\n";
    let tables = loaded(&[gaps, &thing("path: $.name, rule: not-carried")]).unwrap();
    let document = json!({ "name": "n" }).to_string();
    let converted = convert(
        document.as_bytes(),
        &Small(tables, CodeSystems::default()),
        None,
    );
    let gaps: Vec<String> = converted
        .unwrap()
        .findings
        .into_iter()
        .map(|finding| finding.gap)
        .collect();
    assert_eq!(gaps, ["urn:example#fromTheTables"]);
}

/// What a document's record is given as `ex:id`, by the row every kind has.
fn ids(thing: &str) -> usize {
    let all = "kind: all\nrows:\n  - { path: $.id, predicate: ex:id, rule: text }\n";
    let tables = loaded(&[all, thing]).unwrap();
    let document = json!({ "id": "1" }).to_string();
    let converted = convert(
        document.as_bytes(),
        &Small(tables, CodeSystems::default()),
        None,
    );
    converted
        .unwrap()
        .graph
        .matches("<urn:example#id> \"1\"")
        .count()
}

#[test]
fn a_kind_that_is_alone_has_none_of_the_rows_every_kind_has() {
    let thing = "kind: Thing\nbecomes: ex:Thing\nrows: []\n";
    assert_eq!(ids(thing), 1);
    assert_eq!(ids(&format!("{thing}alone: true\n")), 0);
}

/// A rule that reports two things by names of its own, `short` and `long`.
struct ReportsTwo;

impl cascade_convert::Rule for ReportsTwo {
    fn apply<'t>(
        &'t self,
        _: &Value,
        _: &str,
        _: &cascade_convert::Ctx,
        _: &mut cascade_convert::Out<'_, 't>,
    ) {
    }
}

fn reports_two(name: &str) -> Option<cascade_convert::Make> {
    (name == "reports-two").then_some(|row: &mut cascade_convert::Params| {
        row.gap_named("short")?;
        row.gap_named("long")?;
        Ok(Box::new(ReportsTwo) as Box<dyn cascade_convert::Rule>)
    })
}

/// Whether tables load with the rule that reports two things, or why not.
fn loaded_reporting(tables: &[&str]) -> Result<(), String> {
    let files: Vec<String> = tables.iter().map(|table| (*table).to_owned()).collect();
    Table::load(&files, &PREFIXES, &reports_two).map(|_| ())
}

#[test]
fn a_gap_a_rule_reports_by_name_is_the_rows_else_the_tables() {
    let row = thing("rule: reports-two, gaps: { short: ex:short, long: ex:long }");
    assert_eq!(loaded_reporting(&[&row]), Ok(()));
    let shared = "kind: all\ngaps: { long: ex:long }\nrows: []\n";
    let row = thing("rule: reports-two, gaps: { short: ex:short }");
    assert_eq!(loaded_reporting(&[&row, shared]), Ok(()));
}

#[test]
fn a_gap_a_rule_reports_by_name_that_nothing_names_is_refused() {
    let row = thing("rule: reports-two, gaps: { short: ex:short }");
    assert_eq!(
        loaded_reporting(&[&row]),
        Err("Thing, the row at `$`: the rule reports-two can report `long`, and neither the row nor the tables name its gap".to_owned())
    );
}

#[test]
fn a_named_gap_the_rule_does_not_report_is_refused() {
    let row = thing("rule: reports-two, gaps: { short: ex:a, long: ex:b, wide: ex:c }");
    assert_eq!(
        loaded_reporting(&[&row]),
        Err("Thing, the row at `$`: the rule reports-two reports no `wide`, and the row names its gap".to_owned())
    );
}

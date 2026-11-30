use super::lift;
use crate::lift::{admitting, Admission, Lift, Reading, Unit};

fn envelope(root: &str, value: Option<&str>, records: &str) -> Admission {
    Admission {
        root: Some(root.to_owned()),
        value: value.map(str::to_owned),
        records: Some(records.to_owned()),
    }
}

fn records(text: &str, reading: &Reading<'_>) -> Vec<Unit> {
    let mut lift = lift(text, reading).expect("the lift");
    let mut records = Vec::new();
    while let Some(record) = Lift::next_unit(&mut lift).expect("a record") {
        records.push(record);
    }
    records
}

/// Reading a JSON document as records · Loaded::convert(), Document::envelope
mod reading_a_json_document_as_records {
    use super::*;

    /// given JSON text
    mod given_json_text {
        use super::*;

        #[test]
        fn refuses_a_document_whose_value_is_neither_an_object_nor_an_array() {
            let reading = Reading {
                element: None,
                breaking: &[],
                positions: false,
                envelopes: Vec::new(),
                named: None,
            };
            for text in ["\"text\"", "1", "null"] {
                assert!(lift(text, &reading).is_err(), "{text}");
            }
        }
    }

    mod given_more_than_one_envelope {
        use super::*;

        /// reads a document in an envelope naming its member's value before one naming none
        #[test]
        fn reads_a_document_in_an_envelope_naming_its_member_s_value_before_one_naming_none() {
            let any = envelope("kind", None, "$");
            let set = envelope("kind", Some("set"), "$.records[*]");
            let other = envelope("kind", Some("other"), "$.other[*]");
            let reading = Reading {
                element: None,
                breaking: &[],
                positions: false,
                envelopes: vec![&any, &other, &set],
                named: None,
            };
            let text = r#"{"kind": "set", "records": [{"a": "1"}, {"a": "2"}]}"#;
            let lift = lift(text, &reading).expect("the lift");
            assert_eq!(admitting(&lift, &reading), Some(2));
            let selectors: Vec<String> =
                records(text, &reading).iter().map(Unit::selector).collect();
            assert_eq!(selectors, ["/records/0", "/records/1"]);
        }

        #[test]
        fn reads_a_document_in_the_envelope_named_whether_or_not_it_admits_it() {
            let set = envelope("kind", Some("set"), "$.records[*]");
            let whole = envelope("absent", None, "$");
            let reading = Reading {
                element: None,
                breaking: &[],
                positions: false,
                envelopes: vec![&set, &whole],
                named: Some(1),
            };
            let text = r#"{"kind": "set", "records": [{"a": "1"}]}"#;
            let records = records(text, &reading);
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].selector(), "");
            assert_eq!(records[0].text, text);
        }

        #[test]
        fn splits_nothing_where_no_envelope_admits_the_document() {
            let set = envelope("kind", Some("set"), "$.records[*]");
            let reading = Reading {
                element: None,
                breaking: &[],
                positions: false,
                envelopes: vec![&set],
                named: None,
            };
            assert!(records(r#"{"kind": "list", "records": [{}]}"#, &reading).is_empty());
        }
    }
}

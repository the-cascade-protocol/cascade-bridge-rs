//! A number keeps the text it was written with, an exponent too.

use cascade_convert::parse;

fn written(json: &str) -> Vec<String> {
    let document = parse(json.as_bytes()).unwrap();
    document["n"]
        .as_array()
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn an_exponent_is_kept_as_written_capital_or_small_signed_or_not() {
    assert_eq!(
        written(r#"{ "n": [6.20E3, 4.0e3, 1e+2, 1E-2, 5.50] }"#),
        ["6.20E3", "4.0e3", "1e+2", "1E-2", "5.50"]
    );
}

#[test]
fn an_e_in_a_string_or_a_word_is_no_exponent() {
    assert_eq!(
        written(r#"{ "note": "1e3 \" 2E5", "t": true, "f": false, "n": [7E1] }"#),
        ["7E1"]
    );
}

#[test]
fn numbers_in_members_written_out_of_order_keep_their_own_text() {
    let document = parse(br#"{ "z": 1E1, "a": { "y": 2e2, "b": 3E+3 } }"#).unwrap();
    assert_eq!(document["z"].to_string(), "1E1");
    assert_eq!(document["a"]["y"].to_string(), "2e2");
    assert_eq!(document["a"]["b"].to_string(), "3E+3");
}

#[test]
fn where_a_member_is_written_twice_the_numbers_are_left_as_read() {
    let document = parse(br#"{ "a": 1E1, "b": 2E2, "a": 3E3 }"#).unwrap();
    assert_eq!(document["b"].to_string(), "2e+2");
}

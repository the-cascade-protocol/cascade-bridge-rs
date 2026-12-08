//! A number keeps the text it was written with. The JSON library keeps every digit, and writes
//! an exponent its own way as it reads: `6.20E3` becomes `6.20e+3`. So the numbers written with
//! an exponent are found in the document's text, and put back in the tree as written.

use serde_json::{Number, Value};
use std::collections::HashMap;

/// Each number of a JSON text that is written with an exponent, in the order they stand, and
/// how many members the text's objects have.
fn exponents(bytes: &[u8]) -> (Vec<&str>, usize) {
    let mut found = Vec::new();
    let mut members = 0;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => at = after_string(bytes, at),
            b'-' | b'0'..=b'9' => {
                let (written, end) = number(bytes, at);
                found.extend(written);
                at = end;
            }
            b':' => {
                members += 1;
                at += 1;
            }
            _ => at += 1,
        }
    }
    (found, members)
}

/// Where the string that opens at `at` ends: after its closing quote.
fn after_string(bytes: &[u8], at: usize) -> usize {
    let mut at = at + 1;
    while at < bytes.len() && bytes[at] != b'"' {
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    at + 1
}

/// The number that starts at `at`, where it is written with an exponent, and where it ends.
fn number(bytes: &[u8], at: usize) -> (Option<&str>, usize) {
    let mut end = at;
    let mut exponent = false;
    while end < bytes.len() && matches!(bytes[end], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
    {
        exponent |= matches!(bytes[end], b'e' | b'E');
        end += 1;
    }
    // A number is ASCII, so this is text.
    let written = std::str::from_utf8(&bytes[at..end]).ok();
    (written.filter(|_| exponent), end)
}

/// The numbers written with an exponent that the tree read from a JSON text holds, in the
/// tree's order: of a member written twice the tree holds the last, where the first stood.
/// `at` is where a value starts, and is left where it ends. The text is JSON: the library read
/// it.
fn held<'a>(bytes: &'a [u8], at: &mut usize) -> Vec<&'a str> {
    let space = |at: &mut usize| {
        while matches!(
            bytes.get(*at),
            Some(b' ' | b'\t' | b'\n' | b'\r' | b',' | b':')
        ) {
            *at += 1;
        }
    };
    space(at);
    match bytes.get(*at) {
        Some(b'{') => {
            *at += 1;
            let mut members: Vec<Vec<&str>> = Vec::new();
            let mut places: HashMap<String, usize> = HashMap::new();
            loop {
                space(at);
                if bytes.get(*at) != Some(&b'"') {
                    *at += 1;
                    return members.concat();
                }
                let end = after_string(bytes, *at);
                let name: String = serde_json::from_slice(&bytes[*at..end]).unwrap_or_default();
                *at = end;
                let within = held(bytes, at);
                match places.get(&name) {
                    Some(place) => members[*place] = within,
                    None => {
                        places.insert(name, members.len());
                        members.push(within);
                    }
                }
            }
        }
        Some(b'[') => {
            *at += 1;
            let mut items = Vec::new();
            loop {
                space(at);
                if matches!(bytes.get(*at), Some(b']') | None) {
                    *at += 1;
                    return items;
                }
                items.extend(held(bytes, at));
            }
        }
        Some(b'"') => {
            *at = after_string(bytes, *at);
            Vec::new()
        }
        Some(b'-' | b'0'..=b'9') => {
            let (written, end) = number(bytes, *at);
            *at = end;
            written.into_iter().collect()
        }
        // true, false or null.
        _ => {
            while matches!(bytes.get(*at), Some(b'a'..=b'z')) {
                *at += 1;
            }
            Vec::new()
        }
    }
}

/// How many members the tree's objects have.
fn members(value: &Value) -> usize {
    match value {
        Value::Array(items) => items.iter().map(members).sum(),
        Value::Object(held) => held.len() + held.values().map(members).sum::<usize>(),
        _ => 0,
    }
}

fn put_back(value: &mut Value, written: &mut std::slice::Iter<&str>) {
    match value {
        Value::Number(number) if number.as_str().contains('e') => {
            if let Some(written) = written.next() {
                *number = Number::from_string_unchecked((*written).to_owned());
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| put_back(item, written)),
        Value::Object(members) => members
            .values_mut()
            .for_each(|member| put_back(member, written)),
        _ => {}
    }
}

/// Reads a JSON text, each number keeping the text it was written with. Where no member is
/// written twice the tree holds the text's numbers in the text's order; where one is, the text
/// is read again for the order the tree holds them in.
pub(crate) fn parse(bytes: &[u8]) -> serde_json::Result<Value> {
    let mut document: Value = serde_json::from_slice(bytes)?;
    let (written, written_members) = exponents(bytes);
    if written.is_empty() {
        return Ok(document);
    }
    if written_members == members(&document) {
        put_back(&mut document, &mut written.iter());
    } else {
        put_back(&mut document, &mut held(bytes, &mut 0).iter());
    }
    Ok(document)
}

#[cfg(test)]
mod tests {
    use super::parse;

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
    fn an_e_or_a_colon_in_a_string_or_a_word_is_no_exponent_and_no_member() {
        assert_eq!(
            written(r#"{ "note": "1e3 \" 2E5 : ", "t": true, "f": false, "n": [7E1] }"#),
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
    fn where_a_member_is_written_twice_each_number_the_tree_holds_keeps_its_own_text() {
        let document = parse(br#"{ "a": 1E1, "b": [2E2, { "c": 4e4 }], "a": 3E3 }"#).unwrap();
        assert_eq!(document["a"].to_string(), "3E3");
        assert_eq!(document["b"][0].to_string(), "2E2");
        assert_eq!(document["b"][1]["c"].to_string(), "4e4");
    }

    #[test]
    fn a_member_written_twice_with_its_name_spelled_two_ways_is_one_member() {
        let document = parse(br#"{ "a": 1E1, "b": 2E2, "a": 3e3 }"#).unwrap();
        assert_eq!(document["a"].to_string(), "3e3");
        assert_eq!(document["b"].to_string(), "2E2");
    }
}

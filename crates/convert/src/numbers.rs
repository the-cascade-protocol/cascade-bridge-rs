//! A number keeps the text it was written with. The JSON library keeps every digit, and writes
//! an exponent its own way as it reads: `6.20E3` becomes `6.20e+3`. So the numbers written with
//! an exponent are found in the document's text, and put back in the tree as written.

use serde_json::{Number, Value};

/// Each number of a JSON text that is written with an exponent, in the order they stand.
pub(crate) fn exponents(bytes: &[u8]) -> Vec<&str> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at += 1;
            }
            b'-' | b'0'..=b'9' => {
                let start = at;
                let mut exponent = false;
                while at < bytes.len()
                    && matches!(bytes[at], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
                {
                    exponent |= matches!(bytes[at], b'e' | b'E');
                    at += 1;
                }
                if exponent {
                    // A number is ASCII, so this is text.
                    found.extend(std::str::from_utf8(&bytes[start..at]));
                }
            }
            _ => at += 1,
        }
    }
    found
}

/// A number written with an exponent as the JSON library holds it: `e`, then always a sign.
fn as_held(written: &str) -> String {
    let (mantissa, exponent) = written.split_once(['e', 'E']).unwrap_or((written, ""));
    let sign = if exponent.starts_with(['+', '-']) {
        ""
    } else {
        "+"
    };
    format!("{mantissa}e{sign}{exponent}")
}

fn held(value: &Value, into: &mut Vec<String>) {
    match value {
        Value::Number(number) if number.as_str().contains('e') => {
            into.push(number.as_str().to_owned());
        }
        Value::Array(items) => items.iter().for_each(|item| held(item, into)),
        Value::Object(members) => members.values().for_each(|member| held(member, into)),
        _ => {}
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

/// Puts the numbers `exponents` found back in the tree read from the same text. Where the tree
/// does not hold them one for one in that order, as where a member is written twice, it is left
/// as read.
pub(crate) fn restore(document: &mut Value, written: &[&str]) {
    if written.is_empty() {
        return;
    }
    let mut read = Vec::new();
    held(document, &mut read);
    if read.iter().eq(written
        .iter()
        .map(|written| as_held(written))
        .collect::<Vec<_>>()
        .iter())
    {
        put_back(document, &mut written.iter());
    }
}

/// Reads a JSON text, each number keeping the text it was written with.
pub fn parse(bytes: &[u8]) -> serde_json::Result<Value> {
    let mut document: Value = serde_json::from_slice(bytes)?;
    restore(&mut document, &exponents(bytes));
    Ok(document)
}

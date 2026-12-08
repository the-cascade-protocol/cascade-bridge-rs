use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};
use uuid::Uuid;

const NAMESPACE: &str = "90c60849-c5ef-4ca6-bfb8-8662bd07d2b5";

/// RFC 6920: what a document or a version's content is named by.
pub fn ni_name(octets: &[u8]) -> String {
    format!(
        "ni:///sha-256;{}",
        URL_SAFE_NO_PAD.encode(Sha256::digest(octets))
    )
}

/// A record's name under one of the vocabulary's naming rules: the rule's IRI and its inputs,
/// each with `%` and `|` escaped, joined by `|`, hashed, and the hash's first 16 octets written
/// as a version 8 UUID.
pub fn record_name(rule: &str, inputs: &[&str]) -> String {
    let mut text = format!("{NAMESPACE}|{rule}");
    for input in inputs {
        text.push('|');
        text.push_str(&input.replace('%', "%25").replace('|', "%7C"));
    }
    let mut first = [0; 16];
    first.copy_from_slice(&Sha256::digest(text.as_bytes())[..16]);
    Uuid::new_v8(first).urn().to_string()
}

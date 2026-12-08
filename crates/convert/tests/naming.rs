//! How a document and a record are named.
//!
//! A document, and a version's content, is named by RFC 6920: `ni:///sha-256;` and the SHA-256
//! of its octets in base64url without padding.
//!
//! A record is named under one of the vocabulary's naming rules: the rule's IRI and its inputs,
//! each with `%` written `%25` and then `|` written `%7C`, joined by `|` after the namespace
//! 90c60849-c5ef-4ca6-bfb8-8662bd07d2b5, hashed with SHA-256, and the first 16 octets written
//! as a version 8 UUID. The names below are the vocabulary's own naming vectors
//! (cascade-vocabulary, tests/vectors/naming/manifest.ttl).

use cascade_convert::{ni_name, record_name};

const FROM_DOCUMENT: &str = "https://ns.cascadeprotocol.org/cascade#RecordFromDocumentNamingRule";
const CONTAINED: &str = "https://ns.cascadeprotocol.org/cascade#ContainedRecordNamingRule";
const DOCUMENT: &str = "ni:///sha-256;K96dQ7NMCx_qaokgjdYAocBi7_dSJVtKQmYSfWR4rRc";
const CONTAINER: &str = "urn:uuid:7435b3b8-2d93-8912-9d48-940c5870dc81";

#[test]
fn octets_are_named_by_their_sha_256_in_base64url_without_padding() {
    // The SHA-256 of "abc" is the first test vector of FIPS 180-2.
    assert_eq!(
        ni_name(b"abc"),
        "ni:///sha-256;ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0"
    );
}

#[test]
fn a_record_from_a_document_is_named_by_the_document_and_its_selector() {
    assert_eq!(
        record_name(FROM_DOCUMENT, &[DOCUMENT, "/entry/3"]),
        "urn:uuid:4404ca96-5724-8b33-a5b8-9ee8c40c53d1"
    );
}

#[test]
fn a_bar_in_an_input_is_escaped_so_two_splits_of_one_text_differ() {
    assert_eq!(
        record_name(FROM_DOCUMENT, &[DOCUMENT, "a|b"]),
        "urn:uuid:e4781240-2d1f-8eb6-94c0-0127fe578fef"
    );
    assert_eq!(
        record_name(FROM_DOCUMENT, &[&format!("{DOCUMENT}|a"), "b"]),
        "urn:uuid:608215e3-c82f-8360-be03-a82af1668f5a"
    );
}

#[test]
fn a_percent_is_escaped_first_so_a_written_escape_differs_from_a_bar() {
    assert_eq!(
        record_name(FROM_DOCUMENT, &[DOCUMENT, "a%7Cb"]),
        "urn:uuid:ddbdfd9c-e3d2-8fcb-a70e-3017c6bcba28"
    );
}

#[test]
fn a_contained_record_is_named_by_its_container_the_containers_version_and_its_id() {
    assert_eq!(
        record_name(CONTAINED, &[CONTAINER, "3", "r1"]),
        "urn:uuid:69f0ceda-f508-84a6-a393-9a2e67d62b11"
    );
    assert_eq!(
        record_name(CONTAINED, &[CONTAINER, "", "r1"]),
        "urn:uuid:8c53f9d3-783c-8a5b-a8a7-c303c43ffa40"
    );
    assert_eq!(
        record_name(CONTAINED, &[CONTAINER, "3", "r|1%"]),
        "urn:uuid:d113c40a-3c47-891f-8772-ba63a909ae6c"
    );
}

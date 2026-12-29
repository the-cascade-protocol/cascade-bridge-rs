//! `ni_name` and `record_name`, on the vocabulary's own naming vectors (cascade-vocabulary,
//! tests/vectors/naming/manifest.ttl).

use cascade_convert::{ni_name, record_name};
use std::path::{Path, PathBuf};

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

/// Every file of `folder`, by its path from `folder`.
fn files_of(folder: &Path, from: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_of(folder, &path, found);
        } else {
            found.push(path.strip_prefix(folder).unwrap().to_owned());
        }
    }
}

/// The vectors in `tests/naming/` are copies of the vocabulary's `tests/vectors/naming/` at the
/// commit `vocabulary-rev` names. CI checks that commit out and sets `CASCADE_VOCABULARY` to it;
/// a copy that differs from it fails here. Where the variable is not set, the check is not run.
#[test]
fn the_copies_of_the_vocabularys_naming_vectors_are_the_vocabularys_at_the_named_commit() {
    let ours = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/naming");
    let rev = std::fs::read_to_string(ours.join("vocabulary-rev")).unwrap();
    let rev = rev.trim();
    assert_eq!(rev.len(), 40, "vocabulary-rev holds a full commit hash");
    let Some(vocabulary) = std::env::var_os("CASCADE_VOCABULARY") else {
        eprintln!("CASCADE_VOCABULARY is not set: the copies were not compared with {rev}");
        return;
    };
    let theirs = Path::new(&vocabulary).join("tests/vectors/naming");
    let mut copies = Vec::new();
    files_of(&ours, &ours, &mut copies);
    copies.retain(|path| path != Path::new("vocabulary-rev"));
    assert!(!copies.is_empty());
    let drifted: Vec<String> = copies
        .iter()
        .filter(|path| {
            std::fs::read(ours.join(path)).unwrap() != std::fs::read(theirs.join(path)).unwrap_or_default()
        })
        .map(|path| path.display().to_string())
        .collect();
    assert!(
        drifted.is_empty(),
        "tests/naming differs from the vocabulary's tests/vectors/naming at {rev}: {}",
        drifted.join(", ")
    );
}

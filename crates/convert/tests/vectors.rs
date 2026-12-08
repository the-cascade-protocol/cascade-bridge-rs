//! Every vector file in `vectors/` is run.

use cascade_convert::{rules, vectors, CodeSystems};
use std::path::Path;

const PREFIXES: [(&str, &str); 3] = [
    ("ex", "urn:example#"),
    ("xsd", "http://www.w3.org/2001/XMLSchema#"),
    ("cascade", "https://ns.cascadeprotocol.org/cascade#"),
];

#[test]
fn each_shared_rule_passes_its_vectors() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("vectors");
    let read = |name: &str| {
        std::fs::read_to_string(folder.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
    };
    let codes = CodeSystems::from_turtle(
        &read("code-systems.ttl"),
        "urn:example:systems",
        "urn:example:reasons",
    )
    .unwrap();
    let mut failures = Vec::new();
    let mut files: Vec<String> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".yaml"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no vector file in {}", folder.display());
    for file in &files {
        let rule = file.trim_end_matches(".yaml");
        let (ran, failed) = vectors::run(
            &read(file),
            &PREFIXES,
            &rules::shared,
            &codes,
        )
        .unwrap_or_else(|error| panic!("{rule}: {error}"));
        assert!(ran > 0, "{rule} has no vector");
        failures.extend(
            failed
                .into_iter()
                .map(|failure| format!("{rule}: {failure}")),
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

//! Each rule FHIR alone needs passes its vectors, and the adapter's tables load.

use cascade_convert::{vectors, Adapter};
use cascade_convert_fhir_r4::FhirR4;
use std::path::Path;

const PREFIXES: [(&str, &str); 4] = [
    ("ex", "urn:example#"),
    ("xsd", "http://www.w3.org/2001/XMLSchema#"),
    ("cascade", "https://ns.cascadeprotocol.org/cascade#"),
    (
        "fhirr4",
        "https://ns.cascadeprotocol.org/adapter/fhir-r4/v1-draft#",
    ),
];

#[test]
fn each_rule_of_the_adapter_passes_its_vectors() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let adapter = FhirR4::load(&here.join("tables")).unwrap();
    let mut failures = Vec::new();
    for rule in [
        "first-category-in-system",
        "patient-reference",
        "lab-value",
        "why-not-a-lab-result",
    ] {
        let yaml =
            std::fs::read_to_string(here.join("vectors").join(format!("{rule}.yaml"))).unwrap();
        let (ran, failed) = vectors::run(
            &yaml,
            &PREFIXES,
            &cascade_convert_fhir_r4::rule,
            adapter.codes(),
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

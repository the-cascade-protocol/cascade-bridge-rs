use crate::finding_rows::Finding;
use crate::terms::{BRIDGE_ADDRESS_NOT_ONE_NODE, BRIDGE_PREDICATE_NOT_DECLARED, SH_VIOLATION};
use crate::validate::names_a_schema_rule;
use std::collections::BTreeSet;

const SHACL: &str = "http://www.w3.org/ns/shacl#";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    SourceSchema,
    OutputValidation,
    UndeclaredPredicate,
    UnresolvedAddress,
    Note,
}

fn kind_of(finding: &Finding) -> Kind {
    let body = finding.body.as_str();
    if names_a_schema_rule(body) {
        Kind::SourceSchema
    } else if body == BRIDGE_PREDICATE_NOT_DECLARED {
        Kind::UndeclaredPredicate
    } else if body == BRIDGE_ADDRESS_NOT_ONE_NODE {
        Kind::UnresolvedAddress
    } else if body.starts_with(SHACL) && finding.severity.as_deref() == Some(SH_VIOLATION) {
        Kind::OutputValidation
    } else {
        Kind::Note
    }
}

fn said(finding: &Finding) -> String {
    let mut said = match &finding.row {
        Ok(row) => row.to_string(),
        Err(_) => format!("<{}>", finding.body),
    };
    for (name, carried) in [
        ("sh:resultPath", &finding.path),
        ("sh:focusNode", &finding.focus),
    ] {
        if let Some(carried) = carried {
            said.push_str(&format!(", {name} {carried}"));
        }
    }
    said
}

/// What a conversion test fails on whatever else it compares: a finding that means something
/// is wrong, unless the test lists the findings it expects.
pub(crate) fn problems(findings: &[Finding], lists_findings: bool) -> Vec<String> {
    let mut problems = BTreeSet::new();
    for finding in findings {
        let what = match kind_of(finding) {
            Kind::SourceSchema => "the input breaks its source schema",
            Kind::OutputValidation => "the output breaks the vocabulary's shapes at sh:Violation",
            Kind::UndeclaredPredicate => {
                "the output writes a predicate no vocabulary file of the adapter declares"
            }
            Kind::UnresolvedAddress => {
                "an address of the adapter's findings queries selects other than one node"
            }
            Kind::Note => continue,
        };
        if !lists_findings {
            problems.insert(format!(
                "{what}: {}; if the input is meant to break it, list it in the test's bridge:expectedFindingRows (`convert --finding-rows` writes the file)",
                said(finding)
            ));
        }
    }
    problems.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::problems;
    use crate::finding_rows::Finding;
    use crate::terms::{
        BRIDGE_ADDRESS_NOT_ONE_NODE, BRIDGE_PREDICATE_NOT_DECLARED, BRIDGE_SCHEMA_RULE_UNNAMED,
        BRIDGE_VERSION_NOT_KEPT, SH_INFO, SH_VIOLATION, SH_WARNING,
    };

    fn finding(body: &str, severity: &str) -> Finding {
        Finding {
            body: body.to_owned(),
            severity: Some(severity.to_owned()),
            path: None,
            focus: None,
            beyond: Vec::new(),
            row: Err("not a row".to_owned()),
        }
    }

    fn unlisted(findings: &[Finding]) -> Vec<String> {
        problems(findings, false)
    }

    /// Running an adapter's test manifest · test(), TestOptions, TestReport
    mod running_an_adapter_s_test_manifest {
        use super::*;

        /// `test(adapter, vocabulary, options)`
        mod test {
            use super::*;

            #[test]
            fn fails_each_kind_of_finding_that_means_something_is_wrong_where_no_findings_are_listed(
            ) {
                let wrong = [
                    "https://www.w3.org/TR/xmlschema-1/#cvc-elt",
                    "https://www.w3.org/TR/xmlschema-2/#cvc-datatype-valid",
                    "https://datatracker.ietf.org/doc/html/draft-wright-json-schema-validation-01#section-6.28",
                    BRIDGE_SCHEMA_RULE_UNNAMED,
                    BRIDGE_PREDICATE_NOT_DECLARED,
                    BRIDGE_ADDRESS_NOT_ONE_NODE,
                    "http://www.w3.org/ns/shacl#MinCountConstraintComponent",
                ];
                for body in wrong {
                    let said = unlisted(&[finding(body, SH_VIOLATION)]);
                    assert_eq!(said.len(), 1, "{body}: {said:?}");
                    assert!(said[0].contains(body), "{said:?}");
                    assert!(
                        problems(&[finding(body, SH_VIOLATION)], true).is_empty(),
                        "{body} is fine where the test lists its findings"
                    );
                }
            }

            #[test]
            fn fails_nothing_that_is_a_note() {
                let notes = [
                    finding("https://ns.cascadeprotocol.org/adapter/x#gap", SH_VIOLATION),
                    finding(BRIDGE_VERSION_NOT_KEPT, SH_WARNING),
                    finding(
                        "http://www.w3.org/ns/shacl#MaxLengthConstraintComponent",
                        SH_WARNING,
                    ),
                    finding(
                        "http://www.w3.org/ns/shacl#MaxLengthConstraintComponent",
                        SH_INFO,
                    ),
                ];
                assert!(unlisted(&notes).is_empty(), "{:?}", unlisted(&notes));
            }
        }
    }
}

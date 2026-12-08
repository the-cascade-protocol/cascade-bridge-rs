//! A server's base URL is written one way however its caller wrote it. The cases are the
//! vocabulary's, `tests/vectors/naming/manifest.ttl` in cascade-vocabulary.

use cascade_convert::normalised_base_url;

fn normal(url: &str) -> String {
    normalised_base_url(url).unwrap()
}

#[test]
fn the_scheme_and_host_are_lower_case_and_the_path_is_kept() {
    assert_eq!(
        normal("HTTPS://FHIR.Example.ORG/api/FHIR/R4"),
        "https://fhir.example.org/api/FHIR/R4"
    );
}

#[test]
fn a_default_port_an_empty_port_and_trailing_slashes_are_dropped() {
    assert_eq!(
        normal("https://fhir.example.org:443/r4//"),
        "https://fhir.example.org/r4"
    );
    assert_eq!(
        normal("http://fhir.example.org:80/r4"),
        "http://fhir.example.org/r4"
    );
    assert_eq!(
        normal("https://fhir.example.org:/r4"),
        "https://fhir.example.org/r4"
    );
    assert_eq!(
        normal("https://fhir.example.org:0443/r4"),
        "https://fhir.example.org/r4"
    );
    assert_eq!(
        normal("https://fhir.example.org/"),
        "https://fhir.example.org"
    );
}

#[test]
fn another_port_is_kept() {
    assert_eq!(
        normal("https://fhir.example.org:8443/r4"),
        "https://fhir.example.org:8443/r4"
    );
}

#[test]
fn dot_segments_are_worked_out() {
    assert_eq!(
        normal("https://fhir.example.org/a/./b/../r4"),
        "https://fhir.example.org/a/r4"
    );
}

#[test]
fn a_percent_encoding_is_decoded_where_it_need_not_be_one_and_upper_case_where_it_must() {
    assert_eq!(
        normal("https://fhir.example.org/%7e%41pi/a%7cb"),
        "https://fhir.example.org/~Api/a%7Cb"
    );
    assert_eq!(
        normal("https://%41PI.%c3%a9xample.ORG/r4"),
        "https://api.%C3%A9xample.org/r4"
    );
}

#[test]
fn a_bracketed_address_is_lower_case() {
    assert_eq!(
        normal("HTTPS://[2001:DB8::1]:443/r4/"),
        "https://[2001:db8::1]/r4"
    );
    assert_eq!(normal("https://[V1.Fe]/r4"), "https://[v1.fe]/r4");
}

#[test]
fn a_refusal_says_which_rule_and_never_the_url() {
    for (url, why) in [
        (
            "https://user:secret@fhir.example.org/r4",
            "carries userinfo",
        ),
        (
            "https://fhir.example.org/r4?token=secret",
            "carries a query or a fragment",
        ),
        ("fhir.example.org/r4", "has no scheme"),
        ("https:///r4", "has no host"),
        (
            "https://fhir.example.org:99999/r4",
            "has a port above 65535",
        ),
    ] {
        assert_eq!(
            normalised_base_url(url).unwrap_err(),
            format!("a server base URL {why}")
        );
    }
}

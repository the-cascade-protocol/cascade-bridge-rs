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

#[test]
fn the_rest_of_the_vocabularys_vectors_are_written_as_it_says() {
    for (url, written) in [
        ("https://[::1]:8443/r4", "https://[::1]:8443/r4"),
        (
            "https://fhir.example.org:08080/r4",
            "https://fhir.example.org:8080/r4",
        ),
        (
            "https://fhir.example.org:65535/r4",
            "https://fhir.example.org:65535/r4",
        ),
        ("https://h.example/a%2Fb/r4", "https://h.example/a%2Fb/r4"),
        ("https://h.example", "https://h.example"),
        ("https://h.example:00000/r4", "https://h.example:0/r4"),
        ("https://h.example:0000080/r4", "https://h.example:80/r4"),
        (
            "https://h.example/a/%2e%2e/b/%2E/r4",
            "https://h.example/b/r4",
        ),
        ("https://h.example/%2e%2e/r4", "https://h.example/r4"),
        ("https://h.example/a%zz/r4", "https://h.example/a%zz/r4"),
        (
            "https://h.example/r%C3%A9/\u{e9}",
            "https://h.example/r%C3%A9/\u{e9}",
        ),
        ("https://[::FFFF:1.2.3.4]/r4", "https://[::ffff:1.2.3.4]/r4"),
        ("http://[::1]:80/r4", "http://[::1]/r4"),
        ("https://h_x.example/r4", "https://h_x.example/r4"),
        ("https://h.example./r4", "https://h.example./r4"),
        ("ftp://h.example/r4", "ftp://h.example/r4"),
    ] {
        assert_eq!(normal(url), written, "{url}");
    }
}

#[test]
fn the_rest_of_the_vocabularys_refusals_are_refused() {
    for url in [
        "https://fhir.example.org/r 4",
        "https://fhir.example.org/r4\u{0}",
        "https://fhir.example.org/r4\u{7f}",
        "https://fhir.example.org/r4?",
        "https://fhir.example.org/r4#x",
        "https://fhir.example.org/r4#",
        "https://user@fhir.example.org/r4",
        "https://fhir.example.org:https/r4",
        "//fhir.example.org/r4",
        "https://fhir.example.org/r\t4",
        "https://fhir.example.org/r4\n",
        "https://\u{39f}\u{394}\u{39f}\u{3a3}.example.org/r4",
        "https://a\u{2100}b/r4",
        "https://[abc/r4",
        "https://abc]/r4",
        "https://[zzz]/r4",
        "https://[]/r4",
        "https://[fe80::1%25eth0]/r4",
        "https://a%zz.example.org/r4",
        "https://fhir.example.org:\u{664}\u{664}\u{663}/r4",
        "https://fhir.example.org:65536/r4",
        "https://[fe80::1%eth0]/r4",
        "https:h.example/r4",
        "a:1:2",
        "https://[::1]x/r4",
        "https://[1:2:3:4:5:6:7:8:9]/r4",
    ] {
        assert!(normalised_base_url(url).is_err(), "{url:?}");
    }
}

//! What is read of one concept scheme of a vocabulary file.

use cascade_convert::Scheme;
use std::collections::{HashMap, HashSet};

/// `a` and `b` are of the scheme and have a notation; `c` is of another scheme; `d` is of the
/// scheme and has no notation; `one` is of no scheme.
const VOCABULARY: &str = r#"
@prefix skos: <http://www.w3.org/2004/02/skos/core#> .
@prefix ex: <urn:example#> .
ex:a skos:inScheme ex:scheme ; skos:notation "A" ; skos:prefLabel "Alpha" ; skos:altLabel "Ay" ;
  skos:exactMatch ex:one .
ex:b skos:inScheme ex:scheme ; skos:notation "B" ; skos:broadMatch ex:one .
ex:c skos:inScheme ex:other ; skos:notation "C" ; skos:prefLabel "Gamma" ; skos:exactMatch ex:one .
ex:d skos:inScheme ex:scheme ; skos:prefLabel "Delta" ; skos:exactMatch ex:one .
ex:one skos:notation "1" .
"#;
const SCHEME: &str = "urn:example#scheme";

fn pairs<const N: usize>(pairs: [(&str, &str); N]) -> HashMap<String, String> {
    pairs
        .into_iter()
        .map(|(one, other)| (one.to_owned(), other.to_owned()))
        .collect()
}

#[test]
fn the_notations_are_those_of_the_schemes_concepts() {
    let expected: HashSet<String> = ["A".to_owned(), "B".to_owned()].into();
    assert_eq!(
        Scheme::read(VOCABULARY, SCHEME).unwrap().notations(),
        expected
    );
}

#[test]
fn an_exact_match_is_given_by_the_notation_of_the_concept_that_has_it() {
    assert_eq!(
        Scheme::read(VOCABULARY, SCHEME).unwrap().exact_matches(),
        pairs([("A", "urn:example#one")])
    );
}

#[test]
fn an_exact_or_broad_match_to_a_node_with_a_notation_is_given_notation_to_notation() {
    assert_eq!(
        Scheme::read(VOCABULARY, SCHEME)
            .unwrap()
            .matched_notations(),
        pairs([("A", "1"), ("B", "1")])
    );
}

#[test]
fn a_concept_with_a_notation_has_its_preferred_and_alternative_labels_under_it() {
    let expected: HashMap<String, Vec<String>> = [
        ("A".to_owned(), vec!["Alpha".to_owned(), "Ay".to_owned()]),
        ("B".to_owned(), Vec::new()),
    ]
    .into();
    assert_eq!(Scheme::read(VOCABULARY, SCHEME).unwrap().labels(), expected);
}

#[test]
fn a_file_that_is_not_turtle_is_refused() {
    assert!(Scheme::read("ex:a ex:b", SCHEME).is_err());
}

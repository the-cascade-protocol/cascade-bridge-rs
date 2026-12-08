//! RDF terms are oxrdf's; these are the three a rule makes.

pub use oxrdf::Term;
use oxrdf::{Literal, NamedNode};

pub fn iri(iri: impl Into<String>) -> Term {
    NamedNode::new_unchecked(iri).into()
}

pub fn text(text: impl Into<String>) -> Term {
    Literal::new_simple_literal(text).into()
}

/// A value and the IRI of its datatype.
pub fn typed(value: impl Into<String>, datatype: impl Into<String>) -> Term {
    Literal::new_typed_literal(value, NamedNode::new_unchecked(datatype)).into()
}

/// Whether a text may be written as an IRI.
pub fn is_iri(text: &str) -> bool {
    oxrdf::NamedNode::new(text).is_ok()
}

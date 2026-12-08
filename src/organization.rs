//! The organizations a document names, as every format's adapter makes records of them: how
//! one is named, which of the elements that name one gives its version, and the roles it has
//! in its document.

use crate::rule::{Object, Out, Subject};
use crate::{record_name, term};
use std::collections::BTreeSet;

const NAMING_RULE: &str = "https://ns.cascadeprotocol.org/cascade#OrganizationNamingRule";
/// The role of the organization that keeps a document.
pub const CUSTODIAN_ROLE: &str = "https://ns.cascadeprotocol.org/cascade#CustodianRole";
/// The role of an organization an author of a document writes for.
pub const AUTHOR_ROLE: &str = "https://ns.cascadeprotocol.org/cascade#AuthorRole";
const WAS_GENERATED_BY: &str = "http://www.w3.org/ns/prov#wasGeneratedBy";
const WAS_ATTRIBUTED_TO: &str = "http://www.w3.org/ns/prov#wasAttributedTo";
const QUALIFIED_ASSOCIATION: &str = "http://www.w3.org/ns/prov#qualifiedAssociation";
const AGENT: &str = "http://www.w3.org/ns/prov#agent";
const HAD_ROLE: &str = "http://www.w3.org/ns/prov#hadRole";

/// The name of the record of an organization a document names by an identifier: the
/// vocabulary's OrganizationNamingRule over the identifier's system and its value.
pub fn named_by_identifier(system: &str, value: &str) -> String {
    record_name(NAMING_RULE, &[system, value])
}

/// The name of the record of an organization on a server: the vocabulary's
/// OrganizationNamingRule over the server's normalised base, `Organization` and the id.
pub fn named_on_server(server: &str, id: &str) -> String {
    record_name(NAMING_RULE, &[server, "Organization", id])
}

/// Of the elements of a document that name one organization, each given as what orders it and
/// what a version would carry of it: the place of the one that gives the record's version, the
/// least in order, and the place of each other that holds something that version does not
/// carry. None where there is no element.
pub fn duplicates<K: Ord>(elements: &[(K, BTreeSet<String>)]) -> Option<(usize, Vec<usize>)> {
    let (kept, (_, carried)) = elements
        .iter()
        .enumerate()
        .min_by_key(|(_, (order, _))| order)?;
    let holding_more = elements
        .iter()
        .enumerate()
        .filter(|(at, (_, content))| *at != kept && !content.is_subset(carried))
        .map(|(at, _)| at)
        .collect();
    Some((kept, holding_more))
}

/// Writes the roles a document names the record's organization in: the document as attributed
/// to the record, and each role on an association of an act that generated the document.
pub fn document_roles(record: &str, roles: &[&str], out: &mut Out) {
    if !roles.is_empty() {
        out.write_on(Subject::Document, WAS_ATTRIBUTED_TO, term::iri(record));
    }
    for role in roles {
        let writing = format!("writing {role}");
        let association = format!("association {role}");
        out.write_on(
            Subject::Document,
            WAS_GENERATED_BY,
            Object::Unnamed(writing.clone()),
        );
        out.write_on(
            Subject::Unnamed(writing),
            QUALIFIED_ASSOCIATION,
            Object::Unnamed(association.clone()),
        );
        out.write_on(
            Subject::Unnamed(association.clone()),
            AGENT,
            term::iri(record),
        );
        out.write_on(Subject::Unnamed(association), HAD_ROLE, term::iri(*role));
    }
}

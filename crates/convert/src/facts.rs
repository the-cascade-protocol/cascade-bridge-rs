//! What a caller says of a document beside its octets: the server it came from, who wrote it,
//! when it was retrieved. The facts are Turtle about `bridge:thisDocument` and
//! `bridge:thisImport`; they are written into the graph about the document and the conversion.

use oxrdf::{BlankNode, NamedOrBlankNode, Term, Triple};
use oxttl::TurtleParser;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::Ipv6Addr;

const THIS_DOCUMENT: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#thisDocument";
const THIS_IMPORT: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#thisImport";
const SERVER_BASE_URL: &str = "https://ns.cascadeprotocol.org/cascade#serverBaseUrl";

/// A Turtle file of the facts a caller supplies with a document, and the IRI it is read against.
pub struct Supplied<'a> {
    pub iri: &'a str,
    pub turtle: &'a str,
}

/// The supplied facts as read: each blank node named alike in every run, and a server's base URL
/// normalised.
#[derive(Default)]
pub struct Facts {
    triples: Vec<Triple>,
}

/// A blank node the same parts name alike in every run, so a graph is written alike byte for byte.
pub(crate) fn stable(parts: &[&str]) -> BlankNode {
    let digest = Sha256::digest(parts.join("|").as_bytes());
    let mut id = [0; 16];
    id.copy_from_slice(&digest[..16]);
    BlankNode::new_from_unique_id(u128::from_be_bytes(id))
}

impl Facts {
    /// Reads the facts supplied with the document of this name.
    pub fn read(supplied: Option<Supplied<'_>>, document: &str) -> Result<Facts, String> {
        let Some(supplied) = supplied else {
            return Ok(Facts::default());
        };
        let mut relabelled: HashMap<BlankNode, BlankNode> = HashMap::new();
        let mut relabel = |node: &BlankNode| {
            let next = relabelled.len().to_string();
            relabelled
                .entry(node.clone())
                .or_insert_with(|| stable(&[document, "supplied", &next]))
                .clone()
        };
        let parser = TurtleParser::new()
            .with_base_iri(supplied.iri)
            .map_err(|error| format!("{}: {error}", supplied.iri))?;
        let mut triples = Vec::new();
        for fact in parser.for_slice(supplied.turtle) {
            let mut fact = fact.map_err(|error| format!("{}: {error}", supplied.iri))?;
            if let NamedOrBlankNode::BlankNode(node) = &fact.subject {
                fact.subject = relabel(node).into();
            }
            if let Term::BlankNode(node) = &fact.object {
                fact.object = relabel(node).into();
            }
            if fact.predicate.as_str() == SERVER_BASE_URL {
                if let Term::Literal(url) = &fact.object {
                    fact.object =
                        oxrdf::Literal::new_simple_literal(normalised_base_url(url.value())?)
                            .into();
                }
            }
            triples.push(fact);
        }
        Ok(Facts { triples })
    }

    /// What the facts say of the document under one predicate, each as its text.
    pub fn of_the_document<'a>(&'a self, predicate: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.triples
            .iter()
            .filter(move |fact| {
                fact.predicate.as_str() == predicate
                    && matches!(&fact.subject, NamedOrBlankNode::NamedNode(node) if node.as_str() == THIS_DOCUMENT)
            })
            .filter_map(|fact| match &fact.object {
                Term::Literal(literal) => Some(literal.value()),
                Term::NamedNode(node) => Some(node.as_str()),
                _ => None,
            })
    }

    /// The base URL of the server the document came from, normalised.
    pub fn server(&self) -> Option<&str> {
        self.of_the_document(SERVER_BASE_URL).next()
    }

    /// The facts as lines of N-Triples, said of the document and the import by their names.
    pub(crate) fn written(&self, document: &str, import: &str, into: &mut String) -> usize {
        let in_place = |term: &str| match term {
            THIS_DOCUMENT => Some(format!("<{document}>")),
            THIS_IMPORT => Some(import.to_owned()),
            _ => None,
        };
        for fact in &self.triples {
            let subject = match &fact.subject {
                NamedOrBlankNode::NamedNode(node) => in_place(node.as_str()),
                NamedOrBlankNode::BlankNode(_) => None,
            }
            .unwrap_or_else(|| fact.subject.to_string());
            let object = match &fact.object {
                Term::NamedNode(node) => in_place(node.as_str()),
                _ => None,
            }
            .unwrap_or_else(|| fact.object.to_string());
            into.push_str(&format!("{subject} {} {object} .\n", fact.predicate));
        }
        self.triples.len()
    }
}

const DEFAULT_PORTS: [(&str, &str); 2] = [("http", "80"), ("https", "443")];

fn unreserved(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '-' | '.' | '_' | '~')
}

/// Each percent-encoded unreserved character decoded and every other encoding's hex digits upper
/// case; with `lower`, every other character lower case too (RFC 3986 section 6.2.2.1).
fn percent_normalised(text: &str, lower: bool) -> String {
    let case = |character: char, into: &mut String| {
        if lower {
            into.extend(character.to_lowercase());
        } else {
            into.push(character);
        }
    };
    let mut normal = String::new();
    let mut rest = text;
    while let Some(character) = rest.chars().next() {
        let hex = rest
            .strip_prefix('%')
            .and_then(|after| after.get(..2))
            .filter(|digits| digits.chars().all(|digit| digit.is_ascii_hexdigit()));
        match hex {
            Some(digits) => {
                let decoded = char::from(u8::from_str_radix(digits, 16).expect("hex digits"));
                if unreserved(decoded) {
                    case(decoded, &mut normal);
                } else {
                    normal.push('%');
                    normal.push_str(&digits.to_ascii_uppercase());
                }
                rest = &rest[3..];
            }
            None => {
                case(character, &mut normal);
                rest = &rest[character.len_utf8()..];
            }
        }
    }
    normal
}

/// RFC 3986 section 5.2.4.
fn without_dot_segments(path: &str) -> String {
    let mut path = path;
    let mut output: Vec<&str> = Vec::new();
    while !path.is_empty() {
        if let Some(rest) = path.strip_prefix("../") {
            path = rest;
        } else if let Some(rest) = path.strip_prefix("./") {
            path = rest;
        } else if path.starts_with("/./") {
            path = &path[2..];
        } else if path == "/." {
            path = "/";
        } else if path.starts_with("/../") {
            path = &path[3..];
            output.pop();
        } else if path == "/.." {
            path = "/";
            output.pop();
        } else if path == "." || path == ".." {
            path = "";
        } else {
            let start = usize::from(path.starts_with('/'));
            let end = path[start..].find('/').map_or(path.len(), |at| at + start);
            output.push(&path[..end]);
            path = &path[end..];
        }
    }
    output.concat()
}

/// A server's base URL as the vocabulary's naming vectors write it: RFC 3986 sections 6.2.2 and
/// 6.2.3, a path kept where it is no URI's path, then every
/// trailing `/` removed. Refused: userinfo, a control character or space, a query or a fragment
/// (empty ones too), no scheme, no host, a host that is not ASCII or not a registered name,
/// bracketed IPv6 address or IPvFuture, and a port that is not ASCII digits or is above 65535.
/// A refusal says which rule, never the URL: it may carry a credential.
pub fn normalised_base_url(url: &str) -> Result<String, String> {
    let refused = |why: &str| format!("a server base URL {why}");
    if url
        .chars()
        .any(|character| character <= ' ' || character == '\x7f')
    {
        return Err(refused("holds a control character or space"));
    }
    if url.contains(['?', '#']) {
        return Err(refused("carries a query or a fragment"));
    }
    let (scheme, rest) = url
        .split_once(':')
        .filter(|(scheme, _)| {
            scheme.starts_with(|first: char| first.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        })
        .ok_or_else(|| refused("has no scheme"))?;
    let scheme = scheme.to_ascii_lowercase();
    let rest = rest
        .strip_prefix("//")
        .ok_or_else(|| refused("has no host"))?;
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    if authority.contains('@') {
        return Err(refused("carries userinfo"));
    }
    let (host, port) = if authority.starts_with('[') {
        let close = authority
            .find(']')
            .ok_or_else(|| refused("has a bracket that is not closed"))?;
        authority.split_at(close + 1)
    } else {
        authority.split_at(authority.find(':').unwrap_or(authority.len()))
    };
    if !host.is_ascii() {
        return Err(refused("has a host that is not ASCII"));
    }
    if host.starts_with('[') {
        let literal = &host[1..host.len() - 1];
        if !(literal.parse::<Ipv6Addr>().is_ok() || ip_vfuture(literal)) {
            return Err(refused("has a bracketed host that is not an IP literal"));
        }
    } else if !reg_name(host) {
        return Err(refused("has a host that is not a registered name"));
    }
    let port = match port.strip_prefix(':') {
        Some(digits) => digits,
        None if port.is_empty() => "",
        None => return Err(refused("has a port that is not digits")),
    };
    if !port.chars().all(|digit| digit.is_ascii_digit()) {
        return Err(refused("has a port that is not digits"));
    }
    let significant = port.trim_start_matches('0');
    let port = if significant.is_empty() && !port.is_empty() {
        "0"
    } else {
        significant
    };
    if port.len() > 5 || port.parse::<u32>().is_ok_and(|number| number > 65535) {
        return Err(refused("has a port above 65535"));
    }
    if host.is_empty() {
        return Err(refused("has no host"));
    }
    let host = percent_normalised(host, true);
    let default = DEFAULT_PORTS
        .iter()
        .find_map(|(named, port)| (*named == scheme).then_some(*port));
    let authority = if port.is_empty() || Some(port) == default {
        host
    } else {
        format!("{host}:{port}")
    };
    let path = without_dot_segments(&percent_normalised(path, false));
    Ok(format!(
        "{scheme}://{authority}{}",
        path.trim_end_matches('/')
    ))
}

/// RFC 3986 section 3.2.2's reg-name: unreserved and sub-delimiter characters and `%` before two hex digits.
fn reg_name(host: &str) -> bool {
    let mut rest = host;
    while let Some(character) = rest.chars().next() {
        if character == '%' {
            if !rest
                .get(1..3)
                .is_some_and(|digits| digits.chars().all(|d| d.is_ascii_hexdigit()))
            {
                return false;
            }
            rest = &rest[3..];
        } else if unreserved(character) || "!$&'()*+,;=".contains(character) {
            rest = &rest[1..];
        } else {
            return false;
        }
    }
    true
}

/// RFC 3986 section 3.2.2: `v`, hex digits, `.`, then unreserved, sub-delimiter and `:` characters.
fn ip_vfuture(literal: &str) -> bool {
    literal
        .strip_prefix(['v', 'V'])
        .and_then(|rest| rest.split_once('.'))
        .is_some_and(|(version, address)| {
            !version.is_empty()
                && version.chars().all(|c| c.is_ascii_hexdigit())
                && !address.is_empty()
                && address
                    .chars()
                    .all(|c| unreserved(c) || ":!$&'()*+,;=".contains(c))
        })
}

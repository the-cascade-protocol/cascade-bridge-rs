use oxttl::TurtleParser;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

static ABSOLUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^[A-Za-z][A-Za-z0-9+.-]*:[^\s<>"{}|\\^`]+$"#).expect("a regular expression")
});

const IN_SCHEME: &str = "http://www.w3.org/2004/02/skos/core#inScheme";
const NOTATION: &str = "http://www.w3.org/2004/02/skos/core#notation";
const HIDDEN_LABEL: &str = "http://www.w3.org/2004/02/skos/core#hiddenLabel";
const CODING_SYSTEM_URI: &str = "https://ns.cascadeprotocol.org/cascade#codingSystemUri";
const URI_SPACE: &str = "http://rdfs.org/ns/void#uriSpace";

/// The notation of each concept of a scheme in a vocabulary file.
pub fn notations(turtle: &str, scheme: &str) -> Result<HashSet<String>, String> {
    let mut in_scheme = HashSet::new();
    let mut notations = Vec::new();
    for triple in TurtleParser::new().for_slice(turtle) {
        let triple = triple.map_err(|error| error.to_string())?;
        match (triple.predicate.as_str(), &triple.object) {
            (IN_SCHEME, oxrdf::Term::NamedNode(stated)) if stated.as_str() == scheme => {
                in_scheme.insert(triple.subject.to_string());
            }
            (NOTATION, oxrdf::Term::Literal(notation)) => {
                notations.push((triple.subject.to_string(), notation.value().to_owned()));
            }
            _ => {}
        }
    }
    Ok(notations
        .into_iter()
        .filter(|(subject, _)| in_scheme.contains(subject))
        .map(|(_, notation)| notation)
        .collect())
}

/// What each concept of a scheme in a vocabulary file matches exactly, by its notation.
pub fn exact_matches(turtle: &str, scheme: &str) -> Result<HashMap<String, String>, String> {
    const EXACT_MATCH: &str = "http://www.w3.org/2004/02/skos/core#exactMatch";
    let mut in_scheme = HashSet::new();
    let mut notations = Vec::new();
    let mut matches = HashMap::new();
    for triple in TurtleParser::new().for_slice(turtle) {
        let triple = triple.map_err(|error| error.to_string())?;
        let subject = triple.subject.to_string();
        match (triple.predicate.as_str(), &triple.object) {
            (IN_SCHEME, oxrdf::Term::NamedNode(stated)) if stated.as_str() == scheme => {
                in_scheme.insert(subject);
            }
            (NOTATION, oxrdf::Term::Literal(notation)) => {
                notations.push((subject, notation.value().to_owned()));
            }
            (EXACT_MATCH, oxrdf::Term::NamedNode(matched)) => {
                matches.insert(subject, matched.as_str().to_owned());
            }
            _ => {}
        }
    }
    Ok(notations
        .into_iter()
        .filter(|(subject, _)| in_scheme.contains(subject))
        .filter_map(|(subject, notation)| Some((notation, matches.get(&subject)?.clone())))
        .collect())
}

/// Each concept of a scheme whose exact or broad match is a node with a notation of its own: its
/// notation, and the notation it is matched to.
pub fn matched_notations(turtle: &str, scheme: &str) -> Result<HashMap<String, String>, String> {
    const MATCHES: [&str; 2] = [
        "http://www.w3.org/2004/02/skos/core#exactMatch",
        "http://www.w3.org/2004/02/skos/core#broadMatch",
    ];
    let mut in_scheme = HashSet::new();
    let mut notations = HashMap::new();
    let mut matches = Vec::new();
    for triple in TurtleParser::new().for_slice(turtle) {
        let triple = triple.map_err(|error| error.to_string())?;
        let subject = triple.subject.to_string();
        match (triple.predicate.as_str(), &triple.object) {
            (IN_SCHEME, oxrdf::Term::NamedNode(stated)) if stated.as_str() == scheme => {
                in_scheme.insert(subject);
            }
            (NOTATION, oxrdf::Term::Literal(notation)) => {
                notations.insert(subject, notation.value().to_owned());
            }
            (predicate, matched) if MATCHES.contains(&predicate) => {
                matches.push((subject, matched.to_string()));
            }
            _ => {}
        }
    }
    Ok(matches
        .into_iter()
        .filter(|(subject, _)| in_scheme.contains(subject))
        .filter_map(|(subject, matched)| {
            Some((
                notations.get(&subject)?.clone(),
                notations.get(&matched)?.clone(),
            ))
        })
        .collect())
}

/// Each concept of a scheme that has a notation: its notation, and its preferred and alternative
/// labels.
pub fn labels(turtle: &str, scheme: &str) -> Result<HashMap<String, Vec<String>>, String> {
    const LABELS: [&str; 2] = [
        "http://www.w3.org/2004/02/skos/core#prefLabel",
        "http://www.w3.org/2004/02/skos/core#altLabel",
    ];
    let mut in_scheme = HashSet::new();
    let mut notations = HashMap::new();
    let mut labels: HashMap<String, Vec<String>> = HashMap::new();
    for triple in TurtleParser::new().for_slice(turtle) {
        let triple = triple.map_err(|error| error.to_string())?;
        let subject = triple.subject.to_string();
        match (triple.predicate.as_str(), &triple.object) {
            (IN_SCHEME, oxrdf::Term::NamedNode(stated)) if stated.as_str() == scheme => {
                in_scheme.insert(subject);
            }
            (NOTATION, oxrdf::Term::Literal(notation)) => {
                notations.insert(subject, notation.value().to_owned());
            }
            (predicate, oxrdf::Term::Literal(label)) if LABELS.contains(&predicate) => {
                labels
                    .entry(subject)
                    .or_default()
                    .push(label.value().to_owned());
            }
            _ => {}
        }
    }
    Ok(notations
        .into_iter()
        .filter(|(subject, _)| in_scheme.contains(subject))
        .map(|(subject, notation)| (notation, labels.remove(&subject).unwrap_or_default()))
        .collect())
}

/// The code systems a coding's system is read as, and the stem of the IRIs its codes are written as.
#[derive(Default)]
pub struct CodeSystems {
    by_oid: HashMap<String, String>,
    by_other_name: HashMap<String, String>,
    stems: HashMap<String, String>,
    absent_reasons: HashSet<String>,
    lists: HashMap<String, HashSet<String>>,
    maps: HashMap<String, HashMap<String, String>>,
}

impl CodeSystems {
    /// Reads the adapter's vocabulary file: each concept of the scheme `systems` is a code system,
    /// with its URI, its OID as a notation, the names it is also written by as hidden labels and
    /// the stem of its codes' IRIs; each concept of the scheme `absent_reasons` is a reason a
    /// value is absent.
    pub fn from_turtle(turtle: &str, systems: &str, absent_reasons: &str) -> Result<Self, String> {
        let mut said: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for triple in TurtleParser::new().for_slice(turtle) {
            let triple = triple.map_err(|error| error.to_string())?;
            let object = match &triple.object {
                oxrdf::Term::NamedNode(node) => node.as_str().to_owned(),
                oxrdf::Term::Literal(literal) => literal.value().to_owned(),
                _ => continue,
            };
            said.entry(triple.subject.to_string())
                .or_default()
                .push((triple.predicate.as_str().to_owned(), object));
        }
        let mut read = CodeSystems::default();
        for (subject, statements) in &said {
            let all = |predicate: &'static str| {
                statements
                    .iter()
                    .filter(move |(stated, _)| stated == predicate)
                    .map(|(_, object)| object)
            };
            if all(IN_SCHEME).any(|scheme| scheme == absent_reasons) {
                read.absent_reasons
                    .insert(subject.trim_matches(['<', '>']).to_owned());
            }
            if !all(IN_SCHEME).any(|scheme| scheme == systems) {
                continue;
            }
            let Some(uri) = all(CODING_SYSTEM_URI).next() else {
                continue;
            };
            for oid in all(NOTATION) {
                read.by_oid.insert(oid.clone(), uri.clone());
            }
            for name in all(HIDDEN_LABEL) {
                read.by_other_name.insert(name.clone(), uri.clone());
            }
            if let Some(stem) = all(URI_SPACE).next() {
                read.stems.insert(uri.clone(), stem.clone());
            }
        }
        Ok(read)
    }

    /// The system a written one is read as: the listed system of its OID or of a name the list
    /// gives as not preferred, else as written. One that is no absolute URI is read as none.
    pub fn read(&self, written: &str) -> Option<String> {
        if !ABSOLUTE.is_match(written) {
            return None;
        }
        let cased = match written.get(..8) {
            Some(prefix) if prefix.eq_ignore_ascii_case("urn:oid:") => {
                format!("urn:oid:{}", &written[8..])
            }
            _ => written.to_owned(),
        };
        let oid = cased.strip_prefix("urn:oid:").unwrap_or(&cased);
        Some(
            self.by_oid
                .get(oid)
                .or_else(|| self.by_other_name.get(&cased))
                .cloned()
                .unwrap_or(cased),
        )
    }

    /// The IRI of a code in a system the list gives a stem for.
    pub fn code_iri(&self, system: &str, code: &str) -> Option<String> {
        let stem = self.stems.get(system)?;
        Some(format!("{stem}{}", urlencoding::encode(code)))
    }

    /// Adds a list of codes a rule asks about by name.
    pub fn list(&mut self, name: &str, codes: HashSet<String>) {
        self.lists.insert(name.to_owned(), codes);
    }

    /// Gives the adapter's rules a named map from a code to what it is read as.
    pub fn map(&mut self, name: &str, codes: HashMap<String, String>) {
        self.maps.insert(name.to_owned(), codes);
    }

    /// What a code is read as in a named map.
    pub fn mapped(&self, map: &str, code: &str) -> Option<&str> {
        Some(self.maps.get(map)?.get(code)?.as_str())
    }

    pub fn is_listed(&self, list: &str, code: &str) -> bool {
        self.lists
            .get(list)
            .is_some_and(|codes| codes.contains(code))
    }

    pub fn is_absent_reason(&self, iri: &str) -> bool {
        self.absent_reasons.contains(iri)
    }
}

use oxrdf::Term;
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

const EXACT_MATCH: &str = "http://www.w3.org/2004/02/skos/core#exactMatch";
const BROAD_MATCH: &str = "http://www.w3.org/2004/02/skos/core#broadMatch";
const PREF_LABEL: &str = "http://www.w3.org/2004/02/skos/core#prefLabel";
const ALT_LABEL: &str = "http://www.w3.org/2004/02/skos/core#altLabel";

/// What a file says of one subject: each predicate and its object, in the file's order.
type Said = Vec<(String, Term)>;

/// A vocabulary file, read once: what it says of each subject, the subjects in the file's order.
struct Vocabulary {
    subjects: Vec<(String, Said)>,
    /// Where each subject stands in `subjects`, by the subject as N-Triples writes it.
    places: HashMap<String, usize>,
}

impl Vocabulary {
    fn read(turtle: &str) -> Result<Vocabulary, String> {
        let mut read = Vocabulary {
            subjects: Vec::new(),
            places: HashMap::new(),
        };
        for triple in TurtleParser::new().for_slice(turtle) {
            let triple = triple.map_err(|error| error.to_string())?;
            let subject = triple.subject.to_string();
            let place = match read.places.get(&subject) {
                Some(place) => *place,
                None => {
                    read.places.insert(subject.clone(), read.subjects.len());
                    read.subjects.push((subject, Vec::new()));
                    read.subjects.len() - 1
                }
            };
            read.subjects[place]
                .1
                .push((triple.predicate.into_string(), triple.object));
        }
        Ok(read)
    }

    fn said_of(&self, subject: &str) -> Option<&Said> {
        Some(&self.subjects[*self.places.get(subject)?].1)
    }
}

/// The objects a subject has under any of some predicates, in the file's order.
fn objects<'a>(said: &'a Said, predicates: &'a [&str]) -> impl Iterator<Item = &'a Term> + 'a {
    said.iter()
        .filter(move |(predicate, _)| predicates.contains(&predicate.as_str()))
        .map(|(_, object)| object)
}

/// Those of them that are literals, each as its text.
fn literals<'a>(said: &'a Said, predicates: &'a [&str]) -> impl Iterator<Item = &'a str> + 'a {
    objects(said, predicates).filter_map(|object| match object {
        Term::Literal(literal) => Some(literal.value()),
        _ => None,
    })
}

/// Those of them that are IRIs.
fn iris<'a>(said: &'a Said, predicates: &'a [&str]) -> impl Iterator<Item = &'a str> + 'a {
    objects(said, predicates).filter_map(|object| match object {
        Term::NamedNode(node) => Some(node.as_str()),
        _ => None,
    })
}

/// One concept scheme of a vocabulary file. The file is read once, and each question below is
/// asked of what was read.
pub struct Scheme {
    vocabulary: Vocabulary,
    scheme: String,
}

impl Scheme {
    pub fn read(turtle: &str, scheme: &str) -> Result<Scheme, String> {
        Ok(Scheme {
            vocabulary: Vocabulary::read(turtle)?,
            scheme: scheme.to_owned(),
        })
    }

    /// The concepts of the scheme, in the file's order, each with what the file says of it.
    fn concepts(&self) -> impl Iterator<Item = &Said> + '_ {
        self.vocabulary
            .subjects
            .iter()
            .map(|(_, said)| said)
            .filter(|said| iris(said, &[IN_SCHEME]).any(|scheme| scheme == self.scheme))
    }

    /// The notation a subject of the file has, the last where it has several.
    fn notation<'a>(&'a self, said: &'a Said) -> Option<&'a str> {
        literals(said, &[NOTATION]).last()
    }

    /// The notation of each concept of the scheme.
    pub fn notations(&self) -> HashSet<String> {
        self.concepts()
            .flat_map(|said| literals(said, &[NOTATION]))
            .map(str::to_owned)
            .collect()
    }

    /// What each concept of the scheme matches exactly, by its notation.
    pub fn exact_matches(&self) -> HashMap<String, String> {
        let mut matches = HashMap::new();
        for said in self.concepts() {
            if let Some(matched) = iris(said, &[EXACT_MATCH]).last() {
                for notation in literals(said, &[NOTATION]) {
                    matches.insert(notation.to_owned(), matched.to_owned());
                }
            }
        }
        matches
    }

    /// Each concept of the scheme whose exact or broad match is a node with a notation of its
    /// own: its notation, and the notation it is matched to.
    pub fn matched_notations(&self) -> HashMap<String, String> {
        let mut matches = HashMap::new();
        for said in self.concepts() {
            for matched in objects(said, &[EXACT_MATCH, BROAD_MATCH]) {
                let matched = self
                    .vocabulary
                    .said_of(&matched.to_string())
                    .and_then(|said| self.notation(said));
                if let (Some(notation), Some(matched)) = (self.notation(said), matched) {
                    matches.insert(notation.to_owned(), matched.to_owned());
                }
            }
        }
        matches
    }

    /// Each concept of the scheme that has a notation: its notation, and its preferred and
    /// alternative labels.
    pub fn labels(&self) -> HashMap<String, Vec<String>> {
        self.concepts()
            .filter_map(|said| {
                let labels = literals(said, &[PREF_LABEL, ALT_LABEL]);
                Some((
                    self.notation(said)?.to_owned(),
                    labels.map(str::to_owned).collect(),
                ))
            })
            .collect()
    }
}

/// The notation of each concept of a scheme in a vocabulary file.
pub fn notations(turtle: &str, scheme: &str) -> Result<HashSet<String>, String> {
    Ok(Scheme::read(turtle, scheme)?.notations())
}

/// What each concept of a scheme in a vocabulary file matches exactly, by its notation.
pub fn exact_matches(turtle: &str, scheme: &str) -> Result<HashMap<String, String>, String> {
    Ok(Scheme::read(turtle, scheme)?.exact_matches())
}

/// Each concept of a scheme whose exact or broad match is a node with a notation of its own: its
/// notation, and the notation it is matched to.
pub fn matched_notations(turtle: &str, scheme: &str) -> Result<HashMap<String, String>, String> {
    Ok(Scheme::read(turtle, scheme)?.matched_notations())
}

/// Each concept of a scheme that has a notation: its notation, and its preferred and alternative
/// labels.
pub fn labels(turtle: &str, scheme: &str) -> Result<HashMap<String, Vec<String>>, String> {
    Ok(Scheme::read(turtle, scheme)?.labels())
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
        let vocabulary = Vocabulary::read(turtle)?;
        let mut read = CodeSystems::default();
        for (subject, said) in &vocabulary.subjects {
            // An object that is an IRI or a literal, as its text.
            let all = |predicate: &'static [&'static str]| {
                objects(said, predicate).filter_map(|object| match object {
                    Term::NamedNode(node) => Some(node.as_str()),
                    Term::Literal(literal) => Some(literal.value()),
                    _ => None,
                })
            };
            if all(&[IN_SCHEME]).any(|scheme| scheme == absent_reasons) {
                read.absent_reasons
                    .insert(subject.trim_matches(['<', '>']).to_owned());
            }
            if !all(&[IN_SCHEME]).any(|scheme| scheme == systems) {
                continue;
            }
            let Some(uri) = all(&[CODING_SYSTEM_URI]).next() else {
                continue;
            };
            for oid in all(&[NOTATION]) {
                read.by_oid.insert(oid.to_owned(), uri.to_owned());
            }
            for name in all(&[HIDDEN_LABEL]) {
                read.by_other_name.insert(name.to_owned(), uri.to_owned());
            }
            if let Some(stem) = all(&[URI_SPACE]).next() {
                read.stems.insert(uri.to_owned(), stem.to_owned());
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

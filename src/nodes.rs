//! `cascade:NestedNodeNamingRule`: a node nested in a version is named by its content, so no name
//! holds a place. An adapter gives a node as the statement that links it, the parent's, a link
//! and a key local to the record, and the statements about it; the names are made here.

use crate::rule::{Object, Statement, Subject};
use crate::term::Term;
use crate::write::local;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};

const PADDED_DATE_TIME: &str = "https://ns.cascadeprotocol.org/cascade#paddedDateTime";
const PADDED_DATE_TIME_PROPERTY: &str =
    "https://ns.cascadeprotocol.org/cascade#paddedDateTimeProperty";
const VALUE_ABSENT_FOR_REASON: &str = "https://ns.cascadeprotocol.org/cascade#valueAbsentForReason";
const ABSENT_VALUE_PROPERTY: &str = "https://ns.cascadeprotocol.org/cascade#absentValueProperty";
/// How many characters of a node's hash its name holds.
const HASH_LENGTH: usize = 16;

/// A node merged into an earlier sibling of one name: the link it hangs from, and the keys the
/// adapter gave the node that was merged away and the one that stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Merge {
    pub(crate) link: String,
    pub(crate) merged: String,
    pub(crate) kept: String,
}

/// What names the nodes of one version give.
#[derive(Debug, Default)]
pub(crate) struct Named {
    /// Each node's key, and its name from the version: written after `#`.
    pub(crate) names: HashMap<String, String>,
    /// Each node merged into an earlier sibling that holds the same, outermost first.
    pub(crate) merged: Vec<Merge>,
}

/// One line of a node's content: the node's own place is `-` steps down from it.
struct Row {
    /// Where the subject stands from the node: empty for the node itself, else a step down,
    /// each written `-` and the step.
    at: String,
    predicate: String,
    object: Written,
}

enum Written {
    Text(String),
    Node(String),
}

impl Row {
    fn line(&self) -> String {
        let object = match &self.object {
            Written::Text(text) => text.clone(),
            Written::Node(at) => format!("<urn:cascade:this-node{at}>"),
        };
        format!(
            "<urn:cascade:this-node{}> <{}> {object} .\n",
            self.at, self.predicate
        )
    }

    fn down(self, step: &str) -> Row {
        Row {
            at: format!("-{step}{}", self.at),
            object: match self.object {
                Written::Node(at) => Written::Node(format!("-{step}{at}")),
                text => text,
            },
            ..self
        }
    }
}

/// A node's step, its rows, and the node and every node under it by their place from it.
struct Settled {
    step: String,
    rows: Vec<Row>,
    /// The rows' lines in order, each once: what the hash is of, and what two siblings are
    /// told alike by.
    lines: String,
    keys: Vec<(String, String)>,
    merged: Vec<Merge>,
}

struct Tree<'s, 't> {
    version: Vec<&'s Statement<'t>>,
    of_node: HashMap<&'s str, Vec<&'s Statement<'t>>>,
    unnamed: &'s dyn Fn(&str) -> String,
}

/// The name of every node the statements about a version hold. `unnamed` writes a node with no
/// name of its own as it is written.
pub(crate) fn name_nodes(
    statements: &[Statement],
    unnamed: &dyn Fn(&str) -> String,
) -> Result<Named, String> {
    let mut tree = Tree {
        version: Vec::new(),
        of_node: HashMap::new(),
        unnamed,
    };
    let mut linked: HashMap<&str, (Option<&str>, &str)> = HashMap::new();
    for statement in statements {
        let parent = match &statement.subject {
            Subject::Version => {
                tree.version.push(statement);
                None
            }
            Subject::Node(key) => {
                tree.of_node
                    .entry(key.as_str())
                    .or_default()
                    .push(statement);
                Some(key.as_str())
            }
            _ => {
                if let Object::Node(key) = &statement.object {
                    return Err(format!(
                        "the node {key} is linked from what is no version and no node"
                    ));
                }
                continue;
            }
        };
        if let Object::Node(key) = &statement.object {
            let place = (parent, statement.predicate);
            if *linked.entry(key.as_str()).or_insert(place) != place {
                return Err(format!(
                    "the node {key} is linked from two places: no two parents share a node"
                ));
            }
        }
    }
    let version = tree.gather(None)?;
    let mut names = HashMap::with_capacity(version.keys.len());
    for (key, at) in version.keys {
        names.insert(key, at[1..].to_owned());
    }
    if let Some(key) = tree.of_node.keys().find(|key| !names.contains_key(**key)) {
        return Err(format!("the node {key} is linked from no version"));
    }
    Ok(Named {
        names,
        merged: version.merged,
    })
}

struct Gathered {
    rows: Vec<Row>,
    keys: Vec<(String, String)>,
    merged: Vec<Merge>,
}

impl Tree<'_, '_> {
    /// The rows of the version (`None`) or of one node, and of every node under it, each of
    /// those moved down by its step. Two siblings of one name are one, and are refused where
    /// their rows differ.
    fn gather(&self, node: Option<&str>) -> Result<Gathered, String> {
        let statements = match node {
            None => &self.version,
            Some(key) => self.of_node.get(key).map_or(&[][..], Vec::as_slice),
        };
        let mut gathered = Gathered {
            rows: Vec::new(),
            keys: Vec::new(),
            merged: Vec::new(),
        };
        // The first node of each step, with what it is told by.
        let mut children: HashMap<String, (String, String)> = HashMap::new();
        let mut seen: BTreeSet<(&str, &str)> = BTreeSet::new();
        for statement in statements {
            let predicate = statement.predicate.to_owned();
            let object = match &statement.object {
                Object::Term(term) => Written::Text(term.to_string()),
                Object::Unnamed(label) => Written::Text((self.unnamed)(label)),
                Object::Node(key) => {
                    if !seen.insert((statement.predicate, key)) {
                        continue;
                    }
                    let child = self.settle(key, statement.predicate)?;
                    let step = child.step.clone();
                    let at = format!("-{step}");
                    match children.get(&step) {
                        Some((kept, lines)) => {
                            if *lines != child.lines {
                                return Err(format!(
                                    "the nodes {kept} and {key} are one name, {step}, and differ"
                                ));
                            }
                            gathered.merged.push(Merge {
                                link: statement.predicate.to_owned(),
                                merged: key.clone(),
                                kept: kept.clone(),
                            });
                        }
                        None => {
                            children.insert(step.clone(), (key.clone(), child.lines.clone()));
                            gathered.merged.extend(child.merged);
                            gathered
                                .rows
                                .extend(child.rows.into_iter().map(|row| row.down(&step)));
                        }
                    }
                    gathered.keys.extend(
                        child
                            .keys
                            .into_iter()
                            .map(|(key, within)| (key, format!("{at}{within}"))),
                    );
                    Written::Node(at)
                }
            };
            gathered.rows.push(Row {
                at: String::new(),
                predicate,
                object,
            });
        }
        Ok(gathered)
    }

    /// A node: its step from the link it hangs from, and what stands in it.
    fn settle(&self, key: &str, link: &str) -> Result<Settled, String> {
        let mut gathered = self.gather(Some(key))?;
        let mut lines: Vec<String> = gathered.rows.iter().map(Row::line).collect();
        lines.sort_unstable();
        lines.dedup();
        let lines: String = lines.concat();
        let step = match link {
            PADDED_DATE_TIME => self.property_step("padded-", key, PADDED_DATE_TIME_PROPERTY)?,
            VALUE_ABSENT_FOR_REASON => self.property_step("absent-", key, ABSENT_VALUE_PROPERTY)?,
            _ => format!("{}-{}", kebab(local(link)), hash(&lines)),
        };
        gathered.keys.push((key.to_owned(), String::new()));
        Ok(Settled {
            step,
            rows: gathered.rows,
            lines,
            keys: gathered.keys,
            merged: gathered.merged,
        })
    }

    /// A node that stands for one property of its parent is named by the property.
    fn property_step(&self, start: &str, key: &str, predicate: &str) -> Result<String, String> {
        let mut properties = BTreeSet::new();
        for statement in self.of_node.get(key).into_iter().flatten() {
            if statement.predicate == predicate {
                match &statement.object {
                    Object::Term(Term::NamedNode(property)) => {
                        properties.insert(property.as_str());
                    }
                    _ => return Err(format!("the node {key} names no property by an IRI")),
                }
            }
        }
        match properties.into_iter().collect::<Vec<_>>()[..] {
            [property] => Ok(format!("{start}{}", local(property))),
            _ => Err(format!(
                "the node {key} is a padded time or an absent value and names no one property"
            )),
        }
    }
}

/// A link's local name in kebab case: a hyphen before each upper-case letter but a first one,
/// every letter A to Z in lower case.
fn kebab(local: &str) -> String {
    let mut kebab = String::with_capacity(local.len() + 4);
    for (at, letter) in local.chars().enumerate() {
        if letter.is_ascii_uppercase() && at > 0 {
            kebab.push('-');
        }
        kebab.push(letter.to_ascii_lowercase());
    }
    kebab
}

/// The first 16 characters of the unpadded base64url SHA-256 of a node's lines.
fn hash(lines: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(lines.as_bytes()))[..HASH_LENGTH].to_owned()
}

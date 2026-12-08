use crate::path::Path;
use crate::rule::Rule;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// Where a row writes: on the record's version unless it says otherwise.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum On {
    #[default]
    Version,
    Record,
    Arrival,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TableFile {
    kind: String,
    #[serde(default)]
    from: From,
    becomes: Option<String>,
    /// What the adapter reads of a resource to tell that it is of this kind: paths of member
    /// names.
    #[serde(default)]
    told_by: Vec<String>,
    /// A kind of record that has only its own rows, none of those every kind has.
    #[serde(default)]
    alone: bool,
    /// The gap a rule's refusals are reported under where a row names none, by the rule's name.
    #[serde(default)]
    gaps: BTreeMap<String, String>,
    rows: Vec<RowFile>,
}

/// Which resources are of a table's kind.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct From {
    #[serde(rename = "resourceType")]
    resource_type: Option<String>,
    when: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RowFile {
    /// The resource itself where the row names no path. Of several paths, the first that reaches
    /// a value is read.
    #[serde(default = "whole")]
    path: Paths,
    predicate: Option<String>,
    rule: String,
    #[serde(default)]
    with: BTreeMap<String, String>,
    gap: Option<String>,
    #[serde(default)]
    on: On,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Paths {
    One(String),
    FirstOf(Vec<String>),
}

impl Paths {
    fn each(&self) -> &[String] {
        match self {
            Paths::One(path) => std::slice::from_ref(path),
            Paths::FirstOf(paths) => paths,
        }
    }
}

fn whole() -> Paths {
    Paths::One("$".to_owned())
}

pub struct Table {
    /// The kind of record its rows are for; `all` is every kind's.
    pub kind: String,
    /// The `resourceType` a resource of this kind states.
    pub resource_type: Option<String>,
    /// Which resources of that type, where the adapter tells several kinds apart.
    pub when: Option<String>,
    /// The class a record of this kind is. A kind with none is no record: its rows only report.
    pub class: Option<String>,
    /// Whether the kind has only its own rows, none of those every kind has.
    pub alone: bool,
    /// What the adapter reads of a resource to tell that it is of this kind: paths of member
    /// names. The kind carries them.
    pub told_by: Vec<String>,
    pub(crate) rows: Vec<Row>,
}

pub(crate) struct Row {
    /// Where the row reads: the first of these that reaches a value.
    paths: Vec<Path>,
    pub(crate) on: On,
    /// Whether the row only reports what it reads: it names a gap and no predicate. Such a row
    /// carries nothing, whatever its rule says it reads.
    pub(crate) reports_only: bool,
    /// The row's rule, holding what the row gave it.
    pub(crate) rule: Box<dyn Rule>,
}

/// Makes a rule from what a row gives it, or says what the row lacks.
pub type Make = fn(&mut Params) -> Result<Box<dyn Rule>, String>;

/// What a row gives its rule. A rule takes what it needs as it is made; a row that gives it
/// anything it did not take is refused, so a misspelt or misplaced parameter never loads.
pub struct Params<'a> {
    rule: &'a str,
    predicate: Option<String>,
    gap: Option<String>,
    with: BTreeMap<String, String>,
    prefixes: &'a [(&'a str, &'a str)],
}

impl Params<'_> {
    pub fn predicate(&mut self) -> Result<String, String> {
        self.predicate.take().ok_or_else(|| {
            format!(
                "the rule {} writes, and the row names no predicate",
                self.rule
            )
        })
    }

    pub fn gap(&mut self) -> Result<String, String> {
        self.gap.take().ok_or_else(|| {
            format!(
                "the rule {} can refuse a value, and neither the row nor the tables name its gap",
                self.rule
            )
        })
    }

    pub fn text(&mut self, name: &str) -> Result<String, String> {
        self.optional(name)
            .ok_or_else(|| format!("the rule {} needs `{name}`", self.rule))
    }

    pub fn optional(&mut self, name: &str) -> Option<String> {
        self.with.remove(name)
    }

    /// A parameter that is an IRI, which the row may write as a prefixed name.
    pub fn optional_iri(&mut self, name: &str) -> Option<String> {
        self.optional(name).map(|iri| expand(&iri, self.prefixes))
    }
}

/// A prefixed name as its IRI; anything else as written.
fn expand(name: &str, prefixes: &[(&str, &str)]) -> String {
    match name.split_once(':') {
        Some((prefix, local)) => match prefixes.iter().find(|(known, _)| *known == prefix) {
            Some((_, namespace)) => format!("{namespace}{local}"),
            None => name.to_owned(),
        },
        None => name.to_owned(),
    }
}

impl RowFile {
    /// The row with its rule made. `kind` says whose row it is where it is refused, `gaps` gives
    /// the gap of a rule the row names none for, and `rule` finds a rule by its name.
    pub(crate) fn made(
        &self,
        kind: &str,
        gaps: &BTreeMap<&str, &str>,
        prefixes: &[(&str, &str)],
        rule: &dyn Fn(&str) -> Option<Make>,
    ) -> Result<Row, String> {
        let refused = |why: String| {
            let at = self.path.each().join("`, else `");
            format!("{kind}, the row at `{at}`: {why}")
        };
        let make = rule(&self.rule).ok_or_else(|| refused(format!("{} is no rule", self.rule)))?;
        let gap = self
            .gap
            .as_deref()
            .or_else(|| gaps.get(self.rule.as_str()).copied());
        let mut params = Params {
            rule: &self.rule,
            predicate: self.predicate.as_deref().map(|name| expand(name, prefixes)),
            gap: gap.map(|name| expand(name, prefixes)),
            with: self.with.clone(),
            prefixes,
        };
        let made = make(&mut params).map_err(&refused)?;
        if params.predicate.is_some() {
            return Err(refused(format!(
                "the rule {} writes nothing, and the row names a predicate",
                self.rule
            )));
        }
        if params.gap.is_some() && self.gap.is_some() {
            return Err(refused(format!(
                "the rule {} refuses nothing, and the row names a gap",
                self.rule
            )));
        }
        if let Some(name) = params.with.keys().next() {
            return Err(refused(format!("the rule {} takes no `{name}`", self.rule)));
        }
        let paths = self
            .path
            .each()
            .iter()
            .map(|path| Path::parse(path))
            .collect::<Result<_, _>>()
            .map_err(&refused)?;
        Ok(Row {
            paths,
            on: self.on,
            reports_only: self.predicate.is_none() && self.gap.is_some(),
            rule: made,
        })
    }
}

impl Table {
    /// Reads an adapter's tables, each a YAML file, and makes every row's rule. `rule` finds a
    /// rule by its name.
    pub fn load(
        files: &[String],
        prefixes: &[(&str, &str)],
        rule: &dyn Fn(&str) -> Option<Make>,
    ) -> Result<Vec<Table>, String> {
        let files: Vec<TableFile> = files
            .iter()
            .map(|yaml| serde_saphyr::from_str(yaml).map_err(|error| error.to_string()))
            .collect::<Result<_, _>>()?;
        let gaps: BTreeMap<&str, &str> = files
            .iter()
            .flat_map(|file| &file.gaps)
            .map(|(rule, gap)| (rule.as_str(), gap.as_str()))
            .collect();
        files
            .iter()
            .map(|file| {
                Ok(Table {
                    kind: file.kind.clone(),
                    resource_type: file.from.resource_type.clone(),
                    when: file.from.when.clone(),
                    class: file.becomes.as_deref().map(|name| expand(name, prefixes)),
                    alone: file.alone,
                    told_by: file.told_by.clone(),
                    rows: file
                        .rows
                        .iter()
                        .map(|row| row.made(&file.kind, &gaps, prefixes, rule))
                        .collect::<Result<_, String>>()?,
                })
            })
            .collect()
    }
}

impl Row {
    /// Calls `found` with each value the row reads in `resource`, and its JSON Pointer from there.
    pub(crate) fn read<'v>(&self, resource: &'v Value, found: &mut dyn FnMut(&'v Value, &str)) {
        for path in &self.paths {
            let mut reached = false;
            path.walk(resource, &mut |value, pointer| {
                reached = true;
                found(value, pointer);
            });
            if reached {
                return;
            }
        }
    }
}

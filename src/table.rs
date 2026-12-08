use crate::path::Path;
use crate::rule::{Ctx, Out, Reads, Rule};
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
    /// Which things of the source are of this kind. A file that names several has one table
    /// of its rows for each.
    #[serde(default)]
    from: Froms,
    becomes: Option<String>,
    /// For a record the source gives no id: the paths of what tells it from another of its
    /// kind. The adapter reads them.
    #[serde(default)]
    key: Vec<String>,
    /// What the adapter reads of a resource to tell that it is of this kind: paths of member
    /// names.
    #[serde(default)]
    told_by: Vec<String>,
    /// A kind of record that has only its own rows, none of those every kind has.
    #[serde(default)]
    alone: bool,
    /// The gap a rule's refusals are reported under where a row names none, by the rule's name;
    /// and the gap of each thing a rule reports by a name of its own, by that name.
    #[serde(default)]
    gaps: BTreeMap<String, String>,
    rows: Vec<RowFile>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Froms {
    One(From),
    Several(Vec<From>),
}

impl Default for Froms {
    fn default() -> Self {
        Froms::One(From::default())
    }
}

impl Froms {
    fn each(&self) -> &[From] {
        match self {
            Froms::One(from) => std::slice::from_ref(from),
            Froms::Several(froms) => froms,
        }
    }
}

/// Which resources are of a table's kind.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct From {
    /// What the source calls a thing of this kind.
    #[serde(rename = "type")]
    source_type: Option<String>,
    when: Option<String>,
    /// Where in a document things of this kind stand: a path the adapter reads.
    at: Option<String>,
    /// These things have only the table's own rows, none of those every kind has.
    #[serde(default)]
    alone: bool,
    /// What else tells a thing of this kind, by names the adapter gives a meaning.
    #[serde(default)]
    with: BTreeMap<String, String>,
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
    /// The gap of each thing the rule reports by a name of its own, by that name.
    #[serde(default)]
    gaps: BTreeMap<String, String>,
    #[serde(default)]
    on: On,
    /// The rule reads everything the path reaches together, as one list, once: for a rule that
    /// takes the first of what several places hold.
    #[serde(default)]
    together: bool,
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
    /// The kind of record its rows are for. `all` is every kind's, or, where the table names a
    /// source, every table's of that source: the rows several kinds share are written once.
    pub kind: String,
    /// What the source calls a thing of this kind.
    pub source_type: Option<String>,
    /// Which things of that type, where the adapter tells several kinds apart.
    pub when: Option<String>,
    /// Where in a document things of this kind stand: a path the adapter reads.
    pub at: Option<String>,
    /// What else tells a thing of this kind, by names the adapter gives a meaning.
    pub with: BTreeMap<String, String>,
    /// For a record the source gives no id: the paths of what tells it from another of its
    /// kind. The adapter reads them.
    pub key: Vec<String>,
    /// The class a record of this kind is. A kind with none is no record: its rows only report.
    pub class: Option<String>,
    /// Whether the kind has only its own rows, none of those every kind has.
    pub alone: bool,
    /// What the adapter reads of a resource to tell that it is of this kind: paths of member
    /// names. The kind carries them.
    pub told_by: Vec<String>,
    /// The gaps the adapter's tables name for every row, by the name each is reported under.
    pub gaps: BTreeMap<String, String>,
    pub(crate) rows: Vec<Row>,
}

pub(crate) struct Row {
    /// Where the row reads: the first of these that reaches a value.
    paths: Vec<Path>,
    pub(crate) on: On,
    /// Whether the rule reads everything the paths reach together, as one list, once.
    pub(crate) together: bool,
    /// The gap of each name the row's rule may report under: the tables' and the row's own.
    pub(crate) gaps: BTreeMap<String, String>,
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
    /// The gaps the row names by a name, and those every table of the adapter does.
    named: BTreeMap<String, String>,
    shared: &'a BTreeMap<&'a str, &'a str>,
    /// The gaps the rule said it reports by a name, as it was made.
    reported: BTreeMap<String, String>,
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

    /// The gap of something the rule reports by a name of its own: the one the row's `gaps`
    /// gives that name, else the one the tables' `gaps` give it.
    pub fn gap_named(&mut self, name: &str) -> Result<String, String> {
        let gap = self
            .named
            .remove(name)
            .or_else(|| self.shared.get(name).map(|gap| (*gap).to_owned()))
            .ok_or_else(|| {
                format!(
                    "the rule {} can report `{name}`, and neither the row nor the tables name its gap",
                    self.rule
                )
            })?;
        let gap = expand(&gap, self.prefixes);
        self.reported.insert(name.to_owned(), gap.clone());
        Ok(gap)
    }

    /// Says the rule reports under each of these names, so the row or the tables must name the
    /// gap of each. What the rule reports it reports through [`Out::gap`].
    pub fn reports(&mut self, names: &[&str]) -> Result<(), String> {
        names
            .iter()
            .try_for_each(|name| self.gap_named(name).map(|_| ()))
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
            named: self.gaps.clone(),
            shared: gaps,
            reported: BTreeMap::new(),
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
        if let Some(name) = params.named.keys().next() {
            return Err(refused(format!(
                "the rule {} reports no `{name}`, and the row names its gap",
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
        let mut named: BTreeMap<String, String> = gaps
            .iter()
            .map(|(name, gap)| ((*name).to_owned(), expand(gap, prefixes)))
            .collect();
        named.extend(params.reported);
        Ok(Row {
            paths,
            on: self.on,
            together: self.together,
            gaps: named,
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
            .flat_map(|file| file.from.each().iter().map(move |from| (file, from)))
            .map(|(file, from)| {
                Ok(Table {
                    kind: file.kind.clone(),
                    source_type: from.source_type.clone(),
                    when: from.when.clone(),
                    at: from.at.clone(),
                    with: from.with.clone(),
                    key: file.key.clone(),
                    class: file.becomes.as_deref().map(|name| expand(name, prefixes)),
                    alone: file.alone || from.alone,
                    told_by: file.told_by.clone(),
                    gaps: gaps
                        .iter()
                        .map(|(name, gap)| ((*name).to_owned(), expand(gap, prefixes)))
                        .collect(),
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

impl Table {
    /// Each value of a resource that a row of the table reads: what its path reaches, or of
    /// that the members its rule says it reads. An adapter asks this where what it does with
    /// a part of a document depends on whether a rule reads it.
    pub fn read<'v>(&self, resource: &'v Value) -> Vec<&'v Value> {
        let mut read = Vec::new();
        for row in &self.rows {
            let reads = row.rule.reads();
            row.read(resource, &mut |value, _| match reads {
                Reads::Whole => read.push(value),
                Reads::Members(members) => {
                    for names in members {
                        along(value, names, &mut read);
                    }
                }
                Reads::Nothing => {}
            });
        }
        read
    }
}

/// Adds to `found` each value at a path of member names joined by `/`, a list passed through
/// to each of its items, or to the one at the place the path names next.
fn along<'v>(from: &'v Value, names: &str, found: &mut Vec<&'v Value>) {
    if let Value::Array(items) = from {
        let (first, rest) = names.split_once('/').unwrap_or((names, ""));
        match first.parse::<usize>() {
            Ok(place) => {
                if let Some(item) = items.get(place) {
                    along(item, rest, found);
                }
            }
            Err(_) => {
                for item in items {
                    along(item, names, found);
                }
            }
        }
        return;
    }
    if names.is_empty() {
        found.push(from);
        return;
    }
    let (name, rest) = names.split_once('/').unwrap_or((names, ""));
    if let Some(held) = from.get(name) {
        along(held, rest, found);
    }
}

impl Row {
    /// Gives the row's rule each value the row reads in `resource`, or, where the row reads
    /// together, all of them once as one list at the resource. `read` is told the place of each.
    pub(crate) fn run<'t>(
        &'t self,
        resource: &Value,
        ctx: &Ctx,
        out: &mut Out<'_, 't>,
        read: &mut dyn FnMut(&str),
    ) {
        let mut together = Vec::new();
        self.read(resource, &mut |value, pointer| {
            read(pointer);
            match value {
                _ if !self.together => self.rule.apply(value, pointer, ctx, out),
                Value::Array(items) => together.extend(items.iter().cloned()),
                one => together.push(one.clone()),
            }
        });
        if !together.is_empty() {
            self.rule.apply(&Value::Array(together), "", ctx, out);
        }
    }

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

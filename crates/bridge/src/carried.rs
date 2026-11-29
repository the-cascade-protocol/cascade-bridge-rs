use crate::error::{Error, Result};
use crate::json::{self, Node, Value};
use crate::resolver::Resolver;
use crate::validate::json_schema::JsonSchema;
use crate::validate::xsd::Xsd;
use json_types::SchemaTypes;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

pub(crate) mod json_types;

const ANY: &str = "*";
const EVERYTHING: &str = "**";

/// A line of the list naming a place: a type, or `*`, then the steps below it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    of: String,
    steps: Vec<String>,
    everything: bool,
}

impl Line {
    fn read(written: &str) -> Option<Self> {
        if written.chars().any(|c| c.is_whitespace() || c == '=') {
            return None;
        }
        let mut parts = written.split('/');
        let of = parts.next()?.to_owned();
        let mut steps: Vec<String> = parts.map(str::to_owned).collect();
        let everything = steps.last().is_some_and(|step| step == EVERYTHING);
        if everything {
            steps.pop();
        }
        let bad = |part: &String| part.is_empty() || part == EVERYTHING;
        if bad(&of) || steps.iter().any(|step| bad(step) || step == ANY) {
            return None;
        }
        Some(Self {
            of,
            steps,
            everything,
        })
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.of)?;
        for step in &self.steps {
            write!(f, "/{step}")?;
        }
        if self.everything {
            write!(f, "/{EVERYTHING}")?;
        }
        Ok(())
    }
}

/// The line up to its first tab, or to a `#` that begins it or follows a space (a `#` inside a
/// word is part of it), without the spaces before either.
fn content_of(line: &str) -> &str {
    let mut before = None;
    for (at, character) in line.char_indices() {
        if character == '\t' || (character == '#' && before.is_none_or(char::is_whitespace)) {
            return line[..at].trim_end();
        }
        before = Some(character);
    }
    line
}

fn a_name_for_an_id(written: &str) -> Option<(&str, &str)> {
    let (name, id) = written.split_once(" = ")?;
    let word = |part: &str| !part.is_empty() && !part.chars().any(char::is_whitespace);
    (word(name) && word(id) && name != ANY && !name.contains('/')).then_some((name, id))
}

struct List {
    lines: Vec<Line>,
    /// By id, the name a `Name = id` line gives it.
    names: HashMap<String, String>,
}

impl List {
    fn read(bytes: &[u8], file: &str) -> Result<Self> {
        let text = std::str::from_utf8(bytes)
            .map_err(|e| Error::adapter(format!("the list of carried fields {file}: {e}")))?;
        let mut list = Self {
            lines: Vec::new(),
            names: HashMap::new(),
        };
        for (index, line) in text.lines().enumerate() {
            let written = content_of(line);
            if written.is_empty() {
                continue;
            }
            if let Some((name, id)) = a_name_for_an_id(written) {
                let named = list
                    .names
                    .entry(id.to_owned())
                    .or_insert_with(|| name.to_owned());
                if named != name {
                    return Err(Error::adapter(format!(
                        "the list of carried fields {file}, line {}: {written} gives the id a second \
                         name, it is already {named}",
                        index + 1
                    )));
                }
                continue;
            }
            list.lines.push(Line::read(written).ok_or_else(|| {
                Error::adapter(format!(
                    "the list of carried fields {file}, line {}: {written} is neither a place (a type \
                     or *, then /step for each step below it, then optionally /**) nor a name for \
                     an id (Name = id)",
                    index + 1
                ))
            })?);
        }
        Ok(list)
    }

    fn applying<'a>(&'a self, of: &'a str) -> impl Iterator<Item = &'a Line> {
        self.lines
            .iter()
            .filter(move |line| line.of == of || line.of == ANY)
    }

    fn names_type(&self, of: &str) -> bool {
        self.lines.iter().any(|line| line.of == of)
    }

    fn name_of<'a>(&'a self, id: &'a str) -> &'a str {
        self.names.get(id).map_or(id, String::as_str)
    }

    /// Whether `name` is `_x`, `x_is_there` (the source schema defines `x`, or the document holds
    /// it beside `_x`) and no line reads `x`: the member holds only what `x` is missing, and `x`'s
    /// own row says so, so it is no place of its own.
    fn is_beside_a_field_not_carried(
        &self,
        frames: &[Frame],
        name: &str,
        x_is_there: bool,
    ) -> bool {
        x_is_there
            && name
                .strip_prefix('_')
                .is_some_and(|field| self.reach(frames, field).0 == Reach::Not)
    }

    /// How far the lines read through `frames` reach the field `step`, and the frames that go on
    /// into it.
    fn reach(&self, frames: &[Frame], step: &str) -> (Reach, Vec<Frame>) {
        let mut reach = Reach::Not;
        let mut on = Vec::new();
        for frame in frames {
            let mut steps = frame.steps.clone();
            steps.push(step.to_owned());
            let mut goes_on = false;
            for line in self.applying(&frame.of) {
                let this = if line.everything && steps.starts_with(&line.steps) {
                    Reach::Everything
                } else if line.steps.len() > steps.len() && line.steps.starts_with(&steps) {
                    Reach::Passed
                } else if line.steps == steps {
                    Reach::Carried
                } else {
                    continue;
                };
                goes_on |= this != Reach::Everything;
                reach = reach.max(this);
            }
            if goes_on {
                on.push(Frame {
                    of: frame.of.clone(),
                    steps,
                });
            }
        }
        (reach, on)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    Not,
    Passed,
    Carried,
    Everything,
}

/// A type whose lines are read at a node, and the steps from the node of that type down to it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Frame {
    of: String,
    steps: Vec<String>,
}

/// How the lines read a node's fields: the frames they are read through, the nearest node above
/// whose type the list names and the steps from it, and the path of the member that states what the
/// nearest node stating one is, below this node.
#[derive(Clone)]
struct Reading {
    frames: Vec<Frame>,
    place: Frame,
    everything: bool,
    stating: Option<Vec<String>>,
    /// Whether the nearest node that states what it is states an absolute URL, so a relative one
    /// inside it names a field of it.
    absolute: bool,
}

impl Reading {
    fn of(of: &str, stating: Option<Vec<String>>, absolute: bool) -> Self {
        let frame = Frame {
            of: of.to_owned(),
            steps: Vec::new(),
        };
        Self {
            frames: vec![frame.clone()],
            place: frame,
            everything: false,
            stating,
            absolute,
        }
    }

    fn place(&self, step: &str) -> String {
        let mut place = self.place.of.clone();
        for step in self.place.steps.iter().map(String::as_str).chain([step]) {
            place.push('/');
            place.push_str(step);
        }
        place
    }

    /// Into a field the lines reach, whose value is of the schema type `into`.
    fn into(&self, list: &List, step: &str, mut frames: Vec<Frame>, into: Option<&str>) -> Self {
        let place = match into.filter(|of| list.names_type(of)) {
            Some(of) => {
                let frame = Frame {
                    of: of.to_owned(),
                    steps: Vec::new(),
                };
                if !frames.contains(&frame) {
                    frames.push(frame.clone());
                }
                frame
            }
            None => {
                let mut place = self.place.clone();
                place.steps.push(step.to_owned());
                place
            }
        };
        Self {
            frames,
            place,
            everything: false,
            stating: None,
            absolute: self.absolute,
        }
    }
}

/// A place of a document no line carries, how many nodes stand there, and the JSON Pointer of the
/// first of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotCarried {
    pub place: String,
    pub count: usize,
    pub first: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CoverageList {
    NotCarried,
    TypeNotNamed,
    NotInSchema,
}

impl CoverageList {
    pub fn name(self) -> &'static str {
        match self {
            Self::NotCarried => "not-carried",
            Self::TypeNotNamed => "type-not-named",
            Self::NotInSchema => "not-in-schema",
        }
    }
}

/// A row of what an adapter's list does not cover of its source schema. `fields_below` is the
/// number of direct members of a type that has any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageRow {
    pub list: CoverageList,
    pub place: String,
    pub schema_type: Option<String>,
    pub fields_below: Option<usize>,
}

/// An adapter's list of carried fields, with where its nodes state what they are and, for a JSON
/// adapter, the types of its source schema.
pub(crate) struct Carried {
    list: List,
    stating: Vec<Line>,
    types: Option<SchemaTypes>,
}

fn member<'a>(node: &'a Node, name: &str) -> Option<&'a Node> {
    match &node.value {
        Value::Object(members) => members
            .iter()
            .find(|(named, _)| named == name)
            .map(|(_, member)| member),
        _ => None,
    }
}

fn is_absolute(id: &str) -> bool {
    id.contains(':')
}

impl Carried {
    pub(crate) fn read(
        resolver: &dyn Resolver,
        iri: &str,
        stating: &[String],
        schema: Option<&JsonSchema>,
    ) -> Result<Self> {
        let stating = stating
            .iter()
            .map(|written| {
                Line::read(written)
                    .filter(|line| !line.everything && !line.steps.is_empty())
                    .ok_or_else(|| {
                        Error::adapter(format!(
                            "the bridge:pathOfTypeIdBelowNode {written} is not a type or *, then \
                             the path to the member stating what a node is"
                        ))
                    })
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            list: List::read(&resolver.read(iri)?, iri)?,
            stating,
            types: schema.and_then(|schema| match schema.named() {
                (iri, Some(document)) => Some(SchemaTypes::of(iri, document)),
                (_, None) => None,
            }),
        })
    }

    pub(crate) fn types(&self) -> Option<&SchemaTypes> {
        self.types.as_ref()
    }

    pub(crate) fn not_carried_xml(&self, _xsd: &Xsd, _xml: &str) -> Result<Vec<NotCarried>> {
        Ok(Vec::new())
    }

    /// The id a node states and the path it states it at, where it states one.
    fn stated<'n>(&self, node: &'n Node, schema: Option<&str>) -> Option<(&'n str, &[String])> {
        self.stating
            .iter()
            .filter(|path| path.of == ANY || Some(path.of.as_str()) == schema)
            .find_map(|path| {
                let mut at = node;
                for step in &path.steps {
                    at = member(at, step)?;
                    if let Value::Array(items) = &at.value {
                        at = items.first()?;
                    }
                }
                match &at.value {
                    Value::String(id) => Some((id.as_str(), path.steps.as_slice())),
                    _ => None,
                }
            })
    }

    fn type_of<'t>(&'t self, of: Option<&'t str>, node: &Node) -> Option<&'t str> {
        match &self.types {
            Some(types) => types.chosen(of?, node),
            None => of,
        }
    }

    /// Each place of the JSON document no line carries, sorted by place.
    pub(crate) fn not_carried(&self, document: &Node) -> Vec<NotCarried> {
        let mut counting = Counting {
            carried: self,
            at: Vec::new(),
            counted: BTreeMap::new(),
        };
        let schema = self.types.as_ref().and_then(|types| types.root(document));
        match self.stated(document, schema) {
            Some((id, path)) => counting.alone(document, schema, id, path),
            None => counting.read_as(document, schema, schema.unwrap_or_default(), None, false),
        }
        counting
            .counted
            .into_iter()
            .map(|(place, (count, first))| NotCarried {
                place,
                count,
                first,
            })
            .collect()
    }
}

/// A walk of a document, at `at`, counting by place each node no line carries, with the JSON
/// Pointer of the first.
struct Counting<'c> {
    carried: &'c Carried,
    at: Vec<String>,
    counted: BTreeMap<String, (usize, String)>,
}

impl Counting<'_> {
    fn count(&mut self, place: String) {
        if place.is_empty() {
            return;
        }
        let first = json::pointer(&self.at);
        self.counted.entry(place).or_insert((0, first)).0 += 1;
    }

    /// A node that states what it is, read by the lines of the name the list gives what it states.
    fn alone(&mut self, node: &Node, schema: Option<&str>, id: &str, path: &[String]) {
        let schema = self.carried.type_of(schema, node);
        let of = self.carried.list.name_of(id);
        self.read_as(node, schema, of, Some(path.to_vec()), is_absolute(id));
    }

    /// A node read by the lines of `of` alone, or one row where the list has none.
    fn read_as(
        &mut self,
        node: &Node,
        schema: Option<&str>,
        of: &str,
        stating: Option<Vec<String>>,
        absolute: bool,
    ) {
        if self.carried.list.names_type(of) {
            self.fields(node, schema, &Reading::of(of, stating, absolute));
        } else {
            self.count(of.to_owned());
        }
    }

    fn fields(&mut self, node: &Node, schema: Option<&str>, reading: &Reading) {
        let Value::Object(members) = &node.value else {
            return;
        };
        let carried = self.carried;
        for (name, value) in members {
            let beside = carried.list.is_beside_a_field_not_carried(
                &reading.frames,
                name,
                members
                    .iter()
                    .any(|(other, _)| name.strip_prefix('_') == Some(other)),
            );
            let stating = reading.stating.as_deref();
            if stating == Some(std::slice::from_ref(name)) {
                continue;
            }
            let below = stating
                .and_then(|path| path.split_first())
                .filter(|(first, rest)| *first == name && !rest.is_empty())
                .map(|(_, rest)| rest.to_vec());
            let of = schema.and_then(|schema| carried.types.as_ref()?.member(schema, name));
            self.at.push(name.clone());
            match &value.value {
                Value::Array(items) => {
                    for (index, item) in items.iter().enumerate() {
                        self.at.push(index.to_string());
                        self.field(item, of, name, reading, below.clone(), beside);
                        self.at.pop();
                    }
                }
                _ => self.field(value, of, name, reading, below, beside),
            }
            self.at.pop();
        }
    }

    fn field(
        &mut self,
        node: &Node,
        of: Option<&str>,
        name: &str,
        reading: &Reading,
        mut stating: Option<Vec<String>>,
        beside: bool,
    ) {
        let carried = self.carried;
        let mut step = name;
        if let Some((id, path)) = carried.stated(node, of) {
            if !(reading.absolute && !is_absolute(id)) {
                return self.alone(node, of, id, path);
            }
            step = id;
            stating = Some(path.to_vec());
        }
        let into = carried.type_of(of, node);
        let (reach, frames) = if reading.everything {
            (Reach::Everything, Vec::new())
        } else {
            carried.list.reach(&reading.frames, step)
        };
        let mut next = match reach {
            Reach::Not => {
                if !beside {
                    self.count(reading.place(step));
                }
                return;
            }
            Reach::Everything => Reading {
                everything: true,
                ..reading.clone()
            },
            Reach::Carried | Reach::Passed => reading.into(&carried.list, step, frames, into),
        };
        next.stating = stating;
        self.fields(node, into, &next);
    }
}

impl Carried {
    /// What the list does not cover of the source schema: each field of a type it names that no
    /// line carries or passes through, each type a node can state that it names no line of, and
    /// each of its lines the schema does not define.
    pub(crate) fn coverage(&self, types: &SchemaTypes) -> Vec<CoverageRow> {
        let named: BTreeSet<&str> = self
            .list
            .lines
            .iter()
            .map(|line| line.of.as_str())
            .filter(|of| *of != ANY)
            .collect();
        let mut not_carried = BTreeMap::new();
        let mut walked = HashSet::new();
        for of in named {
            if let Some(schema) = self.schema_type(types, of) {
                let reading = Reading::of(of, None, self.names_an_absolute_id(of));
                self.uncovered(types, schema, &reading, &mut walked, &mut not_carried);
            }
        }
        let mut rows: Vec<CoverageRow> = not_carried
            .into_iter()
            .map(|(place, (schema_type, fields_below))| CoverageRow {
                list: CoverageList::NotCarried,
                place,
                schema_type,
                fields_below,
            })
            .collect();
        let mut not_named = BTreeMap::new();
        for (key, defined) in types.keys() {
            for (name, _) in &defined.members {
                let Some(id) = defined.fixed(name).filter(|_| self.states_by(key, name)) else {
                    continue;
                };
                if !self.list.names_type(self.list.name_of(id)) {
                    not_named.insert(id.to_owned(), (key, defined.members.len()));
                }
            }
        }
        rows.extend(
            not_named
                .into_iter()
                .map(|(place, (key, members))| CoverageRow {
                    list: CoverageList::TypeNotNamed,
                    place,
                    schema_type: Some(key.to_owned()),
                    fields_below: (members > 0).then_some(members),
                }),
        );
        let undefined: BTreeSet<String> = self
            .list
            .lines
            .iter()
            .filter(|line| !self.defines(types, line))
            .map(ToString::to_string)
            .collect();
        rows.extend(undefined.into_iter().map(|place| CoverageRow {
            list: CoverageList::NotInSchema,
            place,
            schema_type: None,
            fields_below: None,
        }));
        rows
    }

    fn names_an_absolute_id(&self, of: &str) -> bool {
        self.list
            .names
            .iter()
            .any(|(id, name)| name == of && is_absolute(id))
    }

    /// The schema type of the nodes the list's type `of` is read from: itself, or for a name given
    /// to an id, the type that states the id.
    fn schema_type<'a>(&'a self, types: &SchemaTypes, of: &'a str) -> Option<&'a str> {
        if types.get(of).is_some() {
            return Some(of);
        }
        if !self.list.names.values().any(|name| name == of) {
            return None;
        }
        self.stating
            .iter()
            .map(|path| path.of.as_str())
            .find(|stater| *stater != ANY && types.get(stater).is_some())
    }

    /// Whether the member `name` of a node of type `of` states what the node is.
    fn states_by(&self, of: &str, name: &str) -> bool {
        self.stating
            .iter()
            .any(|path| (path.of == ANY || path.of == of) && path.steps == [name])
    }

    /// Whether a node of type `of`, or of a type it chooses between, states what it is.
    fn can_state(&self, types: &SchemaTypes, of: &str) -> bool {
        let Some(defined) = types.get(of) else {
            return false;
        };
        let one = [of.to_owned()];
        let candidates = match defined.branches() {
            [] => &one[..],
            branches => branches,
        };
        candidates.iter().any(|candidate| {
            types.get(candidate).is_some_and(|defined| {
                defined
                    .members
                    .iter()
                    .any(|(name, _)| self.states_by(candidate, name))
            })
        })
    }

    fn uncovered(
        &self,
        types: &SchemaTypes,
        schema: &str,
        reading: &Reading,
        walked: &mut HashSet<(String, Vec<Frame>, Frame)>,
        rows: &mut BTreeMap<String, (Option<String>, Option<usize>)>,
    ) {
        let Some(defined) = types.get(schema) else {
            return;
        };
        let state = (
            schema.to_owned(),
            reading.frames.clone(),
            reading.place.clone(),
        );
        if !walked.insert(state) {
            return;
        }
        for (name, of) in &defined.members {
            let of = of.as_deref();
            if self.states_by(schema, name) || of.is_some_and(|of| self.can_state(types, of)) {
                continue;
            }
            match self.list.reach(&reading.frames, name) {
                (Reach::Not, _) => {
                    if self
                        .list
                        .is_beside_a_field_not_carried(&reading.frames, name, true)
                    {
                        continue;
                    }
                    let fields_below = of
                        .and_then(|of| types.get(of))
                        .map(|defined| defined.members.len())
                        .filter(|members| *members > 0);
                    rows.entry(reading.place(name))
                        .or_insert_with(|| (of.map(str::to_owned), fields_below));
                }
                (Reach::Everything, _) => {}
                (Reach::Carried | Reach::Passed, frames) => {
                    if let Some(of) = of {
                        let next = reading.into(&self.list, name, frames, Some(of));
                        self.uncovered(types, of, &next, walked, rows);
                    }
                }
            }
        }
    }

    fn defines(&self, types: &SchemaTypes, line: &Line) -> bool {
        if line.of == ANY {
            return types
                .keys()
                .any(|(key, _)| self.path_defined(types, key, &line.steps, false));
        }
        self.schema_type(types, &line.of).is_some_and(|schema| {
            let inside = self.names_an_absolute_id(&line.of);
            self.path_defined(types, schema, &line.steps, inside)
        })
    }

    /// Whether the schema defines `steps` below a node of type `of`; `inside` takes a step no member
    /// of a type that states what it is names as the relative URL of one inside it.
    fn path_defined(&self, types: &SchemaTypes, of: &str, steps: &[String], inside: bool) -> bool {
        let mut at = Some(of.to_owned());
        for step in steps {
            let Some(here) = at.as_deref() else {
                return false;
            };
            match types
                .get(here)
                .and_then(|defined| defined.members.iter().find(|(name, _)| name == step))
            {
                Some((_, of)) => at = of.clone(),
                None if inside && self.can_state(types, here) => {}
                None => return false,
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;

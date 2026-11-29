use crate::error::{Error, Result};
use crate::json::{self, Node, Value};
use crate::resolver::Resolver;
use crate::validate::json_schema::JsonSchema;
use crate::validate::xsd::Xsd;
use json_types::SchemaTypes;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::OnceLock;
use xml_types::Element;

pub(crate) mod json_types;
pub(crate) mod xml_types;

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

    /// Whether a line written on `of` itself, not a `*` line, reaches one of `steps`.
    fn reaches_any<'s>(&self, of: &str, mut steps: impl Iterator<Item = &'s str>) -> bool {
        let lines: Vec<&Line> = self.lines.iter().filter(|line| line.of == of).collect();
        lines
            .iter()
            .any(|line| line.everything && line.steps.is_empty())
            || steps.any(|step| {
                lines
                    .iter()
                    .any(|line| line.steps.first().is_some_and(|first| first == step))
            })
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

    /// Into a field the lines reach, whose value is of the schema type `into`: its own lines and the
    /// `*` lines are read from it.
    fn into(&self, list: &List, step: &str, mut frames: Vec<Frame>, into: Option<&str>) -> Self {
        let mut place = self.place.clone();
        place.steps.push(step.to_owned());
        let star_lines = list.names_type(ANY);
        if let Some(of) = into {
            let own_lines = list.names_type(of);
            // A type with no lines of its own is still read by the `*` lines, so it gets a frame,
            // but its place stays the field's: no row is named for a type no line is written on.
            if own_lines || star_lines {
                let frame = Frame {
                    of: of.to_owned(),
                    steps: Vec::new(),
                };
                if !frames.contains(&frame) {
                    frames.push(frame.clone());
                }
                if own_lines {
                    place = frame;
                }
            }
        }
        Self {
            frames,
            place,
            everything: false,
            stating: None,
            absolute: self.absolute,
        }
    }
}

/// A place of a document no line carries, how many nodes stand there, and the address of the first
/// of them.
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
    /// For an XML adapter, its schema's types, read the first time a document needs them.
    xml_types: OnceLock<SchemaTypes>,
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
            xml_types: OnceLock::new(),
        })
    }

    pub(crate) fn types(&self) -> Option<&SchemaTypes> {
        self.types.as_ref()
    }

    pub(crate) fn xml_types(&self, xsd: &Xsd) -> &SchemaTypes {
        self.xml_types.get_or_init(|| xml_types::types(xsd))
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
            xml: false,
            counted: BTreeMap::new(),
        };
        let schema = self.types.as_ref().and_then(|types| types.root(document));
        match self.stated(document, schema) {
            Some((id, path)) => counting.alone(document, schema, id, path),
            None => counting.read_as(document, schema, schema.unwrap_or_default(), None, false),
        }
        counting.rows()
    }

    /// Each place of the XML document no line carries, sorted by place, each element typed by a
    /// validation run against `xsd`.
    pub(crate) fn not_carried_xml(&self, xsd: &Xsd, xml: &str) -> Result<Vec<NotCarried>> {
        let Some(mut root) = xml_types::typed(xsd, xml)? else {
            return Ok(Vec::new());
        };
        if root.holds_one_untyped() {
            root.type_untyped(self.xml_types(xsd), None);
        }
        let mut counting = Counting {
            carried: self,
            at: vec![root.address.write(false)],
            xml: true,
            counted: BTreeMap::new(),
        };
        match self.ids(&root) {
            Some((ids, path)) => counting.element_alone(&root, &ids, path),
            None => {
                let of = root.of.as_deref().unwrap_or_default();
                if self.list.names_type(of) {
                    counting.elements(&root, &Reading::of(of, None, false));
                } else {
                    counting.count(of.to_owned());
                }
            }
        }
        Ok(counting.rows())
    }

    /// The ids an element states, in document order, and the path it states them at, where it
    /// states one.
    fn ids<'e>(&self, element: &'e Element) -> Option<(Vec<&'e str>, &[String])> {
        fn below<'e>(element: &'e Element, steps: &[String], ids: &mut Vec<&'e str>) {
            match steps {
                [] => {}
                [last] => ids.extend(
                    element
                        .attributes
                        .iter()
                        .filter(|attribute| &attribute.field == last)
                        .map(|attribute| attribute.value.as_str()),
                ),
                [step, rest @ ..] => {
                    for child in element.children.iter().filter(|child| &child.step == step) {
                        below(child, rest, ids);
                    }
                }
            }
        }
        self.stating
            .iter()
            .filter(|path| path.of == ANY || Some(path.of.as_str()) == element.of.as_deref())
            .find_map(|path| {
                let mut ids = Vec::new();
                below(element, &path.steps, &mut ids);
                (!ids.is_empty()).then_some((ids, path.steps.as_slice()))
            })
    }
}

/// A walk of a document, at `at`, counting by place each node no line carries, with the address of
/// the first: a JSON Pointer, or an XPath for XML.
struct Counting<'c> {
    carried: &'c Carried,
    at: Vec<String>,
    xml: bool,
    counted: BTreeMap<String, (usize, String)>,
}

impl Counting<'_> {
    fn count(&mut self, place: String) {
        if place.is_empty() {
            return;
        }
        let first = match self.xml {
            true => format!("/{}", self.at.join("/")),
            false => json::pointer(&self.at),
        };
        self.counted.entry(place).or_insert((0, first)).0 += 1;
    }

    fn rows(self) -> Vec<NotCarried> {
        self.counted
            .into_iter()
            .map(|(place, (count, first))| NotCarried {
                place,
                count,
                first,
            })
            .collect()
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

    /// An element that states ids: read by the lines of every name the list gives one of them and
    /// of its schema type, its fields named from the first named; with none named, by its schema
    /// type's lines where one written on that type reaches into it, else one row, its first id.
    fn element_alone(&mut self, element: &Element, ids: &[&str], path: &[String]) {
        let carried = self.carried;
        let list = &carried.list;
        let mut names: Vec<&str> = Vec::new();
        for name in ids.iter().filter_map(|id| list.names.get(*id)) {
            if !names.contains(&name.as_str()) {
                names.push(name);
            }
        }
        let schema = element.of.as_deref();
        if names.is_empty() {
            let inside = element
                .attributes
                .iter()
                .map(|attribute| attribute.field.as_str())
                .chain(element.children.iter().map(|child| child.step.as_str()));
            if !schema.is_some_and(|of| list.reaches_any(of, inside)) {
                return self.count(ids[0].to_owned());
            }
        }
        let place = names.first().copied().unwrap_or(ids[0]);
        let frame = |of: &str| Frame {
            of: of.to_owned(),
            steps: Vec::new(),
        };
        let mut frames: Vec<Frame> = names.iter().map(|name| frame(name)).collect();
        if let Some(of) = schema.filter(|of| !names.contains(of)) {
            frames.push(frame(of));
        }
        let reading = Reading {
            frames,
            place: frame(place),
            everything: false,
            stating: Some(path.to_vec()),
            absolute: false,
        };
        self.elements(element, &reading);
    }

    /// The attributes and the child elements of an element read by `reading`.
    fn elements(&mut self, element: &Element, reading: &Reading) {
        let carried = self.carried;
        let list = &carried.list;
        let stating = reading.stating.as_deref();
        for attribute in &element.attributes {
            let field = &attribute.field;
            if stating == Some(std::slice::from_ref(field)) {
                continue;
            }
            if !reading.everything && list.reach(&reading.frames, field).0 == Reach::Not {
                self.at.push(attribute.address.clone());
                self.count(reading.place(field));
                self.at.pop();
            }
        }
        for child in &element.children {
            self.at.push(child.address.write(true));
            let below = stating
                .and_then(|path| path.split_first())
                .filter(|(first, rest)| **first == child.step && !rest.is_empty())
                .map(|(_, rest)| rest.to_vec());
            self.element(child, reading, below);
            self.at.pop();
        }
    }

    fn element(&mut self, element: &Element, reading: &Reading, stating: Option<Vec<String>>) {
        let carried = self.carried;
        if let Some((ids, path)) = carried.ids(element) {
            return self.element_alone(element, &ids, path);
        }
        let list = &carried.list;
        let (reach, frames) = if reading.everything {
            (Reach::Everything, Vec::new())
        } else {
            list.reach(&reading.frames, &element.step)
        };
        let mut next = match reach {
            Reach::Not => return self.count(reading.place(&element.step)),
            Reach::Everything => Reading {
                everything: true,
                ..reading.clone()
            },
            Reach::Carried | Reach::Passed => {
                reading.into(list, &element.step, frames, element.of.as_deref())
            }
        };
        next.stating = stating;
        self.elements(element, &next);
    }
}

impl Carried {
    /// What the list does not cover of the source schema: each field of a type it names that no
    /// line carries or passes through (for a name the schema could be several types of, each such
    /// field of every one of them), each type a node can state that it names no line of, and each
    /// of its lines the schema does not define.
    pub(crate) fn coverage(&self, types: &SchemaTypes) -> Vec<CoverageRow> {
        let named: BTreeSet<&str> = self
            .list
            .lines
            .iter()
            .map(|line| line.of.as_str())
            .filter(|of| *of != ANY)
            .collect();
        let mut not_carried = BTreeMap::new();
        for of in named {
            let named = Reading::of(of, None, self.names_an_absolute_id(of));
            let mut common: Option<BTreeMap<_, _>> = None;
            for schema in self.schema_types(types, of) {
                let mut reading = named.clone();
                if schema != of {
                    reading.frames.push(Frame {
                        of: schema.to_owned(),
                        steps: Vec::new(),
                    });
                }
                let mut rows = BTreeMap::new();
                self.uncovered(types, schema, &reading, &mut HashSet::new(), &mut rows);
                if let Some(kept) = &mut common {
                    kept.retain(|place, _| rows.contains_key(place));
                } else {
                    common = Some(rows);
                }
            }
            for (place, row) in common.unwrap_or_default() {
                not_carried.entry(place).or_insert(row);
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
        if !types.ids_in_schema {
            for stater in self.staters(types) {
                if !self.list.names_type(stater) {
                    let members = types.get(stater).map_or(0, |defined| defined.members.len());
                    not_named.insert(stater.to_owned(), (stater, members));
                }
            }
        }
        for (key, defined) in types.keys().filter(|_| types.ids_in_schema) {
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

    /// The schema types the nodes of the list's type `of` may be read from: itself; for a name
    /// given to an id, the type written as stating ids; where none is written, each type that
    /// states one and defines every line of the name that one of them defines, else each type that
    /// states one.
    fn schema_types<'a>(&'a self, types: &'a SchemaTypes, of: &'a str) -> Vec<&'a str> {
        if types.get(of).is_some() {
            return vec![of];
        }
        if !self.list.names.values().any(|name| name == of) {
            return Vec::new();
        }
        if let Some(stater) = self
            .stating
            .iter()
            .map(|path| path.of.as_str())
            .find(|stater| *stater != ANY && types.get(stater).is_some())
        {
            return vec![stater];
        }
        let staters = self.staters(types);
        let defined =
            |stater: &str, line: &Line| self.path_defined(types, stater, &line.steps, false);
        let lines: Vec<&Line> = self
            .list
            .lines
            .iter()
            .filter(|line| line.of == of && staters.iter().any(|stater| defined(stater, line)))
            .collect();
        let defining_all: Vec<&str> = staters
            .iter()
            .copied()
            .filter(|stater| lines.iter().all(|line| defined(stater, line)))
            .collect();
        match defining_all.is_empty() {
            true => staters,
            false => defining_all,
        }
    }

    /// Each schema type, by name, a node of which states an id at a path written on `*`.
    fn staters<'t>(&self, types: &'t SchemaTypes) -> Vec<&'t str> {
        let mut staters: Vec<&str> = types
            .keys()
            .map(|(key, _)| key)
            .filter(|key| {
                self.stating
                    .iter()
                    .any(|path| path.of == ANY && self.path_defined(types, key, &path.steps, false))
            })
            .collect();
        staters.sort_unstable();
        staters
    }

    /// Whether the field `name`, read by `reading`, is the member that states what a node is.
    fn is_stating_member(&self, reading: &Reading, name: &str) -> bool {
        reading.frames.iter().any(|frame| {
            self.stating.iter().any(|path| {
                let Some((last, before)) = path.steps.split_last() else {
                    return false;
                };
                last == name
                    && frame.steps.ends_with(before)
                    && (path.of == ANY
                        || (frame.steps.len() == before.len() && frame.of == path.of))
            })
        })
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
            if self.states_by(schema, name)
                || self.is_stating_member(reading, name)
                || of.is_some_and(|of| self.can_state(types, of))
            {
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
        let inside = self.names_an_absolute_id(&line.of);
        self.schema_types(types, &line.of)
            .into_iter()
            .any(|schema| self.path_defined(types, schema, &line.steps, inside))
    }

    /// Whether the schema defines `steps` below a node of type `of`, or of a type derived from it;
    /// `inside` takes a step no member of a type that states what it is names as the relative URL
    /// of one inside it.
    fn path_defined(&self, types: &SchemaTypes, of: &str, steps: &[String], inside: bool) -> bool {
        let Some((step, rest)) = steps.split_first() else {
            return true;
        };
        let mut found = false;
        let derived = types.derived_from(of).iter().map(String::as_str);
        for here in std::iter::once(of).chain(derived) {
            let member = types
                .get(here)
                .and_then(|defined| defined.members.iter().find(|(name, _)| name == step));
            match member {
                Some((_, Some(into))) if self.path_defined(types, into, rest, inside) => {
                    return true
                }
                Some((_, None)) if rest.is_empty() => return true,
                Some(_) => found = true,
                None => {}
            }
        }
        !found && inside && self.can_state(types, of) && self.path_defined(types, of, rest, inside)
    }
}

#[cfg(test)]
mod tests;

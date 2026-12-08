use crate::codes::CodeSystems;
use crate::table::{On, Table};
use crate::term::Term;
use serde_json::Value;
use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};

/// One resource the adapter says is a record.
pub struct Record<'d> {
    /// Which of the adapter's tables is its kind's.
    pub table: usize,
    /// The record's IRI.
    pub name: String,
    /// Where the record stands in the document, a JSON Pointer: `/entry/3`.
    pub selector: String,
    /// From there to this resource: `/resource`, or `/resource/contained/0`.
    pub step: String,
    /// What stands at the selector.
    pub envelope: &'d Value,
    pub resource: &'d Value,
    /// Where the record itself stands, which its arrival is selected by: the selector, or for a
    /// resource another contains, the selector and the step.
    pub place: String,
    /// Where the source serves the record, where it says.
    pub address: Option<String>,
}

/// The document being converted: its name, and what its caller said of it.
pub struct Source<'a> {
    pub name: &'a str,
    pub facts: &'a crate::facts::Facts,
}

/// What an adapter release is named by.
pub struct Release {
    pub label: String,
    pub version: String,
}

/// A resource the document holds at its top level, a record or not.
pub struct Held<'d> {
    pub selector: String,
    pub resource_type: &'d str,
    pub id: Option<&'d str>,
    pub url: Option<&'d str>,
    /// The resource itself, for a rule that reads one record from another.
    pub resource: Option<&'d Value>,
}

/// What a rule may ask of the whole document.
#[derive(Default)]
pub struct Index<'d> {
    held: Vec<Held<'d>>,
    by_url: HashMap<&'d str, Vec<usize>>,
    by_type_and_id: HashMap<(&'d str, &'d str), Vec<usize>>,
    by_selector: HashMap<String, usize>,
    /// What the adapter worked out of the whole document for its own rules, one of each type.
    whole: HashMap<TypeId, Box<dyn Any + Send + Sync>>,
}

impl<'d> Index<'d> {
    pub fn hold(&mut self, held: Held<'d>) {
        let place = self.held.len();
        if let Some(url) = held.url {
            self.by_url.entry(url).or_default().push(place);
        }
        if let Some(id) = held.id {
            self.by_type_and_id
                .entry((held.resource_type, id))
                .or_default()
                .push(place);
        }
        self.by_selector.insert(held.selector.clone(), place);
        self.held.push(held);
    }

    /// What the document holds at a selector.
    pub fn at(&self, selector: &str) -> Option<&Held<'d>> {
        self.by_selector
            .get(selector)
            .map(|place| &self.held[*place])
    }

    /// Everything the document holds at its top level, in order.
    pub fn all(&self) -> &[Held<'d>] {
        &self.held
    }

    /// Keeps what the adapter worked out of the whole document, for its rules to ask: one
    /// value of each type.
    pub fn keep<T: Any + Send + Sync>(&mut self, whole: T) {
        self.whole.insert(TypeId::of::<T>(), Box::new(whole));
    }

    /// What the adapter kept, where it is of this type.
    pub fn kept<T: Any>(&self) -> Option<&T> {
        self.whole.get(&TypeId::of::<T>())?.downcast_ref()
    }

    pub fn at_url<'a>(&'a self, url: &str) -> impl Iterator<Item = &'a Held<'d>> + 'a {
        self.by_url
            .get(url)
            .into_iter()
            .flatten()
            .map(|place| &self.held[*place])
    }

    pub fn of_type_and_id<'a>(
        &'a self,
        resource_type: &'a str,
        id: &'a str,
    ) -> impl Iterator<Item = &'a Held<'d>> + 'a {
        self.by_type_and_id
            .get(&(resource_type, id))
            .into_iter()
            .flatten()
            .map(|place| &self.held[*place])
    }
}

/// A value of the source that was not carried, and under which gap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub gap: String,
    /// The record's selector.
    pub record: String,
    /// The JSON Pointer of the value, from the record.
    pub at: String,
    pub value: Option<Term>,
}

/// What a statement is about. A version has no name until its content is hashed, so a rule says
/// which of these it means and the converter writes the name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    Record,
    Version,
    /// A node nested in the version, named by the version, `#` and this.
    Node(String),
    Arrival,
    /// The document the record was read from.
    Document,
    /// A node with no name of its own, told from the record's others by this.
    Unnamed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Object {
    Term(Term),
    /// A node nested in the version.
    Node(String),
    /// A node with no name of its own, told from the record's others by this.
    Unnamed(String),
}

impl From<Term> for Object {
    fn from(term: Term) -> Self {
        Object::Term(term)
    }
}

pub(crate) struct Statement<'t> {
    pub(crate) subject: Subject,
    pub(crate) predicate: &'t str,
    pub(crate) object: Object,
}

pub struct Ctx<'a> {
    pub record: &'a Record<'a>,
    pub index: &'a Index<'a>,
    pub codes: &'a CodeSystems,
    pub source: &'a Source<'a>,
}

/// Where a rule writes what it read and reports what it refused.
pub struct Out<'o, 't> {
    pub(crate) statements: &'o mut Vec<Statement<'t>>,
    pub(crate) findings: &'o mut Vec<Finding>,
    pub(crate) not_built: &'o mut BTreeMap<String, usize>,
    pub(crate) record: &'o Record<'o>,
    pub(crate) on: On,
}

impl<'t> Out<'_, 't> {
    /// On what the row writes on: the version, unless the row says the record or the arrival.
    pub fn write(&mut self, predicate: &'t str, object: impl Into<Object>) {
        let subject = match self.on {
            On::Version => Subject::Version,
            On::Record => Subject::Record,
            On::Arrival => Subject::Arrival,
        };
        self.write_on(subject, predicate, object);
    }

    pub fn write_on(&mut self, subject: Subject, predicate: &'t str, object: impl Into<Object>) {
        self.statements.push(Statement {
            subject,
            predicate,
            object: object.into(),
        });
    }

    /// `pointer` is from the record's resource.
    pub fn refuse(&mut self, gap: &str, pointer: &str, holding: Option<Term>) {
        self.findings.push(Finding {
            gap: gap.to_owned(),
            record: self.record.selector.clone(),
            at: format!("{}{pointer}", self.record.step),
            value: holding,
        });
    }

    /// `pointer` is from the record's selector: for what stands beside the record's resource.
    pub fn refuse_beside(&mut self, gap: &str, pointer: &str, holding: Option<Term>) {
        self.findings.push(Finding {
            gap: gap.to_owned(),
            record: self.record.selector.clone(),
            at: pointer.to_owned(),
            value: holding,
        });
    }

    /// Behaviour of today's adapter this converter does not have yet, counted so that a run says so.
    pub fn not_built(&mut self, what: &str) {
        *self.not_built.entry(what.to_owned()).or_default() += 1;
    }
}

/// A row's rule: it holds what its row gave it, and reads one value at a time.
pub trait Rule: Sync {
    /// Reads `value`, which stands at `pointer` from the record's resource.
    fn apply<'t>(&'t self, value: &Value, pointer: &str, ctx: &Ctx, out: &mut Out<'_, 't>);
}

pub trait Adapter {
    fn accepts(&self, document: &Value) -> bool;
    /// Which resources of the document are records, and what a rule may ask of the whole of it.
    /// A kind of resource the adapter does not read yet is counted in `not_built`.
    fn records<'d>(
        &self,
        document: &'d Value,
        source: &Source,
        not_built: &mut BTreeMap<String, usize>,
    ) -> (Vec<Record<'d>>, Index<'d>);
    /// For an adapter of an XML source: the namespaces of its names, and the prefix each is
    /// written with. None where the source is JSON.
    fn xml(&self) -> Option<&'static crate::xml::Namespaces> {
        None
    }
    /// The adapter's tables, one of the kind `all` for every record.
    fn tables(&self) -> &[Table];
    fn codes(&self) -> &CodeSystems;
    /// What this release of the adapter is named by, written as the plan of the conversion.
    fn release(&self) -> Release;
}

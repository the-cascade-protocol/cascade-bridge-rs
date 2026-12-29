use crate::codes::CodeSystems;
use crate::convert::Merged;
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

/// Something the document holds beside the records, a record or not, that a rule may ask for.
pub struct Held<'d> {
    /// Where it stands in the document, a JSON Pointer.
    pub selector: String,
    /// What the adapter calls its kind.
    pub kind: &'d str,
    /// The thing itself, for a rule that reads one record from another.
    pub value: Option<&'d Value>,
    /// The keys a rule may ask for it by.
    pub under: Vec<String>,
}

/// What a rule may ask of the whole document.
#[derive(Default)]
pub struct Index<'d> {
    held: Vec<Held<'d>>,
    by_key: HashMap<String, Vec<usize>>,
    by_selector: HashMap<String, usize>,
    /// What the adapter worked out of the whole document for its own rules, one of each type.
    whole: HashMap<TypeId, Box<dyn Any + Send + Sync>>,
}

impl<'d> Index<'d> {
    /// Holds something under each of its keys.
    pub fn hold(&mut self, held: Held<'d>) {
        let place = self.held.len();
        for key in &held.under {
            self.by_key.entry(key.clone()).or_default().push(place);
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

    /// Everything held under a key.
    pub fn under<'a>(&'a self, key: &str) -> impl Iterator<Item = &'a Held<'d>> + 'a {
        self.by_key
            .get(key)
            .into_iter()
            .flatten()
            .map(|place| &self.held[*place])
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
    /// A node nested in the version, told from the others of the record by this key, which only
    /// means something while the record is converted: the converter names the node by its content.
    Node(String),
    Arrival,
    /// The document the record was read from.
    Document,
    /// A node nested in the document, told from the others of the record by this key: the
    /// converter names it.
    DocumentNode(String),
    /// A node with no name of its own, told from the record's others by this.
    Unnamed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Object {
    Term(Term),
    /// A node nested in the version, by the key its statements are written under. A statement
    /// whose object is a node gives the node's parent, its link and its key together.
    Node(String),
    /// A node nested in the document, by the key its statements are written under.
    DocumentNode(String),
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
    pub(crate) record: &'o Record<'o>,
    pub(crate) on: On,
    /// Where the rule said it read, each a JSON Pointer from the record's resource.
    pub(crate) carried: &'o mut Vec<String>,
    /// The gap of each name the row's rule may report under.
    pub(crate) gaps: &'t BTreeMap<String, String>,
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

    /// The gap the row, else the tables, name for what a rule reports under a name of its own.
    ///
    /// # Panics
    /// Where neither names it: a rule says what it reports as it is made, with
    /// [`Params::reports`](crate::Params::reports), so that such tables never load.
    pub fn gap(&self, name: &str) -> &'t str {
        match self.gaps.get(name) {
            Some(gap) => gap,
            None => panic!("neither the row nor the tables name the gap of `{name}`"),
        }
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

    /// Says the rule read what stands at `pointer`, from the record's resource, and everything
    /// in it: for a place a rule reads that is not below the value its row gave it, and so is
    /// not one its `reads` can name.
    pub fn carried(&mut self, pointer: &str) {
        self.carried.push(pointer.to_owned());
    }
}

/// A row's rule: it holds what its row gave it, and reads one value at a time.
pub trait Rule: Sync {
    /// Reads `value`, which stands at `pointer` from the record's resource.
    fn apply<'t>(&'t self, value: &Value, pointer: &str, ctx: &Ctx, out: &mut Out<'_, 't>);

    /// What the rule reads of the value its row gives it, which a document's places no row
    /// carries are worked out from: the whole value, unless the rule says otherwise.
    fn reads(&self) -> Reads<'_> {
        Reads::Whole
    }
}

/// What a rule reads of the value its row gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reads<'a> {
    /// The value and everything in it. The record's resource itself is never read whole: a
    /// rule given it reads what it says with `Out::carried`.
    Whole,
    /// These of its members, each a path of member names joined by `/`, and everything in each.
    /// A number in a path is a place in the list before it, from 0: `value/0/originalText` is
    /// the first value's alone, for an adapter that asks which values a table's rows read. What
    /// no row carries is worked out by names, whatever the place.
    Members(&'a [&'a str]),
    /// Nothing: the rule only reports the value. This is the one way a row carries nothing.
    Nothing,
}

pub trait Adapter {
    fn accepts(&self, document: &Value) -> bool;
    /// Which resources of the document are records, and what a rule may ask of the whole of it.
    fn records<'d>(&self, document: &'d Value, source: &Source) -> (Vec<Record<'d>>, Index<'d>);
    /// For an adapter of an XML source: the namespaces of its names, and the prefix each is
    /// written with. None where the source is JSON.
    fn xml(&self) -> Option<&'static crate::xml::Namespaces> {
        None
    }
    /// The names of the XML elements that keep the order of what they hold, as `xml` says: a
    /// source's prose.
    fn prose(&self) -> &[&str] {
        &[]
    }
    /// What the adapter itself reads of every record's resource, to find it and name it: paths
    /// of member names, as `Reads::Members` gives them.
    fn reads(&self) -> &[&str] {
        &[]
    }
    /// The lists whose items a place nothing carries is called after, one by one: the name of
    /// the list's member, and the member of an item whose text the place is called. `("extension", "url")` calls an extension nothing carries by its URL.
    fn called_by(&self) -> &[(&str, &str)] {
        &[]
    }
    /// Calls `found` with each place of the document outside every record that the adapter
    /// does not read, by what the place is called and its JSON Pointer from the document's top:
    /// a resource of a kind with no table, a member of what wraps the records.
    fn left_beside_records(
        &self,
        _document: &Value,
        _index: &Index,
        _found: &mut dyn FnMut(&str, &str),
    ) {
    }
    /// The rules of the source's schema that the document breaks, each a finding named by its
    /// rule at the place that breaks it. Called only where the caller asks for the check; an
    /// adapter with no schema, or made without its schema's files, says so.
    fn broken_schema_rules(
        &self,
        _bytes: &[u8],
        _document: &Value,
        _records: &[Record],
    ) -> Result<Vec<Finding>, String> {
        Err("the adapter checks no source schema".to_owned())
    }
    /// The adapter's tables, one of the kind `all` for every record.
    fn tables(&self) -> &[Table];
    fn codes(&self) -> &CodeSystems;
    /// What this release of the adapter is named by, written as the plan of the conversion.
    fn release(&self) -> Release;
    /// A finding for a node the converter merged into an earlier sibling, or none where the adapter
    /// does not report that link. The merge's record is the raw selector, as the adapter gave it
    /// (`Converted::merged` holds the XPath one for an XML source); its `table` says which kind of
    /// record it came from. `at` is the place of the node merged, the adapter's to say from
    /// the key it gave the node, as for any finding.
    fn merged(&self, _merge: &Merged) -> Option<Finding> {
        None
    }
}

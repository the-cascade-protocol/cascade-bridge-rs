use crate::facts::{stable, Facts, Supplied};
use crate::naming::ni_name;
use crate::nodes::name_nodes;
use crate::numbers;
use crate::rule::{Adapter, Ctx, Finding, Object, Out, Reads, Record, Source, Statement, Subject};
use crate::table::{Row, Table};
use crate::term;
use crate::xml;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::time::Duration;
use web_time::Instant;

const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const RDF_VALUE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#value";
const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const PAV_VERSION: &str = "http://purl.org/pav/version";
const PROV: &str = "http://www.w3.org/ns/prov#";
const OA: &str = "http://www.w3.org/ns/oa#";
const ARRIVED_AS: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#arrivedAs";
/// What this software is named by in what it writes.
const SOFTWARE: &str = "Cascade Convert";
const SOURCE_URL: &str = "https://ns.cascadeprotocol.org/cascade#sourceUrl";
const SPECIALIZATION_OF: &str = "http://www.w3.org/ns/prov#specializationOf";
/// What a version is written as while its content is hashed.
const THIS_VERSION: &str = "urn:cascade:this-version";
/// The gap of a version of a record that a document states and the graph does not hold.
const VERSION_NOT_KEPT: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#versionNotKept";
/// The gap of a record that is carried, but not wholly.
const CARRIED_WITH_LOSS: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#carriedWithLoss";

/// A place of the document no row carries: the kind of record it is in and the member names
/// down to it, how many values stand there, and where the first of them is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotCarried {
    pub place: String,
    pub count: usize,
    /// A JSON Pointer from the document's top, or for an XML document, XPath.
    pub first: String,
}

/// What a caller asks of a conversion beside the graph.
#[derive(Clone, Copy, Debug, Default)]
pub struct Asked {
    /// The places of the document no row carries.
    pub not_carried: bool,
    /// The rules of the source's schema that the document breaks, as findings. Not asked for,
    /// nothing of the schema is read or run.
    pub source_schema: bool,
}

/// A node an adapter gave that the converter merged into an earlier sibling of the same
/// content: the two are one node in the graph. The keys are the ones the adapter gave the nodes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merged {
    /// The record's selector. Where the adapter's `merged` is called it is the raw selector the
    /// adapter gave; in `Converted::merged` it is converted to XPath, as a finding's is, after the
    /// adapter's findings were converted with the others.
    pub record: String,
    /// The table the record came from, by what the source calls its kind (`MedicationRequest`,
    /// not `MedicationStatement`), else the table's kind: the array a key stands for can depend
    /// on it.
    pub table: String,
    /// The link the nodes hang from.
    pub link: String,
    /// The key of the node that is not written.
    pub merged: String,
    /// The key of the sibling that is written for both.
    pub kept: String,
}

pub struct Converted {
    /// The graph as N-Triples.
    pub graph: String,
    pub triples: usize,
    pub findings: Vec<Finding>,
    /// Each node merged into an earlier sibling, outermost only: the node under one that is
    /// merged is not named again.
    pub merged: Vec<Merged>,
    pub records: usize,
    /// The places of the document no row carries, by place, where the caller asked.
    pub not_carried: Vec<NotCarried>,
    pub timings: Vec<(&'static str, Duration)>,
}

/// Lines of N-Triples, counted as they are written.
#[derive(Default)]
struct Lines {
    text: String,
    count: usize,
}

impl Lines {
    fn statement(&mut self, statement: &Statement, names: &Names) {
        statement.write(names, &mut self.text);
        self.count += 1;
    }

    /// One line: the subject and the object as N-Triples writes them, the predicate an IRI.
    fn line(&mut self, subject: &str, predicate: &str, object: &str) {
        self.text
            .extend([subject, " <", predicate, "> ", object, " .\n"]);
        self.count += 1;
    }
}

/// The version of a record the graph holds so far: whose it is, its name, and which of the
/// records written so far it is.
struct Kept<'r, 'd> {
    record: &'r Record<'d>,
    version: String,
    at: usize,
}

pub(crate) struct Names<'a> {
    pub(crate) record: &'a str,
    pub(crate) version: &'a str,
    /// The arrival's blank node, as it is written.
    pub(crate) arrival: &'a str,
    pub(crate) document: &'a str,
    /// Where the record stands in the document.
    pub(crate) place: &'a str,
    /// Each node's key, and its name after the version's `#`.
    pub(crate) nodes: &'a HashMap<String, String>,
    /// Each node of the document's key, and its name after the document's `#`.
    pub(crate) document_nodes: &'a HashMap<String, String>,
}

/// A node with no name of its own, named alike in every run.
pub(crate) fn unnamed_node(document: &str, place: &str, label: &str) -> String {
    stable(&[document, "node", place, label]).to_string()
}

impl Names<'_> {
    fn unnamed(&self, label: &str) -> String {
        unnamed_node(self.document, self.place, label)
    }

    fn node(&self, key: &str) -> &str {
        self.nodes
            .get(key)
            .expect("the converter has named each node a version links")
    }

    fn document_node(&self, key: &str) -> &str {
        self.document_nodes
            .get(key)
            .expect("the converter has named each node the document links")
    }
}

impl Statement<'_> {
    /// The statement as one N-Triples line.
    pub(crate) fn write(&self, names: &Names, into: &mut String) {
        match &self.subject {
            Subject::Record => into.extend(["<", names.record, ">"]),
            Subject::Version => into.extend(["<", names.version, ">"]),
            Subject::Node(key) => into.extend(["<", names.version, "#", names.node(key), ">"]),
            Subject::Arrival => into.push_str(names.arrival),
            Subject::Document => into.extend(["<", names.document, ">"]),
            Subject::DocumentNode(key) => {
                into.extend(["<", names.document, "#", names.document_node(key), ">"]);
            }
            Subject::Unnamed(label) => into.push_str(&names.unnamed(label)),
        }
        into.extend([" <", self.predicate, "> "]);
        match &self.object {
            Object::Term(term) => write!(into, "{term}").expect("a String takes any text"),
            Object::Node(key) => into.extend(["<", names.version, "#", names.node(key), ">"]),
            Object::DocumentNode(key) => {
                into.extend(["<", names.document, "#", names.document_node(key), ">"]);
            }
            Object::Unnamed(label) => into.push_str(&names.unnamed(label)),
        }
        into.push_str(" .\n");
    }

    fn is_content(&self) -> bool {
        matches!(self.subject, Subject::Version | Subject::Node(_))
    }
}

/// The document's name and its tree.
fn name_and_parse(bytes: &[u8], adapter: &dyn Adapter) -> Result<(String, Value), String> {
    let document = match adapter.xml() {
        None => numbers::parse(bytes).map_err(|error| format!("the document is not JSON: {error}")),
        Some(namespaces) => xml::parse(bytes, namespaces, adapter.prose())
            .map_err(|error| format!("the document is not XML: {error}")),
    }?;
    Ok((ni_name(bytes), document))
}

/// Whether an adapter reads a document: it is JSON or XML, as the adapter reads, and of the
/// adapter's format.
pub fn accepts(bytes: &[u8], adapter: &dyn Adapter) -> bool {
    match adapter.xml() {
        None => serde_json::from_slice(bytes).is_ok_and(|document| adapter.accepts(&document)),
        Some(namespaces) => xml::parse(bytes, namespaces, adapter.prose())
            .is_ok_and(|document| adapter.accepts(&document)),
    }
}

/// The document and the conversion, said once for every record: what the caller supplied, that
/// the document is an entity the conversion used, and the adapter release and this software the
/// conversion is associated with.
fn described(
    adapter: &dyn Adapter,
    document: &str,
    import: &str,
    facts: &Facts,
    graph: &mut Lines,
) {
    graph.count += facts.written(document, import, &mut graph.text);
    let node = |role: &str| stable(&[document, role]).to_string();
    let association = node("association");
    let plan = node("http://www.w3.org/ns/prov#Plan");
    let agent = node("http://www.w3.org/ns/prov#SoftwareAgent");
    let release = adapter.release();
    let text = |text: &str| term::text(text).to_string();
    let prov = |name: &str| format!("{PROV}{name}");
    let class = |name: &str| format!("<{PROV}{name}>");
    let document = format!("<{document}>");
    for (subject, predicate, object) in [
        (document.as_str(), RDF_TYPE.to_owned(), class("Entity")),
        (import, RDF_TYPE.to_owned(), class("Activity")),
        (import, prov("used"), document.clone()),
        (import, prov("qualifiedAssociation"), association.clone()),
        (association.as_str(), prov("hadPlan"), plan.clone()),
        (plan.as_str(), RDF_TYPE.to_owned(), class("Plan")),
        (plan.as_str(), RDFS_LABEL.to_owned(), text(&release.label)),
        (
            plan.as_str(),
            PAV_VERSION.to_owned(),
            text(&release.version),
        ),
        (association.as_str(), prov("agent"), agent.clone()),
        (agent.as_str(), RDF_TYPE.to_owned(), class("SoftwareAgent")),
        (agent.as_str(), RDFS_LABEL.to_owned(), text(SOFTWARE)),
        (
            agent.as_str(),
            PAV_VERSION.to_owned(),
            text(env!("CARGO_PKG_VERSION")),
        ),
    ] {
        graph.line(subject, &predicate, &object);
    }
}

/// A JSON Pointer without the places of its steps in their lists: the member names alone.
fn member_names(pointer: &str) -> String {
    let mut names = String::new();
    for step in pointer.split('/').skip(1) {
        if step.parse::<usize>().is_err() {
            names.push('/');
            names.push_str(step);
        }
    }
    names
}

/// A place nothing carried: a member, by the names down to it from its resource, or an item
/// of a list that is called after its own text.
enum Place<'a> {
    Member(&'a str),
    Called(&'a str),
}

/// What the rows read of one record's resource, by member names.
#[derive(Default)]
struct Carried {
    /// Read whole.
    whole: HashSet<String>,
    /// Above something read.
    passed: HashSet<String>,
}

/// The places of a document no row carries, by place: how many values stand there, and where
/// the first of them is, a JSON Pointer from the document's top.
type Left = BTreeMap<String, (usize, String)>;

impl Carried {
    fn clear(&mut self) {
        self.whole.clear();
        self.passed.clear();
    }

    /// Adds to `left` each place of a record that neither its rows, nor what its rules said
    /// they read, nor the adapter itself reads.
    fn leaves(
        &mut self,
        said: &mut Vec<String>,
        adapter: &dyn Adapter,
        table: &Table,
        record: &Record,
        left: &mut Left,
    ) {
        for pointer in said.drain(..) {
            self.whole(member_names(&pointer));
        }
        for read in adapter.reads() {
            self.whole(format!("/{read}"));
        }
        for read in &table.told_by {
            self.whole(format!("/{read}"));
        }
        let kind = table.source_type.as_deref().unwrap_or(&table.kind);
        let from = format!("{}{}", record.selector, record.step);
        self.left(
            record.resource,
            adapter.called_by(),
            &mut String::new(),
            &mut String::new(),
            &mut |place, pointer, count| {
                let place = match place {
                    Place::Member(names) => format!("{kind}{names}"),
                    Place::Called(called) => called.to_owned(),
                };
                let place = left
                    .entry(place)
                    .or_insert_with(|| (0, format!("{from}{pointer}")));
                place.0 += count;
            },
        );
    }

    /// A value a row reached at `pointer`, of which its rule reads `reads`.
    fn read(&mut self, pointer: &str, reads: Reads) {
        let names = member_names(pointer);
        match reads {
            Reads::Whole => self.whole(names),
            Reads::Members(members) => {
                for member in members {
                    self.whole(member_names(&format!("{names}/{member}")));
                }
            }
            Reads::Nothing => {}
        }
    }

    /// The record's resource itself is never read whole.
    fn whole(&mut self, names: String) {
        if names.is_empty() {
            return;
        }
        for (at, _) in names.match_indices('/').skip(1) {
            self.passed.insert(names[..at].to_owned());
        }
        self.whole.insert(names);
    }

    /// Calls `found` with each member below `value` that nothing read, by its member names
    /// and its pointer, and how many values it holds.
    fn left(
        &self,
        value: &Value,
        called_by: &[(&str, &str)],
        names: &mut String,
        pointer: &mut String,
        found: &mut dyn FnMut(Place<'_>, &str, usize),
    ) {
        match value {
            Value::Object(members) => {
                for (name, member) in members {
                    let (names_before, pointer_before) = (names.len(), pointer.len());
                    names.extend(["/", name]);
                    pointer.push('/');
                    pointer.push_str(&crate::path::pointer_step(name));
                    if self.whole.contains(names.as_str()) {
                    } else if self.passed.contains(names.as_str()) {
                        self.left(member, called_by, names, pointer, found);
                    } else {
                        let key = called_by
                            .iter()
                            .find(|(list, _)| list == name)
                            .map(|(_, key)| *key);
                        let mut unnamed = None;
                        let mut count = 0;
                        let listed = match member {
                            Value::Array(items) => items.as_slice(),
                            one => std::slice::from_ref(one),
                        };
                        for (at, item) in listed.iter().enumerate() {
                            let listed = if member.is_array() {
                                format!("{pointer}/{at}")
                            } else {
                                pointer.clone()
                            };
                            let called = key.and_then(|key| item.get(key)).and_then(Value::as_str);
                            match called {
                                Some(called) => found(Place::Called(called), &listed, 1),
                                None => {
                                    unnamed.get_or_insert(listed);
                                    count += 1;
                                }
                            }
                        }
                        if let Some(first) = unnamed {
                            found(Place::Member(names), &first, count);
                        }
                    }
                    names.truncate(names_before);
                    pointer.truncate(pointer_before);
                }
            }
            Value::Array(items) => {
                for (at, item) in items.iter().enumerate() {
                    let before = pointer.len();
                    write!(pointer, "/{at}").expect("a String takes any text");
                    self.left(item, called_by, names, pointer, found);
                    pointer.truncate(before);
                }
            }
            _ => {}
        }
    }
}

/// Converts one document. `facts` is what the caller says of it beside its octets.
pub fn convert(
    bytes: &[u8],
    adapter: &dyn Adapter,
    facts: Option<Supplied<'_>>,
) -> Result<Converted, String> {
    convert_asking(bytes, adapter, facts, Asked::default())
}

/// Runs a record's rows: what they write goes to `statements` and what they refuse to
/// `findings`. `carried`, where the caller asks what no row carries, takes what each row reads.
fn run<'t>(
    rows: impl Iterator<Item = &'t Row>,
    ctx: &Ctx,
    statements: &mut Vec<Statement<'t>>,
    findings: &mut Vec<Finding>,
    said_carried: &mut Vec<String>,
    mut carried: Option<&mut Carried>,
) {
    for row in rows {
        let mut out = Out {
            statements: &mut *statements,
            findings: &mut *findings,
            record: ctx.record,
            on: row.on,
            carried: &mut *said_carried,
            gaps: &row.gaps,
        };
        row.run(ctx.record.resource, ctx, &mut out, &mut |pointer| {
            if let Some(carried) = carried.as_deref_mut() {
                carried.read(pointer, row.rule.reads());
            }
        });
    }
}

/// What every record is given beside what its rows write: its class, that its version is a
/// version of it, and where the source serves it. An address that is no IRI is not written,
/// and is a finding at the record.
fn of_every_record<'t>(
    record: &Record,
    class: &'t str,
    statements: &mut Vec<Statement<'t>>,
    findings: &mut Vec<Finding>,
) {
    let mut say = |subject, predicate, object: &str| {
        statements.push(Statement {
            subject,
            predicate,
            object: term::iri(object).into(),
        });
    };
    say(Subject::Record, RDF_TYPE, class);
    say(Subject::Version, SPECIALIZATION_OF, &record.name);
    match record.address.as_deref() {
        Some(address) if term::is_iri(address) => say(Subject::Record, SOURCE_URL, address),
        Some(address) => findings.push(Finding {
            gap: CARRIED_WITH_LOSS.to_owned(),
            record: record.selector.clone(),
            at: record.step.clone(),
            value: Some(term::text(address)),
        }),
        None => {}
    }
}

/// What a version is named by, and the statements of its content.
struct Named<'s, 't> {
    version: String,
    content: Vec<&'s Statement<'t>>,
    nodes: crate::nodes::Named,
}

/// A version is named by its content: each statement about it one line, the version written as
/// a placeholder and each node by its name, the lines in order and each once.
fn named_by_content<'s, 't>(
    statements: &'s [Statement<'t>],
    record: &Record,
    document: &str,
) -> Result<Named<'s, 't>, String> {
    let nodes = name_nodes(statements, &|label| {
        unnamed_node(document, &record.place, label)
    })
    .map_err(|why| format!("the record at {}: {why}", record.place))?;
    let unnamed = Names {
        record: &record.name,
        version: THIS_VERSION,
        arrival: "",
        document,
        place: &record.place,
        nodes: &nodes.names,
        document_nodes: &nodes.document,
    };
    let mut content: Vec<(String, &Statement)> = statements
        .iter()
        .filter(|statement| statement.is_content())
        .map(|statement| {
            let mut line = String::new();
            statement.write(&unnamed, &mut line);
            (line, statement)
        })
        .collect();
    content.sort_unstable_by(|one, other| one.0.cmp(&other.0));
    content.dedup_by(|one, other| one.0 == other.0);
    let hashed: String = content.iter().map(|(line, _)| line.as_str()).collect();
    let content = content.into_iter().map(|(_, statement)| statement);
    Ok(Named {
        version: ni_name(hashed.as_bytes()),
        content: content.collect(),
        nodes,
    })
}

/// A record's lines: what its rows wrote, its version's content, and how the version arrived,
/// selected in the document by a JSON Pointer or, in an XML document, by XPath.
fn arrived(
    statements: &[Statement],
    named: &Named,
    record: &Record,
    document: &str,
    import: &str,
    namespaces: Option<&xml::Namespaces>,
) -> Lines {
    let version = named.version.as_str();
    let arrival = stable(&[document, "arrival", version, &record.selector]).to_string();
    let selector = stable(&[document, "selector", version, &record.place]).to_string();
    let names = Names {
        record: &record.name,
        version,
        arrival: &arrival,
        document,
        place: &record.place,
        nodes: &named.nodes.names,
        document_nodes: &named.nodes.document,
    };
    let mut lines = Lines::default();
    let others = statements
        .iter()
        .filter(|statement| !statement.is_content());
    for statement in others.chain(named.content.iter().copied()) {
        lines.statement(statement, &names);
    }
    let document = format!("<{document}>");
    lines.line(&arrival, ARRIVED_AS, &format!("<{version}>"));
    lines.line(&arrival, &format!("{OA}hasSource"), &document);
    lines.line(&arrival, &format!("{PROV}wasDerivedFrom"), &document);
    lines.line(&arrival, &format!("{PROV}wasGeneratedBy"), import);
    lines.line(&arrival, &format!("{OA}hasSelector"), &selector);
    let place = match namespaces {
        None => {
            lines.line(&selector, RDF_TYPE, &format!("<{OA}FragmentSelector>"));
            lines.line(
                &selector,
                "http://purl.org/dc/terms/conformsTo",
                "<https://www.rfc-editor.org/rfc/rfc6901>",
            );
            record.place.clone()
        }
        Some(namespaces) => {
            lines.line(&selector, RDF_TYPE, &format!("<{OA}XPathSelector>"));
            xml::xpath(&record.place, namespaces)
        }
    };
    lines.line(&selector, RDF_VALUE, &term::text(place).to_string());
    lines
}

/// Converts one document, with what the caller asks beside the graph.
pub fn convert_asking(
    bytes: &[u8],
    adapter: &dyn Adapter,
    facts: Option<Supplied<'_>>,
    asked: Asked,
) -> Result<Converted, String> {
    let mut timings = Vec::new();
    let mut clock = Instant::now();
    let mut lap = |name: &'static str, clock: &mut Instant| {
        timings.push((name, clock.elapsed()));
        *clock = Instant::now();
    };

    let (named, document) = name_and_parse(bytes, adapter)?;
    lap("hash and parse", &mut clock);
    if !adapter.accepts(&document) {
        return Err("the adapter does not read this document".to_owned());
    }
    let facts = Facts::read(facts, &named)?;
    let source = Source {
        name: &named,
        facts: &facts,
    };
    let (records, index) = adapter.records(&document, &source);
    lap("find the records", &mut clock);

    let namespaces = adapter.xml();
    let tables = adapter.tables();
    let every = tables
        .iter()
        .find(|table| table.kind == "all" && table.source_type.is_none());
    let import = stable(&[&named, "import"]).to_string();
    let mut findings = Vec::new();
    let mut statements: Vec<Statement> = Vec::new();
    let mut carried = Carried::default();
    let mut said_carried: Vec<String> = Vec::new();
    let mut left = Left::new();
    // A document's graph holds one version of a record. Where two of its records have one name,
    // the version whose name is least is kept, the first of them where they are the same, and
    // each other is a finding at its record, holding the kept version's name.
    let mut written: Vec<Lines> = Vec::new();
    let mut merged_in: Vec<Vec<Merged>> = Vec::new();
    let mut kept: HashMap<&str, Kept> = HashMap::new();
    let not_kept = |at: &Record, kept: &str| Finding {
        gap: VERSION_NOT_KEPT.to_owned(),
        record: at.selector.clone(),
        at: at.step.clone(),
        value: Some(term::iri(kept)),
    };
    for record in &records {
        let table = &tables[record.table];
        statements.clear();
        carried.clear();
        said_carried.clear();
        let ctx = Ctx {
            record,
            index: &index,
            codes: adapter.codes(),
            source: &source,
        };
        // The rows every record has are not read for a kind that is no record.
        let shared = every.filter(|_| table.class.is_some() && !table.alone);
        // The rows the tables of the record's source share are read for it, a record or not.
        let of_source = tables.iter().filter(|shared| {
            shared.kind == "all"
                && shared.source_type.is_some()
                && shared.source_type == table.source_type
                && shared.when == table.when
        });
        let rows = shared
            .into_iter()
            .chain(of_source)
            .flat_map(|table| &table.rows)
            .chain(&table.rows);
        run(
            rows,
            &ctx,
            &mut statements,
            &mut findings,
            &mut said_carried,
            asked.not_carried.then_some(&mut carried),
        );
        if asked.not_carried {
            carried.leaves(&mut said_carried, adapter, table, record, &mut left);
        }
        let Some(class) = table.class.as_deref() else {
            continue;
        };
        if !term::is_iri(&record.name) {
            return Err(format!(
                "the adapter names the record at {} by what is no IRI",
                record.place
            ));
        }
        of_every_record(record, class, &mut statements, &mut findings);
        let mut content = named_by_content(&statements, record, &named)?;
        if let Some(earlier) = kept.get(record.name.as_str()) {
            if earlier.version <= content.version {
                findings.push(not_kept(record, &earlier.version));
                continue;
            }
            findings.push(not_kept(earlier.record, &content.version));
            written[earlier.at] = Lines::default();
            merged_in[earlier.at].clear();
        }
        let lines = arrived(&statements, &content, record, &named, &import, namespaces);
        let at = written.len();
        written.push(lines);
        merged_in.push(
            std::mem::take(&mut content.nodes.merged)
                .into_iter()
                .map(|merge| Merged {
                    record: record.selector.clone(),
                    table: table
                        .source_type
                        .as_deref()
                        .unwrap_or(&table.kind)
                        .to_owned(),
                    link: merge.link,
                    merged: merge.merged,
                    kept: merge.kept,
                })
                .collect(),
        );
        kept.insert(
            record.name.as_str(),
            Kept {
                record,
                version: content.version,
                at,
            },
        );
    }
    let mut graph = Lines::default();
    graph
        .text
        .reserve(written.iter().map(|lines| lines.text.len()).sum());
    for lines in &written {
        graph.text.push_str(&lines.text);
        graph.count += lines.count;
    }
    described(adapter, &named, &import, &facts, &mut graph);
    let mut merged: Vec<Merged> = merged_in.into_iter().flatten().collect();
    findings.extend(merged.iter().filter_map(|merge| adapter.merged(merge)));
    lap("run the rows and name the versions", &mut clock);

    if asked.source_schema {
        findings.extend(adapter.broken_schema_rules(bytes, &document, &records)?);
        lap("check against the source schema", &mut clock);
    }

    if let Some(namespaces) = namespaces {
        // A finding's place is from its record's: XPath with no slash before its first step.
        for finding in &mut findings {
            finding.record = xml::xpath(&finding.record, namespaces);
            finding.at = xml::xpath_within(&finding.at, namespaces);
        }
        for merge in &mut merged {
            merge.record = xml::xpath(&merge.record, namespaces);
        }
    }
    if asked.not_carried {
        adapter.left_beside_records(&document, &index, &mut |place, pointer| {
            let place = left
                .entry(place.to_owned())
                .or_insert_with(|| (0, pointer.to_owned()));
            place.0 += 1;
        });
    }
    let not_carried = left
        .into_iter()
        .map(|(place, (count, first))| NotCarried {
            place,
            count,
            first: match namespaces {
                Some(namespaces) => xml::xpath(&first, namespaces),
                None => first,
            },
        })
        .collect();
    Ok(Converted {
        graph: graph.text,
        triples: graph.count,
        findings,
        merged,
        not_carried,
        records: kept.len(),
        timings,
    })
}

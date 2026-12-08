use crate::facts::{stable, Facts, Supplied};
use crate::naming::ni_name;
use crate::numbers;
use crate::rule::{Adapter, Ctx, Finding, Object, Out, Reads, Source, Statement, Subject};
use crate::term;
use crate::xml;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::time::Duration;
use web_time::Instant;

const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const SOURCE_URL: &str = "https://ns.cascadeprotocol.org/cascade#sourceUrl";
const SPECIALIZATION_OF: &str = "http://www.w3.org/ns/prov#specializationOf";
/// What a version is written as while its content is hashed.
const THIS_VERSION: &str = "urn:cascade:this-version";
/// The gap of a version of a record that a document states and the graph does not hold.
const VERSION_NOT_KEPT: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#versionNotKept";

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

pub struct Converted {
    /// The graph as N-Triples.
    pub graph: String,
    pub triples: usize,
    pub findings: Vec<Finding>,
    pub records: usize,
    /// The places of the document no row carries, by place, where the caller asked.
    pub not_carried: Vec<NotCarried>,
    /// Behaviour not built yet that the document called for, and how often.
    pub not_built: BTreeMap<String, usize>,
    pub timings: Vec<(&'static str, Duration)>,
}

/// The version of a record the graph holds so far: whose it is, its name, and the octets and
/// the triples of the graph that are its.
struct Kept<'r, 'd> {
    record: &'r crate::rule::Record<'d>,
    version: String,
    from: usize,
    to: usize,
    triples: usize,
}

pub(crate) struct Names<'a> {
    pub(crate) record: &'a str,
    pub(crate) version: &'a str,
    /// The arrival's blank node, as it is written.
    pub(crate) arrival: &'a str,
    pub(crate) document: &'a str,
    /// Where the record stands in the document.
    pub(crate) place: &'a str,
}

impl Names<'_> {
    /// A node with no name of its own, named alike in every run.
    fn unnamed(&self, label: &str) -> String {
        stable(&[self.document, "node", self.place, label]).to_string()
    }
}

impl Statement<'_> {
    /// The statement as one N-Triples line.
    pub(crate) fn write(&self, names: &Names, into: &mut String) {
        match &self.subject {
            Subject::Record => into.extend(["<", names.record, ">"]),
            Subject::Version => into.extend(["<", names.version, ">"]),
            Subject::Node(fragment) => into.extend(["<", names.version, "#", fragment, ">"]),
            Subject::Arrival => into.push_str(names.arrival),
            Subject::Document => into.extend(["<", names.document, ">"]),
            Subject::Unnamed(label) => into.push_str(&names.unnamed(label)),
        }
        into.extend([" <", self.predicate, "> "]);
        match &self.object {
            Object::Term(term) => write!(into, "{term}").expect("a String takes any text"),
            Object::Node(fragment) => into.extend(["<", names.version, "#", fragment, ">"]),
            Object::Unnamed(label) => into.push_str(&names.unnamed(label)),
        }
        into.push_str(" .\n");
    }

    fn is_content(&self) -> bool {
        matches!(self.subject, Subject::Version | Subject::Node(_))
    }
}

/// The document's name and its tree. Where there are threads, it is hashed while it is parsed.
#[cfg(not(target_family = "wasm"))]
fn name_and_parse(bytes: &[u8]) -> (String, serde_json::Result<Value>) {
    std::thread::scope(|scope| {
        let beside = scope.spawn(|| (ni_name(bytes), numbers::exponents(bytes)));
        let mut document = serde_json::from_slice(bytes);
        let (named, written) = beside.join().expect("hashing does not panic");
        if let Ok(document) = &mut document {
            numbers::restore(document, &written);
        }
        (named, document)
    })
}

#[cfg(target_family = "wasm")]
fn name_and_parse(bytes: &[u8]) -> (String, serde_json::Result<Value>) {
    (ni_name(bytes), numbers::parse(bytes))
}

/// Whether an adapter reads a document: it is JSON, and of the adapter's format.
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
    graph: &mut String,
) -> usize {
    let mut said = facts.written(document, &stable(&[document, "import"]), graph);
    let association = stable(&[document, "association"]);
    let plan = stable(&[document, "http://www.w3.org/ns/prov#Plan"]);
    let agent = stable(&[document, "http://www.w3.org/ns/prov#SoftwareAgent"]);
    let release = adapter.release();
    let mut line = |subject: &str, predicate: &str, object: String| {
        graph.push_str(&format!("{subject} <{predicate}> {object} .\n"));
        said += 1;
    };
    let text = |text: &str| term::text(text).to_string();
    line(
        &format!("<{document}>"),
        RDF_TYPE,
        "<http://www.w3.org/ns/prov#Entity>".to_owned(),
    );
    line(
        import,
        RDF_TYPE,
        "<http://www.w3.org/ns/prov#Activity>".to_owned(),
    );
    line(
        import,
        "http://www.w3.org/ns/prov#used",
        format!("<{document}>"),
    );
    line(
        import,
        "http://www.w3.org/ns/prov#qualifiedAssociation",
        association.to_string(),
    );
    let association = association.to_string();
    let (plan, agent) = (plan.to_string(), agent.to_string());
    line(
        &association,
        "http://www.w3.org/ns/prov#hadPlan",
        plan.clone(),
    );
    line(
        &plan,
        RDF_TYPE,
        "<http://www.w3.org/ns/prov#Plan>".to_owned(),
    );
    line(&plan, RDFS_LABEL, text(&release.label));
    line(&plan, PAV_VERSION, text(&release.version));
    line(
        &association,
        "http://www.w3.org/ns/prov#agent",
        agent.clone(),
    );
    line(
        &agent,
        RDF_TYPE,
        "<http://www.w3.org/ns/prov#SoftwareAgent>".to_owned(),
    );
    line(&agent, RDFS_LABEL, text(SOFTWARE));
    line(&agent, PAV_VERSION, text(env!("CARGO_PKG_VERSION")));
    said
}

/// What this software is named by in what it writes.
const SOFTWARE: &str = "Cascade Convert";
const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const PAV_VERSION: &str = "http://purl.org/pav/version";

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
enum Left<'a> {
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

impl Carried {
    fn clear(&mut self) {
        self.whole.clear();
        self.passed.clear();
    }

    /// A value a row reached at `pointer`, of which its rule reads `reads`.
    fn read(&mut self, pointer: &str, reads: Reads) {
        let names = member_names(pointer);
        match reads {
            Reads::Whole => self.whole(names),
            Reads::Members(members) => {
                for member in members {
                    self.whole(format!("{names}/{member}"));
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
        found: &mut dyn FnMut(Left<'_>, &str, usize),
    ) {
        match value {
            Value::Object(members) => {
                for (name, member) in members {
                    let (names_before, pointer_before) = (names.len(), pointer.len());
                    names.extend(["/", name]);
                    pointer.push('/');
                    pointer.push_str(&name.replace('~', "~0").replace('/', "~1"));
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
                                Some(called) => found(Left::Called(called), &listed, 1),
                                None => {
                                    unnamed.get_or_insert(listed);
                                    count += 1;
                                }
                            }
                        }
                        if let Some(first) = unnamed {
                            found(Left::Member(names), &first, count);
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

    let namespaces = adapter.xml();
    let (named, document) = match namespaces {
        None => {
            let (named, document) = name_and_parse(bytes);
            let document =
                document.map_err(|error| format!("the document is not JSON: {error}"))?;
            (named, document)
        }
        Some(namespaces) => (
            ni_name(bytes),
            xml::parse(bytes, namespaces, adapter.prose())
                .map_err(|error| format!("the document is not XML: {error}"))?,
        ),
    };
    lap("hash and parse", &mut clock);
    if !adapter.accepts(&document) {
        return Err("the adapter does not read this document".to_owned());
    }
    let facts = Facts::read(facts, &named)?;
    let source = Source {
        name: &named,
        facts: &facts,
    };
    let import = stable(&[&named, "import"]).to_string();
    let mut not_built = BTreeMap::new();
    let (records, index) = adapter.records(&document, &source, &mut not_built);
    lap("find the records", &mut clock);

    let tables = adapter.tables();
    let every = tables.iter().find(|table| table.kind == "all");
    let mut graph = String::new();
    let mut triples = 0;
    let mut written = 0;
    let mut findings = Vec::new();
    let mut statements: Vec<Statement> = Vec::new();
    let mut carried = Carried::default();
    let mut said_carried: Vec<String> = Vec::new();
    let mut left: BTreeMap<String, (usize, String)> = BTreeMap::new();
    // A document's graph holds one version of a record. Where two of its records have one name,
    // the version whose name is least is kept, the first of them where they are the same, and
    // each other is a finding at its record, holding the kept version's name.
    let mut kept: HashMap<&str, Kept> = HashMap::new();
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
        for row in shared
            .into_iter()
            .flat_map(|table| &table.rows)
            .chain(&table.rows)
        {
            let mut out = Out {
                statements: &mut statements,
                findings: &mut findings,
                not_built: &mut not_built,
                record,
                on: row.on,
                carried: &mut said_carried,
            };
            row.read(record.resource, &mut |value, pointer| {
                if asked.not_carried && !row.reports_only {
                    carried.read(pointer, row.rule.reads());
                }
                row.rule.apply(value, pointer, &ctx, &mut out)
            });
        }
        if asked.not_carried {
            for pointer in said_carried.drain(..) {
                carried.whole(member_names(&pointer));
            }
            for read in adapter.reads() {
                carried.whole(format!("/{read}"));
            }
            for read in &table.told_by {
                carried.whole(format!("/{read}"));
            }
            let kind = table.resource_type.as_deref().unwrap_or(&table.kind);
            let from = format!("{}{}", record.selector, record.step);
            carried.left(
                record.resource,
                adapter.called_by(),
                &mut String::new(),
                &mut String::new(),
                &mut |place, pointer, count| {
                    let place = match place {
                        Left::Member(names) => format!("{kind}{names}"),
                        Left::Called(called) => called.to_owned(),
                    };
                    let place = left
                        .entry(place)
                        .or_insert_with(|| (0, format!("{from}{pointer}")));
                    place.0 += count;
                },
            );
        }
        let Some(class) = table.class.as_deref() else {
            continue;
        };
        statements.push(Statement {
            subject: Subject::Record,
            predicate: RDF_TYPE,
            object: term::iri(class).into(),
        });
        statements.push(Statement {
            subject: Subject::Version,
            predicate: SPECIALIZATION_OF,
            object: term::iri(record.name.as_str()).into(),
        });
        if let Some(address) = &record.address {
            statements.push(Statement {
                subject: Subject::Record,
                predicate: SOURCE_URL,
                object: term::iri(address.as_str()).into(),
            });
        }

        // A version is named by its content: each statement one line, the version written as a
        // placeholder, the lines in order and each once.
        let unnamed = Names {
            record: &record.name,
            version: THIS_VERSION,
            arrival: "",
            document: &named,
            place: &record.place,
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
        let version = ni_name(hashed.as_bytes());
        let not_kept = |at: &crate::rule::Record, kept: &str| Finding {
            gap: VERSION_NOT_KEPT.to_owned(),
            record: at.selector.clone(),
            at: at.step.clone(),
            value: Some(term::iri(kept)),
        };
        if let Some(earlier) = kept.remove(record.name.as_str()) {
            if earlier.version <= version {
                findings.push(not_kept(record, &earlier.version));
                kept.insert(record.name.as_str(), earlier);
                continue;
            }
            findings.push(not_kept(earlier.record, &version));
            graph.replace_range(earlier.from..earlier.to, "");
            let cut = earlier.to - earlier.from;
            triples -= earlier.triples;
            written -= 1;
            for other in kept.values_mut().filter(|other| other.from >= earlier.to) {
                other.from -= cut;
                other.to -= cut;
            }
        }
        written += 1;
        let (from, triples_before) = (graph.len(), triples);

        let arrival = stable(&[&named, "arrival", &version, &record.selector]).to_string();
        let selector = stable(&[&named, "selector", &version, &record.place]).to_string();
        let names = Names {
            record: &record.name,
            version: &version,
            arrival: &arrival,
            document: &named,
            place: &record.place,
        };
        let others = statements
            .iter()
            .filter(|statement| !statement.is_content());
        for statement in others.chain(content.iter().map(|(_, statement)| *statement)) {
            statement.write(&names, &mut graph);
            triples += 1;
        }
        graph.push_str(&format!(
            "{arrival} <https://ns.cascadeprotocol.org/bridge/v1-draft#arrivedAs> <{version}> .\n\
             {arrival} <http://www.w3.org/ns/oa#hasSource> <{named}> .\n\
             {arrival} <http://www.w3.org/ns/prov#wasDerivedFrom> <{named}> .\n\
             {arrival} <http://www.w3.org/ns/prov#wasGeneratedBy> {import} .\n\
             {arrival} <http://www.w3.org/ns/oa#hasSelector> {selector} .\n"
        ));
        // A place in a JSON document is a JSON Pointer; in an XML document, XPath.
        let place = match namespaces {
            None => {
                graph.push_str(&format!(
                    "{selector} <{RDF_TYPE}> <http://www.w3.org/ns/oa#FragmentSelector> .\n\
                     {selector} <http://purl.org/dc/terms/conformsTo> <https://www.rfc-editor.org/rfc/rfc6901> .\n"
                ));
                triples += 8;
                record.place.clone()
            }
            Some(namespaces) => {
                graph.push_str(&format!(
                    "{selector} <{RDF_TYPE}> <http://www.w3.org/ns/oa#XPathSelector> .\n"
                ));
                triples += 7;
                xml::xpath(&record.place, namespaces)
            }
        };
        writeln!(
            graph,
            "{selector} <http://www.w3.org/1999/02/22-rdf-syntax-ns#value> {} .",
            term::text(place)
        )
        .expect("a String takes any text");
        let now = Kept {
            record,
            version,
            from,
            to: graph.len(),
            triples: triples - triples_before,
        };
        kept.insert(record.name.as_str(), now);
    }
    triples += described(adapter, &named, &import, &facts, &mut graph);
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
        graph,
        triples,
        findings,
        not_carried,
        records: written,
        not_built,
        timings,
    })
}

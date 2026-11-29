use crate::accounting::{gap_scheme, Accounting, Forms, Unmet};
use crate::annotation::{self, Record};
use crate::compiled::{Dataset, Shared};
use crate::error::{Error, ErrorKind, Explained, Result};
use crate::lift::{admitting, Admission, Lift, Paths, Reading, Unit};
use crate::load::{subject, value, Adapter};
use crate::measure::{Skip, Stage, StageTime, Stopwatch};
use crate::query::{Fallback, Form, Planned, Profile, Query};
use crate::rdf::FINDINGS_PREFIXES;
use crate::records::{self, Document, Release, Supplied};
use crate::resolver::Resolver;
use crate::survey::{Seen, Survey};
use crate::syntax::{Addresses, Respelling, Syntax};
use crate::terms::SCHEMA_ENCODING_FORMAT;
use crate::validate::json_schema::JsonSchema;
use crate::validate::xsd::Xsd;
use crate::validate::Schema;
use crate::vocabulary::Vocabulary;
use oxigraph::model::Quad;
use oxrdfio::{RdfFormat, RdfParser};
use std::collections::{BTreeMap, HashMap, HashSet};

struct Envelope {
    iri: String,
    admission: Admission,
    document_schema: Option<Box<dyn Schema>>,
    source_schema: Option<usize>,
    /// Where, from a record read in it, the records nested in it stand.
    nested: Option<String>,
}

pub(crate) struct Prepared {
    pub(crate) syntax: Syntax,
    unit: Option<String>,
    breaking: Vec<String>,
    mappings: Vec<Query>,
    findings_queries: Vec<Query>,
    document_table_queries: Vec<Query>,
    detect: Option<Query>,
    tables: Vec<Quad>,
    /// Every name the mappings give a namespace, the first binding of a name winning.
    pub(crate) prefixes: Vec<(String, String)>,
    pub(crate) findings_prefixes: Vec<(String, String)>,
    envelopes: Vec<Envelope>,
    source_schemas: SourceSchemas,
    source_schema: Option<usize>,
    vocabulary: Option<Vocabulary>,
    accounting: Option<Accounting>,
    /// By gap concept IRI, for a findings query's annotation that declares no severity.
    pub(crate) gap_severities: HashMap<String, String>,
    identifier: Option<String>,
    version: Option<String>,
    pub(crate) skipped: Vec<Skip>,
    pub(crate) loading: Vec<StageTime>,
}

/// Each schema a record may be validated against, compiled once however many name it.
#[derive(Default)]
struct SourceSchemas {
    compiled: Vec<Box<dyn Schema>>,
    by_iri: HashMap<String, usize>,
}

impl SourceSchemas {
    fn compiled(&mut self, iri: &str, syntax: Syntax, resolver: &dyn Resolver) -> Result<usize> {
        if let Some(&index) = self.by_iri.get(iri) {
            return Ok(index);
        }
        self.compiled.push(syntax.schema(iri, resolver)?);
        self.by_iri.insert(iri.to_owned(), self.compiled.len() - 1);
        Ok(self.compiled.len() - 1)
    }
}

impl Prepared {
    pub(crate) fn explanations(&self) -> Vec<Planned> {
        self.mappings
            .iter()
            .chain(&self.findings_queries)
            .chain(&self.document_table_queries)
            .chain(&self.detect)
            .map(Query::explained)
            .collect()
    }

    pub(crate) fn fallbacks(&self) -> Vec<Fallback> {
        self.mappings
            .iter()
            .chain(&self.findings_queries)
            .chain(&self.document_table_queries)
            .chain(&self.detect)
            .filter_map(Query::fallback)
            .collect()
    }

    /// The schema of the envelope a record was read in, else the adapter's.
    fn source_schema(&self, envelope: Option<usize>) -> Option<&dyn Schema> {
        envelope
            .and_then(|chosen| self.envelopes[chosen].source_schema)
            .or(self.source_schema)
            .map(|index| self.source_schemas.compiled[index].as_ref())
    }

    /// The adapter's own source schema, where it is a JSON Schema the adapter was loaded with.
    pub(crate) fn json_source_schema(&self) -> Option<&JsonSchema> {
        self.source_schema(None)?.json()
    }

    /// The adapter's own source schema, where it is an XML Schema the adapter was loaded with.
    pub(crate) fn xml_source_schema(&self) -> Option<&Xsd> {
        self.source_schema(None)?.xml()
    }

    fn named_envelope(&self, iri: &str) -> Result<usize> {
        self.envelopes
            .iter()
            .position(|envelope| envelope.iri == iri)
            .ok_or_else(|| Error::document(format!("the adapter declares no envelope {iri}")))
    }
}

pub(crate) struct Conversion {
    pub(crate) quads: Vec<Quad>,
    pub(crate) findings: Vec<Quad>,
    pub(crate) units: usize,
    pub(crate) detected: Option<bool>,
    pub(crate) unmet: Vec<Unmet>,
}

impl Conversion {
    pub(crate) fn annotations(&self) -> usize {
        annotation::annotations(&self.findings)
    }

    /// `quads` holds a triple constructed for every record once per record, the graph once.
    pub(crate) fn triples(&self) -> usize {
        self.quads.iter().collect::<HashSet<&Quad>>().len()
    }
}

/// Which findings a convert makes: the census, every other finding, both or neither;
/// and, with every other finding, whether it checks what the accounting says is owed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Asked {
    pub(crate) findings: bool,
    pub(crate) census: bool,
    pub(crate) owed: bool,
}

impl Asked {
    pub(crate) const ALL: Self = Self {
        findings: true,
        census: true,
        owed: true,
    };

    fn owing(self) -> bool {
        self.findings && self.owed
    }

    fn any(self) -> bool {
        self.findings || self.census
    }
}

pub(crate) struct Source<'a> {
    pub(crate) iri: &'a str,
    pub(crate) envelope: Option<&'a str>,
    pub(crate) bytes: &'a [u8],
    pub(crate) facts: Option<Supplied<'a>>,
}

pub(crate) fn prepare(adapter: &Adapter, resolver: &dyn Resolver) -> Result<Prepared> {
    prepared(adapter, resolver, &[], false).explained_by(ErrorKind::Adapter)
}

pub(crate) fn prepare_skipping(
    adapter: &Adapter,
    resolver: &dyn Resolver,
    skipping: &[Skip],
) -> Result<Prepared> {
    prepared(adapter, resolver, skipping, true).explained_by(ErrorKind::Adapter)
}

struct AdapterQueries {
    mappings: Vec<Query>,
    findings: Vec<Query>,
    document_table: Vec<Query>,
    detect: Option<Query>,
}

fn adapter_queries(
    adapter: &Adapter,
    resolver: &dyn Resolver,
    skipping_findings: bool,
) -> Result<AdapterQueries> {
    let mappings = queries(resolver, &adapter.mappings, "mapping")?;
    let findings = if skipping_findings {
        Vec::new()
    } else {
        queries(resolver, &adapter.findings_queries, "findings query")?
    };
    let document_table = queries(
        resolver,
        &adapter.document_table_queries,
        "document table query",
    )?;
    let detect = adapter
        .detect_query
        .as_deref()
        .map(|iri| Query::read(resolver, iri, Form::Ask, "detect query"))
        .transpose()?;
    Ok(AdapterQueries {
        mappings,
        findings,
        document_table,
        detect,
    })
}

struct Schemas {
    source_schemas: SourceSchemas,
    source_schema: Option<usize>,
    envelopes: Vec<Envelope>,
}

fn schemas(
    adapter: &Adapter,
    syntax: Syntax,
    resolver: &dyn Resolver,
    compiling: bool,
) -> Result<Schemas> {
    let mut source_schemas = SourceSchemas::default();
    let source_schema = adapter
        .source_schema
        .as_deref()
        .filter(|_| compiling)
        .map(|iri| source_schemas.compiled(iri, syntax, resolver))
        .transpose()?;
    let envelopes = envelopes(adapter, syntax, resolver, compiling, &mut source_schemas)?;
    Ok(Schemas {
        source_schemas,
        source_schema,
        envelopes,
    })
}

fn prepared(
    adapter: &Adapter,
    resolver: &dyn Resolver,
    skipping: &[Skip],
    timed: bool,
) -> Result<Prepared> {
    if adapter.mappings.is_empty() {
        return Err(Error::adapter("the adapter names no bridge:mapping"));
    }
    let skips = |skip: Skip| skipping.contains(&skip);
    let clock = Stopwatch::new(timed);
    let syntax = Syntax::of(adapter.source_media_type.as_deref())?;
    let unit = syntax.records(adapter)?;
    let tables = clock.during(Stage::LoadTables, || tables(adapter, resolver))?;
    let queries = clock.during(Stage::LoadQueries, || {
        adapter_queries(adapter, resolver, skips(Skip::Findings))
    })?;
    let schemas = clock.during(Stage::LoadSchemas, || {
        schemas(adapter, syntax, resolver, !skips(Skip::Schema))
    })?;
    let (scheme, gap_prefixes) = adapter
        .gap_scheme
        .as_deref()
        .map(|iri| gap_scheme(resolver, iri))
        .transpose()?
        .unwrap_or_default();
    let prefixes = prefixes(&queries.mappings);
    let findings_prefixes = findings_prefixes(gap_prefixes);
    let gap_severities = scheme
        .iter()
        .filter_map(|(concept, gap)| Some((concept.clone(), gap.severity.clone()?)))
        .collect();
    let vocabulary = if skips(Skip::Shapes) {
        None
    } else {
        clock.during(Stage::LoadVocabulary, || {
            Vocabulary::read(&adapter.vocabulary_files, resolver)
        })?
    };
    let accounting = adapter
        .source_accounting
        .as_deref()
        .map(|iri| Accounting::read(resolver, iri, &scheme, &Forms::declared(&adapter.envelopes)))
        .transpose()?;
    let mut skipped = skipping.to_vec();
    skipped.sort();
    skipped.dedup();
    Ok(Prepared {
        syntax,
        unit,
        breaking: adapter.element_names_breaking_text.clone(),
        mappings: queries.mappings,
        findings_queries: queries.findings,
        document_table_queries: queries.document_table,
        detect: queries.detect,
        tables,
        prefixes,
        findings_prefixes,
        envelopes: schemas.envelopes,
        source_schemas: schemas.source_schemas,
        source_schema: schemas.source_schema,
        vocabulary,
        accounting,
        gap_severities,
        identifier: adapter.identifier.clone(),
        version: adapter.version.clone(),
        skipped,
        loading: clock.times(),
    })
}

fn tables(adapter: &Adapter, resolver: &dyn Resolver) -> Result<Vec<Quad>> {
    let mut tables = Vec::new();
    for iri in &adapter.tables {
        let format = value(&adapter.graph, &subject(iri)?, SCHEMA_ENCODING_FORMAT)?;
        if format.as_deref() != Some("text/turtle") {
            return Err(Error::adapter(format!(
                "table {iri} is {}; this Bridge loads text/turtle tables",
                format.as_deref().unwrap_or("undeclared")
            )));
        }
        let bytes = resolver.read(iri)?;
        for quad in RdfParser::from_format(RdfFormat::Turtle)
            .with_base_iri(iri)?
            .rename_blank_nodes()
            .for_slice(&bytes)
        {
            tables.push(quad.map_err(|e| Error::adapter(format!("{iri}: {e}")))?);
        }
    }
    Ok(tables)
}

fn queries(resolver: &dyn Resolver, iris: &[String], what: &str) -> Result<Vec<Query>> {
    iris.iter()
        .map(|iri| Query::read(resolver, iri, Form::Construct, what))
        .collect()
}

fn envelopes(
    adapter: &Adapter,
    syntax: Syntax,
    resolver: &dyn Resolver,
    compiling: bool,
    source_schemas: &mut SourceSchemas,
) -> Result<Vec<Envelope>> {
    let mut envelopes = Vec::new();
    for envelope in &adapter.envelopes {
        envelopes.push(Envelope {
            iri: envelope.iri.clone(),
            admission: syntax.admission(envelope)?,
            document_schema: envelope
                .document_schema
                .as_deref()
                .filter(|_| compiling)
                .map(|iri| syntax.schema(iri, resolver))
                .transpose()?,
            source_schema: envelope
                .source_schema
                .as_deref()
                .filter(|_| compiling)
                .map(|iri| source_schemas.compiled(iri, syntax, resolver))
                .transpose()?,
            nested: envelope
                .path_of_contained_content_below_content
                .as_deref()
                .map(|contained| {
                    format!(
                        "{}{contained}",
                        envelope.path_of_content_in_record.as_deref().unwrap_or("")
                    )
                }),
        });
    }
    Ok(envelopes)
}

fn prefixes(mappings: &[Query]) -> Vec<(String, String)> {
    let mut prefixes: Vec<(String, String)> = Vec::new();
    for (name, namespace) in mappings.iter().flat_map(|m| m.prefixes.iter()) {
        if !prefixes.iter().any(|(taken, _)| taken == name) {
            prefixes.push((name.clone(), namespace.clone()));
        }
    }
    prefixes
}

fn findings_prefixes(gap_prefixes: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut findings_prefixes: Vec<(String, String)> = FINDINGS_PREFIXES
        .iter()
        .map(|(name, namespace)| ((*name).to_owned(), (*namespace).to_owned()))
        .collect();
    for (name, namespace) in gap_prefixes {
        if !findings_prefixes
            .iter()
            .any(|(taken, bound)| *taken == name || *bound == namespace)
        {
            findings_prefixes.push((name, namespace));
        }
    }
    findings_prefixes
}

fn reading<'a>(prepared: &'a Prepared, named: Option<usize>) -> Reading<'a> {
    Reading {
        element: prepared.unit.as_deref(),
        breaking: &prepared.breaking,
        envelopes: prepared
            .envelopes
            .iter()
            .map(|envelope| &envelope.admission)
            .collect(),
        named,
    }
}

pub(crate) fn accepts(prepared: &Prepared, source: Source<'_>) -> Result<bool> {
    let Some(detect) = &prepared.detect else {
        return Err(Error::adapter("the adapter names no bridge:detectQuery"));
    };
    let named = source
        .envelope
        .map(|iri| prepared.named_envelope(iri))
        .transpose()?;
    let syntax = prepared.syntax;
    let text = syntax
        .decode(source.bytes)
        .explained_by(ErrorKind::Document)?;
    let reading = reading(prepared, named);
    let mut lift = syntax
        .lift(&text, &reading, Paths::Dropped)
        .explained_by(ErrorKind::Document)?;
    while lift
        .next_unit()
        .explained_by(ErrorKind::Document)?
        .is_some()
    {}
    detected(detect, lift, &Profile::default())
}

/// What one document's records hold at each path, by the record kind it stands in.
struct Surveyed {
    records: usize,
    found: BTreeMap<(Option<String>, String), usize>,
}

/// Why a document that parsed, or did not, holds no record.
fn why_no_record(
    prepared: &Prepared,
    reading: &Reading<'_>,
    lift: &dyn Lift,
    named: Option<usize>,
) -> &'static str {
    if named.is_some() {
        "the envelope it was read in finds no record in it"
    } else if !lift.has_document_element() {
        match prepared.syntax {
            Syntax::Xml => "it is not XML, the syntax this adapter reads",
            Syntax::Json => "it is not JSON, the syntax this adapter reads",
        }
    } else if reading.envelopes.is_empty() {
        "it parses, and holds no record the adapter reads"
    } else if admitting(lift, reading).is_none() {
        "it parses, and no envelope of this adapter accepts it"
    } else {
        "it parses, an envelope accepts it, and it holds no record"
    }
}

/// What one document's records hold at each path, by the record kind it stands in, how many
/// records it has, and, where it has none, why: an `Err` is the document's own fault.
fn surveyed_paths(
    prepared: &Prepared,
    source: &Source<'_>,
    named: Option<usize>,
) -> Result<std::result::Result<Surveyed, String>> {
    if source.bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(Err("the file is empty".to_owned()));
    }
    let syntax = prepared.syntax;
    let text = syntax
        .decode(source.bytes)
        .explained_by(ErrorKind::Document)?;
    let reading = reading(prepared, named);
    let mut lift = syntax
        .lift(&text, &reading, Paths::surveyed())
        .explained_by(ErrorKind::Document)?;
    let mut records = 0;
    let mut found = BTreeMap::new();
    while let Some(unit) = lift.next_unit().explained_by(ErrorKind::Document)? {
        records += 1;
        for occurrence in unit.occurrences() {
            *found
                .entry((occurrence.kind.clone(), occurrence.path.clone()))
                .or_insert(0) += occurrence.count;
        }
    }
    if records == 0 {
        return Ok(Err(
            why_no_record(prepared, &reading, lift.as_ref(), named).to_owned()
        ));
    }
    Ok(Ok(Surveyed { records, found }))
}

/// The envelope a survey is asked to read every document in, if any, once it is known that the
/// adapter can be surveyed at all: it names an accounting, and the envelope is one of its own.
pub(crate) fn refuse_survey(prepared: &Prepared, envelope: Option<&str>) -> Result<Option<usize>> {
    if prepared.accounting.is_none() {
        return Err(Error::adapter(
            "the adapter names no bridge:sourceAccounting, which a survey reads each path against",
        ));
    }
    envelope
        .map(|iri| prepared.named_envelope(iri))
        .transpose()
        .map_err(|refused| Error::adapter(refused.to_string()))
}

/// Adds the document to `into`, or lists it there as not read; an error is one that ends the
/// survey, whichever document it was asked of.
pub(crate) fn survey(
    prepared: &Prepared,
    source: Source<'_>,
    name: &str,
    into: &mut Survey,
) -> Result<()> {
    let named = refuse_survey(prepared, source.envelope)?;
    let accounting = prepared
        .accounting
        .as_ref()
        .expect("refuse_survey found an accounting");
    if prepared
        .envelopes
        .iter()
        .any(|envelope| envelope.admission.unread_kind_path.is_some())
    {
        into.note(
            "record kinds are read for JSON envelopes only; the kind path an XML envelope of this adapter declares is not read, so every record is one kind",
        );
    }
    match surveyed_paths(prepared, &source, named) {
        Ok(Ok(Surveyed { records, found })) => into.read(
            records,
            found.into_iter().map(|((kind, path), occurrences)| {
                let (place, form) = accounting.forms.place_of(&path);
                Seen {
                    decision: accounting.decision_for(&path),
                    place: place.to_owned(),
                    form,
                    kind,
                    occurrences,
                }
            }),
            &accounting.prefixes,
        ),
        Ok(Err(why)) => into.not_read(name, &why),
        Err(refused) => into.not_read(
            name,
            &match prepared.syntax {
                Syntax::Xml => format!("it is not XML, the syntax this adapter reads: {refused}"),
                Syntax::Json => {
                    format!("it is not JSON, the syntax this adapter reads: {refused}")
                }
            },
        ),
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn convert(prepared: &Prepared, source: Source<'_>) -> Result<Conversion> {
    convert_with(prepared, source, &Profile::default(), Asked::ALL)
}

pub(crate) fn convert_with(
    prepared: &Prepared,
    source: Source<'_>,
    profile: &Profile,
    asked: Asked,
) -> Result<Conversion> {
    let named = source
        .envelope
        .map(|iri| prepared.named_envelope(iri))
        .transpose()?;
    let syntax = prepared.syntax;
    let text = syntax
        .decode(source.bytes)
        .explained_by(ErrorKind::Document)?;
    let paths = prepared
        .accounting
        .as_ref()
        .filter(|_| asked.any())
        .map_or(Paths::Dropped, |accounting| accounting.paths(asked.owing()));
    let reading = reading(prepared, named);
    let arrived_in = Document::new(source.bytes, source.facts).explained_by(ErrorKind::Facts)?;

    let table = document_table(prepared, &text, &reading, &arrived_in, profile)
        .explained_by(ErrorKind::Document)?;
    let arrived_in = arrived_in.with_table(table);
    let shared = shared(prepared, &arrived_in);
    let mut lift =
        lifting(prepared, &text, &reading, paths, profile).explained_by(ErrorKind::Document)?;
    let followed = syntax.addresses();
    let spelling = syntax.respelling(&text);
    let mut conversion = Conversion {
        quads: Vec::new(),
        findings: Vec::new(),
        units: 0,
        detected: None,
        unmet: Vec::new(),
    };
    while let Some(unit) = profile
        .during(Stage::Lift, || lift.next_unit())
        .explained_by(ErrorKind::Document)?
    {
        conversion.units += 1;
        // A record was read, so the document root was: no envelope is needed yet.
        let document = lift.document_selector(None);
        let envelope = admitting(lift.as_ref(), &reading);
        let schema = prepared.source_schema(envelope);
        let nested = envelope.and_then(|chosen| prepared.envelopes[chosen].nested.as_deref());
        let (produced, findings, unmet) = unit_converted(
            prepared,
            schema,
            source.iri,
            &document,
            &unit,
            nested,
            followed.as_ref(),
            spelling.as_ref(),
            &arrived_in,
            &shared,
            profile,
            asked,
        )?;
        conversion.quads.extend(produced);
        conversion.findings.extend(findings);
        conversion.unmet.extend(unmet);
    }
    conversion.quads.extend(arrived_in.described(
        &Release {
            label: prepared.identifier.as_deref(),
            version: prepared.version.as_deref(),
        },
        &Release {
            label: Some(crate::library::NAME),
            version: Some(env!("CARGO_PKG_VERSION")),
        },
    ));
    if asked.findings {
        let envelope = admitting(lift.as_ref(), &reading).map(|chosen| &prepared.envelopes[chosen]);
        conversion.findings.extend(
            document_findings(
                prepared,
                envelope,
                source.iri,
                lift.as_ref(),
                &text,
                profile,
            )
            .explained_by(ErrorKind::Document)?,
        );
    }
    conversion.detected = prepared
        .detect
        .as_ref()
        .map(|detect| detected(detect, lift, profile))
        .transpose()?;
    within_budgets(conversion, profile)
}

fn within_budgets(conversion: Conversion, profile: &Profile) -> Result<Conversion> {
    match profile.watch.outgrown_by_its_end() {
        Some(outgrown) => Err(outgrown),
        None => Ok(conversion),
    }
}

#[allow(clippy::too_many_arguments)]
fn unit_converted(
    prepared: &Prepared,
    schema: Option<&dyn Schema>,
    iri: &str,
    document: &str,
    unit: &Unit,
    nested: Option<&str>,
    followed: &dyn Addresses,
    spelling: &dyn Respelling,
    arrived_in: &Document,
    shared: &Shared,
    profile: &Profile,
    asked: Asked,
) -> Result<(Vec<Quad>, Vec<Quad>, Vec<Unmet>)> {
    let selector = unit.selector();
    let selector_type = prepared.syntax.selector_type();
    let record = Record {
        source: iri,
        selector: &selector,
        selector_type,
    };
    let mut findings = if asked.findings {
        validated(schema, &record, &unit.text, profile)?
    } else {
        Vec::new()
    };
    if let Some(accounting) = prepared.accounting.as_ref().filter(|_| asked.any()) {
        findings.extend(profile.during(Stage::Accounting, || {
            accounting.findings(&record, unit, asked)
        })?);
    }
    fill(unit, &selector, profile)?;
    let data = Dataset::over(&unit.store, shared);
    let versioned = profile.during(Stage::Records, || {
        records::versioned(mapped(prepared, &data, profile)?)
    })?;
    for dropped in versioned.dropped.iter().filter(|_| asked.findings) {
        findings.extend(annotation::not_kept(
            &record,
            dropped.selector.as_deref(),
            &dropped.kept,
        )?);
    }
    let produced = profile.during(Stage::Records, || {
        arrived_in.arrived(versioned, &selector, selector_type, &data)
    })?;
    if !asked.findings {
        return Ok((produced, findings, Vec::new()));
    }
    if let Some(vocabulary) = &prepared.vocabulary {
        findings.extend(profile.during(Stage::OutputValidation, || {
            vocabulary.findings(&record, &produced)
        })?);
    }
    let queried = queried(prepared, &record, &data, profile)?;
    let document = Record {
        source: iri,
        selector: document,
        selector_type,
    };
    let unresolved = profile.during(Stage::UnresolvedAddresses, || {
        followed.unresolved(&document, &unit.text, &queried)
    })?;
    findings.extend(queried);
    findings.extend(unresolved);
    let unmet = match prepared.accounting.as_ref().filter(|_| asked.owing()) {
        Some(accounting) => profile.during(Stage::Accounting, || {
            let nested = nested.map(|nested| format!("{selector}{nested}"));
            accounting.unmet(
                &record,
                unit,
                nested.as_deref(),
                &produced,
                &findings,
                spelling,
                prepared.syntax,
            )
        }),
        None => Vec::new(),
    };
    Ok((produced, findings, unmet))
}

fn validated(
    schema: Option<&dyn Schema>,
    record: &Record<'_>,
    text: &str,
    profile: &Profile,
) -> Result<Vec<Quad>> {
    let mut findings = Vec::new();
    let Some(schema) = schema else {
        return Ok(findings);
    };
    profile.during(Stage::SourceValidation, || {
        for broken in schema.errors(text)? {
            findings.extend(annotation::violation(
                record,
                broken.body(),
                broken.within(),
            )?);
        }
        Ok(findings)
    })
}

fn shared(prepared: &Prepared, arrived_in: &Document) -> Shared {
    let mut quads = arrived_in.dataset();
    quads.extend(prepared.tables.iter().cloned());
    Shared::new(quads)
}

fn fill(unit: &Unit, selector: &str, profile: &Profile) -> Result<()> {
    profile.during(Stage::Dataset, || {
        unit.store.insert(&Document::record(selector))?;
        Ok(())
    })
}

fn mapped(prepared: &Prepared, data: &Dataset<'_>, profile: &Profile) -> Result<Vec<Quad>> {
    profile.during(Stage::Mapping, || {
        let mut produced = Vec::new();
        for mapping in &prepared.mappings {
            produced.extend(mapping.graph(data, profile)?);
        }
        Ok(produced)
    })
}

fn document_table(
    prepared: &Prepared,
    text: &str,
    reading: &Reading<'_>,
    arrived_in: &Document,
    profile: &Profile,
) -> Result<Vec<Quad>> {
    let mut table = Vec::new();
    if prepared.document_table_queries.is_empty() {
        return Ok(table);
    }
    let shared = shared(prepared, arrived_in);
    profile.during(Stage::DocumentTable, || {
        let mut lift = lifting(prepared, text, reading, Paths::Dropped, profile)?;
        while let Some(unit) = profile.during(Stage::Lift, || lift.next_unit())? {
            fill(&unit, &unit.selector(), profile)?;
            let data = Dataset::over(&unit.store, &shared);
            for query in &prepared.document_table_queries {
                table.extend(query.graph(&data, profile)?);
            }
        }
        Ok(table)
    })
}

fn lifting<'a>(
    prepared: &Prepared,
    text: &'a str,
    reading: &Reading<'_>,
    paths: Paths,
    profile: &Profile,
) -> Result<Box<dyn Lift + 'a>> {
    profile.during(Stage::Lift, || prepared.syntax.lift(text, reading, paths))
}

fn queried(
    prepared: &Prepared,
    record: &Record<'_>,
    data: &Dataset<'_>,
    profile: &Profile,
) -> Result<Vec<Quad>> {
    profile.during(Stage::Findings, || {
        let mut findings = Vec::new();
        for findings_query in &prepared.findings_queries {
            let constructed = findings_query.graph(data, profile)?;
            findings.extend(annotation::about(
                record,
                &findings_query.iri,
                constructed,
                &prepared.gap_severities,
            )?);
        }
        Ok(findings)
    })
}

/// This Bridge wrote these addresses, so they are not followed as an adapter's are.
fn document_findings(
    prepared: &Prepared,
    envelope: Option<&Envelope>,
    iri: &str,
    lift: &dyn Lift,
    text: &str,
    profile: &Profile,
) -> Result<Vec<Quad>> {
    let Some((envelope, schema)) =
        envelope.and_then(|envelope| Some((envelope, envelope.document_schema.as_deref()?)))
    else {
        return Ok(Vec::new());
    };
    let selector = lift.document_selector(envelope.admission.root.as_deref());
    let record = Record {
        source: iri,
        selector: &selector,
        selector_type: prepared.syntax.selector_type(),
    };
    validated(Some(schema), &record, text, profile)
}

fn detected(detect: &Query, lift: Box<dyn Lift + '_>, profile: &Profile) -> Result<bool> {
    let skeleton = profile
        .during(Stage::Lift, || lift.into_skeleton())
        .explained_by(ErrorKind::Document)?;
    profile.during(Stage::Detect, || {
        detect.ask(&skeleton, "detect query", profile)
    })
}

#[cfg(test)]
mod adapter_files;
#[cfg(test)]
mod address;
#[cfg(test)]
mod declared_forms;
#[cfg(test)]
mod entry_gaps;
#[cfg(test)]
mod fetching;
#[cfg(test)]
mod finding_bodies;
#[cfg(test)]
mod findings;
#[cfg(test)]
mod json_source;
#[cfg(test)]
mod lookup_misses;
#[cfg(test)]
mod output_validation;
#[cfg(test)]
mod selector;
#[cfg(test)]
mod skips;
#[cfg(test)]
mod source_accounting;
#[cfg(test)]
mod surveying;
#[cfg(test)]
mod validation;
#[cfg(test)]
mod tests {
    use super::{prepare, within_budgets};
    use crate::budget::Budgets;
    use crate::compiled::Executor;
    use crate::error::ErrorKind;
    use crate::fixtures::tiny;
    use crate::fixtures::Fixture;
    use crate::load::load_adapter;
    use crate::query::Profile;
    use crate::resolver::Resolver;
    use crate::Result;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::time::Duration;

    struct Counting {
        directory: Fixture,
        reads: RefCell<BTreeMap<String, usize>>,
    }

    impl Counting {
        fn count(&self, iri: &str) {
            *self.reads.borrow_mut().entry(iri.to_owned()).or_default() += 1;
        }
    }

    impl Resolver for Counting {
        fn root(&self) -> &str {
            self.directory.root()
        }

        fn vocabularies(&self) -> Option<&str> {
            self.directory.vocabularies()
        }

        fn read(&self, iri: &str) -> Result<Vec<u8>> {
            self.count(iri);
            self.directory.read(iri)
        }

        fn read_vocabulary(&self, iri: &str) -> Result<Vec<u8>> {
            self.count(iri);
            self.directory.read_vocabulary(iri)
        }
    }

    fn nothing_converted() -> super::Conversion {
        super::Conversion {
            quads: Vec::new(),
            findings: Vec::new(),
            units: 0,
            detected: None,
            unmet: Vec::new(),
        }
    }

    /// Stopping a convert at its budgets · Budgets, ConvertOptions, Loaded::convert_with()
    mod stopping_a_convert_at_its_budgets {
        use super::*;

        mod given_a_time_budget {
            use super::*;

            #[test]
            fn stops_a_convert_past_its_time_budget_even_when_no_query_is_left_to_notice() {
                let spent = Profile::new(
                    Executor::Compiled,
                    false,
                    Budgets {
                        time: Duration::ZERO,
                        ..Budgets::default()
                    },
                );
                let stopped = within_budgets(nothing_converted(), &spent).err();
                assert_eq!(
                    stopped
                        .as_ref()
                        .map(|error| (error.kind(), error.message())),
                    Some((
                        &ErrorKind::Bridge,
                        "the convert outgrew its time budget of 0ns"
                    ))
                );
                assert!(within_budgets(nothing_converted(), &Profile::default()).is_ok());
            }
        }
    }

    /// Workings no caller sees · crates/bridge/src
    mod workings_no_caller_sees {
        use super::*;

        /// `prepare()`
        mod prepare {
            use super::*;

            #[test]
            fn reads_each_query_of_the_adapter_once_per_prepare() {
                let adapter = load_adapter(&tiny()).expect("adapter");
                let counting = Counting {
                    directory: tiny(),
                    reads: RefCell::default(),
                };
                prepare(&adapter, &counting).expect("prepared");
                let reads = counting.reads.into_inner();
                let queries: Vec<&String> = adapter
                    .mappings
                    .iter()
                    .chain(&adapter.findings_queries)
                    .chain(&adapter.document_table_queries)
                    .chain(&adapter.detect_query)
                    .collect();
                assert!(!adapter.findings_queries.is_empty() && adapter.detect_query.is_some());
                let misread: Vec<(&String, usize)> = queries
                    .into_iter()
                    .map(|query| (query, reads.get(query).copied().unwrap_or_default()))
                    .filter(|(_, times)| *times != 1)
                    .collect();
                assert_eq!(misread, Vec::<(&String, usize)>::new());
            }
        }
    }
}

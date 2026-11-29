use crate::budget::Budgets;
use crate::carried::{Carried, CoverageRow, NotCarried};
use crate::earl::{earl_report, ReportSubject};
use crate::error::{Error, ErrorKind, Explained, Result};
use crate::finding_rows;
use crate::harness::{run_manifest_noting_fallbacks, RunOptions, OFFERED_PROFILES};
use crate::json;
use crate::load::{self, adapter_of, instances, load_adapter, CRATE};
use crate::measure::{Skip, Stage, StageTime};
use crate::query::Profile;
use crate::rdf::{serialise, serialise_at};
use crate::records::Supplied;
use crate::resolver::{key, Maps};
use crate::run::{self, prepare, prepare_skipping, Asked, Prepared, Source};
use crate::survey::Survey;
use crate::syntax::Syntax;
use crate::terms::{
    BRIDGE_ADAPTER, BRIDGE_CASCADE_VOCABULARY_REPOSITORY, BRIDGE_CRATE_FILE, BRIDGE_ENVELOPE,
    BRIDGE_LOAD_FILE, BRIDGE_SOURCE_MEDIA_TYPE, BRIDGE_TEST_MANIFEST, BRIDGE_VOCABULARY_FILE,
    RDF_TYPE, SCHEMA_IDENTIFIER, SCHEMA_MEDIA_OBJECT, SCHEMA_VERSION,
};
use crate::vocabulary::{require_vocabularies, unvalidated_output};
use oxrdf::{GraphName, Literal, NamedNode, NamedOrBlankNode, Quad, Term, TermRef};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
// std's clock panics on wasm32-unknown-unknown, where this one asks the host.
use web_time::Instant;

pub use crate::compiled::Executor;
pub use crate::harness::Outcome;
pub use crate::query::{Fallback, Planned, QueryProfile};
pub use crate::rdf::GraphFormat as Format;

pub const NAME: &str = "Cascade Bridge for Rust";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const BRIDGE: &str = "https://ns.cascadeprotocol.org/bridge/v1-draft#";

/// Each file by its path, as the crate or a `bridge:vocabularyFile` writes it.
pub type Files = BTreeMap<String, Vec<u8>>;

/// A map of files and the IRI its paths resolve against, ending in "/".
#[derive(Clone, Copy)]
pub struct Named<'a> {
    pub iri: &'a str,
    pub files: &'a Files,
}

#[derive(Clone, Copy)]
pub struct Facts<'a> {
    pub iri: &'a str,
    pub bytes: &'a [u8],
}

#[derive(Clone, Copy)]
pub struct Document<'a> {
    pub iri: &'a str,
    pub bytes: &'a [u8],
    pub envelope: Option<&'a str>,
    pub facts: Option<Facts<'a>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    /// The crate's root entity.
    pub iri: String,
    pub identifier: Option<String>,
    pub version: Option<String>,
    pub source_media_type: Option<String>,
    pub envelopes: Vec<String>,
    pub load_files: Vec<String>,
    pub crate_files: Vec<String>,
    pub vocabulary_repository: Option<String>,
    pub vocabulary_files: Vec<String>,
}

pub fn describe(adapter_iri: &str, metadata: &[u8]) -> Result<Description> {
    let adapter = adapter_of(metadata, adapter_iri)?;
    let named_by = |subject: &str| -> Vec<String> {
        let Ok(subject) = NamedNode::new(subject) else {
            return Vec::new();
        };
        adapter
            .graph
            .triples_for_subject(subject.as_ref())
            .filter(|triple| {
                triple.predicate.as_str().starts_with(BRIDGE)
                    && triple.predicate.as_str() != BRIDGE_TEST_MANIFEST
            })
            .filter_map(|triple| match triple.object {
                TermRef::NamedNode(node) => key(adapter_iri, node.as_str()),
                _ => None,
            })
            .collect()
    };
    let mut load_files: BTreeSet<String> = std::iter::once(adapter.root.as_str())
        .chain(
            adapter
                .envelopes
                .iter()
                .map(|envelope| envelope.iri.as_str()),
        )
        .flat_map(named_by)
        .collect();
    load_files.insert(CRATE.to_owned());
    let mut crate_files: BTreeSet<String> = instances(&adapter.graph, SCHEMA_MEDIA_OBJECT)?
        .into_iter()
        .filter_map(|file| match file {
            NamedOrBlankNode::NamedNode(node) => key(adapter_iri, node.as_str()),
            NamedOrBlankNode::BlankNode(_) => None,
        })
        .collect();
    crate_files.insert(CRATE.to_owned());
    Ok(Description {
        iri: adapter.root,
        identifier: adapter.identifier,
        version: adapter.version,
        source_media_type: adapter.source_media_type,
        envelopes: adapter
            .envelopes
            .into_iter()
            .map(|envelope| envelope.iri)
            .collect(),
        load_files: load_files.into_iter().collect(),
        crate_files: crate_files.into_iter().collect(),
        vocabulary_repository: adapter.cascade_vocabulary_repository,
        vocabulary_files: adapter.vocabulary_files,
    })
}

impl Description {
    pub fn graph(&self, format: Format) -> Result<Vec<u8>> {
        let prefixes = [
            ("schema", "http://schema.org/"),
            ("bridge", "https://ns.cascadeprotocol.org/bridge/v1-draft#"),
        ]
        .map(|(name, namespace)| (name.to_owned(), namespace.to_owned()));
        Ok(serialise(&described(self)?, format, &prefixes)?.into_bytes())
    }
}

/// What `describe` read, as the graph the specification's library cases compare.
fn described(description: &Description) -> Result<Vec<Quad>> {
    let adapter = NamedOrBlankNode::from(NamedNode::new(&description.iri)?);
    let literal = |value: &String| Term::from(Literal::new_simple_literal(value));
    let mut said: Vec<(&str, Term)> = vec![(RDF_TYPE, NamedNode::new(BRIDGE_ADAPTER)?.into())];
    if let Some(identifier) = &description.identifier {
        said.push((SCHEMA_IDENTIFIER, literal(identifier)));
    }
    if let Some(version) = &description.version {
        said.push((SCHEMA_VERSION, literal(version)));
    }
    if let Some(media_type) = &description.source_media_type {
        said.push((BRIDGE_SOURCE_MEDIA_TYPE, literal(media_type)));
    }
    for envelope in &description.envelopes {
        said.push((BRIDGE_ENVELOPE, NamedNode::new(envelope)?.into()));
    }
    if let Some(repository) = &description.vocabulary_repository {
        said.push((
            BRIDGE_CASCADE_VOCABULARY_REPOSITORY,
            NamedNode::new(repository)?.into(),
        ));
    }
    for file in &description.vocabulary_files {
        said.push((BRIDGE_VOCABULARY_FILE, literal(file)));
    }
    for file in &description.load_files {
        said.push((BRIDGE_LOAD_FILE, literal(file)));
    }
    for file in &description.crate_files {
        said.push((BRIDGE_CRATE_FILE, literal(file)));
    }
    said.into_iter()
        .map(|(predicate, object)| {
            Ok(Quad::new(
                adapter.clone(),
                NamedNode::new(predicate)?,
                object,
                GraphName::DefaultGraph,
            ))
        })
        .collect()
}

pub struct Loaded {
    adapter: load::Adapter,
    prepared: Prepared,
    carried: Option<Carried>,
    unvalidated: Option<String>,
}

pub fn load(adapter: Named<'_>, vocabulary: Option<Named<'_>>) -> Result<Loaded> {
    loaded_by(adapter, vocabulary, |adapter, maps| prepare(adapter, maps))
}

/// For measuring only: an adapter that leaves out what it is told to skip, for its
/// whole life, and times its loading (`Loaded::load_stages`). What it converts says so,
/// and is not a validated conversion.
pub fn load_skipping(
    adapter: Named<'_>,
    vocabulary: Option<Named<'_>>,
    skipping: &[Skip],
) -> Result<Loaded> {
    loaded_by(adapter, vocabulary, |adapter, maps| {
        prepare_skipping(adapter, maps, skipping)
    })
}

fn loaded_by(
    adapter: Named<'_>,
    vocabulary: Option<Named<'_>>,
    preparing: impl FnOnce(&load::Adapter, &Maps<'_>) -> Result<Prepared>,
) -> Result<Loaded> {
    let maps = Maps {
        adapter,
        vocabulary,
    };
    let loaded = load_adapter(&maps)?;
    let unoffered: Vec<&str> = loaded
        .required_profiles
        .iter()
        .map(String::as_str)
        .filter(|profile| !OFFERED_PROFILES.contains(profile))
        .collect();
    if !unoffered.is_empty() {
        return Err(Error::adapter(format!(
            "the adapter requires {}, which this Bridge does not offer",
            unoffered.join(", ")
        )));
    }
    let prepared = preparing(&loaded, &maps)?;
    let carried = loaded
        .carried_fields
        .as_deref()
        .map(|iri| {
            Carried::read(
                &maps,
                iri,
                &loaded.paths_of_type_id_below_node,
                prepared.json_source_schema(),
            )
        })
        .transpose()?;
    Ok(Loaded {
        carried,
        unvalidated: unvalidated_output(&loaded, &maps),
        adapter: loaded,
        prepared,
    })
}

impl Loaded {
    /// The crate's root entity.
    pub fn iri(&self) -> &str {
        &self.adapter.root
    }

    pub fn identifier(&self) -> Option<&str> {
        self.adapter.identifier.as_deref()
    }

    pub fn load_stages(&self) -> &[StageTime] {
        &self.prepared.loading
    }

    /// For debugging and measuring: each query of the adapter as the compiler plans it.
    pub fn explain(&self) -> Vec<Planned> {
        self.prepared.explanations()
    }

    pub fn accepts(&self, document: &Document<'_>) -> Result<bool> {
        run::accepts(&self.prepared, source(document))
    }

    /// What the adapter's list of carried fields does not cover of its source schema; it reads
    /// no document.
    pub fn coverage(&self) -> Result<Vec<CoverageRow>> {
        let Some(carried) = &self.carried else {
            return Err(Error::adapter(
                "the adapter names no list of carried fields (bridge:carriedFields)",
            ));
        };
        if self.adapter.source_schema.is_none() {
            return Err(Error::adapter(
                "the adapter names no source schema (bridge:sourceSchema)",
            ));
        }
        let unloaded = || Error::adapter("the adapter was loaded without its source schema");
        if self.prepared.syntax == Syntax::Xml {
            let xsd = self.prepared.xml_source_schema().ok_or_else(unloaded)?;
            return Ok(carried.coverage(carried.xml_types(xsd)));
        }
        Ok(carried.coverage(carried.types().ok_or_else(unloaded)?))
    }

    pub fn convert(&self, document: &Document<'_>) -> Result<Conversion> {
        self.convert_with(document, ConvertOptions::default())
    }

    /// Refuses a survey that could not be made of any document: the adapter names no list of
    /// carried fields, or no schema to read the types of its nodes from. A host asks it before
    /// the first document, so a folder with none to read is refused as one with many.
    pub fn check_survey(&self) -> Result<()> {
        self.counting(true)
            .map(|_| ())
            .ok_or_else(|| match self.carried {
                None => Error::adapter("the adapter names no list of carried fields (bridge:carriedFields), which a survey counts against"),
                Some(_) => Error::adapter("the adapter has no schema to read the types of its nodes from"),
            })
    }

    /// Counts what the document holds that the adapter's list does not carry, as `convert` does,
    /// and adds it to `into` as a document of that `name`; a document that cannot be read is
    /// listed there as not read. It fails only where no survey can be made, as `check_survey`
    /// says.
    pub fn survey(&self, into: &mut Survey, name: &str, document: &Document<'_>) -> Result<()> {
        let carried = self.counting(true);
        let Some(carried) = carried else {
            return self.check_survey();
        };
        if document.bytes.iter().all(u8::is_ascii_whitespace) {
            into.not_read(name, "the file is empty");
            return Ok(());
        }
        match self.count(carried, document) {
            Ok(rows) => into.read(name, &rows),
            Err(refused) => into.not_read(
                name,
                &match self.prepared.syntax {
                    Syntax::Xml => {
                        format!("it is not XML, the syntax this adapter reads: {refused}")
                    }
                    Syntax::Json => {
                        format!("it is not JSON, the syntax this adapter reads: {refused}")
                    }
                },
            ),
        }
        Ok(())
    }

    pub fn convert_with(
        &self,
        document: &Document<'_>,
        options: ConvertOptions,
    ) -> Result<Conversion> {
        let profile = Profile::new(options.executor, false, options.budgets);
        let run = run::convert_with(&self.prepared, source(document), &profile, options.asked())?;
        let mut conversion = self.conversion(run, options.asked())?;
        conversion.not_carried = self.not_carried(document, options, &profile)?;
        Ok(conversion)
    }

    /// The adapter's list, where it can be counted against: the adapter has a list and a schema
    /// to type the document's nodes by.
    fn counting(&self, asked: bool) -> Option<&Carried> {
        let xsd = self.prepared.xml_source_schema();
        self.carried
            .as_ref()
            .filter(|carried| asked && (carried.types().is_some() || xsd.is_some()))
    }

    /// Each place of a document the adapter's list does not carry.
    fn count(&self, carried: &Carried, document: &Document<'_>) -> Result<Vec<NotCarried>> {
        let text = self.prepared.syntax.decode(document.bytes)?;
        match self.prepared.xml_source_schema() {
            Some(xsd) => carried.not_carried_xml(xsd, &text),
            None => Ok(carried.not_carried(&json::parse(&text)?)),
        }
    }

    /// Each place of a document the adapter's list does not carry, where the options ask and the
    /// adapter has a list and a schema to type the document's nodes by.
    fn not_carried(
        &self,
        document: &Document<'_>,
        options: ConvertOptions,
        profile: &Profile,
    ) -> Result<Option<Vec<NotCarried>>> {
        let Some(carried) = self.counting(options.not_carried) else {
            return Ok(None);
        };
        let rows = profile
            .during(Stage::NotCarried, || self.count(carried, document))
            .explained_by(ErrorKind::Document)?;
        match profile.watch.outgrown_by_its_end() {
            Some(outgrown) => Err(outgrown),
            None => Ok(Some(rows)),
        }
    }

    pub fn convert_profiled(
        &self,
        document: &Document<'_>,
    ) -> Result<(Conversion, Vec<QueryProfile>)> {
        self.convert_profiled_with(document, ConvertOptions::default())
    }

    pub fn convert_profiled_with(
        &self,
        document: &Document<'_>,
        options: ConvertOptions,
    ) -> Result<(Conversion, Vec<QueryProfile>)> {
        let profile = Profile::new(options.executor, true, options.budgets);
        let run = run::convert_with(&self.prepared, source(document), &profile, options.asked())?;
        let mut conversion =
            profile.during(Stage::Summary, || self.conversion(run, options.asked()))?;
        conversion.not_carried = self.not_carried(document, options, &profile)?;
        conversion.stages = Some(profile.stages());
        Ok((conversion, profile.queries()))
    }

    fn conversion(&self, mut run: run::Conversion, asked: Asked) -> Result<Conversion> {
        if self.unvalidated.is_some() {
            run.findings.clear();
        }
        let finding_count = run.annotations();
        let findings = (asked != Asked::default() && self.unvalidated.is_none())
            .then(|| std::mem::take(&mut run.findings));
        Ok(Conversion {
            records: run.units,
            triples: run.triples(),
            finding_count,
            detected: run.detected,
            unvalidated: self.unvalidated.clone(),
            skipped: self.prepared.skipped.clone(),
            prefixes: self.prepared.prefixes.clone(),
            findings_prefixes: self.prepared.findings_prefixes.clone(),
            gap_severities: self.prepared.gap_severities.clone(),
            quads: run.quads,
            findings,
            not_carried: None,
            stages: None,
            serialising: AtomicU64::default(),
        })
    }
}

fn source<'a>(document: &Document<'a>) -> Source<'a> {
    Source {
        iri: document.iri,
        envelope: document.envelope,
        bytes: document.bytes,
        facts: document.facts.map(|facts| Supplied {
            iri: facts.iri,
            turtle: facts.bytes,
        }),
    }
}

pub struct Conversion {
    pub records: usize,
    pub triples: usize,
    pub finding_count: usize,
    /// The detect query's answer, where the adapter names one.
    pub detected: Option<bool>,
    /// Why the graph was not validated against the vocabulary's files, where it was not. A
    /// conversion with `skipped` was not validated either, and this stays `None` for it.
    pub unvalidated: Option<String>,
    /// What the adapter it was converted by was loaded to leave out: a measurement, not a
    /// validated conversion, wherever this is not empty.
    pub skipped: Vec<Skip>,
    prefixes: Vec<(String, String)>,
    findings_prefixes: Vec<(String, String)>,
    /// By gap concept IRI: the severity a finding of the concept is declared at.
    gap_severities: std::collections::HashMap<String, String>,
    quads: Vec<Quad>,
    findings: Option<Vec<Quad>>,
    not_carried: Option<Vec<NotCarried>>,
    stages: Option<Vec<StageTime>>,
    serialising: AtomicU64,
}

impl Conversion {
    pub fn graph(&self, format: Format) -> Result<Vec<u8>> {
        self.serialised(|| Ok(serialise(&self.quads, format, &self.prefixes)?.into_bytes()))
    }

    /// The findings the convert asked for; `None` where it did not ask, or the graph went
    /// unvalidated. Every IRI the file standing at `relative_to` can name
    /// relative to itself is named that way.
    pub fn findings(&self, format: Format, relative_to: Option<&str>) -> Result<Option<Vec<u8>>> {
        let Some(findings) = &self.findings else {
            return Ok(None);
        };
        self.serialised(|| {
            Ok(Some(
                serialise_at(findings, format, &self.findings_prefixes, relative_to)?.into_bytes(),
            ))
        })
    }

    /// Each place of the document the adapter's list of carried fields does not carry, sorted by
    /// place; `None` where the convert did not ask, or the adapter names no list or has neither a
    /// JSON Schema nor an XML Schema to read the types of its nodes from.
    pub fn not_carried_rows(&self) -> Option<&[NotCarried]> {
        self.not_carried.as_deref()
    }

    /// The findings the convert asked for as the rows a conversion test names as its expected
    /// findings, one sorted row for each; `None` where `findings` is.
    pub fn finding_rows(&self) -> Result<Option<Vec<u8>>> {
        let Some(findings) = &self.findings else {
            return Ok(None);
        };
        let rows = finding_rows::rows_of(&finding_rows::read(findings), &self.gap_severities)
            .map_err(Error::bridge)?;
        Ok(Some(finding_rows::write(&rows).into_bytes()))
    }

    /// Where the convert was profiled: the time in each stage, serialising as far as
    /// the graph and the findings have been written.
    pub fn stages(&self) -> Option<Vec<StageTime>> {
        let mut stages = self.stages.clone()?;
        stages.push(StageTime {
            stage: Stage::Serialising,
            elapsed: Duration::from_nanos(self.serialising.load(Ordering::Relaxed)),
        });
        Some(stages)
    }

    fn serialised<T>(&self, work: impl FnOnce() -> T) -> T {
        if self.stages.is_none() {
            return work();
        }
        let started = Instant::now();
        let done = work();
        let nanoseconds = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.serialising.fetch_add(nanoseconds, Ordering::Relaxed);
        done
    }
}

/// `findings` asks for the findings; `not_carried` asks for the count of what the adapter's list
/// of carried fields does not carry. Neither is asked for by default.
#[derive(Debug, Clone, Copy, Default)]
pub struct ConvertOptions {
    pub executor: Executor,
    pub budgets: Budgets,
    pub findings: bool,
    pub not_carried: bool,
}

impl ConvertOptions {
    fn asked(self) -> Asked {
        Asked {
            findings: self.findings,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TestOptions {
    pub datasets: bool,
    pub executor: Executor,
    pub budgets: Budgets,
}

#[derive(Debug, Clone)]
pub struct TestEntry {
    pub name: String,
    pub outcome: Outcome,
    pub description: String,
    pub elapsed: Duration,
}

#[derive(Debug, Clone)]
pub struct TestReport {
    pub earl: Vec<u8>,
    pub entries: Vec<TestEntry>,
    pub profiles: Vec<String>,
    /// Every query of the adapter the compiler does not compile, whatever the executor of this run (unlike
    /// `QueryProfile::fallback`, which is set only where this run fell back); a plan giving up on given data is not here.
    pub fallbacks: Vec<Fallback>,
}

pub fn test(
    adapter: Named<'_>,
    vocabulary: Option<Named<'_>>,
    options: TestOptions,
) -> Result<TestReport> {
    let maps = Maps {
        adapter,
        vocabulary,
    };
    let loaded = load_adapter(&maps)?;
    require_vocabularies(&loaded, &maps)?;
    let (results, fallbacks) = run_manifest_noting_fallbacks(
        &loaded,
        &maps,
        RunOptions {
            datasets: options.datasets,
            executor: options.executor,
            budgets: options.budgets,
        },
    )?;
    let subject = ReportSubject {
        iri: "https://github.com/the-cascade-protocol/cascade-bridge-rs".to_owned(),
        name: NAME.to_owned(),
        version: VERSION.to_owned(),
    };
    Ok(TestReport {
        earl: earl_report(&results, &subject)?.into_bytes(),
        entries: results
            .into_iter()
            .map(|result| TestEntry {
                name: result.name,
                outcome: result.outcome,
                description: result.description,
                elapsed: result.elapsed,
            })
            .collect(),
        profiles: OFFERED_PROFILES.iter().map(|&p| p.to_owned()).collect(),
        fallbacks,
    })
}

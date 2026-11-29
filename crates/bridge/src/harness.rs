use crate::accounting::{same_place, Unmet};
use crate::annotation;
use crate::budget::Budgets;
use crate::compiled::Executor;
use crate::error::{Error, ErrorKind, Explained, Result};
use crate::finding_rows;
use crate::load::{
    as_subject, list, objects, one, parse_into, subject, term_value, values, Adapter,
};
use crate::query::{Fallback, Profile};
use crate::rdf::{canonical_lines, canonical_parts};
use crate::records::Supplied;
use crate::resolver::Resolver;
use crate::run::{convert_with, prepare, Asked, Conversion, Prepared, Source};
use crate::terms::{
    BRIDGE_ARRIVED_AS, BRIDGE_CONVERSION, BRIDGE_CONVERSION_WRITES_WHAT_THE_ACCOUNTING_CARRIES,
    BRIDGE_DATASET, BRIDGE_ENVELOPE, BRIDGE_EXPECTED_FINDINGS, BRIDGE_EXPECTED_FINDING_ROWS,
    BRIDGE_EXPECTED_GRAPH, BRIDGE_FACTS, BRIDGE_FINDINGS_ARE_WHAT_THE_TEST_NAMES,
    BRIDGE_IDENTITY_RELATION_TEST, BRIDGE_INPUT, BRIDGE_INPUT_ONLY, BRIDGE_ISOMORPHIC,
    BRIDGE_SAME_RECORD, BRIDGE_SELECTOR, BRIDGE_SPARQL_1_1, BRIDGE_TESTS_UNACCOUNTED_SOURCE_PATH,
    MF_ACTION, MF_ENTRIES, MF_NAME, MF_RESULT, OA_HAS_SELECTOR, PROV_AGENT, PROV_HAD_PLAN,
    PROV_QUALIFIED_ASSOCIATION, PROV_SPECIALIZATION_OF, RDF_TYPE, RDF_VALUE,
};
use oxigraph::model::{Graph, NamedOrBlankNode, Quad, Term};
use oxrdfio::{RdfFormat, RdfParser};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;
mod standing;
// std's clock panics on wasm32-unknown-unknown, where this one asks the host.
use web_time::Instant;

pub(crate) const OFFERED_PROFILES: [&str; 1] = [BRIDGE_SPARQL_1_1];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    Passed,
    Failed,
    CantTell,
    Untested,
    Inapplicable,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::CantTell => "cantTell",
            Self::Untested => "untested",
            Self::Inapplicable => "inapplicable",
        }
    }
}

pub(crate) struct EntryResult {
    pub(crate) entry: Term,
    pub(crate) name: String,
    pub(crate) outcome: Outcome,
    pub(crate) description: String,
    pub(crate) unmet: Vec<String>,
    pub(crate) notes_failed: bool,
    pub(crate) elapsed: Duration,
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct RunOptions {
    pub(crate) datasets: bool,
    pub(crate) executor: Executor,
    pub(crate) budgets: Budgets,
}

/// The widths a description cuts a graph's line and a finding at.
const LINE: usize = 160;
const FINDING: usize = 1200;

fn sample<'a>(lines: impl IntoIterator<Item = &'a String>, n: usize, width: usize) -> String {
    lines
        .into_iter()
        .take(n)
        .map(|line| {
            if line.chars().count() > width {
                format!("{}…", line.chars().take(width).collect::<String>())
            } else {
                line.clone()
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn beyond(these: &[String], those: &[String]) -> Vec<String> {
    let mut spare: HashMap<&str, usize> = HashMap::new();
    for one in those {
        *spare.entry(one.as_str()).or_default() += 1;
    }
    these
        .iter()
        .filter(|one| match spare.get_mut(one.as_str()) {
            Some(count) if *count > 0 => {
                *count -= 1;
                false
            }
            _ => true,
        })
        .cloned()
        .collect()
}

fn without_the_release(quads: Vec<Quad>) -> Vec<Quad> {
    let planned: HashSet<Term> = quads
        .iter()
        .filter(|q| q.predicate.as_str() == PROV_HAD_PLAN)
        .map(|q| Term::from(q.subject.clone()))
        .collect();
    let associations: HashSet<Term> = quads
        .iter()
        .filter(|q| q.predicate.as_str() == PROV_QUALIFIED_ASSOCIATION)
        .map(|q| q.object.clone())
        .filter(|association| planned.contains(association))
        .collect();
    let releases: HashSet<Term> = quads
        .iter()
        .filter(|q| q.predicate.as_str() == PROV_AGENT)
        .filter(|q| associations.contains(&Term::from(q.subject.clone())))
        .map(|q| q.object.clone())
        .collect();
    quads
        .into_iter()
        .filter(|q| !releases.contains(&Term::from(q.subject.clone())))
        .collect()
}

fn graph_at(bytes: &[u8], iri: &str) -> Result<Vec<Quad>> {
    let mut quads = Vec::new();
    for quad in RdfParser::from_format(RdfFormat::Turtle)
        .with_base_iri(iri)?
        .for_slice(bytes)
    {
        quads.push(quad.map_err(|e| Error::adapter(format!("{iri}: {e}")))?);
    }
    Ok(quads)
}

struct Entry<'a> {
    graph: &'a Graph,
    resolver: &'a dyn Resolver,
    setup: &'a Prepared,
    executor: Executor,
    budgets: Budgets,
    node: NamedOrBlankNode,
}

impl Entry<'_> {
    /// The conversion an action, or one bridge:conversion of it, describes, and the bytes it read.
    fn converted(&self, action: Option<&NamedOrBlankNode>) -> Result<(Conversion, Vec<u8>)> {
        let graph = self.graph;
        let said = |predicate| {
            action
                .map(|a| one(graph, a, predicate))
                .transpose()
                .map(Option::flatten)
        };
        let input = said(BRIDGE_INPUT)?
            .ok_or_else(|| Error::adapter("the entry's action names no bridge:input"))?;
        let envelope = said(BRIDGE_ENVELOPE)?;
        let facts = said(BRIDGE_FACTS)?
            .map(|iri| Ok::<_, Error>((self.resolver.read(&iri)?, iri)))
            .transpose()?;
        let bytes = self.resolver.read(&input)?;
        let run = convert_with(
            self.setup,
            Source {
                iri: &input,
                envelope: envelope.as_deref(),
                bytes: &bytes,
                facts: facts.as_ref().map(|(turtle, iri)| Supplied { iri, turtle }),
            },
            &Profile::new(self.executor, false, self.budgets),
            Asked::ALL,
        )?;
        Ok((run, bytes))
    }

    /// The one record a conversion names: of the version whose arrival stood at the node
    /// its bridge:selector selects, however each is spelled, or, where it names none, of the
    /// one version arriving at all; and what the conversion owed by the accounting and did
    /// not meet.
    fn record_named(&self, conversion: &NamedOrBlankNode) -> Result<(String, Vec<Unmet>)> {
        let graph = self.graph;
        let selector = one(graph, conversion, BRIDGE_SELECTOR)?;
        let (run, bytes) = self.converted(Some(conversion))?;
        let unmet = run.unmet.clone();
        let source = self.setup.syntax.decode(&bytes)?;
        let spelling = self.setup.syntax.respelling(&source);
        let objects_of = |subject: &NamedOrBlankNode, predicate: &str| -> Vec<Term> {
            run.quads
                .iter()
                .filter(|q| &q.subject == subject && q.predicate.as_str() == predicate)
                .map(|q| q.object.clone())
                .collect()
        };
        let said = |subject: &NamedOrBlankNode, predicate: &str| -> Vec<String> {
            objects_of(subject, predicate)
                .iter()
                .map(term_value)
                .collect()
        };
        let stood_at = |arrival: &NamedOrBlankNode, at: &String| -> bool {
            objects_of(arrival, OA_HAS_SELECTOR)
                .iter()
                .filter_map(as_subject)
                .any(|node| {
                    said(&node, RDF_VALUE)
                        .iter()
                        .any(|stood| same_place(spelling.as_ref(), stood, at))
                })
        };
        let records: BTreeSet<String> = run
            .quads
            .iter()
            .filter(|q| q.predicate.as_str() == BRIDGE_ARRIVED_AS)
            .filter(|q| selector.as_ref().is_none_or(|at| stood_at(&q.subject, at)))
            .filter_map(|q| as_subject(&q.object))
            .flat_map(|version| said(&version, PROV_SPECIALIZATION_OF))
            .collect();
        match (records.len(), records.first()) {
            (1, Some(record)) => Ok((record.clone(), unmet)),
            (named, _) => Err(Error::adapter(format!(
                "a conversion{} names {named} record(s); each conversion of an identity relation test names one",
                selector.map_or_else(String::new, |at| format!(" at {at}"))
            ))),
        }
    }

    /// Whether the findings are the rows a file holds, and what the comparison says.
    fn rows_compared(
        &self,
        iri: &str,
        bytes: &[u8],
        produced: Vec<Quad>,
    ) -> Result<(bool, String)> {
        let text = String::from_utf8(self.resolver.read(iri)?)
            .map_err(|_| Error::adapter(format!("{iri}: the rows are not UTF-8")))?;
        let wanted =
            finding_rows::parse(&text).map_err(|why| Error::adapter(format!("{iri}: {why}")))?;
        let source = self.setup.syntax.decode(bytes)?;
        let spelled = self.setup.syntax.respelling(&source);
        let want = spelled.respelled(finding_rows::as_findings(
            &wanted,
            self.setup.syntax.selector_type(),
        )?);
        let got = spelled.respelled(produced);
        let missed: Vec<String> = want
            .missed
            .iter()
            .map(|said| format!("expected {said}"))
            .chain(got.missed.iter().map(|said| format!("produced {said}")))
            .collect();
        if !missed.is_empty() {
            return Ok((
                false,
                format!(
                    "findings not compared: {} address(es) select other than one node of bridge:input, which is what a finding is about ({})",
                    missed.len(),
                    sample(&missed, 4, LINE)
                ),
            ));
        }
        let rows = |findings: &[Quad]| {
            finding_rows::rows_of(&finding_rows::read(findings), &self.setup.gap_severities)
        };
        let (wanted, got) = match (rows(&want.findings), rows(&got.findings)) {
            (Ok(wanted), Ok(got)) => (wanted, got),
            (Err(why), _) | (_, Err(why)) => {
                return Ok((false, format!("findings not compared: {why}")))
            }
        };
        let difference = finding_rows::difference(&wanted, &got);
        Ok(if difference.is_empty() {
            (
                true,
                format!("findings match the rows ({} row(s))", wanted.len()),
            )
        } else {
            (
                false,
                format!(
                    "findings differ from the rows: {} missing, {} extra ({})",
                    difference.missing.len(),
                    difference.extra.len(),
                    difference.said(&wanted, &got)
                ),
            )
        })
    }

    /// Whether the findings are the Turtle notes the test names, and what that says.
    fn notes_compared(
        &self,
        iri: &str,
        bytes: &[u8],
        produced: Vec<Quad>,
        annotations: usize,
    ) -> Result<(bool, String)> {
        let want = graph_at(&self.resolver.read(iri)?, iri)?;
        let wanted = annotation::annotations(&want);
        // Two addresses that select one node are one address.
        let source = self.setup.syntax.decode(bytes)?;
        let spelled = self.setup.syntax.respelling(&source);
        let want = spelled.respelled(want);
        let got = spelled.respelled(produced);
        let missed: Vec<String> = want
            .missed
            .iter()
            .map(|said| format!("expected {said}"))
            .chain(got.missed.iter().map(|said| format!("produced {said}")))
            .collect();
        if !missed.is_empty() {
            return Ok((
                false,
                format!(
                    "findings not compared: {} address(es) select other than one node of bridge:input, which is what a finding is about ({})",
                    missed.len(),
                    sample(&missed, 4, LINE)
                ),
            ));
        }
        let want = canonical_parts(want.findings)?;
        let got = canonical_parts(got.findings)?;
        let missing = beyond(&want, &got);
        let extra = beyond(&got, &want);
        Ok(if missing.is_empty() && extra.is_empty() {
            (
                true,
                format!("findings isomorphic ({wanted} annotation(s))"),
            )
        } else {
            (
                false,
                format!(
                    "findings differ: {annotations} annotation(s) produced, {wanted} expected; {} finding(s) missing, {} extra (missing: {}; extra: {})",
                    missing.len(),
                    extra.len(),
                    sample(&missing, 1, FINDING),
                    sample(&extra, 1, FINDING)
                ),
            )
        })
    }

    fn related(&self, action: Option<&NamedOrBlankNode>) -> Result<Judged> {
        let graph = self.graph;
        let conversions: Vec<NamedOrBlankNode> = action
            .map(|a| objects(graph, a, BRIDGE_CONVERSION))
            .transpose()?
            .unwrap_or_default()
            .iter()
            .filter_map(as_subject)
            .collect();
        let [first, second] = conversions.as_slice() else {
            return Err(Error::adapter(format!(
                "the entry's action names {} bridge:conversion; an identity relation test names two",
                conversions.len()
            )));
        };
        let result = objects(graph, &self.node, MF_RESULT)?
            .first()
            .and_then(as_subject);
        let same = match result
            .as_ref()
            .map(|r| one(graph, r, BRIDGE_SAME_RECORD))
            .transpose()?
            .flatten()
            .as_deref()
        {
            Some("true" | "1") => true,
            Some("false" | "0") => false,
            _ => {
                return Err(Error::adapter(
                    "the entry's result carries no bridge:sameRecord",
                ))
            }
        };
        let ((first, mut unmet), (second, more)) =
            (self.record_named(first)?, self.record_named(second)?);
        unmet.extend(more);
        let outcome = if (first == second) == same && unmet.is_empty() {
            Outcome::Passed
        } else {
            Outcome::Failed
        };
        Ok(Judged {
            outcome,
            description: format!(
                "the conversions name {first} and {second}, which must be {}{}",
                if same { "one record" } else { "two records" },
                not_met(&unmet)
            ),
            unmet: unmet.iter().map(ToString::to_string).collect(),
            notes_failed: false,
        })
    }

    fn judge(&self, type_iri: &str) -> Result<Judged> {
        let graph = self.graph;
        let action = objects(graph, &self.node, MF_ACTION)?
            .first()
            .and_then(as_subject);
        if type_iri == BRIDGE_IDENTITY_RELATION_TEST {
            return self.related(action.as_ref());
        }
        let (run, bytes) = self.converted(action.as_ref())?;
        let detect = if run.detected == Some(false) {
            "; the detect query is false for this input (reported, not judged)"
        } else {
            ""
        };
        let not_met = not_met(&run.unmet);
        let unmet: Vec<String> = run.unmet.iter().map(ToString::to_string).collect();

        if type_iri == BRIDGE_INPUT_ONLY {
            return Ok(Judged {
                outcome: if unmet.is_empty() {
                    Outcome::CantTell
                } else {
                    Outcome::Failed
                },
                description: format!(
                    "input-only: {} unit(s), {} triples and {} finding(s) recorded, not judged (bridge:InputOnlyTest){not_met}{detect}",
                    run.units,
                    run.triples(),
                    run.annotations()
                ),
                unmet,
                notes_failed: false,
            });
        }

        let result = objects(graph, &self.node, MF_RESULT)?
            .first()
            .and_then(as_subject);
        let graph_iri = result
            .as_ref()
            .map(|r| one(graph, r, BRIDGE_EXPECTED_GRAPH))
            .transpose()?
            .flatten();
        let annotations = run.annotations();
        let (graph_ok, graph_text) = match graph_iri {
            None => (
                true,
                "graph not compared: the entry names no bridge:expectedGraph".to_owned(),
            ),
            Some(graph_iri) => {
                let expected = graph_at(&self.resolver.read(&graph_iri)?, &graph_iri)?;
                let expected = canonical_lines(without_the_release(expected))?;
                let produced = canonical_lines(without_the_release(run.quads))?;
                let missing: Vec<String> = expected.difference(&produced).cloned().collect();
                let extra: Vec<String> = produced.difference(&expected).cloned().collect();
                let same = missing.is_empty() && extra.is_empty();
                let text = if same {
                    format!("graph isomorphic ({} triples)", expected.len())
                } else {
                    format!(
                        "graph differs: {} missing, {} extra (missing: {}; extra: {})",
                        missing.len(),
                        extra.len(),
                        sample(&missing, 2, LINE),
                        sample(&extra, 2, LINE)
                    )
                };
                (same, text)
            }
        };

        let findings_iri = result
            .as_ref()
            .map(|r| one(graph, r, BRIDGE_EXPECTED_FINDINGS))
            .transpose()?
            .flatten();
        let rows_iri = result
            .as_ref()
            .map(|r| one(graph, r, BRIDGE_EXPECTED_FINDING_ROWS))
            .transpose()?
            .flatten();
        if findings_iri.is_some() && rows_iri.is_some() {
            return Err(Error::adapter(
                "the entry's result names both bridge:expectedFindings and bridge:expectedFindingRows; a conversion test names at most one",
            ));
        }
        let named_paths: BTreeSet<String> =
            values(graph, &self.node, BRIDGE_TESTS_UNACCOUNTED_SOURCE_PATH)?
                .into_iter()
                .collect();
        let problems = standing::problems(
            &finding_rows::read(&run.findings),
            &named_paths,
            findings_iri.is_some() || rows_iri.is_some(),
        );
        let mut findings_ok = true;
        let mut findings_text =
            "findings not compared: the entry names no bridge:expectedFindingRows or bridge:expectedFindings"
                .to_owned();
        let compared = match (rows_iri, findings_iri) {
            (Some(iri), _) => Some(self.rows_compared(&iri, &bytes, run.findings)),
            (None, Some(iri)) => Some(self.notes_compared(&iri, &bytes, run.findings, annotations)),
            (None, None) => None,
        };
        // Notes that cannot be read are not what the conversion writes: the same check as a mismatch.
        match compared {
            Some(Err(e)) if is_missing(&e) => return Err(e),
            Some(Err(e)) => (findings_ok, findings_text) = (false, format!("error: {e}")),
            Some(Ok(compared)) => (findings_ok, findings_text) = compared,
            None => {}
        }

        let outcome = if graph_ok && findings_ok && problems.is_empty() && unmet.is_empty() {
            Outcome::Passed
        } else {
            Outcome::Failed
        };
        let standing = standing_said(&problems);
        Ok(Judged {
            outcome,
            description: format!("{graph_text}; {findings_text}{standing}{not_met}{detect}"),
            unmet,
            notes_failed: !findings_ok || !problems.is_empty(),
        })
    }
}

/// An entry's outcome and what it says.
struct Judged {
    outcome: Outcome,
    description: String,
    /// Each occurrence the accounting says is carried that its conversions owed and did not meet.
    unmet: Vec<String>,
    /// The findings are other than the notes its test names, those notes cannot be read, or a
    /// problem stands whatever they compare.
    notes_failed: bool,
}

impl EntryResult {
    /// Each check that failed the entry.
    pub(crate) fn failed_checks(&self) -> Vec<&'static str> {
        let mut checks = Vec::new();
        if !self.unmet.is_empty() {
            checks.push(BRIDGE_CONVERSION_WRITES_WHAT_THE_ACCOUNTING_CARRIES);
        }
        if self.notes_failed {
            checks.push(BRIDGE_FINDINGS_ARE_WHAT_THE_TEST_NAMES);
        }
        checks
    }
}

/// What the accounting says is carried and a conversion owed and did not meet, and each
/// record selector that placed no record so that it could not be told, as an entry's
/// description says it: the first few of each whole, then how many more `--owed` lists;
/// nothing where all was met.
fn not_met(unmet: &[Unmet]) -> String {
    const SAID: usize = 3;
    let (unplaced, occurrences): (Vec<&Unmet>, Vec<&Unmet>) = unmet
        .iter()
        .partition(|one| matches!(one, Unmet::Unplaced { .. }));
    let mut said = String::new();
    for (lead, counted, these) in [
        ("is not met at", "occurrence(s)", occurrences),
        ("cannot be checked for", "record selector(s)", unplaced),
    ] {
        if these.is_empty() {
            continue;
        }
        let first: Vec<String> = these.iter().take(SAID).map(|one| one.summary()).collect();
        let more = match these.len().saturating_sub(SAID) {
            0 => String::new(),
            more => format!("; and {more} more: run `test` with `--owed` to list every one"),
        };
        said.push_str(&format!(
            "; the accounting {lead} {} {counted}: {}{more}",
            these.len(),
            first.join("; ")
        ));
    }
    said
}

/// What fails an entry whatever it compares, as its description says it: the first few whole.
fn standing_said(problems: &[String]) -> String {
    const SAID: usize = 3;
    let mut said = String::new();
    for problem in problems.iter().take(SAID) {
        said.push_str(&format!("; {problem}"));
    }
    if problems.len() > SAID {
        said.push_str(&format!("; and {} more", problems.len() - SAID));
    }
    said
}

fn is_missing(error: &Error) -> bool {
    matches!(error.kind(), ErrorKind::Missing { .. })
}

#[cfg(test)]
pub(crate) fn run_manifest(
    adapter: &Adapter,
    resolver: &dyn Resolver,
    options: RunOptions,
) -> Result<Vec<EntryResult>> {
    Ok(run_manifest_noting_fallbacks(adapter, resolver, options)?.0)
}

pub(crate) fn run_manifest_noting_fallbacks(
    adapter: &Adapter,
    resolver: &dyn Resolver,
    options: RunOptions,
) -> Result<(Vec<EntryResult>, Vec<Fallback>)> {
    let manifest = adapter
        .manifest
        .as_deref()
        .ok_or_else(|| Error::adapter("the adapter names no bridge:testManifest"))?;
    let mut graph = adapter.graph.clone();
    parse_into(
        &mut graph,
        &resolver.read(manifest)?,
        manifest,
        RdfFormat::Turtle,
    )
    .explained_by(ErrorKind::Adapter)?;
    let graph = &graph;
    let manifest = subject(manifest)?;
    let entries = list(graph, objects(graph, &manifest, MF_ENTRIES)?.first())?;

    let unoffered: Vec<String> = adapter
        .required_profiles
        .iter()
        .filter(|p| !OFFERED_PROFILES.contains(&p.as_str()))
        .cloned()
        .collect();
    let setup = match unoffered.is_empty().then(|| prepare(adapter, resolver)) {
        Some(Err(e)) if is_missing(&e) => return Err(e),
        setup => setup,
    };

    let mut results = Vec::new();
    for entry in entries {
        let start = Instant::now();
        let node = as_subject(&entry);
        let (mut types, name) = match &node {
            Some(node) => (values(graph, node, RDF_TYPE)?, one(graph, node, MF_NAME)),
            None => (Vec::new(), Ok(None)),
        };
        types.sort();
        let known = [
            BRIDGE_ISOMORPHIC,
            BRIDGE_INPUT_ONLY,
            BRIDGE_DATASET,
            BRIDGE_IDENTITY_RELATION_TEST,
        ];
        let type_iri = known
            .iter()
            .find(|t| types.iter().any(|got| got == *t))
            .map(|t| (*t).to_owned())
            .or_else(|| types.first().cloned())
            .unwrap_or_default();
        let (name, unnamed) = match name {
            Ok(name) => (name.unwrap_or_else(|| term_value(&entry)), None),
            Err(e) => (term_value(&entry), Some(e)),
        };

        let mut unmet = Vec::new();
        let mut notes_failed = false;
        let (outcome, description) = match (&setup, &node, unnamed) {
            (None, _, _) => (
                Outcome::Inapplicable,
                format!(
                    "the adapter requires {}, which this Bridge does not offer",
                    unoffered.join(", ")
                ),
            ),
            (Some(Err(e)), _, _) => (
                Outcome::Failed,
                format!("the adapter could not be prepared: {e}"),
            ),
            (Some(Ok(_)), None, _) => (
                Outcome::Inapplicable,
                "the entry is a literal, not a test".to_owned(),
            ),
            (Some(Ok(_)), Some(_), Some(e)) => (Outcome::Failed, format!("error: {e}")),
            (Some(Ok(_)), Some(_), None) if type_iri == BRIDGE_DATASET => (
                Outcome::Untested,
                if options.datasets {
                    "--datasets was given, but streaming a referenced dataset is not implemented in this Bridge yet".to_owned()
                } else {
                    "datasets are not fetched; pass --datasets to run them".to_owned()
                },
            ),
            (Some(Ok(_)), Some(_), None)
                if ![
                    BRIDGE_ISOMORPHIC,
                    BRIDGE_INPUT_ONLY,
                    BRIDGE_IDENTITY_RELATION_TEST,
                ]
                .contains(&type_iri.as_str()) =>
            {
                (
                    Outcome::Inapplicable,
                    format!(
                        "entry type {} is not one this Bridge knows",
                        if type_iri.is_empty() {
                            "(none)"
                        } else {
                            &type_iri
                        }
                    ),
                )
            }
            (Some(Ok(setup)), Some(node), None) => {
                let entry = Entry {
                    graph,
                    resolver,
                    setup,
                    executor: options.executor,
                    budgets: options.budgets,
                    node: node.clone(),
                };
                match entry.judge(&type_iri) {
                    Ok(judged) => {
                        unmet = judged.unmet;
                        notes_failed = judged.notes_failed;
                        (judged.outcome, judged.description)
                    }
                    Err(e) if is_missing(&e) => return Err(e),
                    Err(e) => (Outcome::Failed, format!("error: {e}")),
                }
            }
        };

        results.push(EntryResult {
            entry,
            name,
            outcome,
            description,
            unmet,
            notes_failed,
            elapsed: start.elapsed(),
        });
    }
    let fallbacks = match &setup {
        Some(Ok(prepared)) => prepared.fallbacks(),
        _ => Vec::new(),
    };
    Ok((results, fallbacks))
}

#[cfg(test)]
mod identity;
#[cfg(test)]
mod manifest;
#[cfg(test)]
mod owed;
#[cfg(test)]
mod rows;
#[cfg(test)]
mod tests {
    use super::{beyond, graph_at, without_the_release};
    use crate::rdf::canonical_lines;
    use std::collections::BTreeSet;

    fn compared(release: &str, author: &str) -> BTreeSet<String> {
        let turtle = format!(
            "@prefix prov: <http://www.w3.org/ns/prov#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<urn:x:document> prov:wasGeneratedBy _:writing ; prov:wasAttributedTo _:author .
_:writing prov:qualifiedAssociation [ prov:agent _:author ] .
_:author rdfs:label \"{author}\" .
_:import prov:qualifiedAssociation [ prov:hadPlan [ a prov:Plan ] ; prov:agent _:release ] .
_:release rdfs:label \"{release}\" ."
        );
        let quads = graph_at(turtle.as_bytes(), "urn:x:").expect("turtle");
        canonical_lines(without_the_release(quads)).expect("canonical")
    }

    fn findings(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| (*line).to_owned()).collect()
    }

    /// Naming records and their versions · Facts, Document::facts
    ///
    /// A record's name is computed from what the source says, so one record met in two
    /// documents gets one name; a version is what the record says at one time. Facts are what
    /// the host knows of an import that the document does not say, such as the server it came
    /// from.
    mod naming_records_and_their_versions {
        use super::*;

        mod given_the_facts_a_host_supplies {
            use super::*;

            #[test]
            fn leaves_out_of_a_conversion_only_the_agent_of_the_association_that_has_a_plan() {
                assert_eq!(
                    compared("release 1", "Registry"),
                    compared("release 2", "Registry"),
                    "a release named differently still compares equal"
                );
                assert_ne!(
                    compared("release 1", "Registry"),
                    compared("release 1", "Elsewhere"),
                    "an author named differently does not"
                );
            }
        }
    }

    /// Running an adapter's test manifest · test(), TestOptions, TestReport
    mod running_an_adapter_s_test_manifest {
        use super::*;

        /// `test(adapter, vocabulary, options)`
        mod test {
            use super::*;

            #[test]
            fn counts_a_finding_produced_twice_and_expected_once_as_one_extra() {
                let once = findings(&["a finding"]);
                let twice = findings(&["a finding", "a finding"]);
                assert_eq!(beyond(&twice, &once), ["a finding"]);
                assert_eq!(beyond(&once, &twice), Vec::<String>::new());
                assert_eq!(beyond(&twice, &twice), Vec::<String>::new());
            }
        }
    }
}

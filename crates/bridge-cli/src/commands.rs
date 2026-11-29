use crate::folder::{listed, Folder, Inputs};
use crate::iri::file_iri;
use cascade_bridge::{
    describe, load, load_skipping, test, Budgets, ConvertOptions, Description, Document, Executor,
    Facts, Format, Narrowing, Outcome, Skip, Stage, StageTime, Survey, TestOptions, NAME, VERSION,
};
use std::fmt::Write as _;
use std::io::Write as _;
use std::time::{Duration, Instant};

const USAGE: &str = "usage: cascade-bridge test <adapter-dir> [--vocabularies <directory>] [--earl <out.ttl>] [--fallbacks <out.json>] [--datasets] [--executor compiled|spareval|both] [--memory-budget-mib <1-3072>] [--time-budget-seconds <n>] [--owed]
       cascade-bridge convert <adapter-dir> <document> [--envelope <iri>] [--facts <file>] [--vocabularies <directory>] [--out <file>] [--findings <file>] [--finding-rows <file>] [--not-carried <file>] [--format turtle|ntriples] [--executor compiled|spareval|both] [--memory-budget-mib <1-3072>] [--time-budget-seconds <n>] [--profile] [--skip schema|shapes|findings] [--owed]
       cascade-bridge explain <adapter-dir> [--vocabularies <directory>]
       cascade-bridge survey <adapter-dir> <folder> [--envelope <iri>] [--tsv <file>] [--kind <kind>] [--under <path>]
       cascade-bridge coverage <adapter-dir>
       cascade-bridge library <calls file> <results directory>

--skip is for measuring only: the run leaves out the source schema check, the output shapes check or the findings queries, and its conversion is not a validated one.
--finding-rows writes the findings --findings writes as the rows a conversion test names as its expected findings: one sorted line each, the count column only where a finding carries a count.
--not-carried writes as TSV each place of the document the adapter's list of carried fields does not carry, with how many nodes stand there and the address of the first, a JSON Pointer or an XPath: ?place, ?count, ?first. An adapter with no list gives the header alone.
--owed lists each occurrence of a path the accounting says is carried, or whose gap the adapter reports, that a conversion owes and neither writes nor reports, one per line: after test's entries, every one an entry failed for; in place of convert's graph, the document's.
survey converts nothing: it lifts each file directly in <folder> and reads each path of its records against the adapter's accounting, then prints the paths no entry covers, the paths whose entry says no Cascade term carries them, and the paths whose entry says they are left out on purpose, ranked by the documents that hold each, and lists each file it could not read. A path is a place: one written in a bare record and in an envelope's content member is one row, saying the forms it was written in. --tsv writes every place it saw to <file>, the forms as its last column; --kind keeps one record kind; --under keeps a place and the places below it; --envelope reads every document in that envelope. It exits 0 once the adapter was read, and 2 where it was not, an empty folder included.
coverage converts nothing and reads no document: it prints as TSV what the adapter's list of carried fields does not cover of its source schema, ?list being not-carried (a field of a type the list names that no line carries, one row for a field with fields of its own), type-not-named (a type a node can state that the list has no line of) or not-in-schema (a line the schema does not define).";

fn memory_budget(mebibytes: &str) -> Option<usize> {
    Budgets::memory_mib(mebibytes.parse().ok()?)
}

fn time_budget(seconds: &str) -> Option<Duration> {
    let seconds = seconds
        .parse::<f64>()
        .ok()
        .filter(|&seconds| seconds > 0.0)?;
    Duration::try_from_secs_f64(seconds).ok()
}

const METADATA: &str = "ro-crate-metadata.json";

struct Test {
    directory: String,
    vocabularies: Option<String>,
    earl: Option<String>,
    fallbacks: Option<String>,
    datasets: bool,
    executor: Executor,
    budgets: Budgets,
    owed: bool,
}

struct Convert {
    directory: String,
    document: String,
    envelope: Option<String>,
    facts: Option<String>,
    vocabularies: Option<String>,
    out: Option<String>,
    findings: Option<String>,
    finding_rows: Option<String>,
    not_carried: Option<String>,
    format: Format,
    executor: Executor,
    budgets: Budgets,
    profile: bool,
    skip: Vec<Skip>,
    owed: bool,
}

impl Convert {
    fn options(&self) -> ConvertOptions {
        ConvertOptions {
            executor: self.executor,
            budgets: self.budgets,
            findings: self.findings.is_some() || self.finding_rows.is_some(),
            census: self.findings.is_some() || self.finding_rows.is_some(),
            not_carried: self.not_carried.is_some(),
        }
    }
}

struct Explain {
    directory: String,
    vocabularies: Option<String>,
}

struct Surveying {
    directory: String,
    folder: String,
    envelope: Option<String>,
    tsv: Option<String>,
    kind: Option<String>,
    under: Option<String>,
}

enum Command {
    Test(Test),
    Convert(Convert),
    Explain(Explain),
    Survey(Surveying),
    Coverage { directory: String },
    Library { calls: String, results: String },
}

fn parse(argv: impl IntoIterator<Item = String>) -> Option<Command> {
    let mut argv = argv.into_iter();
    match argv.next()?.as_str() {
        "test" => {
            let mut arguments = Test {
                directory: argv.next()?,
                vocabularies: None,
                earl: None,
                fallbacks: None,
                datasets: false,
                executor: Executor::default(),
                budgets: Budgets::default(),
                owed: false,
            };
            while let Some(flag) = argv.next() {
                match flag.as_str() {
                    "--vocabularies" => arguments.vocabularies = Some(argv.next()?),
                    "--owed" => arguments.owed = true,
                    "--earl" => arguments.earl = Some(argv.next()?),
                    "--fallbacks" => arguments.fallbacks = Some(argv.next()?),
                    "--datasets" => arguments.datasets = true,
                    "--executor" => arguments.executor = Executor::named(&argv.next()?)?,
                    "--memory-budget-mib" => {
                        arguments.budgets.memory_bytes = memory_budget(&argv.next()?)?;
                    }
                    "--time-budget-seconds" => {
                        arguments.budgets.time = time_budget(&argv.next()?)?;
                    }
                    _ => return None,
                }
            }
            Some(Command::Test(arguments))
        }
        "convert" => {
            let mut arguments = Convert {
                directory: argv.next()?,
                document: argv.next()?,
                envelope: None,
                facts: None,
                vocabularies: None,
                out: None,
                findings: None,
                finding_rows: None,
                not_carried: None,
                format: Format::Turtle,
                executor: Executor::default(),
                budgets: Budgets::default(),
                profile: false,
                skip: Vec::new(),
                owed: false,
            };
            while let Some(flag) = argv.next() {
                match flag.as_str() {
                    "--envelope" => arguments.envelope = Some(argv.next()?),
                    "--facts" => arguments.facts = Some(argv.next()?),
                    "--vocabularies" => arguments.vocabularies = Some(argv.next()?),
                    "--out" => arguments.out = Some(argv.next()?),
                    "--findings" => arguments.findings = Some(argv.next()?),
                    "--finding-rows" => arguments.finding_rows = Some(argv.next()?),
                    "--not-carried" => arguments.not_carried = Some(argv.next()?),
                    "--format" => arguments.format = Format::named(&argv.next()?)?,
                    "--executor" => arguments.executor = Executor::named(&argv.next()?)?,
                    "--memory-budget-mib" => {
                        arguments.budgets.memory_bytes = memory_budget(&argv.next()?)?;
                    }
                    "--time-budget-seconds" => {
                        arguments.budgets.time = time_budget(&argv.next()?)?;
                    }
                    "--profile" => arguments.profile = true,
                    "--skip" => arguments.skip.push(Skip::named(&argv.next()?)?),
                    "--owed" => arguments.owed = true,
                    _ => return None,
                }
            }
            Some(Command::Convert(arguments))
        }
        "explain" => {
            let mut arguments = Explain {
                directory: argv.next()?,
                vocabularies: None,
            };
            while let Some(flag) = argv.next() {
                match flag.as_str() {
                    "--vocabularies" => arguments.vocabularies = Some(argv.next()?),
                    _ => return None,
                }
            }
            Some(Command::Explain(arguments))
        }
        "survey" => {
            let mut arguments = Surveying {
                directory: argv.next()?,
                folder: argv.next()?,
                envelope: None,
                tsv: None,
                kind: None,
                under: None,
            };
            while let Some(flag) = argv.next() {
                match flag.as_str() {
                    "--envelope" => arguments.envelope = Some(argv.next()?),
                    "--tsv" => arguments.tsv = Some(argv.next()?),
                    "--kind" => arguments.kind = Some(argv.next()?),
                    "--under" => arguments.under = Some(argv.next()?),
                    _ => return None,
                }
            }
            Some(Command::Survey(arguments))
        }
        "coverage" => {
            let command = Command::Coverage {
                directory: argv.next()?,
            };
            argv.next().is_none().then_some(command)
        }
        "library" => {
            let command = Command::Library {
                calls: argv.next()?,
                results: argv.next()?,
            };
            argv.next().is_none().then_some(command)
        }
        _ => None,
    }
}

/// The command's exit status: 0 where it did what it was asked and every entry
/// held, 1 where an entry did not, 2 where it could not do what it was asked.
pub fn run(argv: impl IntoIterator<Item = String>) -> u8 {
    let Some(command) = parse(argv) else {
        eprintln!("{USAGE}");
        return 2;
    };
    let ran = match command {
        Command::Test(arguments) => run_test(&arguments),
        Command::Convert(arguments) => convert(&arguments),
        Command::Explain(arguments) => explain(&arguments),
        Command::Survey(arguments) => survey(&arguments),
        Command::Coverage { directory } => coverage(&directory),
        Command::Library { calls, results } => crate::library::run(&calls, &results),
    };
    ran.unwrap_or_else(|reason| {
        eprintln!("cascade-bridge: {reason}");
        2
    })
}

// A pipe's reader may go away mid-graph; the caller is owed a status, not a panic.
fn out(bytes: &[u8]) -> Result<(), String> {
    let mut stdout = std::io::stdout();
    stdout
        .write_all(bytes)
        .and_then(|()| stdout.flush())
        .map_err(|e| format!("standard output: {e}"))
}

fn written(path: &str, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn iri_of(path: &str) -> Result<String, String> {
    file_iri(path).map_err(|e| format!("{path}: {e}"))
}

/// The adapter's folder and the vocabulary's, with what the crate describes.
fn opened(directory: &str, vocabularies: Option<&str>) -> Result<(Inputs, Description), String> {
    let adapter = Folder::at(directory)?;
    let vocabulary = vocabularies.map(Folder::at).transpose()?;
    let description =
        describe(&adapter.iri, &adapter.read(METADATA)?).map_err(|e| e.to_string())?;
    let vocabulary = vocabulary.map(|folder| folder.with(&description.vocabulary_files));
    Ok((
        Inputs {
            adapter,
            vocabulary,
        },
        description,
    ))
}

fn adapter_line(identifier: Option<&str>, iri: &str) -> String {
    format!("Adapter  {}  ({iri})", identifier.unwrap_or(iri))
}

const FAILING: [Outcome; 2] = [Outcome::Failed, Outcome::Inapplicable];

fn tally(outcomes: &[Outcome]) -> String {
    let mut counts: Vec<(Outcome, usize)> = Vec::new();
    for outcome in outcomes {
        match counts.iter_mut().find(|(o, _)| o == outcome) {
            Some((_, n)) => *n += 1,
            None => counts.push((*outcome, 1)),
        }
    }
    counts
        .iter()
        .map(|(outcome, n)| format!("{n} {}", outcome.as_str()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn run_test(arguments: &Test) -> Result<u8, String> {
    let (mut inputs, description) =
        opened(&arguments.directory, arguments.vocabularies.as_deref())?;
    inputs.adapter = inputs.adapter.with_every_file()?;
    let options = TestOptions {
        datasets: arguments.datasets,
        executor: arguments.executor,
        budgets: arguments.budgets,
    };
    let report = inputs.complete(|adapter, vocabulary| test(adapter, vocabulary, options))?;
    let mut said = format!(
        "{}\nBridge   {NAME} {VERSION}, offers {}\n\n",
        adapter_line(description.identifier.as_deref(), &description.iri),
        report
            .profiles
            .iter()
            .map(|p| p.split('#').nth(1).unwrap_or(p))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let width = report
        .entries
        .iter()
        .map(|entry| entry.name.len())
        .max()
        .unwrap_or(4)
        .max(4);
    for entry in &report.entries {
        let _ = writeln!(
            said,
            "  {:<12} {:<width$}  {:>6} s  {}",
            entry.outcome.as_str(),
            entry.name,
            format!("{:.2}", entry.elapsed.as_secs_f64()),
            entry.description,
        );
    }
    if arguments.owed {
        said.push('\n');
        for entry in &report.entries {
            for line in &entry.unmet {
                let _ = writeln!(said, "Owed     {}  {line}", entry.name);
            }
        }
    }
    let outcomes: Vec<Outcome> = report.entries.iter().map(|entry| entry.outcome).collect();
    let _ = writeln!(said, "\n{}", tally(&outcomes));
    out(said.as_bytes())?;
    if let Some(path) = &arguments.earl {
        written(path, &report.earl)?;
        out(format!("EARL     {path}\n").as_bytes())?;
    }
    if let Some(path) = &arguments.fallbacks {
        let fallbacks: Vec<serde_json::Value> = report
            .fallbacks
            .iter()
            .map(|fallback| {
                serde_json::json!({
                    "query": fallback.query.strip_prefix(&description.iri).unwrap_or(&fallback.query),
                    "reason": fallback.reason,
                })
            })
            .collect();
        let json = serde_json::to_string_pretty(&fallbacks).map_err(|e| e.to_string())?;
        written(path, format!("{json}\n").as_bytes())?;
    }
    Ok(u8::from(outcomes.iter().any(|o| FAILING.contains(o))))
}

/// Resolved as the adapter's `ro-crate-metadata.json` resolves the IRIs it writes.
fn crate_named(adapter: &str, named: &str) -> Result<String, String> {
    let base = oxiri::Iri::parse(format!("{adapter}{METADATA}")).map_err(|e| e.to_string())?;
    Ok(base
        .resolve(named)
        .map_err(|e| format!("--envelope {named}: {e}"))?
        .into_inner())
}

fn skipped(skip: &[Skip]) -> String {
    let names: Vec<&str> = skip.iter().map(|skip| skip.as_str()).collect();
    names.join(", ")
}

fn serialising(stages: &[StageTime]) -> Duration {
    stages
        .iter()
        .filter(|time| time.stage == Stage::Serialising)
        .map(|time| time.elapsed)
        .sum()
}

/// Each stage's time, and what the clock on the wall counted that no stage did.
fn stage_report(what: &str, wall: Duration, stages: &[StageTime]) -> String {
    let counted: Duration = stages.iter().map(|time| time.elapsed).sum();
    let mut said = format!("{what:<8} {:.3} s\n", wall.as_secs_f64());
    for time in stages {
        let _ = writeln!(
            said,
            "  {:<17} {:.3} s",
            time.stage.as_str(),
            time.elapsed.as_secs_f64()
        );
    }
    let _ = writeln!(
        said,
        "  {:<17} {:.3} s",
        "other",
        wall.saturating_sub(counted).as_secs_f64()
    );
    said
}

fn explain(arguments: &Explain) -> Result<u8, String> {
    let (mut inputs, _) = opened(&arguments.directory, arguments.vocabularies.as_deref())?;
    inputs.adapter = inputs.adapter.with_every_file()?;
    let loaded = inputs.complete(load)?;
    let mut said = String::new();
    for explained in loaded.explain() {
        let query = explained
            .query
            .strip_prefix(loaded.iri())
            .unwrap_or(&explained.query);
        match explained.plan {
            Ok(plan) => {
                let _ = write!(said, "Query    {query}\n{plan}\n");
            }
            Err(reason) => {
                let _ = writeln!(said, "Query    {query}\n  evaluated: {reason}\n");
            }
        }
    }
    out(said.as_bytes())?;
    Ok(0)
}

/// What a survey leaves unloaded: it lifts and reads the accounting, and checks and maps nothing.
const SURVEY_SKIPS: [Skip; 3] = [Skip::Schema, Skip::Shapes, Skip::Findings];

fn read_with_iri(path: &std::path::Path) -> Result<(Vec<u8>, String), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let iri = file_iri(path).map_err(|e| e.to_string())?;
    Ok((bytes, iri))
}

fn survey(arguments: &Surveying) -> Result<u8, String> {
    let (mut inputs, _) = opened(&arguments.directory, None)?;
    inputs.adapter = inputs.adapter.with_every_file()?;
    let loaded =
        inputs.complete(|adapter, vocabulary| load_skipping(adapter, vocabulary, &SURVEY_SKIPS))?;
    let envelope = arguments
        .envelope
        .as_deref()
        .map(|named| crate_named(&inputs.adapter.iri, named))
        .transpose()?;
    loaded
        .check_survey(envelope.as_deref())
        .map_err(|e| e.to_string())?;
    let mut surveyed = Survey::new();
    for file in listed(&arguments.folder)? {
        if file.linked {
            surveyed.not_read(&file.name, "a symbolic link, which is not read");
            continue;
        }
        let (bytes, iri) = match read_with_iri(&file.path) {
            Ok(read) => read,
            Err(reason) => {
                surveyed.not_read(&file.name, &reason);
                continue;
            }
        };
        let document = Document {
            iri: &iri,
            bytes: &bytes,
            envelope: envelope.as_deref(),
            facts: None,
        };
        loaded
            .survey(&mut surveyed, &file.name, &document)
            .map_err(|e| e.to_string())?;
    }
    let report = surveyed.report(&Narrowing {
        kind: arguments.kind.clone(),
        under: arguments.under.clone(),
    });
    if let Some(path) = &arguments.tsv {
        written(path, report.tsv().as_bytes())?;
    }
    let mut said = format!(
        "{}\n{}",
        adapter_line(loaded.identifier(), loaded.iri()),
        report.text()
    );
    if let Some(path) = &arguments.tsv {
        let _ = writeln!(said, "TSV      {path}");
    }
    out(said.as_bytes())?;
    Ok(0)
}

fn coverage(directory: &str) -> Result<u8, String> {
    let (mut inputs, _) = opened(directory, None)?;
    inputs.adapter = inputs.adapter.with_every_file()?;
    let loaded = inputs.complete(load)?;
    let rows = loaded.coverage().map_err(|e| e.to_string())?;
    let mut said = String::from("?list\t?place\t?schemaType\t?fieldsBelow\n");
    for row in rows {
        let _ = writeln!(
            said,
            "{}\t{}\t{}\t{}",
            row.list.name(),
            row.place,
            row.schema_type.unwrap_or_default(),
            row.fields_below.map(|n| n.to_string()).unwrap_or_default()
        );
    }
    out(said.as_bytes())?;
    Ok(0)
}

/// The flag that asks for the findings, where one does.
fn findings_flag(arguments: &Convert) -> Option<&'static str> {
    match (&arguments.findings, &arguments.finding_rows) {
        (Some(_), _) => Some("--findings"),
        (None, Some(_)) => Some("--finding-rows"),
        (None, None) => None,
    }
}

fn convert(arguments: &Convert) -> Result<u8, String> {
    if let Some(flag) = findings_flag(arguments).filter(|_| !arguments.skip.is_empty()) {
        return Err(format!(
            "{flag} is not written by a run that skips {}: its findings are missing, and would pass for those of a validated conversion",
            skipped(&arguments.skip)
        ));
    }
    if !arguments.skip.is_empty() {
        eprintln!(
            "cascade-bridge: MEASUREMENT ONLY: this run skips {}; its conversion is not a validated one",
            skipped(&arguments.skip)
        );
    }
    let (mut inputs, _) = opened(&arguments.directory, arguments.vocabularies.as_deref())?;
    inputs.adapter = inputs.adapter.with_every_file()?;
    let loading = Instant::now();
    let loaded = inputs.complete(|adapter, vocabulary| {
        if arguments.profile || !arguments.skip.is_empty() {
            load_skipping(adapter, vocabulary, &arguments.skip)
        } else {
            load(adapter, vocabulary)
        }
    })?;
    let loaded_in = loading.elapsed();
    let bytes = read(&arguments.document)?;
    let iri = iri_of(&arguments.document)?;
    let envelope = arguments
        .envelope
        .as_deref()
        .map(|named| crate_named(&inputs.adapter.iri, named))
        .transpose()?;
    let facts = match &arguments.facts {
        Some(path) => Some((iri_of(path)?, read(path)?)),
        None => None,
    };
    let document = Document {
        iri: &iri,
        bytes: &bytes,
        envelope: envelope.as_deref(),
        facts: facts.as_ref().map(|(iri, bytes)| Facts { iri, bytes }),
    };
    if arguments.owed {
        let unmet = loaded
            .unmet(&document, arguments.options())
            .map_err(|e| e.to_string())?;
        let mut said = format!("Owed     {iri}  {} unmet\n", unmet.len());
        for line in &unmet {
            let _ = writeln!(said, "  {line}");
        }
        out(said.as_bytes())?;
        return Ok(0);
    }
    let converting = Instant::now();
    let conversion = if arguments.profile {
        let (conversion, queries) = loaded
            .convert_profiled_with(&document, arguments.options())
            .map_err(|e| e.to_string())?;
        for query in &queries {
            eprintln!(
                "Query    {}  {} run(s), {} row(s), {:.3} s, {} give-up(s), {}, {}",
                query.iri,
                query.executions,
                query.rows,
                query.elapsed.as_secs_f64(),
                query.give_ups,
                query.stage.map_or("in no stage", Stage::as_str),
                match (arguments.executor, query.fallback.as_deref()) {
                    (Executor::Spareval, _) => "evaluated".to_owned(),
                    (_, Some(why)) => format!("evaluated: {why}"),
                    (_, None) => "compiled".to_owned(),
                },
            );
        }
        conversion
    } else {
        loaded
            .convert_with(&document, arguments.options())
            .map_err(|e| e.to_string())?
    };
    let converted_in = converting.elapsed();
    if let (Some(_), Some(unvalidated)) = (findings_flag(arguments), &conversion.unvalidated) {
        return Err(unvalidated.clone());
    }
    let graph = conversion
        .graph(arguments.format)
        .map_err(|e| e.to_string())?;
    if let Some(unvalidated) = &conversion.unvalidated {
        eprintln!("cascade-bridge: {unvalidated}");
    }
    eprint!(
        "{}\nDocument {iri}  {} record(s), {} triples, {} finding(s)\nDetect   {}\n",
        adapter_line(loaded.identifier(), loaded.iri()),
        conversion.records,
        conversion.triples,
        conversion.finding_count,
        match conversion.detected {
            Some(true) => "true",
            Some(false) => "false: this adapter does not claim this document, converted anyway",
            None => "the adapter names no bridge:detectQuery",
        }
    );
    if !conversion.skipped.is_empty() {
        eprintln!(
            "Skipped  {}: a measurement, not a validated conversion",
            skipped(&conversion.skipped)
        );
    }

    // Before the graph, so a findings file that cannot be written leaves standard output empty.
    if let Some(path) = &arguments.findings {
        // Created first, since its own IRI names the document; not emptied, so a run that
        // fails leaves a committed oracle as it was.
        std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(path)
            .map_err(|e| format!("{path}: {e}"))?;
        let at = iri_of(path)?;
        let findings = conversion
            .findings(arguments.format, Some(&at))
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        written(path, &findings)?;
        eprintln!("Findings {path}");
    }
    if let Some(path) = &arguments.finding_rows {
        let rows = conversion
            .finding_rows()
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        written(path, &rows)?;
        eprintln!("Rows     {path}");
    }
    if let Some(path) = &arguments.not_carried {
        let mut rows = String::from("?place\t?count\t?first\n");
        for row in conversion.not_carried_rows().unwrap_or_default() {
            let _ = writeln!(rows, "{}\t{}\t{}", row.place, row.count, row.first);
        }
        written(path, rows.as_bytes())?;
        eprintln!("Left out {path}");
    }

    if let Some(stages) = conversion.stages() {
        eprint!(
            "{}{}",
            stage_report("Load", loaded_in, loaded.load_stages()),
            stage_report("Convert", converted_in + serialising(&stages), &stages)
        );
    }

    match &arguments.out {
        Some(path) => {
            written(path, &graph)?;
            eprintln!("Graph    {path}");
        }
        None => out(&graph)?,
    }
    Ok(0)
}

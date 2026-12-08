use cascade_convert::convert;
use cascade_convert_fhir_r4::FhirR4;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

/// The document becomes a tree of many small pieces; this allocator makes and frees them in
/// about half the time of the system's.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

const USAGE: &str =
    "usage: cascade-convert <tables folder> <document> [--out <file.nt>] [--findings <file.tsv>]";

fn run(arguments: &[String]) -> Result<(), String> {
    let [tables, document, options @ ..] = arguments else {
        return Err(USAGE.to_owned());
    };
    let option = |name: &str| {
        options
            .iter()
            .position(|given| given == name)
            .and_then(|at| options.get(at + 1))
    };
    let started = Instant::now();
    let adapter = FhirR4::load(Path::new(tables))?;
    let loaded = started.elapsed();
    let clock = Instant::now();
    let bytes = std::fs::read(document).map_err(|error| format!("{document}: {error}"))?;
    let read = clock.elapsed();
    let converted = convert(&bytes, &adapter)?;

    let clock = Instant::now();
    let mut rows: Vec<String> = converted
        .findings
        .iter()
        .map(|finding| {
            let value = finding
                .value
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default();
            format!(
                "<{}>\t{:?}\t{:?}\t{value}\n",
                finding.gap, finding.record, finding.at
            )
        })
        .collect();
    rows.sort_unstable();
    rows.dedup();
    let serialised = clock.elapsed();
    let clock = Instant::now();
    if let Some(out) = option("--out") {
        std::fs::write(out, &converted.graph).map_err(|error| format!("{out}: {error}"))?;
    }
    if let Some(out) = option("--findings") {
        std::fs::write(
            out,
            format!("?body\t?record\t?at\t?value\n{}", rows.concat()),
        )
        .map_err(|error| format!("{out}: {error}"))?;
    }
    let written = clock.elapsed();

    eprintln!("{:>9.3} s  load the adapter's tables", loaded.as_secs_f64());
    eprintln!("{:>9.3} s  read the file", read.as_secs_f64());
    for (name, took) in &converted.timings {
        eprintln!("{:>9.3} s  {name}", took.as_secs_f64());
    }
    eprintln!("{:>9.3} s  sort the findings", serialised.as_secs_f64());
    eprintln!("{:>9.3} s  write the files", written.as_secs_f64());
    eprintln!("{:>9.3} s  in all", started.elapsed().as_secs_f64());
    eprintln!(
        "{} records, {} triples, {} findings",
        converted.records,
        converted.triples,
        rows.len()
    );
    for (what, times) in &converted.not_built {
        eprintln!("not built: {what}, {times} time(s)");
    }
    Ok(())
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cascade-convert: {error}");
            ExitCode::from(2)
        }
    }
}

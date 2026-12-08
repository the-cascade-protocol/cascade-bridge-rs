//! The command-line program of an adapter: one document converted natively. An adapter's own
//! program is `fn main() -> ExitCode { cascade_convert::cli::main::<Its>() }`.

use crate::convert::{convert_asking, Asked};
use crate::facts::Supplied;
use crate::package::{load, Packaged};
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

const OPTIONS: &str = "<adapter folder> <document> [--facts <file.ttl>] [--out <file.nt>] \
                       [--findings <file.tsv>] [--not-carried <file.tsv>] [--source-schema]";

fn run<A: Packaged>(arguments: &[String]) -> Result<(), String> {
    let [folder, document, options @ ..] = arguments else {
        return Err(format!("usage: {} {OPTIONS}", A::PROGRAM));
    };
    let option = |name: &str| {
        options
            .iter()
            .position(|given| given == name)
            .and_then(|at| options.get(at + 1))
    };
    let written = |file: &String, text: String| {
        std::fs::write(file, text).map_err(|error| format!("{file}: {error}"))
    };
    let started = Instant::now();
    let adapter: A = load(Path::new(folder))?;
    let loaded = started.elapsed();
    let bytes = std::fs::read(document).map_err(|error| format!("{document}: {error}"))?;
    let facts = option("--facts")
        .map(|file| std::fs::read_to_string(file).map_err(|error| format!("{file}: {error}")))
        .transpose()?;
    let supplied = facts.as_deref().map(|turtle| Supplied {
        iri: "urn:cascade:facts",
        turtle,
    });
    let asked = Asked {
        not_carried: A::TELLS_NOT_CARRIED && option("--not-carried").is_some(),
        source_schema: options.iter().any(|given| given == "--source-schema"),
    };
    let converted = convert_asking(&bytes, &adapter, supplied, asked)?;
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
    if let Some(out) = option("--out") {
        written(out, converted.graph)?;
    }
    if let Some(out) = option("--findings") {
        written(out, format!("gap\trecord\tat\tvalue\n{}", rows.concat()))?;
    }
    if let Some(out) = option("--not-carried").filter(|_| asked.not_carried) {
        let places: String = converted
            .not_carried
            .iter()
            .map(|row| format!("{}\t{}\t{}\n", row.place, row.count, row.first))
            .collect();
        written(out, format!("place\tcount\tfirst\n{places}"))?;
    }
    eprintln!("{:>9.3} s  load the adapter", loaded.as_secs_f64());
    for (name, took) in &converted.timings {
        eprintln!("{:>9.3} s  {name}", took.as_secs_f64());
    }
    eprintln!("{:>9.3} s  in all", started.elapsed().as_secs_f64());
    eprintln!(
        "{} records, {} triples, {} findings",
        converted.records,
        converted.triples,
        rows.len()
    );
    Ok(())
}

/// Converts the document the command line names, and says on standard error how long each
/// stage took.
pub fn main<A: Packaged>() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run::<A>(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}: {error}", A::PROGRAM);
            ExitCode::from(2)
        }
    }
}

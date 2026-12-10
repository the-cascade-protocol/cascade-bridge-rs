# cascade-bridge-rs

**The Cascade converter**: the crate `cascade-convert`, which turns a source document into Cascade triples by running
an adapter's tables. A table belongs to one kind of record; each of its rows names a path in the source, a predicate,
and the rule that reads the value there. The crate knows no source format: an adapter brings its tables, the rules its
format alone needs, and which parts of a document are records.

The adapters, each built with this crate into one WebAssembly module of its own:

- [cascade-bridge-adapter-fhir-r4](https://github.com/the-cascade-protocol/cascade-bridge-adapter-fhir-r4): FHIR R4 JSON.
- [cascade-bridge-adapter-ccda](https://github.com/the-cascade-protocol/cascade-bridge-adapter-ccda): C-CDA R2.1 XML.

[The Cascade hub](https://reference.cascadeprotocol.org/) says where to go for each thing, and lists every repository.

## What the crate holds

- `convert`: one document in; its graph as N-Triples, its findings, and, where the caller asks, the places nothing
  carried and what the document breaks of its format's schema.
- The shared rules, in `src/rules.rs`, each with its vectors in `vectors/`: what it is given and what it must write.
- How a record and a version are named.
- Reading XML into the same tree a JSON document is, so that every rule and path works on both.
- What every adapter writes the same way, in `src/write.rs` and `src/organization.rs`: a quantity, a range's bounds,
  a padded time, why a value is absent, and an organization's name, roles and duplicates.
- What every adapter is shipped as: the module for JavaScript (`wasm_module!`) and the command-line program
  (`cli::main`), each made from an adapter in a line.
- The scripts an adapter is built, packed and checked with, in `adapter/`. An adapter runs them through its own
  `adapter.sh`, at the commit of this repository it is built on.
- The steps of an adapter's workflow, in `.github/actions/adapter-*`: its check, its build, the release of a build
  and the pruning of a closed pull request's. An adapter's workflow names them at that same commit.

## Status: DRAFT

No compatibility is promised.

## Licence

Apache-2.0.

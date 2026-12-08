# cascade-bridge-rs

**The Cascade converter**: the crate `cascade-convert`, which turns a source document into Cascade triples by running
an adapter's tables. A table belongs to one kind of record; each of its rows names a path in the source, a predicate,
and the rule that reads the value there. The crate knows no source format: an adapter brings its tables, the rules its
format alone needs, and which parts of a document are records.

The adapters, each built with this crate into one WebAssembly module of its own:

- [cascade-bridge-adapter-fhir-r4](https://github.com/the-cascade-protocol/cascade-bridge-adapter-fhir-r4): FHIR R4 JSON.
- [cascade-bridge-adapter-ccda](https://github.com/the-cascade-protocol/cascade-bridge-adapter-ccda): C-CDA R2.1 XML.

## What the crate holds

- `convert`: one document in; its graph as N-Triples, its findings, and, where the caller asks, the places nothing
  carried and what the document breaks of its format's schema.
- The shared rules, in `crates/convert/src/rules.rs`, each with its vectors in `crates/convert/vectors/`: what it is
  given and what it must write.
- How a record and a version are named.
- Reading XML into the same tree a JSON document is, so that every rule and path works on both.
- The check of a document against a JSON Schema (feature `json-schema`) or an XML Schema (feature `xsd`).

## Status: DRAFT

No compatibility is promised.

## Licence

Apache-2.0.

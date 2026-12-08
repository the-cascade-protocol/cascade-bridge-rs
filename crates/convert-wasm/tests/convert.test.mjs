// The built module, run in Node: sh crates/convert-wasm/build.sh, then node --test crates/convert-wasm/tests/convert.test.mjs
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import init, { FhirR4 } from "../dist/cascade_convert.js";

const here = (path) => new URL(path, import.meta.url);
await init({ module_or_path: readFileSync(here("../dist/cascade_convert_bg.wasm")) });

const tables = here("../../convert-fhir-r4/tables/");
const files = new Map(
  readdirSync(tables)
    .filter((name) => /\.(yaml|ttl)$/.test(name))
    .map((name) => [name, readFileSync(new URL(name, tables), "utf8")]),
);
const bytes = (document) => new TextEncoder().encode(JSON.stringify(document));
const laboratory = [
  { coding: [{ system: "http://terminology.hl7.org/CodeSystem/observation-category", code: "laboratory" }] },
];

test("a lab result is converted to a record, its triples as N-Triples", () => {
  const conversion = new FhirR4(files).convert(
    bytes({
      resourceType: "Bundle",
      entry: [{ resource: { resourceType: "Observation", category: laboratory, status: "final" } }],
    }),
  );
  const graph = new TextDecoder().decode(conversion.graph);
  assert.equal(conversion.records, 1);
  assert.equal(conversion.triples, graph.split("\n").length - 1);
  assert.match(graph, /> <https:\/\/ns\.cascadeprotocol\.org\/cascade#workflowStatus> "final" \.\n/);
  assert.deepEqual(conversion.findings, []);
});

test("what a row refuses is a finding: its gap, its record and where in it, and the value", () => {
  const conversion = new FhirR4(files).convert(
    bytes({
      resourceType: "Bundle",
      entry: [{ resource: { resourceType: "Observation", category: laboratory, issued: "2019-03-05T10:00:00Z" } }],
    }),
  );
  assert.deepEqual(conversion.findings, [
    {
      gap: "https://ns.cascadeprotocol.org/adapter/fhir-r4/v1-draft#issuedNotCarried",
      record: "/entry/0",
      at: "/resource/issued",
      value: '"2019-03-05T10:00:00Z"',
    },
  ]);
});

test("an adapter without one of its files is refused, naming the file", () => {
  const without = new Map(files);
  without.delete("vital-signs.ttl");
  assert.throws(() => new FhirR4(without), /vital-signs\.ttl/);
});

test("a document that is not JSON is refused", () => {
  assert.throws(() => new FhirR4(files).convert(new TextEncoder().encode("{")), /not JSON/);
});

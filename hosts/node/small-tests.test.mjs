// The parts of small-tests.mjs that need no adapter: `change`, and where the adapter is found.
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { DOMParser } from "@xmldom/xmldom";
import xpath from "xpath";
import * as helper from "./small-tests.mjs";

const { change } = helper;

test("change removes an element of an array, leaving no hole", () => {
  assert.deepEqual(change({ category: ["medication", "food"] }, "category[0]", undefined), { category: ["food"] });
});

test("change removes a member of an object", () => {
  assert.deepEqual(change({ a: 1, b: 2 }, "a", undefined), { b: 2 });
});

test("change makes an array where the next step of a missing place is an index", () => {
  assert.deepEqual(change({}, "identifier[0].value", "x"), {
    identifier: [{ value: "x" }],
  });
});

test("change makes an object where the next step of a missing place is a name", () => {
  assert.deepEqual(change({}, "code.text", "x"), { code: { text: "x" } });
});

test("change copies: the document it was given is not touched", () => {
  const source = { a: { b: 1 } };
  change(source, "a.b", 2);
  assert.deepEqual(source, { a: { b: 1 } });
});

const xml = `<?xml version="1.0"?>
<doc xmlns="urn:hl7-org:v3" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:sdtc="urn:hl7-org:sdtc">
  <item id="a" code="1"><name>Codeine</name><value xsi:type="CD" code="X"/></item>
  <item id="b" code="2"><sdtc:text>by prefix</sdtc:text></item>
</doc>
`;
// What real XPath reads: the default namespace removed so a path needs no prefix, `sdtc:` bound.
const read = (text, path) => {
  const document = new DOMParser().parseFromString(text.replace(' xmlns="urn:hl7-org:v3"', ""), "text/xml");
  return xpath
    .useNamespaces({ sdtc: "urn:hl7-org:sdtc", xsi: "http://www.w3.org/2001/XMLSchema-instance" })(path, document)
    .map((node) => node.nodeValue ?? node.textContent);
};

test("change on XML text writes the path without the document's default namespace, and keeps it on the root", () => {
  const changed = change(xml, "/doc/item[@id='b']/@code", "9");
  assert.equal(changed, xml.replace('code="2"', 'code="9"'));
  assert.deepEqual(read(changed, "/doc/item[2]/@code"), ["9"]);
});

test("change binds sdtc: and xsi: as the document declares them, and sets an element's text", () => {
  assert.deepEqual(read(change(xml, "//sdtc:text", "A < B"), "//sdtc:text"), ["A < B"]);
  assert.deepEqual(read(change(xml, "//value/@xsi:type", "CE"), "//value/@xsi:type"), ["CE"]);
});

test("change removes an attribute and an element, and makes what the path needs: the nth repeat, a chain", () => {
  assert.deepEqual(read(change(xml, "//item[@id='a']/@code", undefined), "//item/@code"), ["2"]);
  assert.deepEqual(read(change(xml, "//item[@id='a']", undefined), "//item/@id"), ["b"]);
  assert.deepEqual(read(change(xml, "/doc/item[3]/name/@lang", "en"), "//item[3]/name/@lang"), ["en"]);
});

test("change refuses a path that selects several places or, to remove, none, and one it cannot make", () => {
  assert.throws(() => change(xml, "//item/@code", "9"), /\/\/item\/@code selects 2 places/);
  assert.throws(() => change(xml, "//item[@id='a']/@gone", undefined), /selects nothing/);
  assert.throws(() => change(xml, "/doc/item[7]/@id", "e"), /item\[7\] is not a place/);
  assert.throws(() => change(xml, "//item[@id='z']/@code", "9"), /selects nothing/);
  assert.throws(() => change("<a><b></a>", "/a", "x"), /not well formed/);
});

test("add puts XML at the end of the one element a path selects, and refuses a path that selects none", () => {
  const added = helper.add(xml, "/doc", `<item id="e"><sdtc:text>x</sdtc:text></item>`);
  assert.deepEqual(read(added, "//item/@id"), ["a", "b", "e"]);
  assert.deepEqual(read(added, "//item[3]/sdtc:text"), ["x"]);
  assert.throws(() => helper.add(xml, "//other", "<x/>"), /selects no element/);
});

test("notesAt keeps both values of a note raised twice at one place, as a list, and one value as it was", () => {
  const row = (value) => `"ccda:codeSystemNotMapped"\t\t\t"${value}"`;
  const rows = (...values) => ({
    findingRows: new TextEncoder().encode(["body\tof\tplace\ttext", ...values.map(row)].join("\n")),
  });
  assert.deepEqual(helper.notesAt(rows("1.2", "3.4"), "")[""], { "ccda:codeSystemNotMapped": ["1.2", "3.4"] });
  assert.deepEqual(helper.notesAt(rows("1.2"), "")[""], { "ccda:codeSystemNotMapped": "1.2" });
  assert.deepEqual(helper.notesAt(rows("1.2", "1.2"), "")[""], { "ccda:codeSystemNotMapped": "1.2" });
});

test("adapterRoot is the nearest folder above the start that holds ro-crate-metadata.json", () => {
  const root = mkdtempSync(join(tmpdir(), "adapter-"));
  writeFileSync(join(root, "ro-crate-metadata.json"), "{}");
  mkdirSync(join(root, "tests", "deeper"), { recursive: true });
  assert.equal(helper.adapterRoot(join(root, "tests", "deeper")), root);
  assert.equal(helper.adapterRoot(root), root);
});

test("adapterRoot with no ro-crate-metadata.json above the start says what it looked for and where", () => {
  const lone = mkdtempSync(join(tmpdir(), "no-adapter-"));
  const said = (error) => error.message.includes("ro-crate-metadata.json") && error.message.includes(lone);
  assert.throws(() => helper.adapterRoot(lone), said);
});

test("documentOf reads who the document is attributed to, and each role, from the source's writing node", () => {
  const nodes = {
    arrival: { "oa:hasSource": ["source"] },
    source: { "prov:wasAttributedTo": ["org"], "prov:wasGeneratedBy": ["custody", "authoring"] },
    custody: { "prov:qualifiedAssociation": ["c"] },
    authoring: { "prov:qualifiedAssociation": ["a"] },
    c: { "prov:agent": ["org"], "prov:hadRole": ["cascade:CustodianRole"] },
    a: { "prov:agent": ["org"], "prov:hadRole": ["cascade:AuthorRole"] },
  };
  const { attributedTo, associations } = helper.documentOf((id) => nodes[id] ?? {}, nodes.arrival);
  assert.deepEqual(attributedTo, ["org"]);
  assert.deepEqual(associations, [
    { agent: "org", role: "cascade:AuthorRole" },
    { agent: "org", role: "cascade:CustodianRole" },
  ]);
});

test("documentOf of a source nobody is attributed to is empty", () => {
  assert.deepEqual(helper.documentOf(() => ({}), {}), { attributedTo: [], associations: [] });
});

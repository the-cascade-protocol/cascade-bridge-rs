// The parts of small-tests.mjs that need no adapter: `change`, and where the adapter is found.
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import * as helper from "./small-tests.mjs";

const { change } = helper;

test("change removes an element of an array, leaving no hole", () => {
  assert.deepEqual(change({ category: ["medication", "food"] }, "category[0]", undefined), { category: ["food"] });
});

test("change removes a member of an object", () => {
  assert.deepEqual(change({ a: 1, b: 2 }, "a", undefined), { b: 2 });
});

test("change makes an array where the next step of a missing place is an index", () => {
  assert.deepEqual(change({}, "identifier[0].value", "x"), { identifier: [{ value: "x" }] });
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
  <item id="a" code="1"><name>Codeine &amp; "more"</name><value xsi:type="CD" code="X"/></item>
  <item id="b" code="2"><name><![CDATA[<raw>]]></name><sdtc:text>by prefix</sdtc:text></item>
  <!-- <item id="c"/> -->
  <item id='d' code='3'/>
</doc>
`;
const { read, readAll } = helper;

test("read gives an attribute's value, and the first when the path selects several", () => {
  assert.equal(read(xml, "//item/@code"), "1");
  assert.deepEqual(readAll(xml, "//item/@code"), ["1", "2", "3"]);
});

test("read gives an element's text with its entities decoded, a CDATA section as it was written", () => {
  assert.equal(read(xml, "/doc/item[1]/name"), 'Codeine & "more"');
  assert.equal(read(xml, "/doc/item[2]/name"), "<raw>");
});

test("read gives undefined where the path selects nothing, and a comment holds no element", () => {
  assert.equal(read(xml, "//item/@missing"), undefined);
  assert.equal(read(xml, "//item[@id='c']"), undefined);
});

test("read: a predicate is a position, an attribute's value, or a child's value", () => {
  assert.equal(read(xml, "//item[2]/@id"), "b");
  assert.equal(read(xml, "//item[@code='3']/@id"), "d");
  assert.equal(read(xml, "//item[value/@xsi:type='CD']/@id"), "a");
  assert.equal(read(xml, "//item[name='<raw>']/@id"), "b");
});

test("read matches a name as the document writes it: a prefix where it has one, none where it has none", () => {
  assert.equal(read(xml, "//sdtc:text"), "by prefix");
  assert.equal(read(xml, "//value/@xsi:type"), "CD");
});

test("read refuses a step it does not know, naming it", () => {
  assert.throws(() => read(xml, "//item/following-sibling::item"), /following-sibling/);
});

test("change on a document that is XML text sets an attribute, and leaves every other byte as it was", () => {
  const changed = change(xml, "//item[@id='b']/@code", "9");
  assert.equal(changed, xml.replace('id="b" code="2"', 'id="b" code="9"'));
});

test("change sets the text of an element, replacing what was in it, and escapes what XML needs", () => {
  const changed = change(xml, "/doc/item[1]/name", "A < B & C");
  assert.match(changed, /<name>A &lt; B &amp; C<\/name>/);
  assert.equal(read(changed, "/doc/item[1]/name"), "A < B & C");
});

test("change sets the text of an element written empty", () => {
  assert.match(change(xml, "//item[@id='d']", "text"), /<item id='d' code='3'>text<\/item>/);
});

test("change removes an attribute, and an element with the line it stood on", () => {
  assert.equal(read(change(xml, "//item[@id='a']/@code", undefined), "//item[@id='a']/@code"), undefined);
  const without = change(xml, "//item[@id='a']", undefined);
  assert.deepEqual(readAll(without, "//item/@id"), ["b", "d"]);
  assert.ok(!without.includes("\n\n"));
});

test("change makes the attribute, the element or the nth repeat a path needs", () => {
  assert.equal(read(change(xml, "//item[@id='d']/@extra", "x"), "//item[@id='d']/@extra"), "x");
  assert.equal(read(change(xml, "//item[@id='d']/name", "n"), "//item[@id='d']/name"), "n");
  assert.deepEqual(readAll(change(xml, "/doc/item[4]/@id", "e"), "//item/@id"), ["a", "b", "d", "e"]);
});

test("change refuses a path that selects several places, saying how many, and a place it cannot make", () => {
  assert.throws(() => change(xml, "//item/@code", "9"), /selects 3 places/);
  assert.throws(() => change(xml, "/doc/item[7]/@id", "e"), /item\[7\]/);
  assert.throws(() => change(xml, "//item[@id='z']/@code", "9"), /selects nothing/);
  assert.throws(() => change(xml, "//other/@id", "e"), /selects nothing/);
});

test("add puts XML at the end of the element a path selects, into an element written empty too", () => {
  const added = helper.add(xml, "/doc", `<item id="e"/>`);
  assert.deepEqual(readAll(added, "//item/@id"), ["a", "b", "d", "e"]);
  assert.equal(read(helper.add(xml, "//item[@id='d']", "<name>n</name>"), "//item[@id='d']/name"), "n");
  assert.throws(() => helper.add(xml, "//item", "<x/>"), /selects 3 places/);
});

test("change removing a place the document does not hold is no change", () => {
  assert.equal(change(xml, "//item[@id='a']/@missing", undefined), xml);
});

test("plain writes a record's place as a person writes XPath, and leaves a JSON pointer as it is", () => {
  const step = (name, uri = "urn:hl7-org:v3", n = 1) => `/*[local-name()='${name}' and namespace-uri()='${uri}'][${n}]`;
  const place = step("doc") + step("item", undefined, 2) + step("text", "urn:hl7-org:sdtc");
  assert.equal(helper.plain(place), "/doc/item[2]/sdtc:text");
  assert.equal(helper.plain("/entry/1"), "/entry/1");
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

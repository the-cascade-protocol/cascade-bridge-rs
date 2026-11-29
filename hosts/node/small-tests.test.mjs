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

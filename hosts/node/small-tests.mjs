// What an adapter's small tests call. `convert` runs the adapter the test file sits in over one
// document and gives back what it made as plain objects; `change` copies a document with one place
// set or removed. The vocabulary is read from the clone beside the adapter that is named as the
// repository its crate names.
import { existsSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { Adapter, describe } from "../../package/dist/node.js";
import { complete, Folder, METADATA } from "./host.mjs";

// The names this file reads the graph by; an adapter's queries add the prefixes they declare.
const PREFIXES = {
  "https://ns.cascadeprotocol.org/cascade#": "cascade:",
  "http://www.w3.org/2001/XMLSchema#": "xsd:",
  "http://www.w3.org/ns/prov#": "prov:",
  "http://purl.org/pav/": "pav:",
  "http://www.w3.org/ns/oa#": "oa:",
  "http://www.w3.org/1999/02/22-rdf-syntax-ns#": "rdf:",
  "https://ns.cascadeprotocol.org/bridge/v1-draft#": "bridge:",
};

let loaded;
function adapter() {
  if (loaded === undefined) {
    const root = adapterRoot(dirname(resolve(process.argv[1])));
    const folder = new Folder(root).withEveryFile();
    const description = describe(folder.iri, folder.read(METADATA));
    const repository = description.vocabulary?.repository;
    const beside = repository && resolve(root, "..", basename(repository));
    const vocabulary = repository && new Folder(beside).with(description.vocabulary.files);
    loaded = {
      folder,
      bridge: complete({ adapter: folder, vocabulary }, (a, v) => Adapter.load(a, v)),
      prefixes: Object.entries({ ...declared(folder), ...PREFIXES }).sort(([a], [b]) => b.length - a.length),
    };
  }
  return loaded;
}

function declared(folder) {
  const taken = new Set(Object.values(PREFIXES));
  const found = {};
  for (const key of [...folder.files.keys()].filter((key) => key.endsWith(".rq")).sort()) {
    const query = new TextDecoder().decode(folder.files.get(key));
    for (const [, name, iri] of query.matchAll(/^PREFIX\s+([A-Za-z][\w.-]*:)\s*<([^>]*)>/gim)) {
      if (!taken.has(name)) found[iri] ??= name;
    }
  }
  return found;
}

function short(iri) {
  for (const [namespace, prefix] of loaded.prefixes) {
    if (iri.startsWith(namespace)) return prefix + iri.slice(namespace.length);
  }
  return iri;
}

const TERM = String.raw`(<[^>]*>|_:\S+|"(?:[^"\\]|\\.)*"(?:\^\^<[^>]*>|@[A-Za-z0-9-]+)?)`;
const TRIPLE = new RegExp(String.raw`^${TERM}\s+${TERM}\s+${TERM}\s*\.\s*$`);

// An IRI is its text, shortened by a prefix where one fits; a plain string is itself; a string in a
// language is `value@language`; any other literal is `value^^type`, so a date reads "2019-03-14^^xsd:date";
// a blank node, or a number a row writes bare, is its text.
function term(text) {
  if (text.startsWith("<")) return short(text.slice(1, -1));
  if (!text.startsWith('"')) return text;
  const [, escaped, datatype, language] = /^"((?:[^"\\]|\\.)*)"(?:\^\^<([^>]*)>|@(.+))?$/.exec(text);
  const value = JSON.parse(
    `"${escaped.replace(/\\U([0-9A-Fa-f]{8})/g, (_, hex) => String.fromCodePoint(parseInt(hex, 16)))}"`,
  );
  if (language !== undefined) return `${value}@${language}`;
  return datatype === undefined || datatype.endsWith("#string") ? value : `${value}^^${short(datatype)}`;
}

function nodes(ntriples) {
  const bySubject = new Map();
  for (const line of ntriples.split("\n")) {
    const triple = TRIPLE.exec(line);
    if (triple === null) continue;
    const [s, p, o] = triple.slice(1).map(term);
    const node = bySubject.get(s) ?? bySubject.set(s, { id: s }).get(s);
    (node[p] ??= []).push(o);
  }
  for (const node of bySubject.values()) for (const key of Object.keys(node)) if (key !== "id") node[key].sort();
  return bySubject;
}

// What the adapter makes of `document` (an object is written as JSON, a string as it is), for the
// record at `at`, a JSON pointer ("" for a document that is one record):
// - `version`: the facts it wrote; `record`: the record they are a version of; `arrival`: how it
//   arrived. Each is keyed by term, every value a sorted list; a term not written is undefined.
// - `absent`: each value the source said was absent and why, as { property: reason }.
// - `notes`: what it reported, as { place in the record: { note: value } }; a note on no one place,
//   such as the source schema's, is under "".
// - `node(term)`: the node a term of the version points at, such as `node(version["cascade:resultQuantity"])`, in
//   the shape of `version`; { } where the adapter wrote none, so a test fails on the value it expected. It also
//   takes a node's id, `node(version["cascade:resultQuantity"][0])`.
// `envelope` is an IRI against the adapter's crate ("#envelope-resource"); `facts` a path in the adapter.
export function convert(document, { at = "", envelope, facts } = {}) {
  const { conversion, get, arrivals, placeOf } = run(document, envelope, facts);
  const arrival = arrivals.find((node) => placeOf(node) === at);
  if (arrival === undefined) {
    const places = arrivals.map((node) => JSON.stringify(placeOf(node))).join(", ") || "none";
    throw new Error(`the adapter made no record of the document at "${at}"; the places it made one at: ${places}`);
  }
  const version = get(arrival["bridge:arrivedAs"][0]);
  const record = get(version["prov:specializationOf"]?.[0]);
  const absent = Object.fromEntries(
    (version["cascade:valueAbsentForReason"] ?? []).map((id) => [
      get(id)["cascade:absentValueProperty"][0],
      get(id)["cascade:absentReasonCode"][0],
    ]),
  );
  const node = (term) => get(Array.isArray(term) ? term[0] : term);
  return { version, record, arrival, absent, notes: notesAt(conversion, at), node };
}

// What the adapter reported about the resource at `at` when it made no record of it, such as a vital sign,
// as `notes` of `convert`. It throws where the adapter did make a record there: use `convert`.
export function reportedWithoutRecord(document, { at = "", envelope, facts } = {}) {
  const { conversion, arrivals, placeOf } = run(document, envelope, facts);
  if (arrivals.some((node) => placeOf(node) === at)) {
    throw new Error(`the adapter made a record of the document at "${at}": use convert`);
  }
  return notesAt(conversion, at);
}

function notesAt(conversion, at) {
  const notes = {};
  for (const row of new TextDecoder().decode(conversion.findingRows).split("\n").slice(1)) {
    const [body, of, place, value] = row.replace(/\r$/, "").split("\t").map((cell) => (cell ? term(cell) : undefined));
    if (body === undefined || (of ?? "") !== at) continue;
    (notes[place ?? ""] ??= {})[body] = value;
  }
  return notes;
}

function run(document, envelope, facts) {
  const { folder, bridge } = adapter();
  const bytes = new TextEncoder().encode(typeof document === "string" ? document : JSON.stringify(document));
  const conversion = bridge.convert(
    {
      iri: "file:///small-tests/document",
      bytes,
      envelope: envelope && new URL(envelope, `${folder.iri}${METADATA}`).href,
      facts: facts && { iri: `${folder.iri}${facts}`, bytes: folder.read(facts) },
    },
    { format: "ntriples", findings: true, census: true, findingRows: true },
  );
  const made = nodes(new TextDecoder().decode(conversion.graph));
  const get = (id) => made.get(id) ?? {};
  const arrivals = [...made.values()].filter((node) => node["bridge:arrivedAs"]);
  const placeOf = (node) => get(node["oa:hasSelector"]?.[0])["rdf:value"]?.[0];
  return { conversion, get, arrivals, placeOf };
}

// A copy of `document` with the place at `path` set to `value`, or removed where `value` is
// undefined. A path is written as JavaScript writes it: "code.coding[0].display".
export function change(document, path, value) {
  const copy = structuredClone(document);
  const steps = path.replace(/\[(\d+)\]/g, ".$1").split(".");
  let holder = copy;
  steps.slice(0, -1).forEach((step, index) => {
    holder = holder[step] ??= /^\d+$/.test(steps[index + 1]) ? [] : {};
  });
  const last = steps.at(-1);
  if (value !== undefined) holder[last] = value;
  else if (Array.isArray(holder)) holder.splice(Number(last), 1);
  else delete holder[last];
  return copy;
}

// The adapter's folder: the nearest one at or above `start` that holds the crate's metadata file, so a test
// runs from the adapter's root, from its tests folder or from anywhere else.
export function adapterRoot(start) {
  for (let folder = resolve(start); ; folder = dirname(folder)) {
    if (existsSync(join(folder, METADATA))) return folder;
    if (dirname(folder) === folder) throw new Error(`no ${METADATA} in ${resolve(start)} or any folder above it`);
  }
}

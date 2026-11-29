// What an adapter's small tests call. `convert` runs the adapter the test file sits in over one
// document and gives back what it made as plain objects; `change` copies a document with one place
// set or removed. The vocabulary is read from the clone beside the adapter that is named as the
// repository its crate names.
import { existsSync } from "node:fs";
import { createRequire } from "node:module";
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
// record at `at`: a JSON pointer ("" for a document that is one record), or, for an XML document, the
// record's XPath as `plain` writes it, or `//` and the end of it where that names one record
// ("//entry/act/entryRelationship/observation"):
// - `version`: the facts it wrote; `record`: the record they are a version of; `arrival`: how it
//   arrived. Each is keyed by term, every value a sorted list; a term not written is undefined.
// - `absent`: each value the source said was absent and why, as { property: reason }.
// - `notes`: what it reported, as { place in the record: { note: value } }; a note on no one place,
//   such as the source schema's, is under "". In an XML document the whole document is the source
//   record, so `notes` holds every note of it: a place inside the record at `at` is written relative
//   to it ("value/@code"), any other from the document element ("/ClinicalDocument/code").
// - `node(term)`: the node a term of the version points at, such as `node(version["cascade:resultQuantity"])`, in
//   the shape of `version`; { } where the adapter wrote none, so a test fails on the value it expected. It also
//   takes a node's id, `node(version["cascade:resultQuantity"][0])`.
// - `detected`: whether the adapter claims the document (undefined where it names no detect query).
// - `document`: `{ attributedTo: [record ids], associations: [{ agent, role }] }`, what the document as a whole says
//   about who it is attributed to, sorted by role.
// `envelope` is an IRI against the adapter's crate ("#envelope-resource"); `facts` a path in the adapter.
export function convert(document, { at = "", envelope, facts } = {}) {
  const { conversion, get, arrivals, placeOf } = run(document, envelope, facts);
  const here = arrivals.filter((node) => isAt(placeOf(node), at));
  const places = () => arrivals.map((node) => JSON.stringify(plain(placeOf(node)))).join(", ") || "none";
  if (here.length === 0) {
    throw new Error(`the adapter made no record of the document at "${at}"; the places it made one at: ${places()}`);
  }
  if (here.length > 1) throw new Error(`"${at}" names ${here.length} records; the places: ${places()}`);
  const arrival = here[0];
  const version = get(arrival["bridge:arrivedAs"][0]);
  const record = get(version["prov:specializationOf"]?.[0]);
  const absent = Object.fromEntries(
    (version["cascade:valueAbsentForReason"] ?? []).map((id) => [
      get(id)["cascade:absentValueProperty"][0],
      get(id)["cascade:absentReasonCode"][0],
    ]),
  );
  const node = (term) => get(Array.isArray(term) ? term[0] : term);
  return {
    version,
    record,
    arrival,
    absent,
    notes: notesAt(conversion, placeOf(arrival)),
    node,
    detected: conversion.detected,
    document: documentOf(get, arrival),
  };
}

// Who the document is attributed to, and in what roles, from the node that wrote it (the source of the arrival).
// Exported for the helper's own test.
export function documentOf(get, arrival) {
  const source = get(arrival["oa:hasSource"]?.[0]);
  const associations = (source["prov:wasGeneratedBy"] ?? [])
    .flatMap((id) => get(id)["prov:qualifiedAssociation"] ?? [])
    .map((id) => ({ agent: get(id)["prov:agent"]?.[0], role: get(id)["prov:hadRole"]?.[0] }))
    .sort((a, b) => `${a.role}${a.agent}`.localeCompare(`${b.role}${b.agent}`));
  return { attributedTo: source["prov:wasAttributedTo"] ?? [], associations };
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

// A note raised twice at one place keeps both values, as a sorted list; a note raised once is its value.
function keep(at, body, value) {
  if (!(body in at)) at[body] = value;
  else if (value !== undefined && ![].concat(at[body]).includes(value))
    at[body] = [].concat(at[body] ?? [], value).sort();
}

// Exported for the helper's own test.
export function notesAt(conversion, at) {
  const notes = {};
  for (const row of new TextDecoder().decode(conversion.findingRows).split("\n").slice(1)) {
    const [body, of, place, text] = row
      .replace(/\r$/, "")
      .split("\t")
      .map((cell) => (cell ? term(cell) : undefined));
    if (body === undefined) continue;
    const value = text !== undefined && isXmlPlace(text) ? plain(text) : text;
    if (isXmlPlace(of ?? "") && (at === of || at.startsWith(`${of}/`))) {
      const whole = plain(place === undefined ? of : `${of}/${place}`);
      const record = plain(at);
      const key = whole === record ? "" : whole.startsWith(`${record}/`) ? whole.slice(record.length + 1) : whole;
      keep((notes[key] ??= {}), body, value);
    } else if ((of ?? "") === at) {
      keep((notes[place ?? ""] ??= {}), body, value);
    }
  }
  return notes;
}

const STEP = /\*\[local-name\(\)='([^']*)' and namespace-uri\(\)='([^']*)'\]/g;
const isXmlPlace = (place) => place.startsWith("/*[local-name()");
const isAt = (place, at) =>
  place === at || plain(place) === at || (at.startsWith("//") && plain(place).endsWith(at.slice(1)));

// A place the adapter writes as XPath, `/*[local-name()='observation' and namespace-uri()='urn:hl7-org:v3'][1]`,
// written as a person writes it: `/observation`. A step is numbered only past the first, and a name in the
// sdtc namespace keeps its prefix. A JSON pointer is returned as it is.
function plain(place) {
  if (!place.includes("local-name()")) return place;
  const named = (_, name, uri) => (uri === "urn:hl7-org:sdtc" ? `sdtc:${name}` : name);
  return place.replace(STEP, named).replace(/\[1\]/g, "");
}

function run(document, envelope, facts) {
  const { folder, bridge } = adapter();
  const bytes = new TextEncoder().encode(typeof document === "string" ? document : JSON.stringify(document));
  const conversion = bridge.convert(
    {
      iri: "file:///small-tests/document",
      bytes,
      envelope: envelope && new URL(envelope, `${folder.iri}${METADATA}`).href,
      facts: facts && {
        iri: `${folder.iri}${facts}`,
        bytes: folder.read(facts),
      },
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
// undefined. A path is written as JavaScript writes it: "code.coding[0].display". A document that is
// XML text takes an XPath instead, and `value` is the text of an element or an attribute's value.
export function change(document, path, value) {
  if (typeof document === "string") return changeXml(document, path, value);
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

// XML documents are read with @xmldom/xmldom and xpath (hosts/node/package.json), loaded only when a test gives XML.
// A path is XPath 1.0, evaluated as any XPath tool would, with one difference: the document's default namespace
// urn:hl7-org:v3 is not written (`//entry/act`, never `//cda:entry/cda:act`), and `sdtc:` and `xsi:` are bound.
// `change` sets an attribute's value or an element's text, removes either, or makes the places a path names that
// the document lacks (`recordTarget[2]/patientRole/id/@root`, an element only as the next one of its name); a path
// selecting nothing to set or remove, or several places, throws, naming it. `add` puts an XML fragment at the end
// of the one element a path selects. The text it gives back is the document serialised, so a byte may differ.
const require = createRequire(import.meta.url);
const HL7 = ' xmlns="urn:hl7-org:v3"';
const HIDDEN = ' hl7-namespace="urn:hl7-org:v3"';
const NAMESPACES = {
  sdtc: "urn:hl7-org:sdtc",
  xsi: "http://www.w3.org/2001/XMLSchema-instance",
};

function parse(text) {
  const onError = (level, message) => {
    if (level !== "warning") throw new Error(`not well formed: ${message}`);
  };
  const { DOMParser } = require("@xmldom/xmldom");
  return new DOMParser({ onError }).parseFromString(text.replaceAll(HL7, HIDDEN), "text/xml");
}

function serialize(document, text) {
  const { XMLSerializer } = require("@xmldom/xmldom");
  const written = new XMLSerializer().serializeToString(document).replaceAll(HIDDEN, HL7);
  return written.trimEnd() + text.slice(text.trimEnd().length);
}

function select(document, path) {
  const found = require("xpath").useNamespaces(NAMESPACES)(path, document);
  if (!Array.isArray(found)) throw new Error(`${path} does not select places in the document`);
  if (found.length > 1) throw new Error(`${path} selects ${found.length} places in the document; name one`);
  return found[0];
}

function changeXml(text, path, value) {
  const document = parse(text);
  const place = select(document, path);
  if (place === undefined) {
    if (value === undefined) throw new Error(`${path} selects nothing, so there is nothing to remove`);
    make(document, path, value);
  } else if (value === undefined) {
    if (place.ownerElement) place.ownerElement.removeAttributeNode(place);
    else place.parentNode.removeChild(place);
  } else if (place.ownerElement) place.ownerElement.setAttribute(place.name, value);
  else place.textContent = value;
  return serialize(document, text);
}

// The missing steps of `path` are made under the nearest element above them that it selects.
function make(document, path, value) {
  const steps = path.split(/\/(?![^[\]]*\])/);
  const present = steps.map((_, count) => elementAt(document, steps.slice(0, count).join("/")));
  const known = present.findLastIndex((element) => element !== undefined);
  if (known < 0) throw new Error(`${path} selects nothing, and no element of it is in the document`);
  let parent = present[known];
  const attribute = steps.at(-1).startsWith("@") ? steps.pop().slice(1) : undefined;
  steps.slice(known).forEach((step, index) => {
    const [, name, position] = /^([\w.:-]+)(?:\[(\d+)\])?$/.exec(step) ?? [];
    const siblings = [...parent.childNodes].filter((child) => child.nodeName === name).length;
    if (name === undefined || (index === 0 ? Number(position ?? siblings + 1) !== siblings + 1 : position)) {
      throw new Error(`${path} selects nothing, and ${step} is not a place change can make`);
    }
    const [prefix] = name.split(":");
    parent = parent.appendChild(
      prefix === name ? document.createElement(name) : document.createElementNS(NAMESPACES[prefix], name),
    );
  });
  if (attribute === undefined) parent.textContent = value;
  else parent.setAttribute(attribute, value);
}

const elementAt = (document, path) => {
  const place = path && select(document, path);
  return place?.nodeType === 1 ? place : undefined;
};

// A copy of the XML text `document` with the XML text `fragment` put at the end of the one element `path` selects.
export function add(document, path, fragment) {
  const xml = parse(document);
  const parent = elementAt(xml, path);
  if (parent === undefined) throw new Error(`${path} selects no element of the document`);
  const declared = Object.entries(NAMESPACES)
    .map(([prefix, uri]) => ` xmlns:${prefix}="${uri}"`)
    .join("");
  for (const child of [...parse(`<fragment${declared}>${fragment}</fragment>`).documentElement.childNodes]) {
    parent.appendChild(xml.importNode(child, true));
  }
  return serialize(xml, document);
}

// The adapter's folder: the nearest one at or above `start` that holds the crate's metadata file, so a test
// runs from the adapter's root, from its tests folder or from anywhere else.
export function adapterRoot(start) {
  for (let folder = resolve(start); ; folder = dirname(folder)) {
    if (existsSync(join(folder, METADATA))) return folder;
    if (dirname(folder) === folder) throw new Error(`no ${METADATA} in ${resolve(start)} or any folder above it`);
  }
}

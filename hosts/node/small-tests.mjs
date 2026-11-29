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
  return { version, record, arrival, absent, notes: notesAt(conversion, placeOf(arrival)), node };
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
    const [body, of, place, text] = row.replace(/\r$/, "").split("\t").map((cell) => (cell ? term(cell) : undefined));
    if (body === undefined) continue;
    const value = text !== undefined && isXmlPlace(text) ? plain(text) : text;
    if (isXmlPlace(of ?? "") && (at === of || at.startsWith(`${of}/`))) {
      const whole = plain(place === undefined ? of : `${of}/${place}`);
      const record = plain(at);
      const key = whole === record ? "" : whole.startsWith(`${record}/`) ? whole.slice(record.length + 1) : whole;
      (notes[key] ??= {})[body] = value;
    } else if ((of ?? "") === at) {
      (notes[place ?? ""] ??= {})[body] = value;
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
export function plain(place) {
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

// XML documents. A test reads and changes the sample document as text: `read` gives what it holds at an XPath
// (the first place that path selects, or undefined), `readAll` every such place, and `change` a copy with one
// place set, removed, or made where the document has none, every other byte as it was written. The XPath a
// test needs: `a/b`, `//` for any depth, `@name`, `*`, and the predicates `[2]`, `[@code]`, `[@code='x']` and
// `[child/@a='x']`. A name is matched as the document writes it: `sdtc:text` and `@xsi:type` with their prefix,
// any other without one. `change` sets the text of an element and the value of an attribute, makes the nth
// repeat of an element (`entryRelationship[3]`, one past the last) and refuses a path that selects several places.
export const read = (document, path) => readAll(document, path)[0];
export const readAll = (document, path) => evaluate([parseXml(document)], parsePath(path)).map(valueOf);

const ENTITIES = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" };
const decode = (text) =>
  text.replace(/&(?:#x([0-9A-Fa-f]+)|#(\d+)|(\w+));/g, (all, hex, decimal, name) =>
    hex || decimal
      ? String.fromCodePoint(hex ? parseInt(hex, 16) : Number(decimal))
      : (ENTITIES[name] ?? all),
  );
const escapeText = (text) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;");
const escapeAttribute = (text, quote) => escapeText(text).replaceAll(quote, quote === '"' ? "&quot;" : "&apos;");

const SKIPPED = String.raw`<!--[\s\S]*?-->|<\?[\s\S]*?\?>|<!\[CDATA\[[\s\S]*?\]\]>|<![^>]*>`;
const CLOSING = String.raw`<\/([^\s>]+)\s*>`;
const OPENING = String.raw`<([^\s/>]+)((?:\s+[^\s=/>]+\s*=\s*(?:"[^"]*"|'[^']*'))*)\s*(\/?)>`;
const TOKEN = new RegExp(`${SKIPPED}|${CLOSING}|${OPENING}`, "g");
const ATTRIBUTE = /\s+([^\s=]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;

// The document as elements with the offsets of their parts in the text, so a change is a splice.
function parseXml(text) {
  const document = { name: "", children: [], attributes: [], text };
  let node = document;
  for (const token of text.matchAll(TOKEN)) {
    const [whole, closing, name, attributes, selfClosing] = token;
    if (closing !== undefined) {
      if (closing !== node.name) {
        throw new Error(`not well formed: </${closing}> at ${token.index} closes <${node.name}>`);
      }
      Object.assign(node, { closeStart: token.index, end: token.index + whole.length });
      node = node.parent;
    } else if (name !== undefined) {
      const element = { name, parent: node, children: [], attributes: [], text, start: token.index };
      element.openEnd = token.index + whole.length;
      for (const found of attributes.matchAll(ATTRIBUTE)) {
        const value = found[2] ?? found[3];
        const end = token.index + 1 + name.length + found.index + found[0].length;
        const quote = found[2] === undefined ? "'" : '"';
        const start = end - found[0].length;
        const from = end - 1 - value.length;
        const to = end - 1;
        const attribute = { name: found[1], value: decode(value), owner: element, quote, start, end, from, to };
        element.attributes.push(attribute);
      }
      node.children.push(element);
      if (selfClosing) Object.assign(element, { selfClosing: true, end: element.openEnd });
      else node = element;
    }
  }
  if (node !== document) throw new Error(`not well formed: <${node.name}> is never closed`);
  return document;
}

const CONTENT = /<!\[CDATA\[([\s\S]*?)\]\]>|<(?:[^>"']|"[^"]*"|'[^']*')*>|([^<]+)/g;
// An element's text is what is inside it, tags and comments left out, entities decoded.
function valueOf(node) {
  if (node.quote) return node.value;
  if (node.selfClosing) return "";
  return node.text
    .slice(node.openEnd, node.closeStart)
    .replace(/<!--[\s\S]*?-->|<\?[\s\S]*?\?>/g, "")
    .replace(CONTENT, (_, cdata, text) => cdata ?? (text ? decode(text) : ""));
}

function parsePath(path) {
  const steps = [];
  let axis = path.startsWith("//") ? "descendant" : "child";
  let from = path.startsWith("//") ? 2 : path.startsWith("/") ? 1 : 0;
  for (;;) {
    let depth = 0;
    let quote = "";
    let end = from;
    for (; end < path.length; end++) {
      const c = path[end];
      if (quote) quote = c === quote ? "" : quote;
      else if (c === '"' || c === "'") quote = c;
      else if (c === "[") depth++;
      else if (c === "]") depth--;
      else if (c === "/" && depth === 0) break;
    }
    const raw = path.slice(from, end);
    const test = raw.split("[")[0];
    if (!/^(@?[\w.-]+(:[\w.-]+)?|\*|@\*)$/.test(test)) {
      const usable = "a name, @name, *, // and [predicates]";
      throw new Error(`the XPath step "${raw}" of "${path}" is not one a test can use: ${usable}`);
    }
    const groups = raw.slice(test.length).matchAll(/\[((?:[^\]'"]|'[^']*'|"[^"]*")*)\]/g);
    const predicates = [...groups].map(([, p]) => predicate(p, path));
    steps.push({ axis, test, predicates });
    if (end >= path.length) return steps;
    axis = path[end + 1] === "/" ? "descendant" : "child";
    from = end + (axis === "descendant" ? 2 : 1);
  }
}

function predicate(text, path) {
  if (/^\d+$/.test(text)) return { position: Number(text) };
  const equals = /^(.+?)\s*=\s*(?:'([^']*)'|"([^"]*)")$/.exec(text);
  if (equals === null) return { steps: parsePath(text) };
  return { steps: parsePath(equals[1]), equals: equals[2] ?? equals[3] };
}

const withDescendants = (node) => [node, ...node.children.flatMap(withDescendants)];

function evaluate(context, steps) {
  for (const { axis, test, predicates } of steps) {
    const next = [];
    for (const origin of axis === "descendant" ? context.flatMap(withDescendants) : context) {
      const name = test.replace(/^@/, "");
      let found = test.startsWith("@")
        ? origin.attributes.filter((a) => name === "*" || a.name === name)
        : origin.children.filter((c) => name === "*" || c.name === name);
      for (const { position, steps: inner, equals } of predicates) {
        if (position !== undefined) found = found.slice(position - 1, position);
        else {
          found = found.filter((candidate) => {
            const reached = evaluate([candidate], inner);
            return equals === undefined ? reached.length > 0 : reached.some((node) => valueOf(node) === equals);
          });
        }
      }
      next.push(...found);
    }
    context = [...new Set(next)];
  }
  return context;
}

// A copy of the XML text `document` with `xml` put at the end of the one element `path` selects.
export function add(document, path, xml) {
  const found = evaluate([parseXml(document)], parsePath(path));
  if (found.length !== 1) throw new Error(`${path} selects ${found.length} places in the document; name one`);
  return insert(document, found[0], xml);
}

function changeXml(text, path, value) {
  const document = parseXml(text);
  const found = evaluate([document], parsePath(path));
  if (found.length > 1) throw new Error(`${path} selects ${found.length} places in the document; name one`);
  if (found.length === 1) return edit(text, found[0], value);
  return value === undefined ? text : make(text, document, path, value);
}

function edit(text, node, value) {
  const splice = (from, to, insert) => text.slice(0, from) + insert + text.slice(to);
  if (node.quote) {
    if (value === undefined) return splice(node.start, node.end, "");
    return splice(node.from, node.to, escapeAttribute(value, node.quote));
  }
  if (value === undefined) {
    let from = node.start;
    while (/[ \t]/.test(text[from - 1] ?? "")) from--;
    const lineStart = from === 0 || text[from - 1] === "\n";
    const newline = text.startsWith("\r\n", node.end) ? 2 : text[node.end] === "\n" ? 1 : 0;
    const to = lineStart ? node.end + newline : node.end;
    return splice(lineStart ? from : node.start, to, "");
  }
  if (node.selfClosing) return splice(node.openEnd - 2, node.end, `>${escapeText(value)}</${node.name}>`);
  return splice(node.openEnd, node.closeStart, escapeText(value));
}

// The places a path needs and the document lacks: each missing step is an element, the last perhaps an attribute.
function make(text, document, path, value) {
  const steps = parsePath(path);
  let parent = document;
  let made = 0;
  for (; made < steps.length; made++) {
    const found = evaluate([parent], [steps[made]]);
    if (found.length > 1) throw new Error(`${path} selects ${found.length} places in the document; name one`);
    if (found.length === 0) break;
    parent = found[0];
  }
  const missing = steps.slice(made);
  const attribute = missing.at(-1).test.startsWith("@") ? missing.pop() : undefined;
  const cannot = (step, position) => {
    const place = `${step.test}${position ? `[${position}]` : ""}`;
    throw new Error(`${path} selects nothing, and ${place} is not a place change can make`);
  };
  missing.forEach((step, index) => {
    const position = step.predicates.find((p) => p.position !== undefined)?.position;
    const next = index === 0 ? parent.children.filter((child) => child.name === step.test).length + 1 : 1;
    const unplaced = step.predicates.some((p) => p.position === undefined) || step.axis === "descendant";
    if (unplaced || step.test === "*" || (position ?? next) !== next) cannot(step, position);
  });
  const unmakable = attribute && (attribute.test === "@*" || attribute.predicates.length || !parent.openEnd);
  if (unmakable) cannot(attribute);
  const named = attribute && ` ${attribute.test.slice(1)}="${escapeAttribute(value, '"')}"`;
  if (missing.length > 0) return insert(text, parent, build(missing, named, attribute ? undefined : escapeText(value)));
  let at = parent.selfClosing ? parent.openEnd - 2 : parent.openEnd - 1;
  while (parent.selfClosing && /\s/.test(text[at - 1])) at--;
  return text.slice(0, at) + named + text.slice(at);
}

function build([{ test }, ...rest], attribute, content) {
  if (rest.length > 0) return `<${test}>${build(rest, attribute, content)}</${test}>`;
  return `<${test}${attribute ?? ""}>${content ?? ""}</${test}>`;
}

function insert(text, parent, fragment) {
  if (parent.selfClosing) {
    return `${text.slice(0, parent.openEnd - 2)}>${fragment}</${parent.name}>${text.slice(parent.end)}`;
  }
  return text.slice(0, parent.closeStart) + fragment + text.slice(parent.closeStart);
}

// The adapter's folder: the nearest one at or above `start` that holds the crate's metadata file, so a test
// runs from the adapter's root, from its tests folder or from anywhere else.
export function adapterRoot(start) {
  for (let folder = resolve(start); ; folder = dirname(folder)) {
    if (existsSync(join(folder, METADATA))) return folder;
    if (dirname(folder) === folder) throw new Error(`no ${METADATA} in ${resolve(start)} or any folder above it`);
  }
}

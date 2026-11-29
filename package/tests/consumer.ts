import { Adapter, describe, Survey, test } from "../dist/cascade_bridge.js";
import type {
  BridgeError,
  Conversion,
  CoverageRow,
  Document,
  Named,
  NotCarriedRow,
  Skip,
  StageTime,
  SurveyReport,
  TestReport,
} from "../dist/cascade_bridge.js";

const files: Map<string, Uint8Array> = new Map();
const adapter: Named = { iri: "https://example.org/adapters/catalog/", files };
const vocabulary: Named = { iri: "https://example.org/vocabularies/", files: new Map() };

const described = describe(adapter.iri, new Uint8Array());
void described;

const document: Document = {
  iri: "https://example.org/documents/catalog.xml",
  bytes: new Uint8Array(),
  facts: { iri: "https://example.org/facts/catalog.ttl", bytes: new Uint8Array() },
  envelope: "https://example.org/adapters/catalog/ro-crate-metadata.json#envelope-catalog",
};

const loaded: Adapter = Adapter.load(adapter, vocabulary);
const accepted: boolean = loaded.accepts(document);
const conversion: Conversion = loaded.convert(document, { findings: true, census: true });
const graph: Uint8Array = conversion.graph;
const findings: Uint8Array | undefined = conversion.findings;
const notCarried: NotCarriedRow[] | undefined = loaded.convert(document, { notCarried: true })
  .notCarried;
const owed: string[] = loaded.unmet(document, { executor: "compiled" });
const uncovered: CoverageRow[] = loaded.coverage();
const survey: Survey = new Survey();
loaded.checkSurvey(document.envelope);
loaded.survey(survey, "catalog.xml", document);
survey.notRead("notes.txt", "a symbolic link, which is not read");
const surveyed: SurveyReport = survey.report({ kind: "Observation", under: "/resource" });
survey.free();
loaded.free();
void [accepted, graph, findings, notCarried, owed, uncovered, surveyed.text, surveyed.tsv];

const measured: Adapter = Adapter.loadForMeasurement(adapter, vocabulary, ["findings", "shapes"]);
const loading: StageTime[] = measured.loadStages();
const profiled: Conversion = measured.convert(document, { profile: true });
const skippedForMeasurement: Skip[] | undefined = profiled.skippedForMeasurement;
const stages: StageTime[] | undefined = profiled.stages;
measured.free();
void [loading, skippedForMeasurement, stages];

const report: TestReport = test(adapter, vocabulary);
const earl: Uint8Array = report.earl;
const unmet: string[][] = report.entries.map((entry) => entry.unmet);
void [earl, unmet];

try {
  Adapter.load(adapter);
} catch (thrown) {
  const failure = thrown as BridgeError;
  const kind: "document" | "facts" | "adapter" | "vocabulary" | "missing" | "bridge" = failure.kind;
  const map: "adapter" | "vocabulary" | undefined = failure.map;
  const path: string | undefined = failure.path;
  const error: Error = failure;
  void [kind, map, path, error];
}

// @ts-expect-error a plain object is not a Map
Adapter.load({ iri: adapter.iri, files: {} });

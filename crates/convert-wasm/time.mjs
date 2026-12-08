// Converts one document several times with the built module and prints each stage's seconds.
// usage: node crates/convert-wasm/time.mjs <document> [runs]
import { readFileSync, readdirSync } from "node:fs";
import init, { FhirR4 } from "./dist/cascade_convert.js";

const [document, runs = "4"] = process.argv.slice(2);
if (!document) {
  console.error("usage: node crates/convert-wasm/time.mjs <document> [runs]");
  process.exit(2);
}
const here = (path) => new URL(path, import.meta.url);
await init({ module_or_path: readFileSync(here("./dist/cascade_convert_bg.wasm")) });
const tables = here("../convert-fhir-r4/tables/");
const files = new Map(
  readdirSync(tables)
    .filter((name) => /\.(yaml|ttl)$/.test(name))
    .map((name) => [name, readFileSync(new URL(name, tables), "utf8")]),
);
let clock = performance.now();
const adapter = new FhirR4(files);
console.log(`${((performance.now() - clock) / 1000).toFixed(3)} s  load the adapter`);
const bytes = readFileSync(document);
for (let run = 0; run < Number(runs); run++) {
  clock = performance.now();
  const conversion = adapter.convert(bytes);
  const all = ((performance.now() - clock) / 1000).toFixed(3);
  const stages = [...conversion.timings].map(([stage, seconds]) => `${seconds.toFixed(3)} ${stage}`);
  console.log(`${all} s  convert: ${stages.join(", ")}`);
}

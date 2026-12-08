// Whether the adapter's module, built in dist/, gives for a document the graph in a file: the
// one its native program wrote. usage: node agree.mjs <document> <graph.nt>
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const [document, graph] = process.argv.slice(2);
const module = await import(pathToFileURL(join(process.cwd(), "dist/adapter.js")).href);
await module.default({ module_or_path: readFileSync("dist/adapter_bg.wasm") });

/** Every file under a path of the adapter's folder: the path itself, or each file of a folder. */
function under(path) {
  if (!path.endsWith("/")) return [path];
  return readdirSync(path).flatMap((name) => {
    const inside = path + name;
    return statSync(inside).isDirectory() ? under(inside + "/") : [inside];
  });
}

const files = new Map(
  module.Adapter.files()
    .flatMap(under)
    .map((path) => [path, readFileSync(path, "utf8")]),
);
const adapter = new module.Adapter(files);
const converted = Buffer.from(adapter.convert(readFileSync(document)).graph).toString("utf8");
if (converted !== readFileSync(graph, "utf8")) {
  console.error(`agree: the module and the native program give different graphs for ${document}`);
  process.exit(1);
}

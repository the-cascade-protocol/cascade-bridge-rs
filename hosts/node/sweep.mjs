// A helper for whoever writes small tests, run by hand; it is no check and runs in no CI. From an adapter's folder:
//   node <path>/sweep.mjs <query file or folder> [--tests <glob>] [--only <line>]
// It copies the adapter to a scratch folder of its own, removes one thing of each query at a time (a UNION
// alternative, a VALUES row, a row of a .tsv/.csv beside the query that names it, a line of the CONSTRUCT/INSERT
// template), runs the small tests, and prints which fail. A UNION alternative is emptied (FILTER (false)), not
// deleted, so the query still loads. `--only <line>` tries the removals that start on that line.
import { spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, symlinkSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";

const args = process.argv.slice(2);
const option = (name, fallback) => (args.includes(name) ? args.splice(args.indexOf(name), 2)[1] : fallback);
const glob = option("--tests", "tests/*.test.mjs");
const only = option("--only");
const target = args[0] && resolve(args[0]);
if (!target) { console.error("usage: node sweep.mjs <query file or folder> [--tests <glob>] [--only <line>]"); process.exit(2); }

const adapter = process.cwd();
const scratchRoot = mkdtempSync(join(tmpdir(), "sw-"));
const links = [];
const clean = () => { for (const link of links) try { unlinkSync(link); } catch {} rmSync(scratchRoot, { recursive: true, force: true }); };
process.on("SIGINT", () => { clean(); process.exit(130); });
const scratch = join(scratchRoot, basename(adapter));
cpSync(adapter, scratch, { recursive: true, filter: (from) => !/[\\/](\.git|node_modules)$/.test(from) });
for (const name of readdirSync(dirname(adapter))) { // the tests read the Bridge and the vocabulary beside the adapter
  if (name !== basename(adapter) && name.startsWith("cascade-") && statSync(join(dirname(adapter), name)).isDirectory()) {
    links.push(join(scratchRoot, name));
    symlinkSync(join(dirname(adapter), name), links.at(-1), "junction");
  }
}

// Strings and IRIs become "_", comments blanks, so braces and keywords inside them are never read; offsets are kept.
const mask = (text) => text.replace(/#[^\n]*|"""[\s\S]*?"""|'''[\s\S]*?'''|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|<[^<>"{}|^`\\\s]*>/g,
  (m) => m.replace(/[^\n]/g, m[0] === "#" ? " " : "_"));
const closing = (m, open, o = "{", c = "}") => { for (let d = 0, i = open; i < m.length; i++) { d += m[i] === o ? 1 : m[i] === c ? -1 : 0; if (!d) return i; } };
const opening = (m, close) => { for (let d = 0, i = close; i >= 0; i--) { d += m[i] === "}" ? 1 : m[i] === "{" ? -1 : 0; if (!d) return i; } };
const ahead = (m, from) => from + m.slice(from).search(/\S/);

function removals(file) {
  const text = readFileSync(file, "utf8"), m = mask(text), out = [];
  const add = (kind, from, to, rep, onFile = file, old = text) => out.push({ kind, file: onFile, old, from, to, rep });
  const arms = new Set();
  for (const u of m.matchAll(/\bUNION\b/g)) {
    const before = m.slice(0, u.index).trimEnd().length - 1, after = ahead(m, u.index + 5);
    if (m[before] === "}") arms.add(opening(m, before));
    if (m[after] === "{") arms.add(after);
  }
  for (const open of arms) add("UNION alternative", open + 1, closing(m, open), " FILTER (false) ");
  for (const v of m.matchAll(/\bVALUES\b/g)) {
    const open = m.indexOf("{", v.index), end = closing(m, open);
    for (const row of m.slice(open + 1, end).matchAll(/\([^()]*\)|\S+/g)) add("VALUES row", open + 1 + row.index, open + 1 + row.index + row[0].length, "");
  }
  for (const t of m.matchAll(/\b(CONSTRUCT|INSERT)\s*\{/g)) {
    const open = t.index + t[0].length - 1, end = closing(m, open);
    for (const line of m.slice(open + 1, end).matchAll(/^[^\n]*\S[^\n]*$/gm)) {
      if (/[.;,]\s*$/.test(line[0])) add("template line", open + 1 + line.index, open + 1 + line.index + line[0].length, "");
    }
  }
  for (const name of readdirSync(dirname(file)).filter((n) => /\.(tsv|csv)$/.test(n) && text.includes(n))) {
    const table = join(dirname(file), name), rows = readFileSync(table, "utf8");
    for (const row of rows.matchAll(/^[^\n]+/gm)) if (row.index) add("table row", row.index, row.index + row[0].length, "", table, rows);
  }
  return out.map((r) => ({ ...r, line: r.old.slice(0, r.from).split("\n").length })).filter((r) => !only || r.line == only)
    .sort((a, b) => a.file.localeCompare(b.file) || a.from - b.from);
}

const run = () => {
  const started = Date.now();
  const out = spawnSync(process.execPath, ["--test", "--test-reporter=spec", glob], { cwd: scratch, encoding: "utf8", maxBuffer: 1 << 28 });
  const text = `${out.stdout}${out.stderr}`;
  const failed = [...new Set([...text.matchAll(/^\s*✖ (.+?) \(\d[\d.]*ms\)/gm)].map((f) => f[1]))];
  return { failed, seconds: (Date.now() - started) / 1000, loads: !/\.rq: error at \d+:\d+/.test(text) };
};

try {
  const files = statSync(target).isDirectory() ? readdirSync(target).filter((n) => n.endsWith(".rq")).map((n) => join(target, n)) : [target];
  const jobs = files.flatMap((f) => removals(join(scratch, f.slice(adapter.length + 1))).map((r) => ({ ...r, shown: f.slice(adapter.length + 1).replaceAll("\\", "/") })));
  const base = run();
  if (base.failed.length) { console.log(`The tests fail before any removal: ${base.failed.join(" | ")}`); process.exitCode = 1; }
  else {
    console.log(`${jobs.length} removals, one test run each (${base.seconds.toFixed(0)} s unbroken): about ${Math.round(jobs.length * base.seconds)} s`);
    let unnoticed = 0;
    for (const job of jobs) {
      writeFileSync(job.file, job.old.slice(0, job.from) + job.rep + job.old.slice(job.to));
      const result = run();
      writeFileSync(job.file, job.old);
      const removed = job.old.slice(job.from, job.to).replace(/\s+/g, " ").trim().slice(0, 60);
      const verdict = !result.loads ? "did not load" : result.failed.length ? result.failed.slice(0, 4).join(" | ") + (result.failed.length > 4 ? ` | and ${result.failed.length - 4} more` : "") : "no test fails";
      unnoticed += !result.loads || result.failed.length ? 0 : 1;
      console.log(`${job.shown}:${job.line}  ${job.kind}  [${removed}]  ${verdict}`);
    }
    console.log(`removals tried: ${jobs.length}`);
    console.log(`removals no test noticed: ${unnoticed}`);
  }
} finally { clean(); }

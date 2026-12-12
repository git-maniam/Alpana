// Usage: node render.mjs a.mmd b.mmd ...   -> JSON lines {file, ok, error?}
// Renders each file to SVG in a temp dir with the pinned mermaid-cli, sharing one browser.
// The generated icon packs are registered (spec docs/ENTERPRISE_HLD_SPEC.md §11.3), and the
// output SVG is read: mmdc exits 0 on a syntax error and draws an error diagram, and an unknown
// icon is drawn as a "?" placeholder, so both are reported as failures here.
import { run } from "@mermaid-js/mermaid-cli";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { gunzipSync } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const out = mkdtempSync(join(tmpdir(), "alpana-oracle-"));

// Packs Mermaid is told about. `aws-dark` (dark artwork) and `builtin` are never registered.
const PACKS = ["aws", "azure", "gcp", "shape"];
const generated = join(here, "..", "..", "resources", "icon-packs", "generated");
const iconPacks = {};
for (const name of PACKS) {
  const json = gunzipSync(readFileSync(join(generated, `${name}.json.gz`)));
  const file = join(out, `${name}.json`);
  writeFileSync(file, json);
  iconPacks[name] = pathToFileURL(file);
}

// Mermaid draws an error diagram for a syntax error and exits 0.
const isErrorDiagram = (svg) => /Syntax error in text|aria-roledescription="error"/.test(svg);
// An unknown icon is Mermaid's 80x80 `unknownIcon`: a blue rect and a "?".
const hasUnknownIcon = (svg) => /fill:\s*#087ebf/i.test(svg) && /<tspan[^>]*>\?<\/tspan>/.test(svg);
// Only architecture diagrams take icons from the registered packs (flowcharts use their own, e.g.
// `fa:user`), so only they are checked for the placeholder.
const isArchitecture = (src) => /^\s*architecture-beta\b/m.test(src);
// A file that names a pack nobody registered gets the placeholder on purpose.
const usesUnregisteredPack = (src) => {
  for (const m of src.matchAll(/\(\s*([A-Za-z0-9_-]+):[^)\s]+\s*\)/g)) {
    if (!PACKS.includes(m[1])) return true;
  }
  return false;
};

for (const f of process.argv.slice(2)) {
  try {
    const svgPath = join(out, "o.svg");
    await run(f, svgPath, {
      puppeteerConfig: { args: ["--no-sandbox"], headless: "shell" },
      quiet: true,
      parseMMDOptions: { iconPacks },
    });
    const svg = readFileSync(svgPath, "utf8");
    const src = readFileSync(f, "utf8");
    if (isErrorDiagram(svg)) {
      console.log(JSON.stringify({ file: f, ok: false, error: "mermaid drew an error diagram (syntax error)" }));
    } else if (isArchitecture(src) && hasUnknownIcon(svg) && !usesUnregisteredPack(src)) {
      console.log(JSON.stringify({ file: f, ok: false, error: "unknown icon placeholder in the output" }));
    } else {
      console.log(JSON.stringify({ file: f, ok: true }));
    }
    rmSync(svgPath, { force: true });
  } catch (e) {
    console.log(JSON.stringify({ file: f, ok: false, error: String(e.message ?? e) }));
  }
}
rmSync(out, { recursive: true, force: true });
process.exit(0);

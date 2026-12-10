// Usage: node render.mjs a.mmd b.mmd ...   -> JSON lines {file, ok, error?}
// Renders each file to SVG in a temp dir with the pinned mermaid-cli, sharing one browser.
import { run } from "@mermaid-js/mermaid-cli";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const out = mkdtempSync(join(tmpdir(), "alpana-oracle-"));
for (const f of process.argv.slice(2)) {
  try {
    await run(f, join(out, "o.svg"), {
      puppeteerConfig: { args: ["--no-sandbox"], headless: "shell" },
      quiet: true,
    });
    console.log(JSON.stringify({ file: f, ok: true }));
  } catch (e) {
    console.log(JSON.stringify({ file: f, ok: false, error: String(e.message ?? e) }));
  }
}
rmSync(out, { recursive: true, force: true });
process.exit(0);

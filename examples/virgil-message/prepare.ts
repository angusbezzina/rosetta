/** Seed one disposable local checkout for both the pilot viewer and the cutaway. */
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { capability, flow, locate, revision, steps } from "./journey";

const [input, output] = process.argv.slice(2);
if (!input || !existsSync(input)) throw new Error("Usage: bun prepare.ts <local-virgil-repo> [new-checkout]");
const binary = resolve(process.env.ROSETTA_BIN ?? join(import.meta.dir, "../../target/debug/rosetta"));
if (!existsSync(binary)) throw new Error("Build rosetta-repo-cli first or set ROSETTA_BIN.");

const source = resolve(input);
execFileSync("git", ["-C", source, "cat-file", "-e", `${revision}^{commit}`]);
const checkout = output ? resolve(output) : mkdtempSync(join(tmpdir(), "virgil-message-"));
if (output) mkdirSync(checkout, { mode: 0o700 }); // Never reuse a directory.
function run(file: string, ...args: string[]) {
  return execFileSync(file, args, { cwd: checkout, encoding: "utf8", maxBuffer: 32 << 20 }).trim();
}

execFileSync("git", ["clone", "--shared", "--no-checkout", source, checkout]);
run("git", "checkout", "--detach", revision);
for (const step of steps) {
  for (const anchor of [step, step.infra]) {
    if (!anchor) continue;
    // The loopback Atlas reader only serves the first 128 KiB of a file.
    const preview = readFileSync(join(checkout, anchor.path)).subarray(0, 128 * 1024);
    locate(anchor, preview.toString("utf8"));
  }
}

const atlas = JSON.parse(readFileSync(join(checkout, ".virgil/atlas.json"), "utf8"));
atlas.capabilities = [capability];
atlas.views.push(flow);
const model = join(checkout, ".rosetta");
mkdirSync(model);
writeFileSync(join(model, "atlas.json"), JSON.stringify(atlas, null, 2) + "\n");
copyFileSync(join(checkout, ".virgil/glossary.json"), join(model, "glossary.json"));
writeFileSync(join(model, "rosetta.toml"), `[refs]
rulebook = "whetstone/rulebook.json"

[[name_sources]]
glob = "packages/virgil-schema/src/generated/schemas.json"
pointer = "/x-virgil-collections"
`);

run(binary, "atlas", "sync");
run(binary, "glossary", "render");
run(binary, "atlas", "export");
run(binary, "glossary", "check");
run(binary, "atlas", "check");
const { snapshot } = JSON.parse(run(binary, "atlas", "bundle"));
console.log(JSON.stringify({ checkout, snapshot }, null, 2));

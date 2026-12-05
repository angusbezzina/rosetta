// Every Mermaid diagram in every fixture's ATLAS.md parses with Mermaid
// itself, as GitHub renders it (E11.2).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { JSDOM } from "jsdom";

test("ATLAS.md diagrams parse for every fixture", async () => {
  const dom = new JSDOM("<!doctype html><html><body></body></html>", { pretendToBeVisual: true });
  const g = globalThis as Record<string, unknown>;
  g.window = dom.window;
  g.document = dom.window.document;
  g.DOMParser = dom.window.DOMParser;
  g.Element = dom.window.Element;
  const { default: mermaid } = await import("mermaid");
  mermaid.initialize({ startOnLoad: false });
  const dir = new URL("../test/atlas/", import.meta.url);
  const files = readdirSync(dir).filter((f) => f.endsWith(".md"));
  assert.ok(files.length >= 8, `fixtures: ${files.length}`);
  let n = 0;
  for (const f of files) {
    const md = readFileSync(new URL(f, dir), "utf8");
    const blocks = [...md.matchAll(/```mermaid\n([\s\S]*?)```/g)].map((m) => m[1]);
    // Software has a context diagram and a containers diagram; a product
    // with no people or third parties has the diagram of its parts.
    const software = md.includes("## Containers and hosting");
    assert.ok(blocks.length >= (software ? 2 : 1), `${f} has its diagrams`);
    for (const b of blocks) {
      try {
        await mermaid.parse(b);
      } catch (e) {
        assert.fail(`${f}: ${String((e as Error).message ?? e).slice(0, 400)}\n${b}`);
      }
      n++;
    }
  }
  assert.ok(n >= 20, `parsed ${n} diagrams`);
});

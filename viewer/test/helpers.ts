// Shared test helpers: the fixture bundle and a jsdom window.
import { readFileSync } from "node:fs";
import { JSDOM } from "jsdom";
import type { Bundle } from "../src/model";

export function fixture(name = "fixture"): Bundle {
  const url = new URL(`../test/${name}.bundle.json`, import.meta.url);
  return JSON.parse(readFileSync(url, "utf8")) as Bundle;
}

/** Install a fresh jsdom as the global window and document. */
export function installDom(hash = ""): JSDOM {
  const dom = new JSDOM(`<!doctype html><html lang="en"><head><title>t</title></head><body><div id="app"></div></body></html>`, {
    url: `http://localhost/${hash}`,
    runScripts: "outside-only",
    pretendToBeVisual: true,
  });
  // axe probes canvas for icon ligatures; jsdom has none.
  dom.window.HTMLCanvasElement.prototype.getContext = (() => null) as never;
  const g = globalThis as Record<string, unknown>;
  for (const k of ["window", "document", "location", "history", "localStorage", "Node", "HTMLElement", "SVGElement", "Element", "KeyboardEvent", "MouseEvent", "Event", "FormData", "HashChangeEvent", "requestAnimationFrame"]) {
    g[k] = (dom.window as unknown as Record<string, unknown>)[k];
  }
  return dom;
}

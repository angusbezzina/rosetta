// Shared test helpers: the fixture bundle and a jsdom window.
import { readFileSync } from "node:fs";
import { JSDOM } from "jsdom";
import type { Bundle } from "../src/model";

export function fixture(name = "fixture"): Bundle {
  const url = new URL(`../test/${name}.bundle.json`, import.meta.url);
  return JSON.parse(readFileSync(url, "utf8")) as Bundle;
}

/**
 * The global window and document, reset for a test. One jsdom serves every
 * test in a file (test/setup.mjs makes it before anything is imported):
 * custom elements are defined once, against one window.
 */
export function installDom(hash = ""): JSDOM {
  const dom = (globalThis as unknown as { rosettaDom: JSDOM }).rosettaDom;
  dom.reconfigure({ url: `http://localhost/${hash}` });
  const { document, localStorage } = dom.window;
  localStorage.clear();
  delete document.documentElement.dataset.theme;
  document.documentElement.className = "";
  document.body.innerHTML = `<div id="app"></div>`;
  return dom;
}

/** Let ui-sdk's elements settle after a change. */
export function settle(): Promise<void> {
  return new Promise((r) => setTimeout(r, 0));
}

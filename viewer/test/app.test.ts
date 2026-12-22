// The app in a DOM (jsdom): views, shared selection, keyboard navigation,
// and an axe audit of the Map and the Outline (E6.1–E6.4, E6.6).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { mount } from "../src/app";
import type { Store } from "../src/state";
import { getViewport, setViewport } from "../src/viewport";
import { fixture, installDom } from "./helpers";
import { mountViewer } from "../src/explorer";

const require = createRequire(import.meta.url);
const AXE = readFileSync(require.resolve("axe-core/axe.min.js"), "utf8");

const tick = () => new Promise((r) => setTimeout(r, 0));

function key(el: Element, k: string, opts: KeyboardEventInit = {}): void {
  el.dispatchEvent(new window.KeyboardEvent("keydown", { key: k, bubbles: true, ...opts }));
}

async function audit(dom: ReturnType<typeof installDom>): Promise<string[]> {
  const w = dom.window as unknown as { axe?: { run: (ctx: unknown, opts: unknown) => Promise<{ violations: { id: string; nodes: { html: string }[] }[] }> } } & Record<string, unknown>;
  if (!w.axe) (w as unknown as { eval: (s: string) => void })["eval"](AXE);
  const r = await w.axe!.run(dom.window.document, {
    // jsdom has no layout, so colour contrast is checked against the palette
    // in palette.test.ts instead.
    rules: { "color-contrast": { enabled: false } },
  });
  return [...r.violations].map((v) => `${v.id}: ${v.nodes.map((n) => n.html.slice(0, 80)).join(" | ")}`);
}

function withNotes() {
  const b = fixture();
  b.product.name = "Shop";
  b.domains = [{ id: "larder", name: "Larder", owners: ["@shop/team"] }];
  b.notes = [
    {
      kind: "why",
      targets: ["svc:checkout"],
      domain: "larder",
      text: "Owns the order flow.",
      by: "angus",
      date: "2024-01-01",
      status: "accepted",
      author: "human",
      stale: ["last reviewed 2024-01-01, over 365 days ago"],
      file: ".rosetta/domains/larder.toml",
      line: 4,
    },
    {
      kind: "why",
      targets: ["svc:checkout"],
      domain: "larder",
      text: "Agent's guess.",
      by: "agent",
      date: "2026-12-01",
      status: "proposed",
      author: "agent",
      file: ".rosetta/domains/larder.toml",
      line: 9,
    },
  ];
  return b;
}

test("the Map renders without WebGL and shares selection with the panel", async () => {
  const dom = installDom();
  const b = withNotes();
  const store: Store = mount(document.getElementById("app")!, b, { world: async () => ({ mount: (m, st) => ({ el: document.createElement("div"), update: () => {} }) }), remember: false }).store;
  await tick();
  const svg = document.querySelector("svg.map");
  assert.ok(svg, "map drawn");
  const cards = document.querySelectorAll("svg.map .part");
  assert.equal(cards.length, b.layouts.logical.parts.length);
  assert.equal(document.querySelectorAll("svg.map .region").length, b.layouts.logical.regions.length);

  store.set({ sel: "svc:checkout" });
  const sel = document.querySelector('.part[data-id="svc:checkout"]')!;
  assert.ok(sel.classList.contains("selected"));
  assert.ok(document.querySelector(".part.faded") || document.querySelectorAll(".part").length < 3);
  assert.ok(document.querySelectorAll("svg.map .edge").length > 0, "edges of the selection");
  const panel = document.getElementById("panel")!;
  assert.match(panel.textContent ?? "", /checkout/);
  assert.match(panel.textContent ?? "", /Owns the order flow/);
  assert.ok(panel.querySelector(".badge.stale"), "stale reason marked");
  assert.ok(panel.querySelector(".badge.proposed"), "proposed reason marked");
  assert.match(panel.textContent ?? "", /@shop\/team/);
  assert.equal(location.hash, "#sel=svc:checkout");
  assert.equal(document.getElementById("announce")!.textContent, "Selected checkout");

  const problems = await audit(dom);
  assert.equal(problems.length, 0, problems.join("\n"));
});

test("the Map is usable by keyboard", async () => {
  installDom();
  const store = mount(document.getElementById("app")!, fixture(), { world: async () => ({ mount: (m, st) => ({ el: document.createElement("div"), update: () => {} }) }), remember: false }).store;
  await tick();
  const svg = document.querySelector("svg.map")!;
  key(svg, "ArrowRight");
  const first = store.get().sel;
  assert.ok(first, "an arrow key selects a part");
  key(svg, "ArrowRight");
  assert.notEqual(store.get().sel, first, "and moves between parts");
  const vb = svg.getAttribute("viewBox");
  key(svg, "+");
  assert.notEqual(svg.getAttribute("viewBox"), vb, "plus zooms");
  key(svg, "0");
  key(svg, "Escape");
  assert.equal(store.get().sel, null);
  // Search by keyboard.
  key(document.body, "/");
  const input = document.getElementById("search") as HTMLInputElement;
  input.value = "payment";
  input.dispatchEvent(new window.Event("input", { bubbles: true }));
  assert.equal(input.getAttribute("aria-expanded"), "true");
  assert.ok(document.querySelectorAll("#search-results [role=option]").length >= 1);
  key(input, "Enter");
  assert.equal(store.get().sel, "svc:payment");
});

test("the Outline is a keyboard treegrid sharing the selection", async () => {
  const dom = installDom("#view=outline");
  const store = mount(document.getElementById("app")!, withNotes(), { world: async () => ({ mount: (m, st) => ({ el: document.createElement("div"), update: () => {} }) }), remember: false }).store;
  await tick();
  const grid = document.querySelector("[role=treegrid]")!;
  assert.ok(grid);
  const rows = () => [...document.querySelectorAll("[role=treegrid] tbody tr")] as HTMLElement[];
  const focused = () => rows().find((r) => r.tabIndex === 0)!;
  assert.equal(rows().filter((r) => r.tabIndex === 0).length, 1, "one row in the tab order");
  const group = focused();
  assert.equal(group.getAttribute("aria-expanded"), "true");
  key(group, "ArrowLeft");
  assert.equal(focused().getAttribute("aria-expanded"), "false", "left collapses");
  key(focused(), "ArrowRight");
  assert.equal(focused().getAttribute("aria-expanded"), "true", "right expands");
  key(focused(), "ArrowDown");
  const partRow = focused();
  assert.ok(partRow.hasAttribute("aria-selected"));
  key(partRow, "Enter");
  const sel = store.get().sel;
  assert.ok(sel);
  assert.equal(document.querySelector(`tr[data-key="${sel}"]`)!.getAttribute("aria-selected"), "true");
  key(focused(), "End");
  key(focused(), "Home");
  assert.equal(focused(), rows()[0]);
  const problems = await audit(dom);
  assert.equal(problems.length, 0, problems.join("\n"));
  // Switching views keeps the selection.
  store.set({ view: "map" });
  await tick();
  assert.ok(document.querySelector(`.part.selected[data-id="${sel}"]`));
});

test("views and projection switch from the URL and the tabs", async () => {
  installDom("#proj=deployment");
  const b = fixture();
  const store = mount(document.getElementById("app")!, b, { remember: false }).store;
  await tick();
  assert.equal(document.querySelectorAll("[role=tab]").length, 2, "no World tab in an export");
  assert.equal(document.querySelectorAll("svg.map .region").length, b.layouts.deployment.regions.length);
  const tab = document.getElementById("tab-map")!;
  key(tab, "ArrowRight");
  assert.equal(store.get().view, "outline");
  window.dispatchEvent(new window.HashChangeEvent("hashchange"));
});

test("the standalone export mounts from embedded JSON", async () => {
  installDom();
  const s = document.createElement("script");
  s.type = "application/json";
  s.id = "rosetta-bundle";
  s.textContent = JSON.stringify(fixture());
  document.body.append(s);
  await import("../src/standalone");
  await tick();
  assert.ok(document.querySelector(".sheet-part svg"));
  assert.deepEqual([...document.querySelectorAll(".ex-switch button")].map(b => b.textContent), ["2D map", "3D cutaway", "Outline"]);
  assert.equal(document.querySelector(".queue"), null);
});

test("the Map opens where the World was looking, and reports where it looks", async () => {
  installDom();
  setViewport({ cx: 10, cy: 6, w: 20, proj: "logical" });
  mount(document.getElementById("app")!, fixture(), { remember: false });
  await tick();
  const [x, , w] = document.querySelector("svg.map")!.getAttribute("viewBox")!.split(" ").map(Number);
  assert.equal(x, 0);
  assert.equal(w, 20);
  const v = getViewport("logical")!;
  assert.equal(v.cx, 10);
  assert.equal(getViewport("deployment"), null, "a viewport belongs to one projection");
});

test("without WebGL the World says so, and the selection carries on", async () => {
  installDom("#view=world&sel=svc:cart");
  const store = mount(document.getElementById("app")!, fixture(), { world: () => import("../src/world"), remember: false }).store;
  await tick();
  await tick();
  assert.match(document.querySelector(".world-placeholder")?.textContent ?? "", /needs WebGL/);
  store.set({ view: "map" });
  await tick();
  assert.ok(document.querySelector('.part.selected[data-id="svc:cart"]'));
});

test("the details panel closes and opens, and says so to assistive technology", async () => {
  installDom("#sel=svc:cart");
  mount(document.getElementById("app")!, fixture(), { remember: true });
  await new Promise((r) => setTimeout(r, 0));
  const panel = document.getElementById("panel")!;
  const toggle = [...document.querySelectorAll<HTMLButtonElement>("ui-toggle button")].find((b) => b.textContent!.startsWith("Details"))!;
  const peek = document.querySelector<HTMLButtonElement>(".peek")!;
  assert.equal(toggle.getAttribute("aria-pressed"), "true");
  assert.ok(!panel.hidden && peek.hidden);
  panel.querySelector<HTMLButtonElement>('button[aria-label="Hide details"]')!.click();
  await new Promise((r) => setTimeout(r, 0));
  assert.ok(panel.hidden, "closed from its own button");
  assert.equal(toggle.getAttribute("aria-pressed"), "false");
  assert.equal(document.activeElement, toggle, "focus goes to the button that reopens it");
  assert.equal(peek.getAttribute("aria-label"), "Show details of cart");
  assert.equal(localStorage.getItem("rosetta.details"), "closed", "the choice is remembered");
  peek.click();
  assert.ok(!panel.hidden && peek.hidden);
  document.body.dispatchEvent(new window.KeyboardEvent("keydown", { key: "i", bubbles: true }));
  assert.ok(panel.hidden, "the i key toggles it");
});

test("the Outline is the first view, and a link to the City opens the World", async () => {
  installDom("#view=city");
  const stub = () => ({ el: document.createElement("div"), update: () => {} });
  const { store } = mount(document.getElementById("app")!, fixture(), { world: async () => ({ mount: stub }), remember: false });
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual([...document.querySelectorAll('[role="tab"]')].map((t) => t.textContent), ["Outline", "Map", "World"]);
  assert.equal(store.get().view, "world");
  assert.equal(document.querySelector('[role="tab"][aria-selected="true"]')!.textContent, "World");
});

test("the sections of the details fold, and stay as the reader left them", async () => {
  installDom("#sel=svc:cart");
  const { store } = mount(document.getElementById("app")!, fixture(), { remember: false });
  await new Promise((r) => setTimeout(r, 0));
  const fold = (title: string) => [...document.querySelectorAll<HTMLButtonElement>("#panel .fold")].find((b) => b.textContent!.startsWith(title))!;
  assert.equal(fold("Why").getAttribute("aria-expanded"), "true");
  assert.equal(fold("Evidence").getAttribute("aria-expanded"), "false", "evidence is folded until asked for");
  fold("Why").click();
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(fold("Why").getAttribute("aria-expanded"), "false");
  store.set({ sel: "svc:checkout" });
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(fold("Why").getAttribute("aria-expanded"), "false", "the next part keeps it folded");
});

test("the illustrated overview and journey have labelled keyboard controls", async () => {
  const dom = installDom();
  mountViewer(document.getElementById("app")!, fixture("journeys"), { remember: false });
  await tick();
  assert.deepEqual(await audit(dom), []);
  document.querySelector<HTMLButtonElement>("#tab-related")!.click();
  await tick();
  assert.deepEqual(await audit(dom), []);
  document.querySelector<HTMLButtonElement>(".ex-choice")!.click();
  await tick();
  assert.deepEqual(await audit(dom), []);
});

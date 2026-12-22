// Exercise the actual CLI and offline entry, including WebGL failure.
import assert from "node:assert/strict";
import { test } from "node:test";
import { createAgent } from "@ui-sdk/web/agent";
import { mountViewer } from "../src/explorer";
import { fromHash } from "../src/state";
import { fixture, installDom, settle } from "./helpers";

function start(hash = "", b = fixture("journeys"), opts: Partial<Parameters<typeof mountViewer>[2]> = {}) {
  installDom(hash);
  return mountViewer(document.getElementById("app")!, b, { remember: false, ...opts });
}

function click(selector: string) {
  const el = document.querySelector<HTMLElement>(selector);
  assert.ok(el, selector);
  el.click();
}

test("software opens on the illustrated map and can drill through groups without losing a link", () => {
  const { store } = start();
  assert.equal(document.querySelectorAll(".ex-home .ex-choice").length, 7);
  assert.ok(document.querySelector('button[data-view=map][aria-pressed=true]'));
  click('.sheet-part[data-id^=":group:"]');
  const group = store.get().group;
  assert.ok(group && fromHash(location.hash).group === group);
  assert.ok(document.querySelector(".sheet-part[aria-pressed=true]"));
  click(".ex-side .ex-choice");
  assert.equal(store.get().group, null);
  assert.equal(document.querySelector<HTMLElement>(".sheet-part[aria-pressed=true]")?.dataset.id, store.get().sel);
  assert.match(document.querySelector<HTMLAnchorElement>(".ex-open")!.href, /\?atlas=1#.*sel=/);
  click(".ex-overview");
  assert.equal(store.get().sel, null);
  click("#tab-related");
  click(".ex-home [data-journey]");
  assert.equal(store.get().tour, "desktop");
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight" }));
  assert.equal(store.get().step, 1);
  click(".ex-actions button");
  assert.equal(store.get().step, 0);
});

test("Structure mirrors map membership and filters large groups across a detail visit", async () => {
  const b = fixture("journeys");
  const service = b.graph.nodes.find(n => n.id === "svc:api")!;
  for (let i = 0; i < 55; i++) {
    b.graph.nodes.push({ ...service, id: "svc:archive" + i, name: "Archive " + i });
  }
  const { store } = start("", b);
  await settle();
  const directory = [...document.querySelectorAll<HTMLElement>("[data-landmark]")];
  assert.deepEqual(directory.map(row => row.dataset.landmark),
    [...document.querySelectorAll<HTMLElement>(".sheet-part")].map(el => el.dataset.id));
  assert.equal(document.querySelector("#tab-parts")?.getAttribute("aria-selected"), "true");
  const compute = directory.find(row => row.dataset.landmark === ":group:Compute")!;
  compute.focus();
  assert.ok(document.querySelector('.sheet-part.traced[data-id=":group:Compute"]'));
  compute.click();
  await settle();
  const field = () => document.querySelector<HTMLInputElement>(".ex-members input")!;
  const filter = (value: string) => field().parentElement!.dispatchEvent(
    new CustomEvent("valuechange", { detail: { value } }));
  assert.equal(document.querySelectorAll(".ex-members .ex-choice").length, 48);
  filter("unmatched");
  assert.equal(document.querySelector(".ex-match-count")?.textContent, "No matching parts");
  filter("ARCHIVE 54");
  assert.equal(document.querySelectorAll(".ex-members .ex-choice").length, 1);
  assert.doesNotMatch(location.hash, /ARCHIVE/);
  click(".ex-members .ex-choice");
  assert.equal(store.get().sel, "svc:archive54");
  assert.equal(document.querySelector(".ex-side .ex-action")?.textContent, "Back to Compute");
  click(".ex-side .ex-action");
  await settle();
  assert.equal(field().value, "ARCHIVE 54");
  click("#tab-related");
  await settle();
  assert.ok(document.querySelector(".ex-trace"));
  click(".ex-trace");
  click(".ex-side .ex-action");
  await settle();
  assert.equal(document.querySelector("#tab-related")?.getAttribute("aria-selected"), "true");
  click(".ex-overview");
  click('[data-landmark=":group:Compute"]');
  await settle();
  assert.equal(field().value, "");
  assert.equal(document.querySelector("#tab-parts")?.getAttribute("aria-selected"), "true");
});

test("part details show only supported source and technology metadata", () => {
  const b = fixture("journeys");
  const node = b.graph.nodes.find(n => n.id === "svc:desktop")!;
  node.attrs = { ...node.attrs, technologies: "SQLite,WebSocket", framework: "Electron" };
  start("#sel=svc:desktop", b);
  const list = document.querySelector(".ex-implementation")!;
  assert.match(list.textContent!, /spec.md:/);
  assert.match(list.textContent!, /SQLite, WebSocket/);
  assert.match(list.textContent!, /Electron/);
  assert.match(list.textContent!, /Ships asdesktop/);
  const redacted = { ...b, redacted: true };
  start("#sel=svc:desktop", redacted);
  assert.ok(!document.querySelector(".ex-implementation"));
  node.provenance = [];
  start("#sel=svc:desktop", b);
  assert.ok(!document.querySelector(".ex-implementation"));
});

test("a repository without tours still has a parts directory", () => {
  const b = fixture("journeys");
  b.tours = [];
  start("", b);
  assert.ok(document.querySelector(".ex-directory-row"));
  assert.equal(document.querySelector(".ex-sections"), null);
  click('[data-landmark=":group:Compute"]');
  assert.ok(document.querySelector(".ex-side .ex-choice"));
});

test("the header toggles the sidebar in place without changing the map, journey or history", async () => {
  const agent = createAgent();
  const { store } = start("#tour=desktop&step=1");
  await settle();
  const toggle = document.querySelector<HTMLButtonElement>('header button[aria-label="Hide sidebar"]')!;
  const side = document.querySelector<HTMLElement>(".ex-side")!;
  assert.equal(toggle.getAttribute("aria-controls"), side.id);
  assert.equal(toggle.getAttribute("aria-expanded"), "true");
  const before = store.get(), url = location.href, length = history.length;
  const sheet = document.querySelector(".map-sheet");
  const evidence = side.querySelector<HTMLDetailsElement>(".ex-evidence")!;
  evidence.open = true;
  side.scrollTop = 64;
  toggle.focus();
  toggle.click();
  assert.ok(side.hidden);
  assert.equal(document.activeElement, toggle);
  assert.equal(toggle.getAttribute("aria-expanded"), "false");
  assert.equal(toggle.getAttribute("aria-label"), "Show sidebar");
  assert.equal(document.querySelector(".map-sheet"), sheet);
  assert.equal(document.querySelector(".ask-open")!.closest("[hidden]"), null);
  assert.ok(agent.snapshot().some(c => c.label === "Show sidebar"));
  const result = await agent.act({ steps: [{ ref: "Show sidebar", action: "press" }] });
  assert.ok(result.ok, result.error?.message);
  assert.equal(side.hidden, false);
  assert.equal(toggle.getAttribute("aria-expanded"), "true");
  assert.equal(side.scrollTop, 64);
  assert.ok(evidence.open && evidence.isConnected);
  assert.deepEqual(store.get(), before);
  assert.equal(location.href, url);
  assert.equal(history.length, length);
  toggle.click();
  click("[data-view=outline]");
  assert.ok(side.hidden);
  click("[data-lens=flow]");
  toggle.click();
  assert.equal(side.hidden, false);
  assert.equal(store.get().step, 1);
  assert.equal(store.get().tour, "desktop");
});

test("the overview marks suggested journeys once for the list or individually in mixed results", () => {
  const b = fixture("journeys");
  for (const tour of b.tours) tour.suggested = true;
  start("", b);
  assert.equal(document.querySelector(".ex-home h1")!.textContent, "System overview");
  assert.equal(document.querySelector("#tab-related")!.textContent, "Suggested journeys 7");
  assert.equal(document.querySelectorAll(".ex-home [data-journey]").length, 7);
  assert.doesNotMatch(document.querySelector(".ex-routes")!.textContent!, /Suggested/);
  b.tours[0].suggested = false;
  start("", b);
  assert.equal(document.querySelector("#tab-related")!.textContent, "Journeys 7");
  for (const tour of b.tours) {
    const row = document.querySelector('[data-journey="' + tour.id + '"]')!;
    assert.equal(row.textContent!.includes("Suggested"), tour.suggested);
    assert.ok(row.textContent!.includes(tour.steps.length + " step"));
  }
});

test("cutaway focus, evidence, layers and platform survive a slider change and context loss", async () => {
  let fail!: () => void;
  let selected: string | null = null;
  let lens: string | undefined;
  let disposed = false;
  const { store } = start("#tour=desktop&step=1&platforms=desktop&layers=platforms", fixture("journeys"), {
    cutaway: async () => ({
      mountCutaway(_, select, fallback) {
        fail = fallback;
        return {
          update(plan) { selected = plan.selected; lens = plan.lens; },
          destroy() { disposed = true; },
          reset() {},
        };
      },
    }),
  });
  const before = store.get();
  click(".ex-evidence summary");
  click("[data-view=world]");
  await settle();
  assert.equal(selected, before.sel);
  const slider = document.querySelector<HTMLInputElement>("#ex-lens")!;
  slider.value = "2";
  slider.dispatchEvent(new Event("input"));
  assert.equal(lens, "infrastructure");
  assert.equal(slider.getAttribute("aria-valuetext"), "Infrastructure");
  assert.deepEqual(fromHash(location.hash), { ...before, view: "world", lens: "infrastructure" });
  fail();
  assert.equal(disposed, true);
  assert.deepEqual(store.get(), { ...before, lens: "infrastructure" });
  assert.ok(document.querySelector(".ex-evidence[open]"));
  assert.match(document.querySelector(".ex-hint")!.textContent!, /3D unavailable/);
  assert.equal(fromHash("#view=world&peel=80").lens, "structure");
  assert.equal(fromHash("#lens=unknown").lens, "structure");
});

test("unavailable WebGL and changed source preserve focus without claiming a missing handoff", async () => {
  const b = fixture("journeys");
  const app = start("#view=world&tour=clip&step=2", b, { cutaway: async () => { throw Error("WebGL unavailable"); } });
  await settle();
  assert.equal(app.store.get().view, "map");
  assert.equal(app.store.get().sel, "svc:daemon");
  const changed = structuredClone(b);
  changed.graph.edges = changed.graph.edges.filter(e => e.from !== "svc:clip");
  app.reload(changed);
  assert.equal(document.querySelector("h1")?.textContent, "Unverified connection");
  assert.ok(!document.querySelector(".ex-outcome"));
  app.store.set({ sel: "svc:guest" });
  assert.equal(document.querySelector<HTMLElement>(".sheet-part[aria-pressed=true]")?.dataset.id, "svc:guest");
  click(".ex-side .ex-action");
  assert.equal(app.store.get().sel, "svc:daemon");
  app.store.set({ step: 500 });
  assert.equal(document.querySelector("h1")?.textContent, "Journey unavailable");
});

test("a platform filter can be relaxed to reveal a stop", () => {
  const { store } = start("#tour=desktop&platforms=ios");
  assert.match(document.querySelector(".ex-gap")!.textContent!, /Outside the selected platforms/);
  click(".ex-gap button");
  assert.deepEqual(store.get().platforms, []);
  assert.equal(document.querySelector<HTMLElement>(".sheet-part[aria-pressed=true]")?.dataset.id, store.get().sel);
});

test("a suggested path through one part keeps context and only cites the identified action", () => {
  const b = fixture("journeys");
  const t = b.tours[0];
  t.suggested = true;
  t.steps = [1, 2].map(line => ({ target: "svc:desktop", text: "Action", evidence: { file: "app.ts", line } }));
  start("#tour=" + t.id, b);
  assert.ok(document.querySelectorAll(".sheet-part").length > 1);
  assert.equal(document.querySelectorAll(".sheet-arrow").length, 0);
  click(".ex-actions .ex-primary");
  assert.match(document.querySelector(".ex-evidence")!.textContent!, /app.ts:2/);
  assert.equal(document.querySelectorAll(".ex-evidence li").length, 1);
  click('.sheet-part[data-id^=":group:"]');
  assert.equal(document.querySelector(".ex-side .ex-action")?.textContent, "Return to step");
  click(".ex-side .ex-action");
  assert.match(document.querySelector(".ex-evidence")!.textContent!, /app.ts:2/);
});

test("non-software and detailed Atlas links retain their existing viewer", () => {
  start("", fixture("robot-arm"));
  assert.equal(document.querySelector(".explorer"), null);
  assert.equal(document.querySelector(".back-explorer"), null);
  start("?atlas=1#sel=svc:desktop");
  assert.equal(document.querySelector(".explorer"), null);
  assert.ok(document.querySelector(".back-explorer"));
});

test("the four stops work in map and outline, preserve filters and restore a deep link", () => {
  const { store } = start("#sel=svc:api&platforms=desktop&layers=compute");
  const slider = document.querySelector<HTMLInputElement>("#ex-lens")!;
  assert.deepEqual([...document.querySelectorAll(".ex-lenses button")].map(b => b.textContent),
    ["Structure", "Data flow", "Infrastructure", "Deployment"]);
  click("button[data-lens=flow]");
  assert.equal(slider.value, "1");
  assert.equal(store.get().sel, "svc:api");
  click("button[data-lens=infrastructure]");
  assert.equal(slider.value, "2");
  assert.match(location.hash, /lens=infrastructure/);
  const hash = location.hash;
  assert.deepEqual(store.get(), fromHash(hash));
  click("[data-view=outline]");
  assert.match(document.querySelector("thead")!.textContent!, /Infrastructure/);
  click("button[data-lens=deployment]");
  assert.match(document.querySelector("thead")!.textContent!, /Deployment/);
  assert.deepEqual(store.get().platforms, ["desktop"]);
  assert.equal(store.get().layers.compute, true);
  history.replaceState(null, "", hash);
  window.dispatchEvent(new Event("popstate"));
  assert.equal(slider.value, "2");
  assert.ok(document.querySelector('button[data-lens=infrastructure][aria-pressed=true]'));
  assert.ok(document.querySelector('.sheet-part[data-id="svc:api"][aria-pressed=true]'));
  click(".ex-overview");
  assert.equal(store.get().lens, "structure");
  assert.equal(slider.value, "0");
});

test("a sidebar row traces the same directed arrow and both endpoints without changing selection", () => {
  const { store } = start("#lens=deployment");
  const row = document.querySelector<HTMLElement>('[data-relation="svc:clip ships_to channel:browser"]')!;
  const hash = location.hash;
  const traced = () => [...document.querySelectorAll<HTMLElement>(".sheet-part.traced")].map(b => b.dataset.id).sort();
  row.dispatchEvent(new Event("pointerover", { bubbles: true }));
  assert.deepEqual(traced(), [row.dataset.from, row.dataset.to].sort());
  assert.equal(document.querySelectorAll(".sheet-link.traced").length, 1);
  row.dispatchEvent(new Event("pointerout", { bubbles: true }));
  assert.deepEqual(traced(), []);
  row.querySelector("button")!.focus();
  assert.equal(document.querySelector(".sheet-link.traced")?.getAttribute("data-to"), row.dataset.to);
  assert.equal(store.get().sel, null);
  assert.equal(location.hash, hash);
  document.querySelector<HTMLInputElement>("#ex-lens")!.focus();
  assert.deepEqual(traced(), []);
});

test("empty evidence cannot silently become a runtime, host or release claim", () => {
  const b = fixture("journeys");
  for (const e of b.graph.edges) e.provenance = [];
  start("", b);
  for (const lens of ["flow", "infrastructure", "deployment"]) {
    click("button[data-lens=" + lens + "]");
    assert.equal(document.querySelector(".sheet-link"), null);
    assert.equal(document.querySelector(".ex-directed"), null);
    assert.match(document.querySelector(".ex-stage .ex-empty")!.textContent!, /Overview/);
  }
  click(".ex-overview");
  assert.ok(document.querySelector(".sheet-part"));
});

test("the header slider, filters and grouped flows give direct access to every journey", () => {
  const { store } = start();
  const slider = document.querySelector<HTMLInputElement>("header #ex-lens")!;
  const from = history.length;
  for (const value of ["1","2","3"]) {
    slider.value = value;
    slider.dispatchEvent(new Event("input"));
  }
  slider.dispatchEvent(new Event("change"));
  assert.equal(history.length, from + 1);
  click("[data-lens=flow]");
  const routes = [...document.querySelectorAll(".ex-routes button")];
  assert.equal(routes.length, 7);
  assert.ok(routes.every(el => !el.closest("details")));
  assert.ok(document.querySelector(".ex-options .platform-choices"));
  assert.equal(document.querySelector("#search")!.getAttribute("aria-label"), "Find on map");
  click('[data-journey="clip"]');
  click('.ex-step-head ui-button:last-child button');
  assert.equal(store.get().stepOnly, true);
  click(".ex-actions .ex-primary");
  const current = store.get();
  click(".ex-neighbor.current");
  assert.equal(fromHash(location.hash).inspect, true);
  click(".ex-action");
  assert.deepEqual(store.get(), current);
  assert.deepEqual(fromHash(location.hash), current);
  click(".ex-action");
  assert.equal(store.get().stepOnly, false);
  assert.equal(document.querySelectorAll(".ex-routes button").length, 7);
});

test("connection filters trace exact verbs, survive reload, and undo to the same scope", () => {
  const { store } = start("#lens=flow");
  const before = store.get();
  const filter = document.querySelector<HTMLSelectElement>(".ex-connections select")!;
  filter.value = "writes";
  filter.dispatchEvent(new Event("change"));
  assert.ok(document.querySelectorAll("[data-relation]").length > 0);
  for (const item of document.querySelectorAll<HTMLElement>("[data-relation]")) assert.equal(item.dataset.kind, "writes");
  click(".ex-trace");
  assert.match(fromHash(location.hash).relation!, / writes /);
  assert.equal(document.querySelectorAll(".ex-links li[data-relation]").length, 1);
  click(".ex-side .ex-action");
  assert.deepEqual(store.get(), before);
  click(".ex-trace");
  click("[data-lens=infrastructure]");
  assert.equal(store.get().relation, null);
  store.set({ relation: "missing" });
  assert.match(document.querySelector(".ex-side")!.textContent!, /Connection unavailable/);
});

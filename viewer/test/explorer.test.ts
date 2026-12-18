// Exercise the actual CLI and offline entry, including WebGL failure.
import assert from "node:assert/strict";
import { test } from "node:test";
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
  click(".ex-home .ex-primary");
  assert.equal(store.get().tour, "desktop");
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight" }));
  assert.equal(store.get().step, 1);
  click(".ex-actions button");
  assert.equal(store.get().step, 0);
});

test("cutaway focus, evidence, layers and platform survive a slider change and context loss", async () => {
  let fail!: () => void;
  let selected: string | null = null;
  let peel = -1;
  let disposed = false;
  const { store } = start("#tour=desktop&step=1&platforms=desktop&layers=platforms", fixture("journeys"), {
    cutaway: async () => ({
      mountCutaway(_, select, fallback) {
        fail = fallback;
        return {
          update(plan, value) { selected = plan.selected; peel = value; },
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
  const slider = document.querySelector<HTMLInputElement>("#ex-peel")!;
  slider.value = "85";
  slider.dispatchEvent(new Event("input"));
  assert.equal(peel, 85);
  assert.deepEqual(fromHash(location.hash), { ...before, view: "world", peel: 85 });
  fail();
  assert.equal(disposed, true);
  assert.deepEqual(store.get(), { ...before, peel: 85 });
  assert.ok(document.querySelector(".ex-evidence[open]"));
  assert.match(document.querySelector(".ex-hint")!.textContent!, /3D unavailable/);
  assert.equal(fromHash("#peel=120").peel, 100);
  assert.equal(fromHash("#peel=-10").peel, 0);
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

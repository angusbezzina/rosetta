// Rehearse the independently specified route, then check what both views
// actually display. Private rehearsals opt into a separate directory.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { mount } from "../src/app";
import { mountViewer } from "../src/explorer";
import type { Plan } from "../src/explorer/plan";
import { type Bundle, Model } from "../src/model";
import { relationId } from "../src/repository";
import { tourEdge } from "../src/route";
import { fixture, installDom, settle } from "./helpers";

type Key = { revision: string; paths: Record<string, string[][]> };
const dir = new URL("../../fixtures/journeys/", import.meta.url);
const revision = createHash("sha256").update(readFileSync(new URL("spec.md", dir))).digest("hex");
const answers: Key = JSON.parse(readFileSync(new URL("answers.json", dir), "utf8"));

function check(b: Bundle, key: Key, rev: string) {
  assert.equal(key.revision, rev, "stale key");
  assert.deepEqual(b.tours.map((t) => t.id).sort(), Object.keys(key.paths).sort());
  const m = new Model(b);
  for (const t of b.tours) {
    const actual = t.steps.map((s, i) => {
      const id = m.resolve(s.target);
      assert.ok(id, "missing part");
      const e = tourEdge(m, s);
      if (s.via) assert.ok(e, "missing directed evidence");
      const claim = e ?? m.node(id)!;
      const expected = key.paths[t.id][i]?.[3];
      const sources = claim.provenance?.flatMap((p) => p.evidence ?? []).map((ev) => `${ev.file}:${ev.line}`);
      assert.ok(sources?.includes(expected), `${t.id} step ${i + 1} lacks ${expected}`);
      const row = [e ? relationId(e) : id, s.condition ?? "", s.outcome ?? "", expected];
      if (s.gap) row.push(s.gap);
      return row;
    });
    assert.deepEqual(actual, key.paths[t.id], t.id);
  }
}

async function rehearse(b: Bundle, key: Key, rev: string) {
  check(b, key, rev);
  await explore(b, key);
  installDom();
  const { store } = mount(document.getElementById("app")!, b, { remember: false });
  for (const view of ["map", "outline"] as const) {
    store.set({ view });
    await settle();
    for (const [tour, steps] of Object.entries(key.paths)) {
      const nodes = new Set(steps.map(([key]) => key.split(" ").at(-1)!));
      const links = new Set(steps.map(([key]) => key).filter((k) => k.includes(" ")));
      const first = steps[0][0];
      store.set({ tour, step: 0, sel: first });
      const bar = document.querySelector<HTMLElement>(".tour-bar")!;
      const shown = (selector: string, attr: string) =>
        new Set([...document.querySelectorAll(selector)].map((el) => el.getAttribute(attr)));
      if (view === "map") {
        assert.deepEqual(shown(".part.on-route", "data-id"), nodes, tour);
        assert.deepEqual(shown(".edge.on-route", "data-relation"), links, tour);
      } else {
        assert.deepEqual(shown("tr.on-route", "data-key"), nodes, tour);
      }
      for (const [i, [key, condition, outcome, source, gap]] of steps.entries()) {
        if (i) bar.dispatchEvent(new window.KeyboardEvent("keydown", { key: "ArrowRight" }));
        const id = key.split(" ").at(-1)!;
        assert.equal(store.get().sel, id);
        assert.equal(store.get().step, i);
        const selector = view === "map" ? `.part.selected[data-id="${id}"]` : `tr[aria-selected="true"][data-key="${id}"]`;
        assert.ok(document.querySelector(selector), selector);
        assert.equal(bar.querySelector("[data-relation]")?.getAttribute("data-relation"), links.has(key) ? key : undefined);
        for (const item of [condition, outcome, source, gap].filter(Boolean)) {
          assert.ok(bar.textContent?.includes(item), `${view}/${tour}/${i} missing ${item}`);
        }
      }
    }
  }
}

async function explore(b: Bundle, key: Key) {
  installDom();
  let scene: Plan | undefined;
  const { store } = mountViewer(document.getElementById("app")!, b, {
    remember: false,
    cutaway: async () => ({
      mountCutaway: () => ({ update(plan) { scene = plan; }, reset() {}, destroy() { scene = undefined; } }),
    }),
  });
  for (const view of ["map", "world", "outline"] as const) {
    store.set({ view });
    await settle();
    for (const [tour, steps] of Object.entries(key.paths)) {
      store.set({ tour, step: 0, sel: steps[0][0] });
      for (const [i, [relation, condition, outcome, source, gap]] of steps.entries()) {
        if (i) document.querySelector<HTMLButtonElement>(".ex-actions .ex-primary")!.click();
        const id = relation.split(" ").at(-1)!;
        const context = [view, tour, i].join("/");
        const selected = view === "map" ? document.querySelector(".sheet-part[aria-pressed=true]")?.getAttribute("data-id") :
          view === "outline" ? document.querySelector("tr[aria-selected=true]")?.getAttribute("data-key") : scene?.selected;
        assert.equal(selected, id, context);
        assert.equal(store.get().step, i, context);
        const body = document.querySelector(".ex-step")!;
        for (const text of [condition, outcome, gap].filter(Boolean)) {
          assert.ok(body.textContent?.includes(text), context + " missing " + text);
        }
        if (!body.textContent?.includes(source)) body.querySelector<HTMLButtonElement>(".ex-evidence button[aria-pressed=false]")?.click();
        assert.ok(body.textContent?.includes(source), context + " missing reference");
      }
    }
  }
}

test("Map and Outline show the same seven sourced journeys", async () => {
  assert.equal(Object.keys(answers.paths).length, 7);
  const b = fixture("journeys");
  b.graph.nodes.reverse();
  b.graph.edges.reverse();
  await rehearse(b, answers, revision);
});

test("a reviewed path fails closed on drift and invented outcomes", () => {
  const b = fixture("journeys");
  assert.throws(() => check(b, answers, "another revision"), /stale key/);
  const mutations: ((b: Bundle) => void)[] = [
    (b) => { b.graph.nodes = b.graph.nodes.filter((n) => n.id !== "svc:desktop"); },
    (b) => { const e = b.graph.edges[0]; [e.from, e.to] = [e.to, e.from]; },
    (b) => { b.graph.edges[0].provenance = []; },
    (b) => { b.graph.edges.push(b.graph.edges[0]); },
    (b) => { b.tours.find((t) => t.id === "push")!.steps[2].outcome = "Read"; },
    (b) => {
      const step = b.tours.find((t) => t.id === "desktop")!.steps[7];
      step.via!.from = "store:records";
      b.graph.edges.push({ ...b.graph.edges[0], ...step.via!, to: step.target });
    },
  ];
  for (const mutate of mutations) {
    const candidate = structuredClone(b);
    mutate(candidate);
    assert.throws(() => check(candidate, answers, revision));
  }
});

test("a removed handoff shows a gap, a detour can rejoin, and obsolete steps can exit", async () => {
  installDom("#tour=clip&step=2&sel=svc:guest");
  const b = fixture("journeys");
  b.graph.edges = b.graph.edges.filter((e) => e.from !== "svc:clip");
  const { store } = mount(document.getElementById("app")!, b, { remember: false });
  await settle();
  const bar = document.querySelector<HTMLElement>(".tour-bar")!;
  assert.equal(store.get().sel, "svc:guest");
  assert.match(bar.textContent!, /Unverified connection/);
  assert.doesNotMatch(bar.textContent!, /Validated/);
  assert.ok(!document.querySelector('.edge[data-relation="svc:clip calls svc:daemon"]'));
  [...bar.querySelectorAll("button")].find((b) => b.textContent === "Return to step")!.click();
  assert.equal(store.get().sel, "svc:daemon");
  store.set({ step: 200 });
  assert.match(bar.textContent!, /no longer available/);
  bar.querySelector("button")!.click();
  assert.equal(store.get().tour, null);
});

const privateDir = process.env.ROSETTA_JOURNEY_DIR;
if (privateDir) {
  test("private snapshot matches the key pinned to the selected revision", async () => {
    const load = (name: string) => JSON.parse(readFileSync(`${privateDir}/${name}.json`, "utf8"));
    const pin = process.env.ROSETTA_JOURNEY_REV;
    assert.ok(pin, "set ROSETTA_JOURNEY_REV to the source revision");
    await rehearse(load("bundle"), load("answers"), pin);
  });
}

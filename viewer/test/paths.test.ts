import assert from "node:assert/strict";
import { test } from "node:test";
import { drawMap } from "../src/explorer/map";
import { attachPaths } from "../src/explorer/paths";
import { project } from "../src/explorer/plan";
import { Model } from "../src/model";
import { OutlineView, projectedRows } from "../src/outline";
import { relationId } from "../src/repository";
import { DEFAULTS, Store } from "../src/state";
import { fixture, installDom } from "./helpers";

const flow = { ...DEFAULTS, lens: "flow" as const };

// Two product surfaces, reciprocal internal calls, a webhook, repeated
// reads and writes to eight stores and a route with an unknown outcome.
function dense() {
  const b = fixture("journeys");
  const edge = b.graph.edges.find(e => e.kind === "reads")!;
  const store = b.graph.nodes.find(n => n.id === edge.to)!;
  b.graph.edges = b.graph.edges.filter(e => e.kind === "calls" && (
    ["svc:desktop", "svc:phone", "ext:billing"].includes(e.from) ||
    ["svc:api", "svc:daemon"].includes(e.from) && ["svc:api", "svc:daemon"].includes(e.to)
  ));
  for (let i = 0; i < 8; i++) {
    const to = "store:sample" + i;
    b.graph.nodes.push({ ...store, id: to, name: "Sample " + i });
    for (const kind of ["reads", "writes"] as const) b.graph.edges.push({
      ...edge, from: "svc:daemon", kind, to, provenance: edge.provenance?.map(p => ({
        ...p, source: "inferred", confidence: 80,
      })),
    });
  }
  return new Model(b);
}

test("the data flow projection reconciles collapsed arrows, internal calls and raw evidence", () => {
  const m = dense();
  const plan = project(m, flow);
  assert.equal(m.bundle.tours.length, 7);
  assert.equal(plan.relations!.length, 21);
  assert.equal(plan.edges.length, 5);
  assert.equal(plan.edges.flatMap(e => e.relations!).length, 19);
  const writes = plan.edges.find(e => e.kind === "writes")!;
  const reads = plan.edges.find(e => e.kind === "reads")!;
  assert.equal(writes.verb, "writes ×8");
  assert.equal(reads.verb, "reads ×8");
  assert.equal(writes.from, reads.from);
  assert.equal(writes.to, reads.to);
  assert.ok(writes.inferred && reads.inferred);
  assert.match(writes.label, /inferred 80%/);
  assert.ok(plan.edges.some(e => e.from === "ext:billing" && e.to === "svc:portal"));
  const rows = projectedRows(m, plan, flow);
  assert.deepEqual(rows.flatMap(r => r.edge ? [relationId(r.edge)] : []).sort(),
    m.bundle.graph.edges.map(relationId).sort());
  for (const edge of plan.relations!) {
    const selected = project(m, { ...flow, relation: relationId(edge) });
    assert.equal(selected.relation, edge);
    assert.deepEqual(selected.relations, [edge]);
    assert.deepEqual(selected.nodes.map(n => n.id), [edge.from, edge.to]);
    assert.equal(selected.edges.length, 1);
    assert.equal(selected.edges[0].relations![0], edge);
  }
});

test("step focus keeps the current visit and its sourced branches without inventing a handoff", () => {
  const m = new Model(fixture("journeys"));
  const state = { ...flow, tour: "desktop", step: 1, stepOnly: true };
  const plan = project(m, state);
  assert.deepEqual(plan.relations!.map(relationId).sort(), [
    "svc:daemon calls svc:api", "svc:daemon writes store:desk", "svc:desktop calls svc:daemon",
  ]);
  assert.ok(!plan.nodes.some(n => n.id === "svc:phone"));
  const back = project(m, { ...state, step: 4 });
  assert.ok(back.relations!.some(e => e.from === "svc:api" && e.to === "svc:daemon"));
  assert.ok(!back.relations!.some(e => e.from === "svc:desktop"));
  const gap = project(m, { ...state, tour: "push", step: 3 });
  assert.equal(gap.edges.length, 0);
  assert.ok(gap.nodes.find(n => n.id === "svc:phone")?.unverified);
  assert.ok(projectedRows(m, gap, { ...state, tour: "push", step: 3 }).some(r => r.links === "Handoff unverified"));
});

test("unavailable, filtered and redacted trace targets stay out of the projection", () => {
  const b = fixture("journeys");
  const relation = "svc:desktop calls svc:daemon";
  const m = new Model(b);
  assert.equal(project(m, { ...flow, relation, platforms: ["ios"] }).relation, undefined);
  assert.equal(project(m, { ...flow, relation, tour: "phone" }).relation, undefined);
  assert.equal(project(m, { ...flow, relation, lens: "deployment" }).relation, undefined);
  const hosting = "svc:api runs_on env:production";
  const release = project(m, { ...flow, lens: "infrastructure", relation: hosting });
  assert.deepEqual(release.nodes[1].targets, ["env:production"]);
  assert.equal(project(m, { ...flow, lens: "infrastructure", env: "staging", relation: hosting }).relation, undefined);
  b.redacted = true;
  assert.equal(project(new Model(b), { ...flow, relation }).relation, undefined);
});

test("parallel map arrows open distinct evidence and trace the exact chosen edge by keyboard", () => {
  installDom();
  const m = dense();
  const store = new Store(flow);
  const plan = project(m, flow);
  const stage = document.getElementById("app")!;
  const host = document.createElement("div");
  stage.append(host);
  attachPaths(stage, () => plan, store, () => m);
  drawMap(host, plan, () => {});
  const reads = stage.querySelector<SVGGElement>(".sheet-link[data-kind=reads]")!;
  const writes = stage.querySelector<SVGGElement>(".sheet-link[data-kind=writes]")!;
  assert.notEqual(reads.querySelector(".shaft")?.getAttribute("d"), writes.querySelector(".shaft")?.getAttribute("d"));
  assert.equal(writes.getAttribute("data-inferred"), "true");
  assert.equal(writes.getAttribute("role"), "button");
  writes.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  const dialog = stage.querySelector("dialog")!;
  assert.ok(dialog.open);
  assert.match(dialog.textContent!, /writes/);
  assert.doesNotMatch(dialog.textContent!, /reads/);
  assert.equal(dialog.querySelectorAll("ol > li").length, 8);
  dialog.querySelectorAll<HTMLButtonElement>("li button")[2].click();
  assert.ok(!dialog.open);
  assert.equal(store.get().relation, "svc:daemon writes store:sample2");
});

test("Outline includes evidence for calls inside a collapsed group and activates it by keyboard", () => {
  installDom();
  const m = dense();
  const store = new Store(flow);
  const plan = project(m, flow);
  const stage = document.getElementById("app")!;
  attachPaths(stage, () => plan, store, () => m);
  const outline = new OutlineView(m, store, () => plan, id => store.set({ sel: id }));
  stage.append(outline.el);
  const api = stage.querySelector<HTMLElement>('tr[data-key="svc:api"]')!;
  api.focus();
  const press = (key: string) => document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
  press("ArrowRight");
  assert.equal(document.activeElement?.getAttribute("data-path-id"), "svc:api calls svc:daemon");
  press("Enter");
  const dialog = stage.querySelector("dialog")!;
  assert.ok(dialog.open);
  assert.match(dialog.textContent!, /spec.md:/);
  dialog.querySelector<HTMLButtonElement>("li button")!.click();
  assert.equal(store.get().relation, "svc:api calls svc:daemon");
});

test("one component can show several numbered actions without becoming a chain of fake calls", () => {
  installDom();
  const b = fixture("journeys");
  const tour = b.tours[0];
  const actions = ["Open", "Compose", "Submit", "Check the outbox"];
  tour.steps = actions.map(title => ({ title, target: "svc:desktop", text: title }));
  tour.suggested = true;
  const m = new Model(b);
  const store = new Store({ ...flow, tour: tour.id });
  const stage = document.getElementById("app")!;
  const plan = () => project(m, store.get());
  const sync = attachPaths(stage, plan, store, () => m);
  store.subscribe(sync);
  sync();
  const buttons = () => [...stage.querySelectorAll<HTMLButtonElement>(".path-visits button")];
  assert.equal(buttons().length, 4);
  buttons()[2].click();
  assert.equal(store.get().step, 2);
  for (const view of ["world", "outline", "map"] as const) {
    store.set({ view });
    assert.equal(plan().nodes.length, 1);
    assert.equal(plan().nodes[0].number, 3);
    assert.ok(buttons()[2].matches("[aria-current=step]"));
    assert.match(buttons()[2].textContent!, /Submit/);
    assert.equal(plan().edges.length, 0);
  }
  store.set({ stepOnly: true });
  assert.match(stage.textContent!, /Step 3 · Submit/);
  assert.equal(buttons().length, 0);
  store.set({ tour: null });
  assert.equal(stage.querySelector(".path-visits")!.textContent, "");
});

test("Full path retains every unique stop in a long data flow", () => {
  const b = fixture("journeys");
  const t = b.tours[0];
  t.steps = b.graph.nodes.slice(0, 20).map(n => ({ text: n.name, target: n.id }));
  const m = new Model(b);
  const plan = project(m, { ...flow, tour: t.id, step: 15 });
  assert.deepEqual(plan.nodes.map(n => n.id), t.steps.map(s => s.target));
  assert.equal(plan.nodes[15].number, 16);
  assert.equal(plan.edges.length, 0);
});

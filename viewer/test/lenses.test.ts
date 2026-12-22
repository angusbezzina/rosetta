import assert from "node:assert/strict";
import { test } from "node:test";
import { project } from "../src/explorer/plan";
import { Model } from "../src/model";
import { isMovement, relationId } from "../src/repository";
import { DEFAULTS, LENSES } from "../src/state";
import { fixture } from "./helpers";

test("the layer determines which relationships may become arrows", () => {
  const m = new Model(fixture("journeys"));
  const expected = {
    flow: m.bundle.graph.edges.filter(e => isMovement(m, e)),
    infrastructure: m.bundle.graph.edges.filter(e => e.kind === "runs_on"),
    deployment: m.bundle.graph.edges.filter(e => ["deploys_to", "ships_to"].includes(e.kind)),
  };
  for (const lens of LENSES) {
    const plan = project(m, { ...DEFAULTS, lens });
    const ids = new Map(plan.nodes.flatMap(n => (n.targets ?? n.members).map(id => [id, n.id])));
    if (lens !== "structure") {
      assert.deepEqual(plan.relations!.map(relationId).sort(), expected[lens].map(relationId).sort());
    }
    for (const n of plan.nodes) assert.ok(plan.tiers![n.tier]);
    for (const link of plan.edges) {
      assert.ok(link.verb && link.relations?.length);
      for (const e of link.relations) {
        assert.equal(ids.get(e.from), link.from);
        assert.equal(ids.get(e.to), link.to);
        assert.ok(link.verb.includes(e.kind.replace(/_/g, " ")));
      }
    }
  }
});

test("infrastructure groups busy providers and respects explicit stages and missing references", () => {
  const b = fixture("journeys");
  const production = b.graph.variants!.find(v => v.id === "env:production")!;
  const edge = b.graph.edges.find(e => e.to === production.id)!;
  for (let i = 0; i < 8; i++) {
    const id = "env:test" + i;
    b.graph.variants!.push({ ...production, id, name: id, attrs: { provider: "gcp", stage: "test" } });
    b.graph.edges.push({ ...edge, to: id });
  }
  b.graph.edges.push({ ...edge, to: "env:missing" });
  const m = new Model(b);
  const st = { ...DEFAULTS, lens: "infrastructure" as const };
  const all = project(m, st);
  assert.equal(all.nodes.filter(n => n.targets).length, 1);
  assert.equal(all.nodes.find(n => n.targets)!.targets!.length, 10);
  assert.ok(!all.relations!.some(e => e.to === "env:missing"));
  const prod = project(m, { ...st, env: "production" });
  assert.ok(prod.relations!.length > 0 && prod.relations!.every(e => e.to === "env:production"));
  assert.equal(project(m, { ...st, env: "absent" }).nodes.length, 0);
});

test("journey numbers and evidence survive a layer switch without adding a handoff", () => {
  const m = new Model(fixture("journeys"));
  for (const t of m.bundle.tours) for (const [step, s] of t.steps.entries()) {
    const sel = m.resolve(s.target)!;
    const route = m.repository.routes.get(t.id)!;
    for (const lens of LENSES) {
      const plan = project(m, { ...DEFAULTS, lens, tour: t.id, step, sel });
      assert.equal(plan.selected, sel);
      assert.equal(plan.nodes.find(n => n.id === sel)?.number, step + 1);
      for (const e of plan.relations!) {
        if (lens === "flow" || lens === "structure") assert.ok(route.edges.has(e));
        else if (e.kind === "deploys_to") assert.ok(route.nodes.has(e.to));
        else assert.ok(route.nodes.has(e.from));
      }
    }
  }
  const off = project(m, { ...DEFAULTS, lens: "deployment", layers: { delivery: false } });
  assert.ok(!off.relations!.some(e => e.kind === "deploys_to"));
  assert.ok(off.relations!.some(e => e.kind === "ships_to"));
});

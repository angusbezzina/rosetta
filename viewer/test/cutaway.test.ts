import { test } from "node:test";
import assert from "node:assert/strict";
import { cutawayGrid, cutawayRoutes, cutawayRows, labelCenters } from "../src/explorer/cutaway";
import { project, type Landmark, type PathLink } from "../src/explorer/plan";
import { Model } from "../src/model";
import { DEFAULTS } from "../src/state";
import { fixture } from "./helpers";

function landmarks(count: number, tiers: number): Landmark[] {
  return Array.from({ length: count }, (_, i) => ({
    id: String(i), tier: (count - i) % tiers, label: "Part " + i, members: [String(i)], shape: "gateway",
  }));
}

test("cutaway rows keep runtime boundaries and give every part one slot and one label", () => {
  for (const [width, height] of [[130, 320], [495, 560], [1090, 620]]) {
    for (let count = 0; count <= 14; count++) for (const tiers of [1, 4]) {
      const nodes = landmarks(count, tiers);
      const { slots, rows, columns } = cutawayRows(nodes, width, height);
      assert.deepEqual(slots.map((s) => s.id), nodes.sort((a, b) => a.tier - b.tier).map((n) => n.id));
      assert.equal(new Set(slots.map((s) => [s.row, s.x].join())).size, count);
      assert.equal(slots.filter((s) => s.side < 0).length, Math.ceil(count / 2));
      assert.equal(slots.filter((s) => s.side > 0).length, Math.floor(count / 2));
      for (let row = 0; row < rows; row++) {
        const entries = slots.filter((s) => s.row === row);
        assert.ok(entries.length <= columns);
        assert.equal(new Set(entries.map((s) => nodes.find((n) => n.id === s.id)!.tier)).size, 1);
      }
    }
  }
});

test("navigating repeated steps or toggling a layer never moves an existing part", () => {
  const model = new Model(fixture("journeys"));
  for (const tour of model.bundle.tours) {
    const state = { ...DEFAULTS, tour: tour.id };
    const base = cutawayRows(project(model, state).nodes, 530, 490);
    for (const [step, { target }] of tour.steps.entries()) {
      const plan = project(model, { ...state, step, sel: target, layers: { flow: true } });
      assert.equal(plan.nodes.find((n) => n.id === plan.selected)?.number, step + 1);
      assert.deepEqual(cutawayRows(plan.nodes, 530, 490), base);
    }
  }
});

test("labels remain on screen and separated even when projected anchors coincide", () => {
  const heights = [32, 46, 32, 32, 46, 46, 32];
  for (const points of [[-20, 0, 0, 10, 180, 200, 325], Array(7).fill(120), Array(7).fill(295)]) {
    const centers = labelCenters(points, heights, 320);
    let end = 0;
    for (const [i, mid] of centers.entries()) {
      assert.ok(mid - heights[i] / 2 > end);
      end = mid + heights[i] / 2;
    }
    assert.ok(end < 320);
  }
  assert.deepEqual(labelCenters([44, 122, 224], [32, 32, 32], 320), [44, 122, 224]);
});

test("each lens fits its tiers between the label rails at desktop and mobile sizes", () => {
  for (const counts of [[7, 2, 1, 1], [1, 6, 1, 1, 1], [1, 2, 1, 6], [2, 3, 1]]) {
    const nodes = counts.flatMap((count, tier) => landmarks(count, 1).map((n) => ({
      ...n, id: tier + "." + n.id, tier,
    })));
    for (const [width, height] of [[970, 500], [370, 400]]) {
      const { shelves, scale, rail, rowHeight } = cutawayGrid(nodes, width, height);
      assert.deepEqual(shelves.map((p) => p.id), nodes.map((n) => n.id));
      for (const p of shelves) {
        assert.ok(p.x - 1.85 * scale > rail && p.x + 1.85 * scale < width - rail);
        assert.ok(p.y - 1.5 * scale > p.row * rowHeight);
        assert.ok(p.y + 1.5 * scale < (p.row + 1) * rowHeight);
      }
    }
  }
});

test("the cutaway routes only witnessed links, separating replies and clearing intervening models", () => {
  const part = (row: number) => {
    const y = 50 + row * 100;
    return { x: 150, y, row, top: y - 27, bottom: y + 29, left: 100, right: 200 };
  };
  const blocks = new Map([["a", part(0)], ["b", part(1)], ["c", part(2)]]);
  const link = (from: string, to: string, conditional = false): PathLink =>
    ({ from, to, label: from + " to " + to, conditional, verb: "calls" });
  assert.deepEqual(cutawayRoutes([], blocks, 100), []);
  const edges = [link("a", "c"), link("c", "a", true), link("a", "a"), link("b", "missing")];
  const routes = cutawayRoutes(edges, blocks, 100);
  assert.deepEqual(routes.map((r) => r.edge), edges.slice(0, 2));
  assert.equal(routes[0].angle, Math.PI / 2);
  assert.equal(routes[1].angle, -Math.PI / 2);
  assert.notEqual(routes[0].points[0].x, routes[1].points.at(-1)!.x);
  for (const { points } of routes) {
    const crossing = points.find((p, i) => i && (points[i - 1].y - 150) * (p.y - 150) < 0);
    assert.ok(crossing && (crossing.x < 100 || crossing.x > 200));
  }
});

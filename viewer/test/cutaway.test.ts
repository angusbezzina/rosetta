import { test } from "node:test";
import assert from "node:assert/strict";
import { cutawayRows, labelCenters } from "../src/explorer/cutaway";
import { project, type Landmark } from "../src/explorer/plan";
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

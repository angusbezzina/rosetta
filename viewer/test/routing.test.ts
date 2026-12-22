import { test } from "node:test";
import assert from "node:assert/strict";
import { routedEdge } from "../src/routing";
import { fixture } from "./helpers";

test("a focused connection navigates intervening cards in either array order", () => {
  const layout = fixture().layouts.logical;
  const [a, b, c] = layout.parts;
  layout.parts = [a, b, c];
  layout.bounds = { x: 0, y: 0, w: 8, h: 2 };
  a.rect = { x: 0, y: 0, w: 2, h: 2 };
  b.rect = { x: 6, y: 0, w: 2, h: 2 };
  c.rect = { x: 3, y: 0, w: 2, h: 2 };
  const path = routedEdge(a, b, layout)!;
  assert.ok(path && path.startsWith("M"));
  const points = path.slice(1).split("L").map((p) => p.split(" ").map(Number));
  for (let i = 1; i < points.length; i++) {
    const [x, y] = points[i], [px, py] = points[i - 1];
    assert.ok(x === px || y === py);
    assert.ok(Math.max(x, px) <= 3 || Math.min(x, px) >= 5 || Math.max(y, py) <= 0 || Math.min(y, py) >= 2, path);
  }
  assert.equal(routedEdge(a, b, { ...layout, parts: [c, b, a] }), path);
  assert.notEqual(routedEdge(b, a, layout), path);
  assert.equal(routedEdge(a, a, layout), null);
  assert.equal(routedEdge(a, b, { ...layout, bounds: { ...layout.bounds, h: 100000 } }), null);
});

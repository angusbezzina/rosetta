// The same cases as crates/render/src/svg.rs, so both renderers agree.
import { test } from "node:test";
import assert from "node:assert/strict";
import { labelLines, nearest } from "../src/map";

test("labels wrap at separators on tall cards, like the Rust renderer", () => {
  assert.deepEqual(labelLines("checkout", 1.5, true), ["checkout"]);
  assert.deepEqual(labelLines("checkout-service", 1.5, true), ["checkout", "service"]);
  assert.deepEqual(labelLines("checkout-service", 1.5, false), ["checkou…"]);
  assert.deepEqual(labelLines("abcdefghijklmnopqrstuvwxyz", 1.5, true), ["abcdefg…"]);
  assert.deepEqual(labelLines("payments-reconciliation-worker", 1.5, true), ["payments", "reconci…"]);
});

test("arrow keys go to the nearest part in that direction", () => {
  const p = (id: string, x: number, y: number) => ({ id, kind: "service" as const, archetype: "compute" as const, slot: "lot" as const, region: "d", rect: { x, y, w: 2, h: 2 } });
  const parts = [p("svc:a", 0, 0), p("svc:b", 3, 0), p("svc:c", 0, 3), p("svc:d", 3, 3)];
  assert.equal(nearest(parts, "svc:a", 1, 0), "svc:b");
  assert.equal(nearest(parts, "svc:a", 0, 1), "svc:c");
  assert.equal(nearest(parts, "svc:a", -1, 0), null);
});

import { test } from "node:test";
import assert from "node:assert/strict";
import { DEFAULTS, Store, fromHash, toHash } from "../src/state";

test("the hash round-trips and leaves defaults out", () => {
  assert.equal(toHash(DEFAULTS), "");
  const s = { ...DEFAULTS, view: "outline" as const, sel: "svc:api", proj: "deployment" as const, layers: { delivery: true, code: false }, tour: "intro", step: 2 };
  const h = toHash(s);
  assert.equal(h, "#view=outline&sel=svc:api&proj=deployment&layers=-code,delivery&tour=intro&step=2");
  assert.deepEqual(fromHash(h), s);
});

test("bad values fall back to defaults", () => {
  const s = fromHash("#view=nope&edges=all&step=-3&theme=dark");
  assert.equal(s.view, "map");
  assert.equal(s.edges, "all");
  assert.equal(s.step, 0);
  assert.equal(s.theme, "dark");
});

test("the store notifies only on change", () => {
  const st = new Store(DEFAULTS);
  let n = 0;
  st.subscribe(() => n++);
  st.set({ sel: "svc:a" });
  st.set({ sel: "svc:a" });
  st.set({ q: "x" });
  assert.equal(n, 2);
});

// Parts inside parts (E15.3): the nested fixture opens a service into its
// code modules.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Model } from "../src/model";
import { rows } from "../src/outline";
import { boxes } from "../src/world/model";
import { mount } from "../src/app";
import { fixture, installDom } from "./helpers";

const API = "svc:larder-api";

test("the Outline lists nested parts under their parent", () => {
  const m = new Model(fixture("nested"));
  const out = rows(m, m.bundle.layouts.logical);
  const api = out.find((r) => r.key === API)!;
  assert.ok(api.children.length >= 3, "the service has modules inside it");
  for (const key of api.children) {
    const kid = out.find((r) => r.key === key)!;
    assert.equal(kid.parent, API);
    assert.equal(kid.level, api.level + 1);
    assert.ok(out.indexOf(kid) > out.indexOf(api), "children follow their parent");
    assert.equal(m.node(key)?.parent, API);
  }
  // Each part is listed once.
  assert.equal(new Set(out.map((r) => r.key)).size, out.length);
  // The same holds grouped by where things run.
  const dep = rows(m, m.bundle.layouts.deployment);
  assert.deepEqual(dep.find((r) => r.key === API)!.children.sort(), [...api.children].sort());
});

test("nested parts sit inside their parent's rectangle", () => {
  const m = new Model(fixture("nested"));
  for (const layout of [m.bundle.layouts.logical, m.bundle.layouts.deployment]) {
    const outer = layout.parts.find((p) => p.id === API)!.rect;
    const inside = layout.parts.filter((p) => p.slot === "inside");
    assert.ok(inside.length >= 3);
    for (const p of inside) {
      assert.equal(p.region, API);
      assert.ok(p.rect.x > outer.x && p.rect.y > outer.y, p.id);
      assert.ok(p.rect.x + p.rect.w < outer.x + outer.w && p.rect.y + p.rect.h < outer.y + outer.h, p.id);
    }
  }
});

test("the World shows the top level only", () => {
  const m = new Model(fixture("nested"));
  const ids = boxes(m, m.bundle.layouts.logical).map((b) => b.id);
  assert.ok(ids.includes(API));
  assert.ok(!ids.some((id) => id.startsWith("mod:")));
});

test("the Map draws an open part under the parts inside it, and the panel shows the parent", async () => {
  installDom();
  const store = mount(document.getElementById("app")!, fixture("nested"), { world: async () => ({ mount: () => ({ el: document.createElement("div"), update: () => {} }) }), remember: false }).store;
  await new Promise((r) => setTimeout(r, 0));
  const cards = [...document.querySelectorAll<SVGGElement>("g.part")];
  const api = cards.find((c) => c.dataset.id === API)!;
  assert.ok(api.classList.contains("open"));
  const kids = cards.filter((c) => c.classList.contains("slot-inside"));
  assert.ok(kids.length >= 3);
  for (const k of kids) assert.ok(cards.indexOf(k) > cards.indexOf(api), "children are drawn after their parent");
  // Each nested card has room for its name.
  for (const k of kids) assert.ok(k.querySelector("text.label"), k.dataset.id);
  store.set({ sel: kids[0].dataset.id! });
  await new Promise((r) => setTimeout(r, 0));
  const panel = document.getElementById("panel")!;
  assert.match(panel.textContent ?? "", /Inside/);
  assert.match(panel.textContent ?? "", /larder-api/);
});

// Layers, environments and tours (E9).
import { test } from "node:test";
import assert from "node:assert/strict";
import { mount } from "../src/app";
import { boxes } from "../src/world/model";
import { INFO_LAYERS, activeLayers, envStatus, graphLayers, partShown, stages, toggle } from "../src/layers";
import { Model } from "../src/model";
import { DEFAULTS } from "../src/state";
import { fixture, installDom } from "./helpers";

const tick = () => new Promise((r) => setTimeout(r, 0));

/** Every card's geometry: what a layer must never change. */
function geometry(): string {
  return [...document.querySelectorAll("svg.map .part")]
    .map((g) => {
      const r = g.querySelector("rect.card")!;
      return `${g.getAttribute("data-id")}:${["x", "y", "width", "height"].map((a) => r.getAttribute(a)).join(",")}`;
    })
    .join("|");
}

test("switching layers never moves a box", async () => {
  installDom();
  const b = fixture();
  b.findings = [{ rule: "missing-why", severity: "error", message: "`svc:cart` has no why", file: ".rosetta/atlas.toml", line: 1, parts: ["svc:cart"] }];
  const { store } = mount(document.getElementById("app")!, b, { remember: false });
  await tick();
  const before = geometry();
  const model = new Model(b);
  const cityBefore = JSON.stringify(boxes(model, b.layouts.logical));
  for (const name of [...INFO_LAYERS.map((l) => l.id), ...graphLayers(model)]) {
    for (const on of [true, false]) {
      store.set({ layers: toggle(store.get(), name, on) });
      assert.equal(geometry(), before, `${name} ${on ? "on" : "off"} moved a box`);
    }
  }
  store.set({ env: "staging" });
  assert.equal(geometry(), before, "the environment moved a box");
  // The World's boxes come from the same layout whatever the layers say.
  assert.equal(JSON.stringify(boxes(model, b.layouts.logical)), cityBefore);
});

test("one owner per channel, a legend and an Outline column for every layer", async () => {
  let st = { ...DEFAULTS };
  st = { ...st, layers: toggle(st, "hosting", true) };
  st = { ...st, layers: toggle(st, "owners", true) };
  assert.deepEqual(activeLayers(st).map((l) => l.id), ["owners"], "ownership took the tint channel from hosting");
  st = { ...st, layers: toggle(st, "why", true) };
  assert.deepEqual(activeLayers(st).map((l) => l.id).sort(), ["owners", "why"]);
  const b = fixture();
  b.terms = [{ term: "larder", definition: "The pantry service group.", refs: ["svc:cart"], status: "accepted" }];
  const m = new Model(b);
  for (const l of INFO_LAYERS) {
    assert.ok(l.legend(m).length > 0, `${l.id} has a legend`);
  }
  installDom("#view=outline&layers=why,glossary,hosting");
  mount(document.getElementById("app")!, b, { remember: false });
  await tick();
  const heads = [...document.querySelectorAll("[role=treegrid] th")].map((t) => t.textContent);
  for (const h of ["Hosting", "Why coverage", "Glossary terms"]) assert.ok(heads.includes(h), `${h} column: ${heads}`);
  const cart = document.querySelector('tr[data-key="svc:cart"]')!.textContent ?? "";
  assert.match(cart, /larder/);
  assert.match(cart, /no reason recorded/);
});

test("the Map paints layers: tint, badge, outline and label", async () => {
  installDom("#layers=hosting,why,checks,glossary");
  const b = fixture();
  b.terms = [{ term: "larder", definition: "d", refs: ["svc:cart"], status: "accepted" }];
  b.findings = [{ rule: "boundary", severity: "error", message: "x", file: "f", line: 1, parts: ["svc:cart"] }];
  mount(document.getElementById("app")!, b, { remember: false });
  await tick();
  const cart = document.querySelector('.part[data-id="svc:cart"]') as SVGGElement;
  assert.ok(cart.classList.contains("tinted"), "hosting tint");
  assert.ok(cart.querySelector(".layer-badge"), "why badge");
  assert.ok(cart.classList.contains("flagged"), "failing check outline");
  assert.equal(cart.querySelector(".layer-label")?.textContent, "larder");
  assert.match(cart.getAttribute("aria-label") ?? "", /no reason recorded/);
});

test("graph layers hide their parts without moving anything", async () => {
  installDom();
  const b = fixture();
  const m = new Model(b);
  assert.deepEqual(graphLayers(m), ["delivery"]);
  const delivery = b.graph.nodes.find((n) => n.layer === "delivery")!.id;
  assert.equal(partShown(m, DEFAULTS, delivery), false, "unlisted layers are off");
  const { store } = mount(document.getElementById("app")!, b, { remember: false });
  await tick();
  const g = document.querySelector(`.part[data-id="${delivery}"]`)!;
  assert.ok(g.classList.contains("layer-off"));
  store.set({ layers: toggle(store.get(), "delivery", true) });
  assert.ok(!g.classList.contains("layer-off"));
});

test("environments: production by default, staging shown as differences", async () => {
  const b = fixture("environments");
  const m = new Model(b);
  assert.deepEqual(stages(m), ["prod", "staging"]);
  assert.equal(envStatus(m, "store:db-replica", "prod"), "in");
  assert.equal(envStatus(m, "store:db-replica", "staging"), "absent");
  assert.equal(envStatus(m, "svc:debug-console", "staging"), "only");
  assert.equal(envStatus(m, "svc:debug-console", "prod"), "absent");
  assert.equal(envStatus(m, "svc:api", "staging"), "in");
  installDom();
  const { store } = mount(document.getElementById("app")!, b, { remember: false });
  await tick();
  const sel = document.querySelector('[aria-labelledby="c-environment"]') as HTMLElement & { value: string };
  assert.equal(sel.value, "prod");
  const cls = (id: string) => document.querySelector(`.part[data-id="${id}"]`)!.classList;
  assert.ok(cls("svc:debug-console").contains("env-absent"), "staging-only part is a difference in prod");
  store.set({ env: "staging" });
  assert.ok(cls("store:db-replica").contains("env-absent"), "the replica is missing in staging");
  assert.ok(cls("svc:debug-console").contains("env-only"), "the debug console is only in staging");
  assert.ok(!cls("svc:api").contains("env-absent"));
  store.set({ view: "outline" });
  await tick();
  assert.match(document.querySelector('tr[data-key="store:db-replica"]')!.textContent ?? "", /not in staging/);
});

test("the checkout tour plays on the small-product fixture", async () => {
  installDom();
  const b = fixture("small-product");
  const t = b.tours.find((x) => x.id === "checkout")!;
  assert.ok(t, "the fixture has a checkout tour");
  const { store } = mount(document.getElementById("app")!, b, { remember: false });
  await tick();
  const menu = [...document.querySelectorAll("ui-popover.menu")].find((d) => d.textContent?.startsWith("Tours"))!;
  const start = [...menu.querySelectorAll("button")].find((x) => x.textContent?.includes(t.title))!;
  start.click();
  await tick();
  const bar = document.querySelector(".tour-bar") as HTMLElement;
  assert.equal(bar.hidden, false);
  for (let i = 0; i < t.steps.length; i++) {
    await tick();
    assert.equal(store.get().step, i);
    assert.equal(store.get().sel, t.steps[i].target, `step ${i + 1} selects its part`);
    assert.match(bar.textContent ?? "", new RegExp(`step ${i + 1} of ${t.steps.length}`));
    assert.ok(document.querySelector(`.part.selected[data-id="${t.steps[i].target}"]`), "the Map follows");
    const next = [...bar.querySelectorAll("button")].find((x) => x.textContent?.startsWith("Next"))!;
    if (i < t.steps.length - 1) next.click();
  }
  assert.match(location.hash, /tour=checkout&step=5/, "a tour position is a link");
  bar.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  assert.equal(store.get().tour, null);
});

test("every published term is navigable, and parts show their vocabulary", async () => {
  installDom();
  const b = fixture();
  b.terms = [
    { term: "larder", definition: "The grocery app.", refs: ["svc:frontend", "svc:cart"], status: "accepted", avoid: ["pantry"] },
    { term: "basket", definition: "What a shopper buys.", refs: [], status: "accepted" },
    { term: "draft", definition: "Maybe.", refs: ["svc:cart"], status: "proposed" },
  ];
  const { store } = mount(document.getElementById("app")!, b, { remember: false });
  await tick();
  const menu = [...document.querySelectorAll("ui-popover.menu")].find((d) => d.textContent?.startsWith("Glossary"))!;
  const terms = [...menu.querySelectorAll("dt")].map((d) => d.textContent);
  assert.deepEqual(terms, ["larder"], "only accepted, defined, anchored terms are published");
  const refs = [...menu.querySelectorAll<HTMLButtonElement>("button[data-ref]")];
  assert.equal(refs.length, 2);
  for (const r of refs) {
    r.click();
    assert.equal(store.get().sel, r.dataset.ref, "term to part");
    assert.ok(document.querySelector(`.part.selected[data-id="${r.dataset.ref}"]`));
  }
  // Part to its vocabulary, proposed terms marked.
  const voc = document.querySelector("#panel .vocabulary")!.textContent ?? "";
  assert.match(voc, /larder/);
  assert.match(voc, /draft/);
  assert.match(voc, /Not: pantry/);
});

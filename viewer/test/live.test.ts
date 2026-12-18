// Live serve in the viewer (E8.3–E8.5): patches apply in place like the
// server's, a reload keeps camera and selection, edits and the review
// queue talk to the server.
import { test } from "node:test";
import assert from "node:assert/strict";
import { mount } from "../src/app";
import { type Op, applyOps } from "../src/live";
import type { Bundle } from "../src/model";
import { fixture, installDom } from "./helpers";

const tick = () => new Promise((r) => setTimeout(r, 0));

test("patches apply like rosetta_serve::patch::apply", () => {
  const b = fixture();
  const ops: Op[] = [
    { op: "upsert", path: ["graph", "nodes"], key: ["id"], items: [{ id: "svc:new", kind: "service", name: "New" }, { id: "svc:cart", kind: "service", name: "Basket" }] },
    { op: "remove", path: ["graph", "edges"], key: ["from", "kind", "to"], ids: [`${b.graph.edges[0].from} ${b.graph.edges[0].kind} ${b.graph.edges[0].to}`] },
    { op: "set", path: ["product", "description"], value: "Now with words." },
    { op: "set", path: ["source"], value: null },
  ];
  const n = b.graph.nodes.length;
  const e = b.graph.edges.length;
  applyOps(b, ops);
  assert.equal(b.graph.nodes.length, n + 1);
  assert.equal(b.graph.nodes.find((x) => x.id === "svc:cart")?.name, "Basket");
  assert.equal(b.graph.edges.length, e - 1);
  assert.equal(b.product.description, "Now with words.");
  assert.ok(!("source" in b));
});

function fakeFetch(log: { url: string; body?: unknown }[], queue: unknown[] = []) {
  (globalThis as Record<string, unknown>).fetch = async (url: string, init?: { body?: string }) => {
    log.push({ url, body: init?.body ? JSON.parse(init.body) : undefined });
    const json = url.includes("queue") ? queue.splice(0) : { ok: true, files: [".rosetta/domains/larder.toml"], rev: 2 };
    return { ok: true, status: 200, json: async () => json } as unknown as Response;
  };
}

test("a live update keeps the camera and selection, and moved cards slide", async () => {
  installDom("#sel=svc:cart");
  fakeFetch([]);
  const b = fixture();
  const app = mount(document.getElementById("app")!, b, { remember: false, live: true });
  await tick();
  const svg = document.querySelector("svg.map")!;
  svg.dispatchEvent(new window.KeyboardEvent("keydown", { key: "+", bubbles: true }));
  const vb = svg.getAttribute("viewBox");
  // The server moved one card and added a part.
  const next: Bundle = structuredClone(b);
  const p = next.layouts.logical.parts.find((x) => x.id === "svc:catalog")!;
  p.rect = { ...p.rect, y: p.rect.y + 2 };
  next.graph.nodes.push({ id: "svc:new", kind: "service", name: "New" });
  next.layouts.logical.parts.push({ id: "svc:new", kind: "service", archetype: "compute", slot: "lot", region: p.region, rect: { x: p.rect.x, y: p.rect.y + 4, w: 2, h: 2 } });
  app.reload(next);
  assert.equal(document.querySelector("svg.map")!.getAttribute("viewBox"), vb, "camera kept");
  assert.equal(app.store.get().sel, "svc:cart", "selection kept");
  assert.ok(document.querySelector('.part.selected[data-id="svc:cart"]'));
  const moved = document.querySelector('.part[data-id="svc:catalog"]') as SVGGElement;
  assert.match(moved.style.transform, /translate\(0px, -2px\)/, "starts where it was");
  assert.ok(document.querySelector('.part.appear[data-id="svc:new"]'), "new part fades in");
});

test("edits post to the server as proposals", async () => {
  installDom("#sel=svc:checkout");
  const log: { url: string; body?: unknown }[] = [];
  fakeFetch(log);
  mount(document.getElementById("app")!, fixture(), { remember: false, live: true });
  await tick();
  const form = document.querySelector('form.edit[aria-label="Add a why"]') as HTMLFormElement;
  assert.ok(form, "edit forms when live");
  (form.querySelector("textarea") as HTMLTextAreaElement).value = "It takes the money.";
  form.dispatchEvent(new window.Event("submit", { bubbles: true, cancelable: true }));
  await tick();
  await tick();
  const sent = log.find((l) => l.url === "api/edit");
  assert.deepEqual(sent?.body, { op: "why", part: "svc:checkout", text: "It takes the money." });
  assert.match(document.querySelector(".edits [role=status]")!.textContent ?? "", /Proposed in .rosetta\/domains\/larder.toml/);
  // Read-only without a server.
  installDom("#sel=svc:checkout");
  mount(document.getElementById("app")!, fixture(), { remember: false });
  await tick();
  assert.equal(document.querySelector("form.edit"), null);
});

test("the review queue lists orphans and links and resolves them", async () => {
  installDom();
  const log: { url: string; body?: unknown }[] = [];
  fakeFetch(log, [
    { key: "orphan:svc:old", topic: "orphan", text: ".rosetta/domains/larder.toml:3", candidates: ["svc:cart", "svc:catalog"] },
    { key: "link:svc:a=svc:b", topic: "link", text: "Are a and b the same?", part: "svc:cart", candidates: [] },
  ]);
  mount(document.getElementById("app")!, fixture(), { remember: false, live: true });
  await tick();
  await tick();
  const button = [...document.querySelectorAll("button")].find((b) => b.textContent?.startsWith("Review"))!;
  assert.equal(button.textContent, "Review (2)");
  const items = document.querySelectorAll(".queue-item");
  assert.equal(items.length, 2);
  const pick = items[0].querySelector("select") as HTMLSelectElement;
  pick.value = "svc:catalog";
  [...items[0].querySelectorAll("button")].find((b) => b.textContent === "Point notes here")!.click();
  await tick();
  await tick();
  assert.deepEqual(log.find((l) => l.url === "api/edit")?.body, { op: "resolve", key: "orphan:svc:old", answer: "accept", value: "svc:catalog" });
  assert.equal(button.textContent, "Review", "the queue is empty now");
});

test("a tour is recorded in the viewer and saved to the overlay", async () => {
  installDom();
  const log: { url: string; body?: unknown }[] = [];
  fakeFetch(log);
  const { store } = mount(document.getElementById("app")!, fixture(), { remember: false, live: true });
  await tick();
  const menu = [...document.querySelectorAll("ui-popover.menu")].find((d) => d.textContent?.startsWith("Tours"))!;
  [...menu.querySelectorAll("button")].find((b) => b.textContent?.startsWith("Record"))!.click();
  const bar = document.querySelector(".tour-bar") as HTMLElement;
  (bar.querySelector("#tour-title") as HTMLInputElement).value = "Buying";
  bar.querySelector("#tour-title")!.dispatchEvent(new window.Event("input"));
  for (const [id, text] of [["svc:frontend", "The shop."], ["svc:checkout", "Pays."]]) {
    store.set({ sel: id });
    (document.querySelector("#tour-caption") as HTMLInputElement).value = text;
    [...document.querySelectorAll<HTMLButtonElement>(".tour-bar button")].find((b) => b.textContent === "Add step")!.click();
  }
  [...document.querySelectorAll<HTMLButtonElement>(".tour-bar button")].find((b) => b.textContent === "Save tour")!.click();
  await tick();
  await tick();
  assert.deepEqual(log.find((l) => l.url === "api/edit")?.body, {
    op: "tour",
    id: "buying",
    title: "Buying",
    steps: [
      { target: "svc:frontend", text: "The shop." },
      { target: "svc:checkout", text: "Pays." },
    ],
  });
});

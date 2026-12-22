// Multi-platform exploration uses the same public bundle as the replay harness.
import { test } from "node:test";
import assert from "node:assert/strict";
import { mount } from "../src/app";
import { activeLayers, hiddenReason, infoLayer, partShown, routeFor } from "../src/layers";
import { rememberRevision } from "../src/live";
import { Model } from "../src/model";
import { isMovement, relationId } from "../src/repository";
import { DEFAULTS, fromHash, toHash } from "../src/state";
import { fixture, installDom, settle } from "./helpers";

const start = (hash = "") => {
  installDom(hash);
  return mount(document.getElementById("app")!, fixture("journeys"), { remember: false });
};

function click(words: string, parent = "body") {
  const button = [...document.querySelectorAll<HTMLButtonElement>(parent + " button")].find((el) => el.textContent?.startsWith(words));
  assert.ok(button, words + " button");
  button.click();
}

test("the repository index follows identities, aliases and roles independently of array position", () => {
  const b = fixture("journeys");
  const phone = b.graph.nodes.find((n) => n.id === "svc:phone")!;
  phone.aliases = ["svc:old-phone", "svc:disputed"];
  b.graph.nodes.find((n) => n.id === "svc:desktop")!.aliases = ["svc:disputed"];
  const worker = b.graph.nodes.find((n) => n.id === "svc:worker")!;
  worker.attrs!.runtime_role = "Outbox,Calendar sync,Outbox";
  const m = new Model(b);
  assert.deepEqual(m.repository.parts.get(worker.id)?.roles, ["Calendar sync", "Outbox"]);
  assert.deepEqual(m.repository.parts.get(phone.id)?.platforms, ["ios", "mobile"]);
  assert.equal(m.resolve("svc:old-phone"), phone.id);
  assert.equal(m.resolve("svc:disputed"), undefined);
  const next = structuredClone(b);
  next.graph.nodes.reverse();
  next.graph.edges.reverse();
  next.tours.reverse();
  const reversed = new Model(next);
  assert.deepEqual([...m.repository.parts.keys()], [...reversed.repository.parts.keys()]);
  assert.deepEqual([...m.repository.relations.keys()], [...reversed.repository.relations.keys()]);
  assert.equal(reversed.resolve("svc:disputed"), undefined);
  const actions = { ...DEFAULTS, capability: "Send to a group", platforms: ["ios"] };
  assert.deepEqual(routeFor(m, actions), routeFor(reversed, actions));
  assert.ok(routeFor(m, actions)?.nodes.has("svc:mobile"));
  assert.ok(!routeFor(m, actions)?.nodes.has("svc:desktop"));
  assert.ok(!routeFor(m, actions)?.nodes.has("svc:daemon"));
  const both = routeFor(m, { ...actions, platforms: ["desktop", "ios"] })!;
  assert.ok(both.nodes.has("svc:desktop") && both.nodes.has("svc:phone"));
  for (const e of both.edges) assert.equal(m.repository.relations.get(relationId(e)), e);
});

test("search and inventory work without tours and distinguish applications from supporting code", async () => {
  const b = fixture("journeys");
  b.tours = [];
  b.terms.push({ status: "accepted", term: "Conversations", aliases: ["Discussions"], definition: "Chat", refs: ["svc:phone"] });
  const m = new Model(b);
  for (const [q, id] of [
    ["HUD", "svc:desktop"], ["iPhone", "svc:phone"], ["Clip a page", "svc:clip"],
    ["Firefox", "svc:clip"], ["Discussions", "svc:phone"], ["MCP", "svc:cli"],
  ]) assert.ok(m.search(q).some((n) => n.id === id), q);
  assert.equal(m.repository.parts.get("pkg:editor")!.group, "Supporting code");
  assert.equal(m.repository.parts.get("svc:relay")!.group, "Compute");
  assert.equal(m.repository.parts.get("svc:build")!.group, "Build & distribution");
  installDom();
  const app = mount(document.getElementById("app")!, b, { remember: true });
  await settle();
  assert.equal(app.store.get().view, "map");
  const list = document.querySelector(".inventory .inventory-list")!;
  assert.equal(list.querySelectorAll("button").length, 7);
  assert.match(list.textContent!, /Compact conversations/);
  assert.match(list.textContent!, /Invitation/);
  assert.match(list.textContent!, /Device settings/);
  assert.match(list.textContent!, /Account settings/);
  assert.doesNotMatch(list.textContent!, /CLI, MCP · CLI, MCP/);
  assert.match(document.querySelector(".inventory")!.textContent!, /Hidden on the delivery layer/);
  assert.equal(document.querySelector("form.edit"), null);
  assert.equal(document.querySelector(".queue"), null);
  assert.match(location.hash, /view=map/);
});

test("eight independent layers preserve geometry, search across filters and restore a hidden selection", async () => {
  const names = ["platforms", "capabilities", "flow", "compute", "records", "integrations", "infrastructure", "deployment"];
  const app = start("#platforms=ios&sel=svc:desktop&capability=Send+to+a+group");
  await settle();
  const { store } = app;
  const shape = () => Array.from(document.querySelectorAll(".map .part .card"), (n) =>
    ["x", "y", "width", "height"].map((k) => n.getAttribute(k)));
  const before = shape();
  assert.match(document.querySelector(".scope-trail")!.textContent!, /Outside the selected platforms/);
  assert.ok(document.querySelector('.part.layer-off[data-id="svc:desktop"]'));
  const input = document.querySelector<HTMLInputElement>("#search")!;
  input.value = "HUD";
  input.dispatchEvent(new Event("input"));
  assert.match(document.querySelector("#search-results")!.textContent!, /Outside the selected platforms/);
  click("Reveal", ".scope-trail");
  assert.deepEqual(store.get().platforms, []);
  assert.ok(document.querySelector('.part.selected:not(.layer-off)[data-id="svc:desktop"]'));
  for (const name of names) {
    const box = document.querySelector("#layer-" + name)!;
    box.dispatchEvent(new CustomEvent("checkedchange", { detail: { value: true } }));
    assert.ok(box.isConnected, "the control retains keyboard focus");
  }
  assert.deepEqual(activeLayers(store.get()).map((l) => l.id), names);
  assert.equal(document.querySelectorAll(".layer-legend:not([hidden])").length, 8);
  assert.deepEqual(before, shape());
  store.set({ platforms: ["desktop", "ios"], env: "staging", view: "outline" });
  await settle();
  assert.deepEqual(fromHash(toHash(store.get())), store.get());
  assert.equal(document.querySelector('tr[data-key="svc:desktop"]')!.getAttribute("aria-selected"), "true");
  assert.ok(!document.querySelector('tr[data-key="svc:clip"]'));
  assert.equal(document.querySelectorAll('tr[data-key="svc:desktop"] .layer-cell').length, 9);
  store.set({ platforms: ["ios"] });
  assert.equal(document.querySelectorAll('[role="treegrid"] tr[tabindex="0"]').length, 1);
  click("Overview", ".scope");
  assert.equal(store.get().sel, null);
  assert.equal(store.get().capability, null);
  assert.equal(store.get().q, "");
  assert.equal(input.value, "");
  assert.deepEqual(store.get().layers, {});
  assert.equal(store.get().view, "outline");
  assert.ok(document.querySelector('tr[data-key="svc:clip"]'));
});

test("published paths, local replicas, integration purposes and release evidence stay distinct", () => {
  const m = new Model(fixture("journeys"));
  const value = (layer: string, id: string, env = "production") => infoLayer(layer)!.text(m, id, { ...DEFAULTS, env });
  assert.match(value("capabilities", "svc:guest"), /partial.*no send handler/);
  assert.doesNotMatch(value("capabilities", "pkg:editor"), /Send/);
  assert.match(value("platforms", "svc:phone"), /iOS.*Tauri.*In-process.*Conversation editor/);
  assert.match(value("platforms", "svc:desktop"), /Electron.*Local socket.*Conversation editor/);
  assert.match(value("flow", "svc:daemon"), /Requires pairing/);
  assert.match(value("flow", "svc:api"), /Return the decision/);
  assert.match(value("records", "store:index"), /index.*Look up matching fragments/);
  assert.match(value("records", "store:desk"), /replica.*SQLite/);
  assert.match(value("records", "store:records"), /source.*Postgres/);
  assert.match(value("records", "store:files"), /attachments.*Bucket/);
  assert.match(value("integrations", "ext:calendar"), /Calendar synchronization.*Fetch changes.*stale/);
  assert.match(value("integrations", "ext:billing"), /Billing.*Stripe → Accounts.*Webhook/);
  assert.match(value("compute", "svc:worker"), /Calendar sync.*Outbox/);
  assert.match(value("deployment", "svc:clip"), /Extension stores.*Build script/);
  assert.equal(value("infrastructure", "svc:clip"), "");
  assert.match(value("infrastructure", "svc:delivery"), /production.*declaration only/);
  assert.match(value("infrastructure", "svc:delivery", "staging"), /Unresolved in staging/);
  assert.equal(partShown(m, fromHash("#layers=deployment"), "svc:build"), true);
  assert.equal(partShown(m, fromHash("#layers=deployment,-delivery"), "svc:build"), false);
  assert.equal(partShown(m, fromHash("#layers=delivery"), "svc:build"), true);
  assert.equal(hiddenReason(m, DEFAULTS, "svc:missing"), "Missing from this revision");
});

test("a missing or disputed source cannot draw a runtime path", async () => {
  const app = start("#layers=flow&sel=svc:clip&edges=all");
  await settle();
  const selector = '.map [data-relation="svc:clip calls svc:daemon"]';
  assert.ok(document.querySelector(selector));
  const b = fixture("journeys");
  const e = b.graph.edges.find((e) => relationId(e) === "svc:clip calls svc:daemon")!;
  const original = e.provenance!;
  const m = new Model(b);
  for (const by of ["env", "manifests"]) {
    assert.equal(isMovement(m, { ...e, provenance: [{ ...original[0], by }] }), false);
  }
  for (const basis of ["dependency", "import", "configuration", "request", "webhook"]) {
    const edge = { ...e, attrs: { basis }, provenance: [{ ...original[0], by: "access" }] };
    assert.equal(isMovement(m, edge), basis === "request" || basis === "webhook", basis);
  }
  assert.equal(isMovement(m, { ...e, provenance: [{ ...original[0], source: "agent" }] }), false);
  assert.equal(isMovement(m, { ...e, from: "pkg:editor" }), false);
  for (const status of ["multiple", "missing", "stale", "withheld"] as const) {
    b.source = { root: "/sample", editor: "", locations: [{ ...original[0].evidence![0], status }] };
    app.reload(structuredClone(b));
    assert.equal(document.querySelector(selector), null, status);
  }
  b.source = null;
  e.provenance = [];
  app.reload(b);
  assert.equal(document.querySelector(selector), null);
  b.graph.nodes = b.graph.nodes.filter((n) => n.id !== "svc:clip");
  app.reload(b);
  assert.match(document.querySelector(".scope-trail")!.textContent!, /Missing or ambiguous/);
  assert.ok(!document.querySelector('.part[data-id="svc:clip"]'));
});

test("back and forward restore the path, platform scope, view and selection", async () => {
  const { store } = start();
  await settle();
  click("Send to a group", ".capability-choices");
  store.set({ sel: "svc:phone", platforms: ["ios"], layers: { flow: true }, env: "staging" });
  const prior = store.get();
  store.set({ sel: "svc:mobile", view: "outline", tour: "phone", step: 1 });
  const later = store.get();
  for (const [go, expected] of [[-1, prior], [1, later]] as const) {
    const landed = new Promise<void>((resolve) => window.addEventListener("popstate", () => resolve(), { once: true }));
    history.go(go);
    await landed;
    await settle();
    assert.deepEqual(store.get(), expected);
  }
});

test("an orphan preview can be undone or invalidated without changing the live model", async (t) => {
  installDom("#sel=svc:phone");
  const b = fixture("journeys");
  b.notes = [{ kind: "why", targets: ["svc:lost"], domain: "products", by: "reviewer", date: "2026-12-01", status: "accepted",
    author: "human", file: "sample.toml", line: 1, text: "An orphan explanation." }];
  rememberRevision(b, 3);
  const edits: string[] = [];
  t.mock.method(globalThis, "fetch", async (url: string, init?: RequestInit) => {
    if (url === "api/edit") edits.push(new Headers(init?.headers).get("x-rosetta-rev")!);
    const rows = [{ key: "orphan:svc:lost", topic: "orphan", text: "sample.toml", candidates: ["svc:phone"] }];
    return new Response(JSON.stringify(url === "api/edit" ? { files: ["sample.toml"] } : rows));
  });
  const app = mount(document.getElementById("app")!, b, { remember: false, live: true });
  await settle();
  const prior = document.querySelector(".notes")!.textContent;
  click("Preview change", ".queue");
  assert.match(document.querySelector(".notes")!.textContent!, /An orphan explanation/);
  assert.ok(document.querySelector(".notes .badge.proposed"));
  assert.match(document.querySelector(".queue")!.textContent!, /1 note/);
  click("Undo preview", ".queue");
  assert.equal(document.querySelector(".notes")!.textContent, prior);
  assert.deepEqual(b.notes[0].targets, ["svc:lost"]);
  assert.equal(b.notes[0].status, "accepted");
  click("Preview change", ".queue");
  const stale = [...document.querySelectorAll<HTMLButtonElement>(".queue button")].find((el) => el.textContent === "Propose replacement")!;
  const next = structuredClone(b);
  rememberRevision(next, 4);
  app.reload(next);
  await settle();
  stale.click();
  assert.match(document.querySelector(".queue [role=status]")!.textContent!, /stale/);
  assert.deepEqual(edits, []);
  click("Preview change", ".queue");
  click("Propose replacement", ".queue");
  await settle();
  assert.deepEqual(edits, ["4"]);
});

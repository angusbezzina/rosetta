import assert from "node:assert/strict";
import { test } from "node:test";
import { createAgent } from "@ui-sdk/web/agent";
import { project } from "../src/explorer/plan";
import { sidebar } from "../src/explorer/sidebar";
import { Model } from "../src/model";
import { relationId } from "../src/repository";
import { DEFAULTS, Store, type State } from "../src/state";
import { fixture, installDom, settle } from "./helpers";

function setup(initial: Partial<State>, b = fixture("journeys")) {
  installDom();
  const m = new Model(b);
  const store = new Store({ ...DEFAULTS, ...initial });
  const render = () => {
    const st = store.get();
    const plan = project(m, st);
    document.body.replaceChildren(sidebar(m, store, plan, plan.nodes.find(n => n.id === st.group)));
    return plan;
  };
  return { store, render };
}

function click(selector: string) {
  const element = document.querySelector<HTMLElement>(selector);
  assert.ok(element, selector);
  element.click();
}

function rows() {
  while (document.querySelector(".ex-connections .ex-action")) click(".ex-connections .ex-action");
  return [...document.querySelectorAll<HTMLElement>("[data-relation]")].map(row => row.dataset.relation!).sort();
}

test("flow lists individual connections, including those within a collapsed group", async () => {
  const { render, store } = setup({ lens: "flow", edges: "none" });
  const plan = render();
  assert.equal(plan.edges.length, 0);
  assert.match(document.querySelector("h1")!.textContent!, /Data flow/);
  assert.ok(document.querySelector('[aria-label="Journeys"]'));
  assert.deepEqual(rows(), plan.relations!.map(relationId).sort());

  const group = plan.nodes.find(n => n.members.includes("svc:api"))!;
  store.set({ group: group.id });
  render();
  const links = rows();
  assert.ok(links.includes("svc:api calls svc:daemon"));
  assert.ok(links.includes("svc:daemon calls svc:api"));
  assert.ok(!links.includes("svc:portal calls ext:email"));
  const internal = '[data-relation="svc:daemon calls svc:api"]';
  assert.match(document.querySelector(internal + " .ex-directed")!.textContent!, /Desktop daemon calls Group API/);
  assert.match(document.querySelector(internal)!.textContent!, /Retry queued edits/);
  assert.match(document.querySelector(internal)!.textContent!, /Online and signed in/);
  assert.equal(document.querySelector(internal + " li"), null);
  click(internal + " summary");
  await settle();
  assert.match(document.querySelector(internal + " .ex-link-source")!.textContent!, /spec.md:/);
  assert.match(document.querySelector(internal + " .ex-link-source")!.textContent!, /Payload · Message operation/);
  assert.doesNotMatch(document.querySelector(internal + " .ex-link-source")!.textContent!, /Retry queued edits/);
  assert.equal(document.querySelector(internal + " .ex-evidence"), null);
  click(internal + ' [data-id="svc:api"]');
  assert.equal(store.get().sel, "svc:api");
  assert.equal(store.get().group, null);
  render();
  assert.ok(rows().every(key => key.split(" ").includes("svc:api")));
  click('[data-relation="svc:daemon calls svc:api"] [data-id="svc:daemon"]');
  assert.equal(store.get().sel, "svc:daemon");
});

test("group directions filter real endpoints and combine with the connection type", async () => {
  const agent = createAgent();
  const { render, store } = setup({ lens: "flow" });
  const group = render().nodes.find(n => n.members.includes("svc:api"))!;
  store.set({ group: group.id });
  const { relations } = render();
  const members = new Set(group.members);
  const expected = (incoming: boolean, outgoing: boolean) => relations!.filter(e =>
    members.has(e.to) === incoming && members.has(e.from) === outgoing).map(relationId).sort();
  await settle();
  assert.ok(agent.snapshot().some(entry => entry.label === "Incoming connections"));
  const result = await agent.act({ steps: [{ ref: "Incoming connections", action: "press" }] });
  assert.ok(result.ok, result.error?.message);
  assert.deepEqual(rows(), expected(true, false));
  click('[aria-label="Outgoing connections"]');
  assert.deepEqual(rows(), expected(false, true));
  click('[aria-label="Internal connections"]');
  assert.deepEqual(rows(), expected(true, true));

  const filter = document.querySelector<HTMLSelectElement>('[aria-label="Filter connections"]')!;
  filter.value = "writes";
  filter.dispatchEvent(new Event("change"));
  assert.equal(document.querySelector('[aria-label="All connections"]')?.getAttribute("aria-pressed"), "true");
  assert.ok(document.querySelector('[aria-label="Internal connections"]:disabled'));
  assert.deepEqual(rows(), expected(false, true).filter(key => key.includes(" writes ")));
  assert.equal(store.get().group, group.id);
  click(".ex-trace");
  assert.match(store.get().relation!, / writes /);
  render();
  assert.equal(document.querySelector(".ex-link-directions"), null);
  assert.ok(document.querySelector(".ex-link-source[open]"));
});

test("a host or channel is a destination that links back to the real participants", () => {
  const { render, store } = setup({ lens: "infrastructure", env: "production", sel: "svc:api" });
  render();
  assert.deepEqual(rows(), ["svc:api runs_on env:production"]);
  click('[data-id="env:production"]');
  assert.equal(store.get().sel, null);
  assert.ok(store.get().group?.startsWith(":group:target:"));
  render();
  assert.equal(document.querySelector("h1")?.textContent, "Production");
  assert.ok(rows().every(key => key.endsWith("runs_on env:production")));
  assert.match(document.querySelector(".ex-evidence")!.textContent!, /spec.md:78/);
  click('[data-id="svc:api"]');
  assert.equal(store.get().sel, "svc:api");
  store.set({ lens: "deployment", sel: null });
  render();
  assert.deepEqual(rows(), ["svc:build deploys_to svc:clip", "svc:clip ships_to channel:browser"]);
  click('[data-id="channel:browser"]');
  render();
  assert.match(document.body.textContent!, /Release channel/);
  assert.deepEqual(rows(), ["svc:clip ships_to channel:browser"]);
});

test("empty and redacted selections retain context without claiming a connection", () => {
  const { render, store } = setup({ lens: "infrastructure", sel: "svc:phone" });
  render();
  assert.match(document.body.textContent!, /No matching connections/);
  assert.deepEqual(rows(), []);
  store.set({ lens: "flow", platforms: ["desktop"] });
  render();
  assert.match(document.body.textContent!, /Outside the selected platforms/);
  assert.deepEqual(rows(), []);
  const b = fixture("journeys");
  b.redacted = true;
  setup({ lens: "flow" }, b).render();
  assert.deepEqual(rows(), []);
  assert.match(document.body.textContent!, /withheld/);
  assert.doesNotMatch(document.body.textContent!, /spec.md/);
});

test("structure selections keep their links and journey evidence stays independent of row disclosures", () => {
  const { render, store } = setup({ sel: "svc:daemon" });
  render();
  assert.ok(rows().includes("svc:clip calls svc:daemon"));
  store.set({ sel: null, lens: "flow", tour: "clip", step: 2 });
  render();
  assert.equal(document.querySelectorAll(".ex-evidence").length, 1);
  assert.match(document.querySelector(".ex-evidence")!.textContent!, /spec.md:/);
  assert.ok(rows().includes("svc:clip calls svc:daemon"));
  assert.ok(!rows().includes("svc:daemon calls svc:api"));
});

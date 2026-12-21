import assert from "node:assert/strict";
import { test } from "node:test";
import { drawMap, releaseMap } from "../src/explorer/map";
import { project } from "../src/explorer/plan";
import { partShown } from "../src/layers";
import { Model } from "../src/model";
import { isMovement } from "../src/movement";
import { DEFAULTS } from "../src/state";
import { fixture, installDom } from "./helpers";

test("the map keeps every visible part reachable among many launchers, even without tours or calls", () => {
  const b = fixture("journeys");
  b.tours = [];
  b.graph.edges = [];
  const cli = b.graph.nodes.find((n) => n.id === "svc:cli")!;
  cli.name = "sample-cli";
  for (let i = 0; i < 180; ++i) {
    b.graph.nodes.push({ ...cli, id: "tool:" + i, name: "tool-" + i, attrs: { ships_as: "cli" } });
  }
  const m = new Model(b);
  const overview = project(m, DEFAULTS);
  const visible = [...m.nodes.keys()].filter((id) => partShown(m, DEFAULTS, id)).sort();
  assert.ok(overview.nodes.length <= 12);
  assert.deepEqual(overview.edges, []);
  assert.deepEqual(overview.nodes.flatMap((n) => n.members).sort(), visible);
  assert.deepEqual(overview.nodes.slice(0, 5).map((n) => n.shape), ["desktop", "phone", "extension", "browser", "terminal"]);
  assert.equal(overview.nodes[4].label, "CLI and MCP");
  assert.equal(overview.nodes[4].sourceName, "sample-cli");
  const group = overview.nodes.find((n) => n.members.includes("tool:2"))!;
  assert.ok(group.id.startsWith(":group:"));
  assert.equal(project(m, { ...DEFAULTS, group: group.id }).selected, group.id);
  const picked = project(m, { ...DEFAULTS, sel: "tool:2" });
  assert.equal(picked.selected, "tool:2");
  assert.deepEqual(picked.nodes.flatMap((n) => n.members).sort(), visible);
  b.graph.nodes.reverse();
  assert.deepEqual(project(new Model(b), DEFAULTS), overview);
});

test("platform and graph filters apply before grouping, information layers preserve membership", () => {
  const m = new Model(fixture("journeys"));
  const st = { ...DEFAULTS, platforms: ["ios"] };
  const base = project(m, st);
  const layered = project(m, { ...st, layers: { platforms: true } });
  assert.deepEqual(base.nodes.map((n) => n.members), layered.nodes.map((n) => n.members));
  assert.match(layered.nodes.find((n) => n.shape === "phone")!.detail!, /iOS/);
  assert.ok(!layered.nodes.flatMap((n) => n.members).includes("svc:desktop"));
  assert.ok(!layered.nodes.flatMap((n) => n.members).includes("svc:build"));
  assert.ok(project(m, { ...st, layers: { deployment: true } }).nodes.flatMap((n) => n.members).includes("svc:build"));
});

test("every aggregate arrow has real endpoints, and selection isolates the exact part's connections", () => {
  const m = new Model(fixture("journeys"));
  const visible = [...m.nodes.keys()].filter((id) => partShown(m, DEFAULTS, id));
  const movements = m.bundle.graph.edges.filter((e) => isMovement(m, e) && visible.includes(e.from) && visible.includes(e.to));
  for (const sel of [null, ...visible]) {
    const plan = project(m, { ...DEFAULTS, sel });
    const group = new Map(plan.nodes.flatMap((n) => n.members.map((id) => [id, n.id] as const)));
    const expected = new Set(movements.filter((e) => !sel || sel === e.from || sel === e.to)
      .map((e) => group.get(e.from) + "→" + group.get(e.to)));
    const shown = new Set(plan.edges.map((edge) => edge.from + "→" + edge.to));
    for (const link of shown) assert.ok(expected.has(link), link);
    if (sel) assert.deepEqual(shown, expected);
  }
});

test("all seven journeys use exact directed route edges, a single position per stop and the active step number", () => {
  const b = fixture("journeys");
  const m = new Model(b);
  for (const t of b.tours) {
    const route = m.repository.routes.get(t.id)!;
    const expected = new Set([...route.edges].map((e) => e.from + "→" + e.to));
    for (const [step, stop] of t.steps.entries()) {
      const plan = project(m, { ...DEFAULTS, tour: t.id, step });
      assert.deepEqual(plan.nodes.map((n) => n.id), [...route.nodes]);
      assert.equal(plan.selected, m.resolve(stop.target));
      assert.equal(plan.nodes.find((n) => n.id === plan.selected)?.number, step + 1);
      assert.deepEqual(new Set(plan.edges.map((e) => e.from + "→" + e.to)), expected);
    }
  }
  const desktop = project(m, { ...DEFAULTS, tour: "desktop" });
  assert.equal(desktop.edges.find((e) => e.to === "store:desk")?.conditional, true);
  assert.equal(desktop.edges.find((e) => e.from === "svc:desktop")?.conditional, false);
  const gap = project(m, { ...DEFAULTS, tour: "push" });
  assert.ok(gap.nodes.some((n) => n.id === "svc:phone"));
  assert.ok(!gap.edges.some((e) => e.to === "svc:phone"));
});

test("long tours retain their active number and unsupported steps never acquire arrows", () => {
  const b = fixture("journeys");
  const tour = b.tours[0];
  tour.steps = b.graph.nodes.slice(0, 20).map((n) => ({ text: n.name, target: n.id }));
  const plan = project(new Model(b), { ...DEFAULTS, tour: tour.id, step: 19 });
  assert.equal(plan.nodes.length, 12);
  assert.equal(plan.nodes.at(-1)?.number, 20);
  assert.equal(plan.selected, tour.steps[19].target);
  assert.deepEqual(plan.edges, []);
  b.graph.edges.forEach((e) => { e.provenance = []; });
  assert.deepEqual(project(new Model(b), { ...DEFAULTS, tour: "desktop" }).edges, []);
});

test("SVG landmarks have keyboard buttons, safe labels, unique positions and directed arrows", () => {
  installDom();
  const host = document.getElementById("app")!;
  const plan = project(new Model(fixture("journeys")), { ...DEFAULTS, tour: "desktop" });
  plan.nodes[0].label = "<strong>Desktop</strong>";
  let clicked = "";
  drawMap(host, plan, (id) => { clicked = id; });
  const buttons = [...host.querySelectorAll("button")];
  assert.equal(buttons.length, plan.nodes.length);
  assert.equal(new Set(buttons.map((b) => b.style.left + "," + b.style.top)).size, buttons.length);
  assert.equal(host.querySelectorAll(".sheet-arrow").length, plan.edges.length);
  assert.equal(host.querySelectorAll(".sheet-links path[stroke-dasharray]").length, plan.edges.filter((e) => e.conditional).length);
  assert.equal(buttons[0].getAttribute("aria-pressed"), "true");
  assert.match(buttons[0].getAttribute("aria-label")!, /Step 01 <strong>Desktop/);
  for (const button of buttons) assert.ok(button.getAttribute("aria-label")!.includes(button.textContent!.trim()));
  assert.equal(host.querySelector("strong"), null);
  for (const button of buttons) {
    button.focus();
    assert.equal(document.activeElement, button);
    button.click();
    assert.equal(clicked, button.dataset.id);
    assert.ok(button.querySelector("svg path"));
  }
  drawMap(host, { nodes: [], edges: [], selected: null }, () => {});
  assert.equal(host.querySelector("button"), null);
  assert.match(host.textContent!, /No parts/);
  releaseMap(host);
});

for (const [width, height] of [[970, 500], [370, 475]]) {
  test(`2D architecture tiers and directional labels fit a ${width} × ${height} stage`, (t) => {
    installDom();
    const host = document.getElementById("app")!;
    t.mock.getter(Element.prototype, "clientWidth", () => width);
    t.mock.getter(Element.prototype, "clientHeight", () => height);
    const model = new Model(fixture("journeys"));
    for (const lens of ["structure", "flow", "infrastructure", "deployment"] as const) {
      const plan = project(model, { ...DEFAULTS, lens });
      drawMap(host, plan, () => {});
      const zones = [...host.querySelectorAll<HTMLElement>(".sheet-zone")];
      assert.deepEqual(zones.map((z) => z.textContent), [...new Set(plan.nodes.map((n) => n.tier))].sort().map((tier) => plan.tiers![tier]));
      for (const n of plan.nodes) {
        const zone = zones.find((z) => Number(z.dataset.tier) === n.tier)!;
        const part = [...host.querySelectorAll("button")].find((b) => b.dataset.id === n.id)!;
        const x = parseFloat(part.style.left) - parseFloat(zone.style.left);
        const y = parseFloat(part.style.top) - parseFloat(zone.style.top);
        assert.ok(x > 0 && x < parseFloat(zone.style.width), n.label);
        assert.ok(y > 0 && y < parseFloat(zone.style.height), n.label);
        assert.ok(part.getAttribute("aria-description")?.includes(zone.textContent!));
      }
      const links = [...host.querySelectorAll<SVGGElement>(".sheet-link")];
      assert.equal(links.length, plan.edges.length);
      for (const edge of plan.edges) {
        const line = links.find((g) => g.dataset.from === edge.from && g.dataset.to === edge.to && g.dataset.kind === edge.kind)!;
        assert.equal(line.querySelector("title")?.textContent, edge.label);
        assert.equal(!!line.querySelector("[stroke-dasharray]"), edge.conditional);
        assert.ok(line.querySelector(".sheet-arrow"));
      }
      const verbs = [...host.querySelectorAll<SVGGElement>(".sheet-verb")].map((g) => {
        const edge = plan.edges.find((e) => e.from === g.dataset.from && e.to === g.dataset.to && e.kind === g.dataset.kind);
        assert.equal(g.textContent, edge?.verb);
        return g.textContent;
      });
      assert.ok(verbs.length, lens);
      assert.ok(verbs.every((v) => plan.edges.some((e) => e.verb === v)), lens);
      if (lens === "deployment") assert.deepEqual(verbs.sort(), ["deploys to", "ships to"]);
      if (lens === "infrastructure") assert.ok(verbs.includes("runs on"));
    }
    releaseMap(host);
  });
}

test("focused route arrows retain their conditions and never promote another connection", () => {
  installDom();
  const host = document.getElementById("app")!;
  const plan = project(new Model(fixture("journeys")), { ...DEFAULTS, lens: "flow", tour: "desktop", step: 1 });
  drawMap(host, plan, () => {});
  const focused = [...host.querySelectorAll<SVGGElement>(".sheet-link.is-focused")];
  assert.ok(focused.some((g) => g.querySelector("[stroke-dasharray]")));
  assert.ok(focused.some((g) => g.dataset.from === plan.selected));
  assert.ok(focused.some((g) => g.dataset.to === plan.selected));
  assert.equal(focused.length, plan.edges.filter((e) => e.from === plan.selected || e.to === plan.selected).length);
  releaseMap(host);
});

// Given placement (E15.4): the robot fixture drawn in its real shape.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Model, scaleGiven } from "../src/model";
import { rows } from "../src/outline";
import { mount } from "../src/app";
import { fromHash } from "../src/state";
import { fixture, installDom } from "./helpers";

test("a robot has a body layout in millimetres; software has none", () => {
  const robot = new Model(fixture("robot-arm"));
  assert.ok(robot.hasBody);
  const body = robot.bundle.layouts.body!;
  assert.equal(body.unit, "mm");
  assert.equal(body.projection, "body");
  // Every part has a place and a pose.
  assert.equal(body.parts.length, robot.bundle.graph.nodes.length);
  for (const p of body.parts) {
    assert.equal(p.pose!.at.length, 3);
    assert.ok(Math.abs(Math.hypot(...p.pose!.rot) - 1) < 1e-4, `${p.id} has a unit rotation`);
    assert.ok(Number.isInteger(p.rect.x) && Number.isInteger(p.rect.w), "whole millimetres");
  }
  // The forearm is a 380 mm box; the arm reaches along x.
  const forearm = body.parts.find((p) => p.id === "link:heron/forearm-link")!;
  assert.deepEqual([forearm.rect.w, forearm.rect.h], [380, 70]);
  assert.ok(!new Model(fixture()).hasBody);
  assert.equal(new Model(fixture()).layout("body").projection, "logical", "falls back");
});

test("the Map's body layout is the real one scaled to lots", () => {
  const m = new Model(fixture("robot-arm"));
  const real = m.bundle.layouts.body!;
  const drawn = m.layout("body");
  assert.equal(drawn, m.layout("body"), "scaled once");
  assert.ok(Math.abs(Math.max(drawn.bounds.w, drawn.bounds.h) - 36) < 1e-9);
  const k = scaleGiven(real).perLot;
  const a = real.parts[3];
  const b = drawn.parts[3];
  assert.ok(Math.abs(a.rect.w / k - b.rect.w) < 1e-9);
  // Views that need groups keep the logical layout.
  assert.equal(m.grouped("body").projection, "logical");
  assert.ok(rows(m, m.grouped("body")).some((r) => r.key === "joint:heron/elbow"));
});

test("the Map draws the body: outlines, joint marks, a scale bar", async () => {
  installDom("#proj=body");
  assert.equal(fromHash("#proj=body").proj, "body");
  mount(document.getElementById("app")!, fixture("robot-arm"), { city: async () => ({ mount: () => ({ el: document.createElement("div"), update: () => {} }) }), remember: false });
  await new Promise((r) => setTimeout(r, 0));
  const parts = [...document.querySelectorAll<SVGGElement>("svg.map g.part.given")];
  assert.equal(parts.length, 21);
  assert.equal(document.querySelectorAll("svg.map g.part.given.root").length, 1);
  assert.equal(document.querySelectorAll("svg.map g.part.given.mark circle").length, 9, "one mark per joint");
  assert.match(document.querySelector(".scale-bar text")!.textContent!, /^\d+ mm$/);
  assert.ok([...document.querySelectorAll("select option")].some((o) => (o as HTMLOptionElement).value === "body"));
  // The root is drawn first, under everything.
  assert.ok(parts[0].classList.contains("root"));
});

test("software offers no real-shape projection", async () => {
  installDom();
  mount(document.getElementById("app")!, fixture(), { city: async () => ({ mount: () => ({ el: document.createElement("div"), update: () => {} }) }), remember: false });
  await new Promise((r) => setTimeout(r, 0));
  assert.ok(![...document.querySelectorAll("select option")].some((o) => (o as HTMLOptionElement).value === "body"));
});

test("a named pose redraws the body in place, at the same scale", async () => {
  installDom("#proj=body");
  const m = new Model(fixture("robot-arm"));
  assert.deepEqual(m.poses.map((p) => p.name).sort(), ["home", "open", "reach"]);
  assert.ok(!m.environments.some((e) => e.id.startsWith("pose:")), "a pose is not an environment");
  const rest = m.layout("body");
  const reach = m.layout("body", "pose:heron/reach");
  assert.notEqual(rest, reach);
  assert.equal((rest as { perLot?: number }).perLot, (reach as { perLot?: number }).perLot);
  const part = (l: typeof rest, id: string) => l.parts.find((p) => p.id === id)!;
  // The base does not move; the wrist does.
  assert.deepEqual(part(rest, "link:heron/base-link").rect, part(reach, "link:heron/base-link").rect);
  assert.notDeepEqual(part(rest, "link:heron/wrist-link").rect, part(reach, "link:heron/wrist-link").rect);
  // A tilted link has an outline that is not its bounding rectangle.
  const o = part(reach, "link:heron/forearm-link").outline!;
  assert.ok(o.length >= 4);
  assert.equal(m.layout("body", "pose:heron/nope"), rest, "an unknown pose is the file as written");

  const store = mount(document.getElementById("app")!, fixture("robot-arm"), { city: async () => ({ mount: () => ({ el: document.createElement("div"), update: () => {} }) }), remember: false }).store;
  await new Promise((r) => setTimeout(r, 0));
  const points = () => document.querySelector(`[data-id="link:heron/forearm-link"] polygon`)!.getAttribute("points");
  const before = points();
  const view = document.querySelector("svg.map")!.getAttribute("viewBox");
  const sel = document.querySelector<HTMLSelectElement>(`select[aria-label="Pose"]`)!;
  assert.deepEqual([...sel.options].map((o) => o.textContent), ["As the file has it", "home", "open", "reach"]);
  store.set({ pose: "pose:heron/reach" });
  await new Promise((r) => setTimeout(r, 0));
  assert.notEqual(points(), before);
  assert.equal(document.querySelector("svg.map")!.getAttribute("viewBox"), view, "the camera stays");
  assert.equal(sel.value, "pose:heron/reach");
  assert.equal(document.querySelectorAll("svg.map g.part.given").length, 21);
});

test("the 3D Model's solids are the parts' real shapes in their frames", async () => {
  const { solids, MARK } = await import("../src/body/solids");
  const m = new Model(fixture("robot-arm"));
  const rest = solids(m);
  // Every part but the robot itself, which is the frame around them.
  assert.equal(rest.length, 20);
  assert.ok(!rest.some((s) => s.id === "robot:heron"));
  const of = (list: typeof rest, id: string) => list.find((s) => s.id === id)!;
  const forearm = of(rest, "link:heron/forearm-link");
  assert.equal(forearm.form, "box");
  assert.deepEqual(forearm.size, [0.07, 0.07, 0.38]);
  assert.deepEqual(forearm.offset, [0, 0, 0.19]);
  // Metres, from the layout's millimetres.
  assert.deepEqual(of(rest, "link:heron/shoulder-link").at, [0, 0, 0.1]);
  const base = of(rest, "link:heron/base-link");
  assert.equal(base.form, "cylinder");
  assert.deepEqual(base.size, [0.18, 0.18, 0.1]);
  const elbow = of(rest, "joint:heron/elbow");
  assert.equal(elbow.form, "mark");
  assert.deepEqual(elbow.size, [MARK, MARK, MARK]);
  for (const s of rest) assert.ok(Math.abs(Math.hypot(...s.rot) - 1) < 1e-4);
  // A pose moves what hangs off the joints it sets, and nothing else.
  const reach = solids(m, "pose:heron/reach");
  assert.deepEqual(of(reach, "link:heron/base-link"), base);
  assert.notDeepEqual(of(reach, "link:heron/forearm-link").rot, forearm.rot);
  assert.deepEqual(solids(m, "pose:heron/nope"), rest);
  assert.deepEqual(solids(new Model(fixture())), []);
});

test("a body has a 3D Model tab; software and single-file exports do not", async () => {
  const stub = () => ({ el: document.createElement("div"), update: () => {} });
  const tabs = () => [...document.querySelectorAll('[role="tab"]')].map((t) => t.textContent);
  installDom("#view=model");
  let made = 0;
  const app = mount(document.getElementById("app")!, fixture("robot-arm"), {
    city: async () => ({ mount: stub, body: () => (made++, { el: Object.assign(document.createElement("div"), { className: "body3d" }), update: () => {} }) }),
    remember: false,
  });
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(tabs(), ["Map", "3D Model", "City", "Outline"]);
  assert.equal(app.store.get().view, "model");
  assert.equal(made, 1);
  assert.ok(document.querySelector("#view .body3d"));
  // Choosing a pose in the Model stays in the Model.
  const sel = document.querySelector<HTMLSelectElement>(`select[aria-label="Pose"]`)!;
  sel.value = "pose:heron/reach";
  sel.dispatchEvent(new window.Event("change"));
  assert.equal(app.store.get().pose, "pose:heron/reach");
  assert.equal(app.store.get().view, "model");
  assert.equal(app.store.get().proj, "logical");

  installDom("#view=model");
  const sw = mount(document.getElementById("app")!, fixture(), { city: async () => ({ mount: stub, body: stub }), remember: false });
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(tabs(), ["Map", "City", "Outline"]);
  assert.equal(sw.store.get().view, "map");

  installDom("#view=model");
  const single = mount(document.getElementById("app")!, fixture("robot-arm"), { remember: false });
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(tabs(), ["Map", "Outline"]);
  assert.equal(single.store.get().view, "map");
});

test("a link whose shape is a mesh is a bone: dashed on the Map, explained in the panel", async () => {
  const { solids } = await import("../src/body/solids");
  // Heron's links all have shapes; give its forearm a mesh, as real robots do.
  const b = structuredClone(fixture("robot-arm"));
  const fid = "link:heron/forearm-link";
  b.graph.nodes.find((n) => n.id === fid)!.shape = { mesh: { file: "package://heron/meshes/forearm.dae" } };
  const placed = b.layouts.body!.parts.find((p) => p.id === fid)!;
  placed.bones = [[800, 70, 180]];
  const m = new Model(b);
  assert.deepEqual(m.bone(fid), { mesh: "forearm.dae" });
  assert.equal(m.bone("link:heron/base-link"), null);
  const s = solids(m).find((x) => x.id === fid)!;
  assert.equal(s.form, "bone");
  assert.deepEqual(s.to, [[0.8, 0.07, 0.18]]);
  assert.ok(!solids(m).some((x) => x.form === "bone" && x.id !== fid));

  installDom(`#proj=body&sel=${fid}`);
  mount(document.getElementById("app")!, b, { remember: false });
  await new Promise((r) => setTimeout(r, 0));
  const bones = [...document.querySelectorAll("svg.map g.part.given.bone")];
  assert.deepEqual(bones.map((g) => g.getAttribute("data-id")), [fid]);
  assert.match(bones[0].getAttribute("aria-label")!, /drawn as a bar between its joints/);
  // Joints are drawn after links, so a bone never hides one.
  const ids = [...document.querySelectorAll("svg.map g.part.given")].map((g) => g.getAttribute("data-id")!);
  const lastLink = Math.max(...ids.map((v, i) => (v.startsWith("link:") ? i : -1)));
  const firstJoint = ids.findIndex((v) => v.startsWith("joint:"));
  assert.ok(firstJoint > lastLink, "every joint mark comes after every link");
  const panel = document.querySelector(".panel")!.textContent!;
  assert.match(panel, /Drawn as/);
  assert.match(panel, /not its true outline: its shape is a mesh \(forearm\.dae\), which Rosetta does not open/);
  assert.match(document.querySelector(".legend")!.textContent!, /Dashed edge: a bar between the part's joints/);

  installDom();
  mount(document.getElementById("app")!, fixture(), { remember: false });
  assert.doesNotMatch(document.querySelector(".legend")!.textContent!, /In its real shape/);
});

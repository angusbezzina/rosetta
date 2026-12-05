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
  const parts = [...document.querySelectorAll<SVGGElement>("g.part.given")];
  assert.equal(parts.length, 21);
  assert.equal(document.querySelectorAll("g.part.given.root").length, 1);
  assert.equal(document.querySelectorAll("g.part.given.mark circle").length, 9, "one mark per joint");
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

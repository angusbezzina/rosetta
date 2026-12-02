// The study panel (E12.1): assigned views, timing, answers posted.
import { test } from "node:test";
import assert from "node:assert/strict";
import { mount } from "../src/app";
import { fixture, installDom } from "./helpers";

const tick = () => new Promise((r) => setTimeout(r, 0));

test("a participant answers each question in its view, timed", async () => {
  installDom();
  const posted: unknown[] = [];
  (globalThis as Record<string, unknown>).fetch = async (url: string, init?: { body?: string }) => {
    if (url === "api/study") posted.push(JSON.parse(init!.body!));
    return { ok: true, status: 200, json: async () => ({}) } as unknown as Response;
  };
  const s = document.createElement("script");
  s.type = "application/json";
  s.id = "rosetta-study";
  s.textContent = JSON.stringify({
    fixture: "microservices",
    participant: 2,
    tasks: [
      { id: "hosting", question: "Where is checkout hosted, and why?", view: "outline" },
      { id: "cache", question: "What breaks if Redis fails?", view: "map" },
    ],
  });
  document.body.append(s);
  const { store } = mount(document.getElementById("app")!, fixture(), { remember: false });
  await tick();
  const panel = document.querySelector(".study")!;
  assert.match(panel.textContent ?? "", /Question 1 of 2 · use the Outline/);
  const button = (label: string) => [...panel.querySelectorAll("button")].find((b) => b.textContent === label)!;
  button("Start").click();
  await tick();
  assert.equal(store.get().view, "outline", "the assigned view opens");
  store.set({ view: "map" });
  store.set({ view: "outline" });
  (panel.querySelector("#study-answer") as HTMLTextAreaElement).value = "On Kubernetes, in the larder cluster.";
  button("Submit answer").click();
  await tick();
  await tick();
  assert.equal(posted.length, 1);
  const a = posted[0] as Record<string, unknown>;
  assert.equal(a.task, "hosting");
  assert.equal(a.view, "outline");
  assert.equal(a.participant, 2);
  assert.deepEqual(a.strayed, ["map"], "switching views is noted");
  assert.equal(typeof a.seconds, "number");
  assert.match(panel.textContent ?? "", /Question 2 of 2 · use the Map/);
  button("Start").click();
  await tick();
  (panel.querySelector("#study-answer") as HTMLTextAreaElement).value = "Cart, then checkout and the frontend.";
  button("Submit answer").click();
  await tick();
  await tick();
  assert.equal(posted.length, 2);
  assert.match(panel.textContent ?? "", /Thank you/);
});

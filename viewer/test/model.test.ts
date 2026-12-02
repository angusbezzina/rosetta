import { test } from "node:test";
import assert from "node:assert/strict";
import { Model, editorLink, fileRank } from "../src/model";
import { fixture } from "./helpers";

test("blast radius follows flows by hop, both ways", () => {
  const m = new Model(fixture());
  const down = m.blast("svc:checkout", "down");
  assert.equal(down.get("svc:checkout"), 0);
  assert.equal(down.get("svc:payment"), 1);
  for (const hop of down.values()) assert.ok(hop <= 3);
  const up = m.blast("svc:payment", "up");
  assert.equal(up.get("svc:checkout"), 1);
  assert.ok(!up.has("store:postgres") || up.get("store:postgres")! > 0);
  // Hosting is not a flow.
  for (const id of m.blast("svc:checkout", "both").keys()) assert.ok(!id.startsWith("env:"));
});

test("search ranks exact, then prefix, then substring", () => {
  const m = new Model(fixture());
  const r = m.search("cart").map((n) => n.id);
  assert.equal(r[0], "svc:cart");
  assert.deepEqual(m.search("svc:payment").map((n) => n.id)[0], "svc:payment");
  assert.ok(m.search("e").length > 3);
  assert.deepEqual(m.search("   "), []);
});

test("evidence lists infrastructure as code first", () => {
  assert.ok(fileRank("infra/main.tf") < fileRank("docker-compose.yml"));
  assert.ok(fileRank("docker-compose.yml") < fileRank("package.json"));
  assert.ok(fileRank("package.json") < fileRank("src/index.ts"));
  const m = new Model(fixture());
  const ev = m.evidence("svc:checkout");
  assert.ok(ev.length > 0);
  for (let i = 1; i < ev.length; i++) assert.ok(fileRank(ev[i - 1].file) <= fileRank(ev[i].file));
});

test("open-in-editor links only with a local source", () => {
  const b = fixture();
  assert.equal(editorLink(b, "a.tf", 3), null);
  b.source = { root: "/r/", editor: "vscode://file/{path}:{line}" };
  assert.equal(editorLink(b, "a.tf", 3), "vscode://file//r/a.tf:3");
});

test("hidden parts are not found", () => {
  const b = fixture();
  b.view.hidden = ["svc:cart"];
  assert.ok(!new Model(b).search("cart").some((n) => n.id === "svc:cart"));
});

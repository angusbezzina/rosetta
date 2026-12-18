import { test } from "node:test";
import assert from "node:assert/strict";
import { mount } from "../src/app";
import { rememberRevision } from "../src/live";
import { fixture, installDom, settle } from "./helpers";

test("refresh drops stale excerpts, keeps agent proposals distinct, and reads edge sources by direction", async () => {
  installDom("#sel=svc:desktop");
  const b = fixture("journeys");
  const ref = { file: "client.rs", line: 2, anchor: { id: "send" }, excerpt: "previous body" };
  b.graph.nodes.find((n) => n.id === "svc:desktop")!.provenance = [{ source: "agent", by: "assistant", evidence: [ref] }];
  b.source = { root: "/sample", editor: "vscode://file/{path}:{line}", locations: [
    { file: "client.rs", line: 2, symbol: "send", status: "moved", actual: 19, declaration: "fn send …", revision: "abc" },
  ] };
  rememberRevision(b, 7);
  const app = mount(document.getElementById("app")!, b, { remember: false });
  await settle();
  const evidence = () => document.querySelector("#panel .evidence")!;
  assert.match(evidence().textContent!, /Agent proposal.*Live revision 7/);
  assert.match(evidence().textContent!, /moved from line 2.*file abc.*fn send/);
  assert.doesNotMatch(evidence().textContent!, /previous body/);
  assert.equal(evidence().querySelector("a")?.getAttribute("href"), "vscode://file//sample/client.rs:19");
  const edge = document.querySelector("#panel .edge-evidence")!;
  edge.querySelector("button")!.click();
  assert.match(edge.textContent!, /spec.md/);
  const next = structuredClone(b);
  next.source!.locations = [{ file: "client.rs", line: 2, symbol: "send", status: "multiple" }];
  rememberRevision(next, 8);
  app.reload(next);
  await settle();
  assert.match(evidence().textContent!, /revision 8.*Multiple declarations/);
  assert.doesNotMatch(evidence().textContent!, /fn send|previous body|file abc/);
  assert.equal(evidence().querySelector("a"), null);
  const share = structuredClone(b);
  delete share.source;
  share.redacted = true;
  app.reload(share);
  await settle();
  assert.match(evidence().textContent!, /redacted/);
  assert.doesNotMatch(evidence().textContent!, /fn send|previous body|file abc/);
  assert.equal(evidence().querySelector("a"), null);
});

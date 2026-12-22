import assert from "node:assert/strict";
import { test } from "node:test";
import { assistant } from "../src/explorer/assistant";
import { destinations } from "../src/explorer/answers";
import { rememberRevision } from "../src/live";
import { Model } from "../src/model";
import { DEFAULTS, Store } from "../src/state";
import { fixture, installDom } from "./helpers";

class Socket {
  static sockets: Socket[] = [];
  readyState = 1;
  sent: Record<string, any>[] = [];
  onmessage?: (event: { data: string }) => void;
  onclose?: () => void;
  constructor(public url: string) { Socket.sockets.push(this); }
  send(text: string) { this.sent.push(JSON.parse(text)); }
  receive(data: unknown) { this.onmessage?.({ data: JSON.stringify(data) }); }
  close() { this.readyState = 3; this.onclose?.(); }
}
function click(selector: string) {
  const b = document.querySelector<HTMLButtonElement>(selector);
  assert.ok(b, selector);
  b.click();
}
function setup(t: import("node:test").TestContext, live = true, redacted = false) {
  const original = globalThis.WebSocket;
  globalThis.WebSocket = Socket as unknown as typeof WebSocket;
  Socket.sockets.length = 0;
  installDom();
  const controller = new AbortController();
  t.after(() => { controller.abort(); globalThis.WebSocket = original; });
  const b = fixture("journeys");
  b.redacted = redacted;
  const m = new Model(b);
  rememberRevision(b, 31);
  const store = new Store({ ...DEFAULTS, tour: "desktop", step: 1, sel: "svc:desktop" });
  const ask = assistant(() => m, store, live, controller.signal);
  document.body.append(ask.launcher, ask.panel);
  assert.equal(Socket.sockets.length, 0);
  click(".ask-open");
  const input = document.querySelector("textarea")!;
  function send(question: string) {
    input.value = question;
    click(".ask-send");
  }
  return { ...ask, store, send, m, input };
}
const providers = [{ id: "codex", name: "Codex" }, { id: "acp", name: "ACP" }];
function connect() {
  const ws = Socket.sockets.at(-1)!;
  assert.equal(ws.url, "ws://localhost/api/assistant");
  ws.receive({ type: "hello", rev: 31, providers });
  assert.equal(ws.sent.length, 0);
  click(".ask-providers button");
  assert.deepEqual(ws.sent[0], { type: "connect", provider: "codex" });
  ws.receive({ type: "ready", provider: "codex" });
  return ws;
}

test("opt-in agent streams inert text and validates navigation, including a specific step", t => {
  const { store, send, panel } = setup(t);
  const ws = connect();
  click('[data-context="repo"]');
  click('[data-context="tour"]');
  send("Private question?");
  send("duplicate");
  assert.deepEqual(ws.sent.slice(1), [{ type: "ask", question: "Private question?", id: 1, rev: 31,
    context: { lens: "structure", sel: "svc:desktop" } }]);
  ws.receive({ type: "delta", id: 1, text: "<img src=never>" });
  click('[aria-label="Minimize"]');
  assert.ok(panel.hidden);
  ws.receive({ type: "delta", id: 1, text: " see this" });
  ws.receive({ type: "done", id: 1, refs: [{ kind: "part", id: "invented" }, { kind: "tour", id: "clip", step: 2 }] });
  assert.equal(store.get().tour, "desktop");
  click(".ask-open");
  assert.equal(panel.querySelector("img"), null);
  assert.equal(panel.querySelector(".ask-reply")!.textContent, "<img src=never> see this");
  assert.equal(panel.querySelectorAll(".ask-links button").length, 1);
  click(".ask-links button");
  assert.ok(panel.hidden);
  assert.equal(store.get().tour, "clip");
  assert.equal(store.get().step, 2);
  assert.equal(store.get().lens, "flow");
  assert.doesNotMatch(location.href + JSON.stringify(localStorage), /Private/);
  click(".ask-open");
  send("Follow up");
  assert.equal(ws.sent[2].context.repo, undefined);
  assert.equal(ws.sent[2].context.tour, undefined);
});

test("stop, retry, disconnect and revision changes isolate pending messages", t => {
  const { send, panel, reload, m } = setup(t);
  const ws = connect();
  send("First");
  click(".ask-stop");
  assert.deepEqual(ws.sent[2], { type: "cancel", id: 1 });
  ws.receive({ type: "cancelled", id: 1 });
  send("Second");
  ws.receive({ type: "delta", id: 1, text: "stale" });
  ws.receive({ type: "error", id: 2, message: "Interrupted" });
  click(".ask-error + ui-button button");
  assert.equal(ws.sent[4].question, "Second");
  assert.equal(ws.sent[4].id, 3);
  assert.doesNotMatch(panel.textContent!, /stale/);
  ws.receive({ type: "done", id: 3, refs: [] });
  click(".ask-providers button");
  assert.equal(ws.readyState, 3);
  assert.doesNotMatch(panel.textContent!, /Second/);
  const next = Socket.sockets.at(-1)!;
  next.receive({ type: "hello", rev: 31, providers });
  document.querySelector("select")!.value = "acp";
  click(".ask-providers button");
  assert.equal(next.sent[0].provider, "acp");
  rememberRevision(m.bundle, 32);
  reload();
  next.receive({ type: "ready", provider: "acp" });
  Socket.sockets.at(-1)!.receive({ type: "hello", rev: 31, providers });
  assert.match(panel.textContent!, /Map changed/);
  assert.equal(panel.querySelector(".ask-links"), null);
});

test("offline questions navigate locally and a redacted map has no agent or shortcuts", t => {
  const { store } = setup(t, false);
  click(".ask-prompts button:nth-of-type(1)");
  assert.equal(Socket.sockets.length, 0);
  assert.ok(store.get().tour);
  assert.ok(document.querySelector(".ask-user"));
  const redacted = setup(t, true, true);
  assert.equal(Socket.sockets.length, 0);
  assert.equal(redacted.panel.querySelector(".ask-prompts button"), null);
  assert.ok(redacted.panel.querySelector<HTMLElement>(".ask-compose")!.hidden);
});

test("unconfigured agent keeps local lookups available", t => {
  const { panel } = setup(t);
  Socket.sockets[0].receive({ type: "hello", rev: 31, providers: [] });
  assert.match(panel.textContent!, /No agent configured/);
  assert.ok(panel.querySelector(".ask-prompts button"));
  assert.ok(panel.querySelector<HTMLElement>(".ask-compose")!.hidden);
});

test("unknown, hidden, redacted, malformed and ambiguous destinations stay inert", () => {
  installDom();
  const b = fixture("journeys");
  b.view.hidden.push("svc:desktop");
  b.tours.push(b.tours.find(t => t.id === "clip")!);
  const store = new Store(DEFAULTS);
  const refs = [null, { kind: "part", id: "svc:desktop" }, { kind: "part", id: "unknown" },
    { kind: "tour", id: "desktop" }, { kind: "tour", id: "clip" }, { kind: "tour", id: "push", step: -1 },
    { kind: "connection", id: "imagined" }, { kind: "part", id: "svc:api" }, { kind: "part", id: "svc:api" }];
  const links = destinations(new Model(b), store, refs, () => {});
  assert.equal(links.childElementCount, 1);
  links.querySelector("button")!.click();
  assert.equal(store.get().sel, "svc:api");
  b.redacted = true;
  assert.equal(destinations(new Model(b), store, refs, () => {}).childElementCount, 0);
});

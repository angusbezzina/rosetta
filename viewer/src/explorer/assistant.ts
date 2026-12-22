import { ArrowUp, ChevronRight, MessageCircle, Minus, RotateCcw, Square } from "lucide";
import { h } from "../dom";
import { iconSvg } from "../ink";
import { revision } from "../live";
import type { Model } from "../model";
import type { Store } from "../state";
import { button } from "../ui";
import { contextOptions, destinations, lookups } from "./answers";

interface Provider { id: string; name: string }
interface Turn { id: number; question: string; reply: HTMLElement }
type Phase = "idle" | "loading" | "choose" | "connecting" | "ready" | "asking" | "stopping" | "failed";

export function assistant(model: () => Model, store: Store, live: boolean, signal: AbortSignal) {
  const launcher = button([iconSvg(MessageCircle, 19), h("span", {}, "Ask Rosetta")], open,
    { class: "ask-open", "aria-label": "Ask Rosetta", "aria-expanded": "false", "aria-controls": "ask-panel" });
  const trigger = launcher.querySelector("button")!;
  launcher.hidden = !!model().bundle.redacted;
  const status = h("p", { class: "ask-status", role: "status" });
  const choice = h("select", { "aria-label": "Local agent" });
  const connect = button("Connect", () => {
    if (phase === "failed" || phase === "idle") return load();
    if (phase === "ready") return clear();
    if (phase !== "choose" || !choice.value) return;
    if (lastProvider && lastProvider !== choice.value) {
      entries.replaceChildren(prompts);
      input.value = "";
    }
    lastProvider = choice.value;
    update("connecting", "Checking agent permissions…");
    send({ type: "connect", provider: choice.value });
  });
  const providers = h("div", { class: "ask-providers" }, choice, connect);
  const notice = h("p", { class: "ask-notice" });
  const entries = h("div", { class: "ask-entries", tabindex: 0, "aria-label": "Conversation", role: "region" });
  const prompts = h("div", { class: "ask-prompts" });
  const context = h("div", { class: "ask-context", role: "group", "aria-label": "Shared context" });
  const input = h("textarea", { rows: 2, maxlength: 4000, placeholder: "Ask a question…", "aria-label": "Question" });
  const submit = button([iconSvg(ArrowUp, 18)], ask, { class: "ask-send", "aria-label": "Send question" });
  const stop = button([iconSvg(Square, 15), "Stop"], () => {
    if (!turn || phase !== "asking") return;
    update("stopping", "Stopping…");
    send({ type: "cancel", id: turn.id });
  }, { class: "ask-stop" });
  const compose = h("div", { class: "ask-compose" }, input, submit, stop);
  const panel = h("section", { class: "ex-chat", id: "ask-panel", hidden: true, role: "dialog", "aria-label": "Ask Rosetta" },
    h("div", { class: "ask-top" }, iconSvg(MessageCircle, 20), h("strong", {}, "Ask Rosetta"),
      button([iconSvg(RotateCcw, 16)], clear, { "aria-label": "Clear conversation", title: "Clear conversation" }),
      button([iconSvg(Minus, 19)], minimize, { "aria-label": "Minimize", title: "Minimize" })),
    providers, status, notice, entries, context, compose);
  let socket: WebSocket | undefined;
  let phase: Phase = "idle";
  let turn: Turn | undefined;
  let serial = 0;
  let lastContext = "";
  let lastProvider = "";
  let timer: ReturnType<typeof setTimeout> | undefined;
  const excluded = new Set<string>();
  let available: Provider[] = [];
  const allowed = () => live && !model().bundle.redacted && revision(model().bundle) !== undefined &&
    ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname) && /^https?:$/.test(location.protocol);

  function update(next: Phase, message: string) {
    const wasComposing = compose.contains(document.activeElement);
    phase = next;
    status.textContent = message;
    const busy = phase === "asking" || phase === "stopping";
    const ready = phase === "ready";
    providers.hidden = !allowed() || (!available.length && phase !== "failed");
    choice.hidden = !available.length;
    choice.disabled = phase !== "choose";
    const toggle = connect.querySelector("button")!;
    toggle.disabled = busy || phase === "connecting" || phase === "loading";
    toggle.textContent = ready || busy ? "Disconnect" : phase === "failed" ? "Reconnect" : "Connect";
    notice.textContent = !allowed() ? "Agent chat requires a live local server. These lookups stay on this device." :
      phase === "choose" ? "Agents may use a remote model and keep history. The graph includes parts, connections and journey summaries." :
      phase === "idle" ? "Start atlas serve with ROSETTA_CODEX or ROSETTA_OPENCODE set to its executable path." : "";
    notice.hidden = !notice.textContent;
    compose.hidden = !ready && !busy;
    context.hidden = compose.hidden && phase !== "choose";
    input.readOnly = busy;
    submit.hidden = busy;
    stop.hidden = !busy;
    stop.querySelector("button")!.disabled = phase === "stopping";
    if (wasComposing && ready) input.focus();
    if (wasComposing && next === "asking") stop.querySelector("button")!.focus();
    clearTimeout(timer);
    if (["connecting", "loading", "asking", "stopping"].includes(phase)) {
      timer = setTimeout(() => fail("Agent timed out. Reconnect to try again."), busy && phase === "asking" ? 120000 : 30000);
    }
  }

  function refreshContext() {
    const m = model();
    if (m.bundle.redacted) {
      context.replaceChildren();
      prompts.replaceChildren();
      return;
    }
    context.replaceChildren(h("small", {}, "Share with agent · Changes start a new session"));
    for (const [key, , label] of contextOptions(m, store.get())) {
      if (key === "step" && excluded.has("tour")) continue;
      context.append(button(label, () => {
        if (excluded.has(key)) excluded.delete(key);
        else excluded.add(key);
        refreshContext();
        context.querySelector<HTMLButtonElement>('[data-context="' + key + '"]')?.focus();
      }, { "data-context": key, "aria-pressed": String(!excluded.has(key)) }));
    }
    prompts.replaceChildren(h("strong", {}, "On this map"));
    for (const { question, answer, refs } of lookups(m, store.get())) {
      prompts.append(button([question, iconSvg(ChevronRight, 16)], () => {
        entries.append(h("p", { class: "ask-user" }, question), h("p", {}, answer), destinations(m, store, refs, minimize));
        bottom();
      }));
    }
  }

  function bottom() { entries.scrollTop = entries.scrollHeight; }
  function open() {
    panel.hidden = false;
    trigger.setAttribute("aria-expanded", "true");
    refreshContext();
    if (!entries.childElementCount) entries.append(prompts);
    if (!socket && phase === "idle") load();
    if (phase === "ready") input.focus();
    else panel.querySelector<HTMLButtonElement>('[aria-label="Minimize"]')?.focus();
  }
  function minimize() {
    panel.hidden = true;
    trigger.setAttribute("aria-expanded", "false");
    trigger.focus({ preventScroll: true });
  }
  function disconnect() {
    const previous = socket;
    socket = undefined;
    previous?.close();
    clearTimeout(timer);
    turn = undefined;
    lastContext = "";
    available = [];
    choice.replaceChildren();
  }
  function clear() {
    disconnect();
    lastProvider = "";
    entries.replaceChildren(prompts);
    input.value = "";
    update("idle", "");
    if (!panel.hidden) load();
  }
  function failedTurn(message: string) {
    if (!turn) return;
    lastContext = "";
    const question = turn.question;
    const retry = button("Retry", () => {
      input.value = question;
      if (phase === "ready") ask();
      else if (phase === "failed") load();
    });
    entries.append(h("p", { class: "ask-error" }, message), retry);
    turn = undefined;
    bottom();
  }
  function fail(message: string) {
    failedTurn(message);
    disconnect();
    update("failed", message);
  }
  function send(data: object) {
    if (socket?.readyState !== 1) return fail("Agent disconnected.");
    socket.send(JSON.stringify(data));
  }
  function load() {
    if (!allowed()) return update("idle", model().bundle.redacted ? "Chat unavailable for redacted exports." : "Local lookups");
    disconnect();
    update("loading", "Looking for configured agents…");
    const rev = revision(model().bundle);
    const url = new URL("/api/assistant", location.href);
    url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
    let ws: WebSocket;
    try { ws = socket = new WebSocket(url.href); }
    catch { return fail("Cannot reach the local agent bridge."); }
    ws.onclose = () => { if (socket === ws) fail("Local connection closed."); };
    ws.onmessage = event => {
      if (ws !== socket) return;
      let msg;
      try { msg = JSON.parse(event.data); }
      catch { return fail("Invalid server response."); }
      if (!msg || typeof msg.type !== "string") return fail("Invalid server response.");
      if (msg.type === "hello" && phase === "loading") {
        if (msg.rev !== rev || rev !== revision(model().bundle)) return fail("Map changed. Reconnect to load this revision.");
        if (!Array.isArray(msg.providers)) return fail("No provider list available.");
        available = msg.providers.filter((p: Provider) => p && typeof p.id === "string" && typeof p.name === "string");
        if (!available.length) {
          disconnect();
          return update("idle", "Local lookups · No agent configured");
        }
        choice.replaceChildren(...available.map(p => h("option", { value: p.id }, p.name)));
        update("choose", "Choose a local agent");
      } else if (msg.type === "ready" && phase === "connecting" && msg.provider === choice.value) {
        update("ready", "Connected · Read-only");
        if (!panel.hidden) input.focus();
      } else if (msg.type === "error" && msg.id == null) {
        fail(String(msg.message || "Could not connect."));
      } else if (turn && msg.id === turn.id) {
        if (msg.type === "error") {
          failedTurn(String(msg.message || "Agent failed."));
          update("ready", "Connected · Read-only");
        } else if (msg.type === "cancelled") {
          turn = undefined;
          lastContext = "";
          entries.append(h("small", {}, "Stopped · The next question starts a new agent session"));
          update("ready", "Stopped");
        } else if (msg.type === "delta" && phase === "asking" && typeof msg.text === "string") {
          const pinned = entries.scrollHeight - entries.scrollTop - entries.clientHeight < 40;
          if (!turn.reply.textContent) status.textContent = "Receiving answer…";
          turn.reply.append(msg.text);
          if (pinned) bottom();
        } else if (msg.type === "done") {
          if (rev !== revision(model().bundle)) return fail("Map changed. Reconnect to continue.");
          const pinned = entries.scrollHeight - entries.scrollTop - entries.clientHeight < 40;
          if (!turn.reply.textContent) turn.reply.textContent = "No answer returned.";
          entries.append(destinations(model(), store, msg.refs, minimize));
          turn = undefined;
          update("ready", "Answer received · Check sources on the map");
          if (pinned) bottom();
        }
      }
    };
  }

  function ask() {
    const question = input.value.trim();
    if (phase !== "ready" || !question || turn) return;
    const selected = Object.fromEntries(contextOptions(model(), store.get())
      .filter(([key]) => !excluded.has(key) && !(key === "step" && excluded.has("tour")))
      .map(([key, value]) => [key, value]));
    const scope = JSON.stringify(selected);
    if (lastContext && lastContext !== scope) entries.append(h("small", {}, "Context changed · New agent session"));
    lastContext = scope;
    const reply = h("p", { class: "ask-reply" });
    turn = { id: ++serial, question, reply };
    entries.append(h("p", { class: "ask-user" }, question), reply);
    input.value = "";
    update("asking", "Waiting for answer…");
    bottom();
    send({ type: "ask", id: turn.id, question, rev: revision(model().bundle), context: selected });
  }

  panel.addEventListener("keydown", e => {
    if (e.key === "Tab") {
      const controls = Array.from(panel.querySelectorAll<HTMLElement>("button, select, textarea, [tabindex]"))
        .filter(el => !el.matches(":disabled") && !el.closest("[hidden]"));
      const first = controls[0], last = controls.at(-1);
      if (e.shiftKey && e.target === first) { e.preventDefault(); last?.focus(); }
      if (!e.shiftKey && e.target === last) { e.preventDefault(); first?.focus(); }
    }
    if (e.key === "Escape") { e.preventDefault(); minimize(); }
    if (e.target === input && e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); ask(); }
  });
  store.subscribe(() => { if (!panel.hidden) refreshContext(); });
  signal.addEventListener("abort", disconnect);
  function reload() {
    launcher.hidden = !!model().bundle.redacted;
    if (launcher.hidden) minimize();
    clear();
    refreshContext();
  }
  return { launcher, panel, reload };
}

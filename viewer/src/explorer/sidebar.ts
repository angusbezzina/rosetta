// A journey is a sequence of questions about the same graph the Atlas uses.
// Only a unique, cited edge can turn two stops into a directed handoff.
import { ArrowLeft, ArrowRight, ChevronRight, CornerUpLeft, type IconNode } from "lucide";
import { h } from "../dom";
import { reference } from "../evidence";
import type { Evidence, Provenance, StepInfo, TourInfo } from "../generated/bundle";
import { iconSvg } from "../ink";
import { activeLayers, hiddenReason, partShown, revealPart } from "../layers";
import { fileRank, type Edge, type Model } from "../model";
import { supported } from "../movement";
import { basis, describeEdge, facts, hasEvidence, platformName, relationId, type Part } from "../repository";
import { tourEdge } from "../route";
import type { State, Store } from "../state";
import { button } from "../ui";
import type { Landmark, Plan } from "./plan";

const pad = (n: number) => String(n).padStart(2, "0");
const eyebrow = (text: string) => h("p", { class: "ex-overline" }, text);
const heading = (text: string) => h("h1", { tabindex: -1 }, text);
const explain = (text: string) => h("p", { class: "ex-copy" }, text);
const gap = (text: string) => h("p", { class: "ex-gap" }, text);
const action = (label: string, pick: () => void, icon: IconNode = ArrowLeft) =>
  button([iconSvg(icon, 16), label], pick, { class: "ex-action" });

function detail(title: string, ...content: HTMLElement[]) {
  return h("details", {}, h("summary", {}, title), ...content);
}

export function goTo(m: Model, store: Store, tour: TourInfo, step: number, patch: Partial<State> = {}) {
  const s = tour.steps[step];
  if (!s) return;
  store.set({ relation: null, ...patch, tour: tour.id, step, inspect: false, group: null, sel: m.resolve(s.target) ?? s.target, q: "" });
}

function choice(title: string, sub: string, pick: () => void, primary = false) {
  return button([
    h("span", {}, title, sub && h("small", {}, sub)),
    iconSvg(primary ? ArrowRight : ChevronRight, primary ? 22 : 17),
  ], pick, { class: primary ? "ex-choice ex-primary" : "ex-choice" });
}

function describePart(part: Part) {
  return [...new Set([...part.platforms.map(platformName), ...part.roles,
    ...facts(part.node, "purpose", "host", "storage")])].join(" · ") || part.node.kind.replace(/_/g, " ");
}

function partList(parts: Part[], store: Store) {
  const list = h("div", { class: "ex-list" });
  let offset = 0;
  const more = () => {
    for (const part of parts.slice(offset, offset + 48)) {
      list.append(choice(part.node.name, describePart(part), () => store.set({ sel: part.node.id })));
      offset++;
    }
    if (offset < parts.length) {
      const next = button("Show more", () => {
        const prev = next.previousElementSibling;
        next.remove();
        more();
        prev?.nextElementSibling?.querySelector("button")?.focus();
      }, { class: "ex-action" });
      list.append(next);
    }
  };
  more();
  return list;
}

function entryPoints(m: Model, st: State) {
  return [...m.repository.parts.values()].filter(p => p.group === "Products & entry points" && partShown(m, st, p.node.id))
    .sort((a, b) => Number(b.node.kind === "frontend") - Number(a.node.kind === "frontend") || a.node.name.localeCompare(b.node.name));
}

function layerFacts(m: Model, st: State, ids: string[]) {
  const layers = activeLayers(st);
  if (!layers.length) return null;
  const el = h("div", { class: "ex-facts" });
  for (const layer of layers) {
    const entries = ids.flatMap(id => {
      if (!partShown(m, st, id)) return [];
      const value = layer.text(m, id, st);
      if (!value) return [];
      return [h("p", {}, ids.length > 1 && h("strong", {}, m.node(id)?.name, " · "), value)];
    });
    const section = detail(layer.label, ...(entries.length ? entries : [explain("No matching facts in this selection.")]));
    section.open = ids.length === 1 || layers.length === 1;
    el.append(section);
  }
  return el;
}

// Group by the action, keeping platform variants individually selectable.
// Unknown authored titles fall back to their actual entry point.
function category(m: Model, tour: TourInfo) {
  const title = tour.title.toLowerCase();
  if (/\b(message|messaging|notification|send|push)\b/.test(title)) return "Messaging";
  if (/\b(clip|capture)\b/.test(title)) return "Capture";
  if (/\b(calendar|sync|invitation|invite)\b/.test(title)) return "Integrations";
  if (/\b(find|search)\b/.test(title)) return "Search";
  const start = m.node(m.resolve(tour.steps[0].target) ?? "");
  return (start && facts(start, "capability")[0]) || start?.name || "Other journeys";
}

function flowList(m: Model, store: Store, tours: TourInfo[]) {
  const groups = new Map<string, TourInfo[]>();
  const titles = new Map<string, number>();
  const mixed = tours.some(t => !t.suggested);
  for (const t of tours) {
    titles.set(t.title, (titles.get(t.title) ?? 0) + 1);
    const name = category(m, t);
    if (!groups.has(name)) groups.set(name, []);
    groups.get(name)!.push(t);
  }
  const list = h("div", { class: "ex-routes", role: "group", "aria-label": "Journeys" });
  for (const [name, routes] of groups) {
    list.append(h("h2", { class: "ex-overline" }, name));
    // Put variants of the same action next to one another.
    const actionName = (t: TourInfo) => t.title.replace(/ (?:from|on) (?:desktop|iPhone|iOS|Android|mobile|web)$/i, "");
    const actions = new Map<string, number>();
    for (const route of routes) {
      const action = actionName(route);
      if (!actions.has(action)) actions.set(action, actions.size);
    }
    routes.sort((a, b) => actions.get(actionName(a))! - actions.get(actionName(b))!);
    for (const t of routes) {
      const count = t.steps.length;
      const title = t.title;
      const start = m.node(m.resolve(t.steps[0].target) ?? "");
      const duplicate = titles.get(title)! > 1;
      const label = duplicate && start ? title + " · " + start.name : title;
      list.append(button([h("span", {}, label), h("small", {}, (t.suggested && mixed ? "Suggested · " : "") + count + (count === 1 ? " step" : " steps")),
        iconSvg(ChevronRight, 16)], () => goTo(m, store, t, 0), { class: "ex-choice", "data-journey": t.id }));
    }
  }
  return list;
}

function home(m: Model, store: Store, plan: Plan) {
  const st = store.get();
  const lens = plan.lens ?? st.lens;
  const el = h("div", { class: "ex-home" });
  const entries = entryPoints(m, st);
  const starts = st.capability ? m.repository.capabilities.get(st.capability) ?? [] : entries;
  const visible = starts.filter(p => partShown(m, st, p.node.id));
  const tours = m.bundle.tours.filter(t => {
    const id = m.resolve(t.steps[0]?.target ?? "");
    if (!id || !partShown(m, st, id)) return false;
    return !st.capability || visible.some(p => p.node.id === id && (p.starts.length === 1 ||
      facts(p.node, "capability").includes(st.capability!) || t.title === st.capability));
  });
  const count = [...m.nodes.keys()].filter(id => partShown(m, st, id)).length;
  if (st.capability) el.append(action("All capabilities", () => store.set({ capability: null })));
  if (lens === "structure") {
    el.append(eyebrow(st.capability ? "Compare entry points" : m.bundle.product.name + " · Atlas"),
      heading(st.capability || (tours.length ? "Explore journeys" : "Explore the repository")));
  } else {
    const titles = { flow: "Data flow", infrastructure: "Infrastructure", deployment: "Deployment" };
    el.append(eyebrow(st.capability ?? m.bundle.product.name), heading(titles[lens]));
    if (plan.relations?.length && lens === "infrastructure") el.append(explain("Hosts may be configured or inferred. Live status is unverified."));
    if (plan.relations?.length && lens === "deployment") el.append(explain("These are release destinations. A successful deployment needs separate evidence."));
    if (lens !== "flow") el.append(connections(m, store, plan));
  }
  if (st.capability && lens !== "flow") {
    if (visible.length) el.append(partList(visible, store));
    else el.append(gap("No matching entry point in this scope."));
  }
  if (tours.length) {
    // Lead with a desktop entry when available, keeping the author's order within each surface.
    const rank = (t: TourInfo) => {
      const p = m.repository.parts.get(m.resolve(t.steps[0].target) ?? "")?.platforms ?? [];
      if (p.includes("desktop")) return 0;
      if (p.some(name => ["mobile", "ios", "android"].includes(name))) return 1;
      return p.includes("extension") ? 2 : 3;
    };
    const ordered = tours.sort((a, b) => rank(a) - rank(b));
    if (lens === "flow") {
      const suggested = tours.filter(t => t.suggested).length;
      el.append(explain(suggested === tours.length ? "Choose a suggested journey. Each step shows its sources and any gaps." :
        "Choose a journey to follow its steps on the map."), flowList(m, store, ordered));
    } else {
      const list = h("div", { class: "ex-list", role: "group", "aria-label": "Journeys" });
      for (const [i, t] of ordered.entries()) {
        const n = t.steps.length;
        const sub = (t.suggested ? "Suggested · " : "") + n + (n === 1 ? " step" : " steps");
        list.append(choice(t.title, sub, () => goTo(m, store, t, 0), i === 0));
      }
      el.append(lens === "structure" ? list : detail("Journeys · " + tours.length, list));
    }
  } else if (lens === "flow") {
    el.append(explain(m.bundle.tours.length ? "No journey matches these filters." :
      "No journeys found. Explore individual connections below."));
  } else if (!st.capability) {
    if (lens === "structure") {
      el.append(explain(m.bundle.tours.length ? "No journey starts in this scope. Change platforms or explore a part." :
        visible.length ? "Choose an entry point to see its connections and supporting evidence." :
        "Choose a group on the map or search for a part."), partList(visible, store));
    } else if (visible.length) el.append(detail("Entry points · " + visible.length, partList(visible, store)));
  }
  if (lens === "flow") {
    const links = connections(m, store, plan);
    const count = plan.relations?.length ?? 0;
    el.append(tours.length && count && !m.bundle.redacted ? detail("All connections · " + count, links) : links);
  }
  if (st.platforms.length) el.append(action("Show all platforms", () => store.set({ platforms: [] })));
  const summary = layerFacts(m, st, plan.nodes.flatMap(n => n.members));
  if (summary) el.append(summary);
  if (lens === "structure") el.append(h("p", { class: "ex-count" }, count + " of " + m.nodes.size + " parts · " + m.bundle.graph.edges.length + " total connections"));
  return el;
}

type Citation = { ev: Evidence; origin: Pick<Provenance, "source" | "by"> };

function inspect(m: Model, refs: Citation[], relationship?: string) {
  const body = detail("Inspect evidence");
  body.className = "ex-evidence";
  fillEvidence(body, m, refs, relationship);
  return body;
}

function fillEvidence(body: HTMLDetailsElement, m: Model, refs: Citation[], relationship?: string) {
  if (relationship) body.append(explain(relationship));
  if (m.bundle.redacted || !refs.length) {
    body.append(explain(m.bundle.redacted ? "Source details were withheld from this export." : "No source reference is available."));
    return;
  }
  const unique = [...new Map(refs.map(c => [JSON.stringify([c.ev, c.origin.source, c.origin.by]), c])).values()];
  const groups = [
    { title: "Code", refs: unique.filter(c => fileRank(c.ev.file) === 3) },
    { title: "Infrastructure", refs: unique.filter(c => fileRank(c.ev.file) < 3) },
  ].filter(g => g.refs.length);
  const list = h("ul", {});
  const tabs = h("div", { role: "group", "aria-label": "Evidence type", class: "ex-switch" });
  const show = (group: typeof groups[number]) => {
    list.replaceChildren(...group.refs.map(({ ev, origin }) => reference(m.bundle, ev, origin)));
    tabs.querySelectorAll("button").forEach(b => b.setAttribute("aria-pressed", String(b.textContent === group.title)));
  };
  if (groups.length > 1) {
    for (const g of groups) tabs.append(button(g.title, () => show(g)));
    body.append(tabs);
  }
  body.append(list);
  show(groups[0]);
}

function citations(ps: Provenance[] = []): Citation[] {
  return ps.flatMap(origin => (origin.evidence ?? []).map(ev => ({ ev, origin })));
}

// A map arrow can stand for many relationships. Keep the original endpoints
// and direction here, including relationships inside a single group.
function connections(m: Model, store: Store, plan: Plan, ids?: string[]) {
  if (m.bundle.redacted) return h("p", { class: "ex-empty" }, "Connection evidence was withheld from this export.");
  const focus = ids && new Set(ids);
  const targets = new Map(plan.nodes.flatMap(n => (n.targets ?? []).map(id => [id, n] as const)));
  const landmarks = new Map(plan.nodes.flatMap(n => (n.targets ?? n.members).map(id => [id, n.id] as const)));
  const scoped = (plan.relations ?? []).filter(e =>
    (!focus || focus.has(e.from) || focus.has(e.to)) &&
    !m.hidden.has(e.from) && !m.hidden.has(e.to));
  if (!scoped.length) return h("p", { class: "ex-empty" }, "No matching connections in this view.");

  // A large group can contain dozens of similar calls. Lead with one
  // example of each direction, or each verb in the overview.
  const first = new Map<string, Edge>();
  for (const e of scoped) {
    const key = focus ? (focus.has(e.from) ? focus.has(e.to) ? "within" : "out" : "in") : e.kind;
    const prev = first.get(key);
    if (!prev || m.node(prev.from)?.kind === "actor" && m.node(e.from)?.kind !== "actor") first.set(key, e);
  }
  const edges = [...new Set([...first.values(), ...scoped])];

  const name = (id: string) => m.node(id)?.name ?? m.envs.get(id)?.name ?? id;
  const endpoint = (id: string) => {
    const target = targets.get(id);
    if (!plan.relation && (target?.id === store.get().group || id === plan.selected)) return h("strong", {}, name(id));
    const pick = () => store.set(target ? { group: target.id, sel: null, relation: null } : { sel: id, group: null, relation: null });
    return button(name(id), pick, { class: "ex-endpoint", "data-id": id, title: id });
  };
  const row = (e: Edge) => {
    const verb = e.kind.replace(/_/g, " ");
    const info = [...new Set([e.label, ...facts(e, "protocol", "status", "condition")].filter(Boolean))];
    const label = "Evidence · " + basis(m, e);
    const source = detail(label);
    source.className = "ex-link-source";
    source.querySelector("summary")!.setAttribute("aria-label", label + " for " + name(e.from) + " " + verb + " " + name(e.to));
    if (plan.relation) source.open = true;
    source.addEventListener("toggle", () => {
      if (source.open && source.childElementCount === 1) fillEvidence(source, m, citations(e.provenance), describeEdge(m, e));
    });
    return h("li", { "data-relation": relationId(e), "data-kind": e.kind, "data-from": landmarks.get(e.from), "data-to": landmarks.get(e.to) },
      h("div", { class: "ex-directed" }, endpoint(e.from), " ",
        h("span", { class: "ex-verb" }, verb, iconSvg(ArrowRight, 15)), " ", endpoint(e.to)),
      info.length ? h("small", {}, info.join(" · ")) : null,
      !plan.relation && button("Trace", () => store.set({ relation: relationId(e) }),
        { class: "ex-trace", "aria-label": "Trace " + name(e.from) + " " + verb + " " + name(e.to) }), source);
  };
  const list = h("ul", { class: "ex-links" });
  const section = h("section", { class: "ex-connections", "aria-label": "Connections" },
    !plan.relation && h("h2", { class: "ex-overline" }, "Connections · " + edges.length), list);
  let offset = 0;
  let filtered = edges;
  const kinds = new Map<string, number>();
  for (const e of edges) kinds.set(e.kind, (kinds.get(e.kind) ?? 0) + 1);
  if (kinds.size > 1) {
    const select = h("select", { "aria-label": "Filter connections" },
      h("option", { value: "" }, "All types"), ...[...kinds.keys()].sort().map(kind =>
        h("option", { value: kind }, kind.replace(/_/g, " ") + " (" + kinds.get(kind) + ")")));
    select.onchange = () => {
      filtered = edges.filter(e => !select.value || e.kind === select.value);
      offset = 0;
      list.replaceChildren();
      section.querySelector(".ex-action")?.parentElement?.remove();
      more();
    };
    section.insertBefore(select, list);
  }
  const more = () => {
    const batch = filtered.slice(offset, offset + (offset ? 12 : 4)).map(row);
    list.append(...batch);
    if (offset) batch[0]?.querySelector<HTMLElement>("button, summary")?.focus();
    offset += batch.length;
    if (offset < filtered.length) {
      const next = button("More connections · " + (filtered.length - offset) + " left", () => {
        next.remove();
        more();
      }, { class: "ex-action" });
      section.append(next);
    }
  };
  more();
  return section;
}

function reveal(m: Model, store: Store, id: string) {
  const st = store.get();
  const reason = hiddenReason(m, st, id);
  if (!reason) return null;
  const patch = revealPart(m, st, id);
  return h("div", { class: "ex-gap" }, reason, partShown(m, { ...st, ...patch }, id) &&
    button("Reveal", () => store.set(patch), { class: "ex-action" }));
}

function describe(m: Model, store: Store, part: Part, plan: Plan) {
  const n = part.node;
  const el = h("div", {}, eyebrow(part.group), heading(n.name), explain(describePart(part)), reveal(m, store, n.id),
    layerFacts(m, store.get(), [n.id]));
  const tours = m.bundle.tours.filter(t => m.repository.routes.get(t.id)?.nodes.has(n.id));
  const hosts = (m.out.get(n.id) ?? []).filter(e => e.kind === "runs_on" && !m.hidden.has(e.to) && hasEvidence(e, m));
  if (hosts.length) el.append(h("div", { class: "ex-owner" }, eyebrow("Runs on"), h("strong", {},
    [...new Set(hosts.map(e => m.envs.get(e.to)?.name ?? m.node(e.to)?.name).filter(Boolean))].join(", "))));
  if (tours.length) el.append(detail("Journeys · " + tours.length, flowList(m, store, tours)));
  el.append(connections(m, store, plan, [n.id]), inspect(m, citations(n.provenance)),
    detail("Technical details", h("code", {}, n.id), explain(n.kind.replace(/_/g, " "))));
  for (const note of m.notesFor(n.id)) el.append(detail(note.title || "Why", explain(note.text), eyebrow(note.status)));
  return el;
}

function stepBody(m: Model, store: Store, tour: TourInfo, step: StepInfo) {
  const st = store.get();
  const id = m.resolve(step.target);
  const node = id && !m.hidden.has(id) ? m.node(id) : undefined;
  const via = tourEdge(m, step);
  const edge = via && m.repository.routes.get(tour.id)?.edges.has(via) ? via : undefined;
  const missing = !node ? "Part unavailable" : step.via && !edge ? "Unverified connection" : null;
  const refs = citations((edge ?? (step.evidence ? undefined : node))?.provenance)
    .filter(c => !edge || !["env", "manifests"].includes(c.origin.by ?? ""));
  if (step.evidence) refs.unshift({ ev: step.evidence, origin: { source: "inferred", by: "source" } });
  const valid = step.evidence ? supported({ source: "inferred", evidence: [step.evidence] }, m) :
    !!(edge || (node && hasEvidence(node, m)));
  const message = missing ?? (step.evidence && !valid ? "Source unavailable" : null);
  const el = h("div", { class: "ex-step", "aria-live": "polite" },
    heading(message || step.title || node?.name || "Unknown step"),
    !message && explain(step.text),
    !message && step.condition && h("p", { class: "ex-condition" }, step.condition),
    !message && valid && step.outcome && h("p", { class: "ex-outcome" }, step.outcome),
    message ? gap("This revision cannot verify the selected step.") : step.gap ? gap(step.gap) : null,
    id && reveal(m, store, id));
  if (node) {
    const path = h("div", { class: "ex-neighbors" });
    for (const offset of [-1, 0, 1]) {
      const i = st.step + offset;
      const s = tour.steps[i];
      if (!s) continue;
      const partId = m.resolve(s.target);
      const part = partId && !m.hidden.has(partId) ? m.node(partId) : null;
      const via = offset === -1 ? edge : tourEdge(m, s);
      const actual = via && m.repository.routes.get(tour.id)?.edges.has(via) &&
        via.from === (offset === -1 ? partId : node.id) ? via : undefined;
      const caption = !offset ? "Current part" : offset < 0 ? "Previous" : "Next";
      const label = !part ? "Part unavailable" : offset && partId === node.id ? s.title || part.name : part.name;
      const handoff = offset && part && partId !== node.id ?
        (actual ? actual.kind.replace(/_/g, " ") + " · " + basis(m, actual) : "Handoff unknown") : "";
      path.append(button([h("small", {}, caption), h("span", {}, label,
        handoff && h("small", {}, handoff)), iconSvg(ChevronRight, 14)],
        () => offset ? goTo(m, store, tour, i) : store.set({ sel: node.id, inspect: true }),
        { class: offset ? "ex-neighbor" : "ex-neighbor current", "data-stop": String(i) }));
    }
    el.append(path);
    const terms = m.bundle.terms.filter(t => t.status === "accepted" && t.refs?.includes(node.id));
    for (const t of terms) el.append(detail(t.term, explain(t.definition)));
    el.append(inspect(m, missing ? [] : refs, edge ? describeEdge(m, edge) :
      missing || !tour.suggested ? undefined : "Suggested order. No direct handoff is claimed here."));
    const layers = layerFacts(m, st, [node.id]);
    if (layers) el.append(layers);
  }
  return el;
}

export function sidebar(m: Model, store: Store, plan: Plan, group?: Landmark) {
  const st = store.get();
  const t = m.bundle.tours.find(t => t.id === st.tour);
  const step = t?.steps[st.step];
  const id = m.resolve(st.sel ?? step?.target ?? "");
  const part = id && !m.hidden.has(id) ? m.repository.parts.get(id) : undefined;
  const leave = () => store.set({ sel: null, group: null, tour: null, step: 0 });
  const back = action(st.lens === "flow" ? "All data flows" : st.capability ? "Back to comparison" : "Overview", leave);
  if (st.relation) {
    const undo = action("Back to " + (t ? "journey" : "map"), () => store.set({ relation: null }));
    const edge = plan.relation;
    if (!edge || m.bundle.redacted) return h("div", {}, undo, heading("Connection unavailable"),
      gap("This connection is outside the current scope or its evidence has changed."));
    return h("div", {}, undo, eyebrow("Selected connection"), heading("Trace " + edge.kind.replace(/_/g, " ")),
      connections(m, store, plan));
  }
  if (st.tour && (!step || !t)) return h("div", {}, back, heading("Journey unavailable"), gap("This journey or step is missing from the current revision."));
  const nav = t && step ? action("Return to step", () => goTo(m, store, t, st.step), CornerUpLeft) : back;
  if (step && t && !st.inspect && !st.group && (!st.sel || st.sel === step.target || id && id === m.resolve(step.target))) {
    const pick = (i: number) => goTo(m, store, t, i);
    const numbers = h("nav", { class: "ex-numbers", "aria-label": "Journey steps" });
    t.steps.forEach((s, i) => {
      const target = m.resolve(s.target);
      const label = !target || m.hidden.has(target) ? "Part unavailable" :
        s.via && !tourEdge(m, s) ? "Unverified connection" : s.title || m.node(target)?.name || target;
      numbers.append(button(String(i + 1), () => pick(i), {
        "aria-current": st.step === i ? "step" : "false", "aria-label": "Step " + (i + 1) + ", " + label, title: label,
      }));
    });
    const end = st.step === t.steps.length - 1;
    return h("div", { class: "ex-story" }, back,
      eyebrow((t.suggested ? "Suggested · " : "") + t.title), numbers,
      h("div", { class: "ex-step-head" }, eyebrow("Step " + pad(st.step + 1) + " / " + pad(t.steps.length)),
        t.steps.length > 1 && h("div", { class: "ex-switch", role: "group", "aria-label": "Journey focus" },
          ...[false, true].map(stepOnly => button(stepOnly ? "This step" : "Full path", () => store.set({ stepOnly }),
            { "aria-pressed": String(stepOnly === st.stepOnly) })))),
      stepBody(m, store, t, step),
      id && st.lens !== "structure" && !m.hidden.has(id) &&
        detail("Related connections", connections(m, store, plan, [id])),
      h("div", { class: "ex-actions" },
        button([iconSvg(ArrowLeft, 15), "Previous"], () => pick(st.step - 1), { disabled: !st.step }),
        button([end ? "Finish" : "Next step", iconSvg(ArrowRight, 15)], () => end ? leave() : pick(st.step + 1), { class: "ex-primary" })));
  }
  if (st.group && !group) return h("div", {}, nav, heading("Group unavailable"),
    gap("This group is outside the current scope or has changed since the last scan."));
  if (group) {
    const members = group.members.map(k => m.repository.parts.get(k)).filter((p): p is Part => !!p);
    const targets = (group.targets ?? []).flatMap(id => m.envs.get(id) ?? []);
    const destination = targets[0]?.axis === "channel" ? "Release channel" : "Hosting environment";
    const kind = targets.length ? destination + (targets.length > 1 ? "s" : "") : "Repository group";
    const panel = h("div", {}, nav, eyebrow(kind), heading(group.label));
    if (targets.length === 1) {
      const { provider, stage, region, variant } = targets[0];
      const attributes = [provider, stage, region].filter(x => x && x.toLowerCase() !== group.label.toLowerCase());
      if (attributes.length) panel.append(explain(attributes.join(" · ")));
      panel.append(inspect(m, citations(variant.provenance)));
    }
    panel.append(connections(m, store, plan, [...group.members, ...(group.targets ?? [])]));
    if (members.length) panel.append(h("h2", { class: "ex-overline" }, "Parts · " + members.length), partList(members, store));
    const facts = layerFacts(m, st, group.members);
    if (facts && members.length) panel.append(facts);
    return panel;
  }
  if (st.sel) {
    return h("div", {}, nav, part ? describe(m, store, part, plan) : heading("Part unavailable"),
      !part && gap("This selection is hidden, missing or ambiguous in this revision."));
  }
  return home(m, store, plan);
}

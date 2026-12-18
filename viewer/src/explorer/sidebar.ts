// A journey is a sequence of questions about the same graph the Atlas uses.
// Only a unique, cited edge can turn two stops into a directed handoff.
import { ArrowLeft, ArrowRight, ChevronRight, CornerUpLeft, type IconNode } from "lucide";
import { h } from "../dom";
import { reference } from "../evidence";
import type { Evidence, Provenance, StepInfo, TourInfo } from "../generated/bundle";
import { iconSvg } from "../ink";
import { activeLayers, hiddenReason, partShown, revealPart } from "../layers";
import { fileRank, type Model } from "../model";
import { supported } from "../movement";
import { describeEdge, facts, hasEvidence, isMovement, platformName, type Part } from "../repository";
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

export function goTo(m: Model, store: Store, tour: TourInfo, step: number) {
  const s = tour.steps[step];
  if (!s) return;
  store.set({ tour: tour.id, step, group: null, sel: m.resolve(s.target) ?? s.target, q: "" });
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

function home(m: Model, store: Store, plan: Plan) {
  const st = store.get();
  const el = h("div", { class: "ex-home" });
  const entries = entryPoints(m, st);
  const starts = st.capability ? m.repository.capabilities.get(st.capability) ?? [] : entries;
  const visible = starts.filter(p => partShown(m, st, p.node.id));
  const tours = m.bundle.tours.filter(t => {
    const id = m.resolve(t.steps[0]?.target ?? "");
    if (!id || !partShown(m, st, id)) return false;
    return !st.capability || visible.some(p => p.node.id === id && (p.starts.length === 1 || t.title === st.capability));
  });
  const count = [...m.nodes.keys()].filter(id => partShown(m, st, id)).length;
  if (st.capability) el.append(action("All capabilities", () => store.set({ capability: null })));
  el.append(eyebrow(st.capability ? "Compare entry points" : m.bundle.product.name + " · Atlas"),
    heading(st.capability || "What do you want to understand?"));
  if (st.capability) {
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
    const list = h("div", { class: "ex-list", role: "group", "aria-label": "Journeys" });
    for (const [i, t] of ordered.entries()) {
      const n = t.steps.length;
      const sub = (t.suggested ? "Suggested · " : "") + n + (n === 1 ? " step" : " steps");
      list.append(choice(t.title, sub, () => goTo(m, store, t, 0), i === 0));
    }
    el.append(list);
  } else if (!st.capability) {
    el.append(explain(m.bundle.tours.length ? "No journey starts in this scope. Change platforms or explore a part." :
      visible.length ? "Choose an entry point to see its connections and supporting evidence." :
      "Choose a group on the map or search for a part."));
    el.append(partList(visible, store));
  }
  if (st.platforms.length) el.append(action("Show all platforms", () => store.set({ platforms: [] })));
  const summary = layerFacts(m, st, plan.nodes.flatMap(n => n.members));
  if (summary) el.append(summary);
  el.append(h("p", { class: "ex-count" }, count + " of " + m.nodes.size + " parts · " + m.bundle.graph.edges.length + " total connections"));
  return el;
}

type Citation = { ev: Evidence; origin: Pick<Provenance, "source" | "by"> };

function inspect(m: Model, refs: Citation[], relationship?: string) {
  const body = detail("Inspect evidence");
  body.className = "ex-evidence";
  if (relationship) body.append(explain(relationship));
  if (m.bundle.redacted || !refs.length) {
    body.append(explain(m.bundle.redacted ? "Source details were withheld from this export." : "No source reference is available."));
    return body;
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
  return body;
}

function citations(ps: Provenance[] = []): Citation[] {
  return ps.flatMap(origin => (origin.evidence ?? []).map(ev => ({ ev, origin })));
}

function reveal(m: Model, store: Store, id: string) {
  const st = store.get();
  const reason = hiddenReason(m, st, id);
  if (!reason) return null;
  const patch = revealPart(m, st, id);
  return h("div", { class: "ex-gap" }, reason, partShown(m, { ...st, ...patch }, id) &&
    button("Reveal", () => store.set(patch), { class: "ex-action" }));
}

function describe(m: Model, store: Store, part: Part) {
  const n = part.node;
  const el = h("div", {}, eyebrow(part.group), heading(n.name), explain(describePart(part)), reveal(m, store, n.id),
    layerFacts(m, store.get(), [n.id]));
  for (const t of part.starts) el.append(choice(t.title, t.suggested ? "Suggested journey" : "Start journey", () => goTo(m, store, t, 0)));
  const movements = [...m.flows(n.id, "down"), ...m.flows(n.id, "up")].filter(e => isMovement(m, e));
  const links = detail("Connections · " + movements.length);
  for (const e of movements) {
    const to = e.from === n.id ? e.to : e.from;
    if (m.hidden.has(to)) continue;
    links.append(choice(m.node(to)?.name ?? to, describeEdge(m, e), () => store.set({ sel: to })));
  }
  if (links.childElementCount === 1) links.append(explain("No supported runtime connections in this scope."));
  el.append(inspect(m, citations(n.provenance)), links);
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
    el.append(h("div", { class: "ex-owner" }, eyebrow("Responsible part"), h("strong", {}, node.name)));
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
  const id = m.resolve(st.sel ?? "");
  const part = id && !m.hidden.has(id) ? m.repository.parts.get(id) : undefined;
  const leave = () => store.set({ sel: null, group: null, tour: null, step: 0 });
  const back = action(st.capability ? "Back to comparison" : "Overview", leave);
  if (st.tour && (!step || !t)) return h("div", {}, back, heading("Journey unavailable"), gap("This journey or step is missing from the current revision."));
  const nav = t && step ? action("Return to step", () => goTo(m, store, t, st.step), CornerUpLeft) : back;
  if (step && t && !group && (!st.sel || st.sel === step.target || id && id === m.resolve(step.target))) {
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
      eyebrow("Step " + pad(st.step + 1) + " / " + pad(t.steps.length)),
      stepBody(m, store, t, step),
      h("div", { class: "ex-actions" },
        button([iconSvg(ArrowLeft, 15), "Previous"], () => pick(st.step - 1), { disabled: !st.step }),
        button([end ? "Finish" : "Next step", iconSvg(ArrowRight, 15)], () => end ? leave() : pick(st.step + 1), { class: "ex-primary" })));
  }
  if (group) {
    const members = group.members.map(k => m.repository.parts.get(k)).filter((p): p is Part => !!p);
    return h("div", {}, nav, eyebrow("Repository group"), heading(group.label), layerFacts(m, st, group.members), partList(members, store));
  }
  if (st.sel) {
    return h("div", {}, nav, part ? describe(m, store, part) : heading("Part unavailable"),
      !part && gap("This selection is hidden, missing or ambiguous in this revision."));
  }
  return home(m, store, plan);
}

import { h } from "../dom";
import { hiddenReason, partShown } from "../layers";
import type { Model } from "../model";
import { isMovement, relationId } from "../repository";
import type { State, Store } from "../state";
import { button } from "../ui";
import { goTo } from "./sidebar";

type Ref = { kind: "part" | "tour" | "connection"; id: string; step?: number };

// Answer text is never markup, an executable command, or a map destination.
// Resolve the structured suggestions independently against the pinned graph.
export function destinations(m: Model, store: Store, refs: unknown, minimize: () => void) {
  const links = h("div", { class: "ask-links" });
  if (!Array.isArray(refs) || m.bundle.redacted) return links;
  const seen = new Set<string>();
  for (const value of refs.slice(0, 40)) {
    if (!value || typeof value.id !== "string") continue;
    const { id, kind, step } = value as Ref;
    const key = JSON.stringify([kind, id, step]);
    if (seen.has(key)) continue;
    seen.add(key);
    let label: string;
    let visit: () => void;
    if (kind === "part") {
      const part = m.node(id);
      if (!part || m.hidden.has(id)) continue;
      label = "Show on map · " + part.name;
      visit = () => store.set({ sel: id, group: null, tour: null, capability: null, relation: null, lens: "structure", q: "" });
    } else if (kind === "tour") {
      const matches = m.bundle.tours.filter(t => t.id === id);
      const tour = matches[0];
      const index = step === undefined ? 0 : step;
      if (matches.length !== 1 || !Number.isSafeInteger(index) || !tour.steps[index] ||
        tour.steps.some(s => { const target = m.resolve(s.target); return !target || m.hidden.has(target); })) continue;
      label = "Walk through flow · " + tour.title + (step === undefined ? "" : " · Step " + (index + 1));
      visit = () => goTo(m, store, tour, index, { lens: "flow", capability: null, stepOnly: false, relation: null });
    } else if (kind === "connection") {
      const edges = m.bundle.graph.edges.filter(e => relationId(e) === id);
      const edge = edges[0];
      if (edges.length !== 1 || !isMovement(m, edge) || m.hidden.has(edge.from) || m.hidden.has(edge.to)) continue;
      label = "Trace · " + m.node(edge.from)!.name + " " + edge.kind + " " + m.node(edge.to)!.name;
      visit = () => store.set({ lens: "flow", relation: id, sel: null, group: null, tour: null, capability: null, q: "" });
    } else continue;
    links.append(button(label, () => { minimize(); visit(); }));
  }
  return links;
}

export function contextOptions(m: Model, st: State) {
  const items: [string, string | number | boolean, string][] = [
    ["repo", true, m.bundle.product.name + " · graph"],
    ["lens", st.lens, st.lens === "flow" ? "Data flow" : st.lens[0].toUpperCase() + st.lens.slice(1)],
  ];
  const tour = m.bundle.tours.find(t => t.id === st.tour);
  if (tour?.steps[st.step]) {
    items.push(["tour", tour.id, tour.title], ["step", st.step, "Step " + (st.step + 1)]);
  }
  if (st.sel && !hiddenReason(m, st, st.sel)) items.push(["sel", st.sel, m.node(st.sel)!.name]);
  if (st.env) items.push(["env", st.env, st.env]);
  return items;
}

/** A small set of deterministic, offline questions, clearly separate from agent replies. */
export function lookups(m: Model, st: State) {
  const found: { question: string; answer: string; refs: Ref[] }[] = [];
  if (m.bundle.redacted) return found;
  const visible = (id: string) => partShown(m, st, id);
  if (st.sel && visible(st.sel)) {
    const part = m.node(st.sel)!;
    for (const incoming of [true, false]) {
      const edges = ((incoming ? m.in : m.out).get(part.id) ?? []).filter(e =>
        isMovement(m, e) && visible(e.from) && visible(e.to));
      const count = edges.length;
      found.push({
        question: incoming ? "What uses " + part.name + "?" : "What does " + part.name + " use?",
        answer: count ? count + " recorded connection" + (count === 1 ? "" : "s") +
          (count > 8 ? ". Showing the first eight." : ".") : "No supported connections in this direction with the current filters.",
        refs: edges.slice(0, 8).map(e => ({ kind: "connection", id: relationId(e) })),
      });
    }
  }
  const journeys = m.bundle.tours.filter(t => t.steps.length && t.steps.every(s => visible(m.resolve(s.target) ?? "")));
  found.push({ question: "Which journeys can I follow?", answer: journeys.length ?
    "These journeys are visible in the current scope. Suggested steps can include unverified handoffs." : "No complete set of steps is visible in this scope.",
    refs: journeys.slice(0, 12).map(t => ({ kind: "tour", id: t.id })) });
  const entries = [...m.repository.parts.values()].filter(p => p.group === "Products & entry points" && visible(p.node.id));
  if (entries.length) found.push({ question: "Where can I start?", answer: "Explore a product or entry point.",
    refs: entries.slice(0, 8).map(p => ({ kind: "part", id: p.node.id })) });
  return found;
}

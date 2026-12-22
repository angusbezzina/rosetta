import "@ui-sdk/web/input";
import {
  AppWindow, ChevronRight, Cloud, Cog, Cpu, Database, Folder, Monitor, Puzzle,
  Radio, Router, Smartphone, Terminal, User, type IconNode,
} from "lucide";
import { h } from "../dom";
import { iconSvg } from "../ink";
import type { Edge } from "../model";
import type { Part } from "../repository";
import type { Store } from "../state";
import { button, tabs } from "../ui";
import type { Landmark, Shape } from "./plan";

const icons: Record<Shape, IconNode> = {
  desktop: Monitor, phone: Smartphone, browser: AppWindow, extension: Puzzle, terminal: Terminal,
  processor: Cpu, gateway: Router, database: Database, radio: Radio, cloud: Cloud, worker: Cog,
  files: Folder, person: User,
};

/** Use the very same groups as the drawing, including the active filters. */
export function directory(nodes: Landmark[], store: Store) {
  if (!nodes.length) return h("p", { class: "ex-copy" }, "No parts match the current filters.");
  return h("div", { class: "ex-directory" }, ...nodes.map(n => {
    const grouped = n.members.length > 1;
    const meta = grouped ? h("small", {}, n.members.length + " parts") :
      n.sourceName && h("code", {}, n.sourceName);
    return button([iconSvg(icons[n.shape], 17), h("span", {}, n.label), meta, iconSvg(ChevronRight, 15)],
      () => store.set(grouped ? { group: n.id, sel: null } : { sel: n.id }),
      { class: "ex-directory-row", "data-landmark": n.id });
  }));
}

// Keep the active panel when returning from a journey or a connection.
// Local reading preferences don't belong in shared map URLs.
interface Panel { related?: boolean; filter?: string }
const selections = new WeakMap<Store, Map<string, Panel>>();

export function resetDirectory(store: Store) {
  selections.delete(store);
}

function panelState(store: Store, key: string) {
  let panels = selections.get(store);
  if (!panels) selections.set(store, panels = new Map());
  let state = panels.get(key);
  if (!state) panels.set(key, state = {});
  return state;
}

export function partTabs(store: Store, key: string, parts: HTMLElement, other: HTMLElement,
  label: string, count: number, group?: Landmark) {
  const state = panelState(store, key);
  const related = state.related ?? (!!group && store.get().lens !== "structure");
  const nav = tabs(group?.label ?? "System overview", [["parts", "Parts"], ["related", label]] as const,
    related ? "related" : "parts", value => { state.related = value === "related"; });
  if (group) nav.tab("parts").append(h("span", {}, " " + group.members.length));
  nav.list.className = "ex-sections";
  nav.tab("related").append(h("span", {}, " " + count));
  for (const id of ["parts", "related"] as const) {
    nav.panel(id).className = "ex-section";
    nav.panel(id).append(id === "parts" ? parts : other);
  }
  nav.root.append(nav.list, nav.panel("parts"), nav.panel("related"));
  return nav.root;
}

export function membersList(store: Store, key: string, parts: Part[], edges: Edge[],
  render: (parts: Part[], counts: Map<string, number>) => HTMLElement) {
  const counts = new Map<string, number>();
  for (const e of edges) {
    for (const id of new Set([e.from, e.to])) counts.set(id, (counts.get(id) ?? 0) + 1);
  }
  const sorted = [...parts].sort((a, b) => a.node.name.localeCompare(b.node.name));
  if (parts.length < 9) return render(sorted, counts);
  const state = panelState(store, key);
  const search = document.createElement("ui-input");
  const label = "Filter " + parts.length + " parts";
  search.setAttribute("default-value", state.filter ?? "");
  search.append(h("input", { type: "search", placeholder: label, "aria-label": label, autocomplete: "off" }));
  const results = h("div");
  const status = h("p", { role: "status", class: "ex-match-count" });
  const filter = (value: string) => {
    state.filter = value;
    const q = value.trim().toLowerCase();
    const matches = sorted.filter(p => p.node.name.toLowerCase().includes(q));
    results.replaceChildren(render(matches, counts));
    status.textContent = !q ? "" : matches.length ? matches.length + " of " + parts.length + " parts" : "No matching parts";
  };
  filter(state.filter ?? "");
  search.addEventListener("valuechange", ev => filter((ev as CustomEvent<{ value: string }>).detail.value));
  return h("div", { class: "ex-members" }, search, status, results);
}

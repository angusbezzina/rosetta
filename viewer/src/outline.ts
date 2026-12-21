// The Outline (E6.3): the map as an accessible tree table (ARIA treegrid).
// Groups follow the current projection's regions; every row is reachable
// by keyboard and shares the selection with the other views.
import { ChevronDown, ChevronRight } from "lucide";
import { clear, h } from "./dom";
import { iconSvg } from "./ink";
import { iconFor } from "./palette";
import type { Edge, Layout, Model, Placed } from "./model";
import { ENV_TEXT, activeLayers, envStatus, partShown, routeFor } from "./layers";
import { type State, type Store, stageOf } from "./state";
import type { Plan } from "./explorer/plan";
import { basis, describeEdge, relationId } from "./repository";

/** A row of the outline: a group (region) or a part. */
export interface Row {
  key: string;
  level: number;
  /** Set on part rows. */
  part?: string;
  /** Explorer rows can navigate to an environment or to evidence. */
  destination?: string;
  edge?: Edge;
  label: string;
  kind: string;
  hosting: string;
  links: string;
  /** Child rows' keys, for groups. */
  children: string[];
  parent?: string;
  /** One value per extra column (active layers, then the environment). */
  extra: string[];
}

/** Extra columns: each active layer, then the environment when one is chosen. */
export function extraColumns(model: Model, st: State): { title: string; value: (id: string) => string }[] {
  const layers = st.lens === "structure" ? st.layers : { ...st.layers, [st.lens]: true };
  const cols = activeLayers({ ...st, layers }).map((l) => ({ title: l.label, value: (id: string) => l.text(model, id, st) }));
  const stage = stageOf(model, st);
  if (stage) cols.push({ title: `In ${stage}`, value: (id: string) => ENV_TEXT[envStatus(model, id, stage)](stage) });
  return cols;
}

const GROUP_ORDER: Record<string, number> = { provider: 0, district: 0, account: 1, region: 2, gates: 3, docks: 4 };

/** The outline's rows, in order, for a layout. Pure, for tests. */
export function rows(model: Model, layout: Layout, st?: State): Row[] {
  const cols = st ? extraColumns(model, st) : [];
  const out: Row[] = [];
  const byParent = new Map<string | undefined, typeof layout.regions>();
  for (const r of layout.regions) {
    const k = r.parent ?? undefined;
    const list = byParent.get(k) ?? [];
    list.push(r);
    byParent.set(k, list);
  }
  const partsByRegion = new Map<string, typeof layout.parts>();
  for (const p of layout.parts) {
    if (model.hidden.has(p.id) || (st && !partShown(model, st, p.id))) continue;
    const list = partsByRegion.get(p.region) ?? [];
    list.push(p);
    partsByRegion.set(p.region, list);
  }
  const groupLabel = (r: (typeof layout.regions)[number]): string => {
    if (r.kind === "district") return model.domainName(r.label === "Unassigned" ? null : r.label);
    if (r.kind === "docks") return `External: ${r.label}`;
    if (r.kind === "gates") return r.label === "actor" ? "Actors" : "Entry points";
    return r.label;
  };
  const byPlace = (a: Placed, b: Placed) => a.rect.y - b.rect.y || a.rect.x - b.rect.x;
  // A part, then the parts inside it (their region is the part's ID).
  const addPart = (p: Placed, level: number, parent: string): string => {
    const n = model.node(p.id);
    const hosts = model.hosts(p.id).map((e) => e.axis === "channel" ? "Released via " + e.name : e.name);
    const inn = model.flows(p.id, "up").length;
    const outn = model.flows(p.id, "down").length;
    const row: Row = {
      key: p.id,
      level,
      part: p.id,
      label: n?.name ?? p.id,
      kind: model.archLabel(p.archetype),
      hosting: hosts.join(", "),
      links: `${inn} in, ${outn} out`,
      children: [],
      parent,
      extra: cols.map((c) => c.value(p.id)),
    };
    out.push(row);
    if (level < 40) {
      for (const k of [...(partsByRegion.get(p.id) ?? [])].sort(byPlace)) row.children.push(addPart(k, level + 1, p.id));
    }
    return p.id;
  };
  const walk = (parent: string | undefined, level: number): string[] => {
    const regions = [...(byParent.get(parent) ?? [])].sort(
      (a, b) => (GROUP_ORDER[a.kind] ?? 9) - (GROUP_ORDER[b.kind] ?? 9) || a.rect.y - b.rect.y || a.rect.x - b.rect.x,
    );
    const keys: string[] = [];
    for (const r of regions) {
      const row: Row = {
        key: r.id,
        level,
        label: groupLabel(r),
        kind: r.kind,
        hosting: "",
        links: "",
        children: [],
        parent,
        extra: cols.map(() => ""),
      };
      out.push(row);
      keys.push(r.id);
      row.children.push(...walk(r.id, level + 1));
      const parts = [...(partsByRegion.get(r.id) ?? [])].sort(byPlace);
      for (const p of parts) row.children.push(addPart(p, level + 1, r.id));
    }
    return keys;
  };
  walk(undefined, 1);
  // Drop groups left empty by hidden layers.
  const keep = new Set(out.filter((r) => r.part || r.children.length).map((r) => r.key));
  return out.filter((r) => keep.has(r.key) && (!r.parent || keep.has(r.parent)));
}

// Expand the shared projection without losing relationships that stayed
// inside a collapsed map group. Each edge appears once, under its source.
export function projectedRows(m: Model, plan: Plan, st: State): Row[] {
  const result: Row[] = [];
  const layers = activeLayers(st);
  const outgoing = new Map<string, Edge[]>();
  const incoming = new Map<string, number>();
  for (const e of plan.relations ?? []) {
    if (!outgoing.has(e.from)) outgoing.set(e.from, []);
    outgoing.get(e.from)!.push(e);
    incoming.set(e.to, (incoming.get(e.to) ?? 0) + 1);
  }
  const name = (id: string) => m.node(id)?.name ?? m.envs.get(id)?.name ?? id;
  const row = (key: string, label: string, parent?: Row): Row => {
    const item: Row = {
      key, label, level: parent ? parent.level + 1 : 1, parent: parent?.key, children: [],
      kind: "", links: "", hosting: "", extra: layers.map(() => ""),
    };
    parent?.children.push(key);
    result.push(item);
    return item;
  };
  for (const [tier, title] of (plan.tiers ?? []).entries()) {
    const members = plan.nodes.filter(n => n.tier === tier);
    if (!members.length) continue;
    const group = row(":tier:" + tier, title);
    for (const n of members) for (const id of n.targets ?? n.members) {
      const part = row(id, (n.number ? String(n.number).padStart(2, "0") + " · " : "") + name(id), group);
      part.part = id;
      part.destination = n.targets && n.id;
      part.kind = m.node(id)?.kind.replaceAll("_", " ") ?? (st.lens === "deployment" ? "Release channel" : "Host");
      if (!n.targets) part.extra = layers.map(layer => layer.text(m, id, st));
      const links = outgoing.get(id) ?? [];
      const count = (incoming.get(id) ?? 0) + " in, " + links.length + " out";
      part.links = n.unverified ? "Handoff unverified" : count;
      for (const e of links) {
        const link = row(":link:" + relationId(e), e.kind.replaceAll("_", " ") + " → " + name(e.to), part);
        link.edge = e;
        link.kind = basis(m, e);
        link.links = "Inspect evidence";
      }
    }
  }
  return result;
}

export class OutlineView {
  readonly el: HTMLElement;
  private model: Model;
  private readonly store: Store;
  private readonly body: HTMLTableSectionElement;
  private readonly head: HTMLTableRowElement;
  private rows: Row[] = [];
  private collapsed = new Set<string>();
  private trs = new Map<string, HTMLTableRowElement>();
  private focusKey: string | null = null;
  private arch = new Map<string, Placed["archetype"]>();

  constructor(model: Model, store: Store, private readonly getPlan?: () => Plan, private readonly pick?: (id: string) => void) {
    this.model = model;
    this.store = store;
    this.body = h("tbody");
    const table = h(
      "table",
      {
        role: "treegrid",
        "aria-label": `Outline of ${model.bundle.product.name}`,
        class: "outline-table",
      },
      h("thead", {}, (this.head = h("tr", {}))),
      this.body,
    );
    this.el = h("div", { class: "outline" }, table);
    table.addEventListener("keydown", (ev) => this.key(ev));
    table.addEventListener("focusin", ev => {
      const key = (ev.target as HTMLElement).closest("tr")?.dataset.key;
      if (key && key !== this.focusKey) this.focus(key);
    });
    this.build(store.get());
    this.update(store.get(), null);
  }

  /** A live update: new rows, same open groups and focus. */
  reload(model: Model, st: State): void {
    this.model = model;
    this.build(st);
    this.update(st, null);
  }

  private build(st: State): void {
    const grouped = this.model.grouped(st.proj);
    const plan = this.getPlan?.();
    this.rows = plan ? projectedRows(this.model, plan, st) : rows(this.model, grouped, st);
    if (plan && !st.tour && this.el.dataset.lens !== st.lens) {
      this.el.dataset.lens = st.lens;
      this.collapsed = new Set(this.rows.filter(r => r.part && r.children.length > 4).map(r => r.key));
    }
    this.arch = new Map(grouped.parts.map((p) => [p.id, p.archetype]));
    clear(this.head);
    const names = { structure: "Structure", flow: "Data flow", infrastructure: "Infrastructure", deployment: "Deployment" };
    const columns = plan ? [names[st.lens], "Kind or source", "Connections", ...activeLayers(st).map(l => l.label)]
      : ["Name", "Kind", "Hosting & release", "Connections", ...extraColumns(this.model, st).map((c) => c.title)];
    for (const t of columns) {
      this.head.append(h("th", { scope: "col" }, t));
    }
    this.el.querySelector(".ex-empty")?.remove();
    if (plan && !this.rows.length) this.el.append(h("p", { class: "ex-empty", role: "status" }, plan.empty));
    this.render();
  }

  private visible(): Row[] {
    const hiddenUnder = new Set<string>();
    const out: Row[] = [];
    for (const r of this.rows) {
      if (r.parent && (hiddenUnder.has(r.parent) || this.collapsed.has(r.parent))) {
        hiddenUnder.add(r.key);
        continue;
      }
      out.push(r);
    }
    return out;
  }

  private render(): void {
    clear(this.body);
    this.trs.clear();
    const vis = this.visible();
    const siblings = new Map<string | undefined, Row[]>();
    for (const r of this.rows) {
      const list = siblings.get(r.parent) ?? [];
      list.push(r);
      siblings.set(r.parent, list);
    }
    const sel = this.getPlan ? this.getPlan().selected : this.store.get().sel;
    if (!this.focusKey || !vis.some((r) => r.key === this.focusKey)) this.focusKey = vis[0]?.key ?? null;
    for (const r of vis) {
      const sib = siblings.get(r.parent) ?? [];
      const isGroup = !r.part && !r.edge;
      const opens = isGroup || r.children.length > 0;
      const tr = h(
        "tr",
        {
          role: "row",
          "aria-level": r.level,
          "aria-setsize": sib.length,
          "aria-posinset": sib.indexOf(r) + 1,
          "aria-expanded": opens ? String(!this.collapsed.has(r.key)) : null,
          "aria-selected": r.part ? String((r.destination ?? r.part) === sel) : null,
          tabindex: r.key === this.focusKey ? 0 : -1,
          class: isGroup ? "group" : r.edge ? "outline-path" : "part-row",
          "data-key": r.key,
          "data-path-id": r.edge && relationId(r.edge),
          "data-from": r.edge?.from,
          "data-to": r.edge?.to,
          "aria-haspopup": r.edge && "dialog",
          title: r.edge && describeEdge(this.model, r.edge),
          onclick: () => this.activate(r, true),
        },
        h(
          "td",
          { role: "gridcell", style: `padding-left: ${0.4 + (r.level - 1) * 1.2}em` },
          opens
            ? h(
                "span",
                {
                  class: "twisty",
                  "aria-hidden": "true",
                  // On a part the row selects, so the twisty alone opens and closes it.
                  onclick: (ev: Event) => {
                    if (isGroup) return;
                    ev.stopPropagation();
                    this.toggle(r);
                  },
                },
                iconSvg(this.collapsed.has(r.key) ? ChevronRight : ChevronDown, 14),
              )
            : null,
          // A part carries the symbol of its kind here as on the Map.
          r.part && this.arch.has(r.key) ? iconSvg(iconFor(this.model.node(r.key)?.kind, this.arch.get(r.key)!), 15) : null,
          r.label,
        ),
        h("td", { role: "gridcell" }, isGroup ? `${r.children.length} item${r.children.length === 1 ? "" : "s"}` : r.kind),
        !this.getPlan && h("td", { role: "gridcell" }, r.hosting),
        h("td", { role: "gridcell" }, r.links),
        ...r.extra.map((x) => h("td", { role: "gridcell", class: "layer-cell" }, h("span", { title: x }, x))),
      );
      this.trs.set(r.key, tr);
      this.body.append(tr);
    }
  }

  fitOverview(): void {
    this.el.scrollTop = 0;
    this.el.scrollLeft = 0;
  }

  fitSelection(id: string): void {
    this.trs.get(id)?.firstElementChild?.scrollIntoView?.({ block: "center", inline: "start" });
  }

  update(st: State, prev: State | null): void {
    const inside = this.el.contains(document.activeElement);
    const changed = prev && (!!this.getPlan || prev.proj !== st.proj || prev.lens !== st.lens || prev.env !== st.env || prev.platforms !== st.platforms || prev.layers !== st.layers);
    if (changed) this.build(st);
    const plan = this.getPlan?.();
    const sel = plan ? plan.selected : st.sel ? this.model.resolve(st.sel) : undefined;
    const route = routeFor(this.model, st);
    if (sel && (plan || partShown(this.model, st, sel)) && (!prev || changed || prev.sel !== st.sel)) {
      // Open the groups above the selection.
      let r = this.rows.find((x) => (x.destination ?? x.part) === sel);
      const key = r?.key;
      let opened = false;
      while (r?.parent) {
        if (this.collapsed.delete(r.parent)) opened = true;
        r = this.rows.find((x) => x.key === r?.parent);
      }
      if (key) this.focusKey = key;
      if (opened) this.render();
      if (key) this.trs.get(key)?.firstElementChild?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
    }
    for (const [key, tr] of this.trs) {
      if (!plan && tr.hasAttribute("aria-selected")) tr.setAttribute("aria-selected", String(key === sel));
      const onRoute = !!route?.nodes.has(key);
      tr.classList.toggle("on-route", onRoute);
      if (onRoute) tr.setAttribute("aria-description", st.tour ? "On this tour" : "On this capability path");
      else tr.removeAttribute("aria-description");
      tr.tabIndex = key === this.focusKey ? 0 : -1;
    }
    if (plan && inside && this.focusKey) this.focus(this.focusKey);
  }

  private activate(r: Row, toggle: boolean): void {
    this.focusKey = r.key;
    if (r.part) {
      if (this.pick) this.pick(r.destination ?? r.part);
      else this.store.set({ sel: r.part });
    } else if (r.edge) {
      this.focus(r.key);
    } else if (toggle) {
      this.toggle(r);
    }
  }

  private toggle(r: Row): void {
    if (!this.collapsed.delete(r.key)) this.collapsed.add(r.key);
    this.render();
    this.focus(r.key);
  }

  private focus(key: string): void {
    this.focusKey = key;
    for (const [k, tr] of this.trs) tr.tabIndex = k === key ? 0 : -1;
    this.trs.get(key)?.focus();
  }

  private key(ev: KeyboardEvent): void {
    const vis = this.visible();
    const i = vis.findIndex((r) => r.key === this.focusKey);
    if (i < 0) return;
    const r = vis[i];
    // A group, or a part with parts inside it.
    const isGroup = (!r.part && !r.edge) || r.children.length > 0;
    switch (ev.key) {
      case "ArrowDown":
        if (i + 1 < vis.length) this.focus(vis[i + 1].key);
        break;
      case "ArrowUp":
        if (i > 0) this.focus(vis[i - 1].key);
        break;
      case "Home":
        this.focus(vis[0].key);
        break;
      case "End":
        this.focus(vis[vis.length - 1].key);
        break;
      case "ArrowRight":
        if (isGroup && this.collapsed.has(r.key)) {
          this.collapsed.delete(r.key);
          this.render();
          this.focus(r.key);
        } else if (isGroup && r.children.length) {
          this.focus(r.children[0]);
        }
        break;
      case "ArrowLeft":
        if (isGroup && !this.collapsed.has(r.key)) {
          this.collapsed.add(r.key);
          this.render();
          this.focus(r.key);
        } else if (r.parent) {
          this.focus(r.parent);
        }
        break;
      case "Enter":
      case " ":
        if (r.edge) this.trs.get(r.key)?.click();
        else this.activate(r, true);
        if (r.part && ev.key === "Enter") document.getElementById("panel")?.focus();
        break;
      default:
        return;
    }
    ev.preventDefault();
  }
}

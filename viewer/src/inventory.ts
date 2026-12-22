// Navigation and summaries over the same parts that Map and Outline draw.
import { h } from "./dom";
import { activeLayers, hiddenReason, partShown, revealPart, routeFor, stages } from "./layers";
import type { Model } from "./model";
import { GROUPS, facts, hasEvidence, platformName, type Part } from "./repository";
import type { State, Store } from "./state";
import { button, link, section } from "./ui";

function heading(p: Part): string {
  if (p.group === "Products & entry points") {
    const labels = [...facts(p.node, "surface"), p.platforms.map(platformName).join(", "), ...facts(p.node, "capability", "availability")];
    return [...new Set(labels.filter(Boolean))].join(" · ") || "Target unknown";
  }
  return [...p.roles, ...facts(p.node, "purpose", "category", "storage", "scope")].join(" · ") || p.node.kind.replace(/_/g, " ");
}

/** First-open inventory. Counts describe parts, never packages as apps. */
export function inventory(m: Model, store: Store): HTMLElement | null {
  if (!m.repository.software) return null;
  const st = store.get();
  const parts = [...m.repository.parts.values()];
  const visible = parts.filter((p) => partShown(m, st, p.node.id));
  const missing = visible.filter((p) => p.node.stub || !hasEvidence(p.node, m));
  const product = GROUPS[0];
  const el = h("div", { class: "inventory" });
  const hidden = parts.length - visible.length;
  el.append(h("p", { class: "scope-count" }, `${visible.length} of ${parts.length} parts · ${m.repository.relations.size} total connections`));
  if (!visible.some((p) => p.group === product)) {
    el.append(h("p", { class: "muted" }, parts.some((p) => p.group === product)
      ? "All entry points are outside this scope."
      : "No product entry points identified in this revision."));
  }
  for (const group of GROUPS) {
    const rows = visible.filter((p) => p.group === group);
    if (!rows.length) continue;
    const list = h("ul", { class: "inventory-list" });
    let shown = 0;
    const appendPage = () => {
      for (const part of rows.slice(shown, shown + 80)) {
        const n = part.node;
        const detail = heading(part);
        list.append(h("li", {}, button([
          h("strong", {}, n.name),
          detail ? h("span", { class: "muted small" }, detail) : null,
        ], () => store.set({ sel: n.id }), { class: "inventory-item", "data-part": n.id })));
        shown++;
      }
      if (shown < rows.length) {
        const more = h("li", {}, link("Show more · " + (rows.length - shown) + " remaining", () => {
          const previous = more.previousElementSibling;
          more.remove();
          appendPage();
          previous?.nextElementSibling?.querySelector("button")?.focus();
        }));
        list.append(more);
      }
    };
    appendPage();
    el.append(section(`inventory-${group}`, group, [list], { count: rows.length, open: group === product }));
  }
  if (hidden) {
    const list = h("ul");
    let excluded = 0;
    for (const { node: n } of parts) {
      const reason = hiddenReason(m, st, n.id);
      if (!reason) continue;
      const reveal = revealPart(m, st, n.id);
      if (!partShown(m, { ...st, ...reveal }, n.id)) {
        excluded++;
        continue;
      }
      list.append(h("li", {}, button(n.name, () => store.set({ ...reveal, sel: n.id }), { class: "link" }), ` · ${reason}`));
    }
    if (excluded) list.append(h("li", {}, `${excluded} excluded by repository settings or an unresolved parent.`));
    el.append(section("inventory-hidden", "Hidden", [list], { count: hidden, open: false }));
  }
  const gaps = [...m.repository.routes.values()].filter((route) => route.partial).length;
  const lost = m.repository.missing.length;
  if (missing.length || gaps || lost) {
    const lines = missing.map(({ node: n }) => h("li", {}, `${n.name} · ${n.stub ? "defined elsewhere" : m.bundle.redacted ? "redacted" : "evidence unavailable"}`));
    if (lost) lines.push(h("li", {}, `${lost} connections have missing endpoints.`));
    if (gaps) lines.push(h("li", {}, `${gaps} tours contain gaps. Inspect the individual steps.`));
    el.append(section("inventory-gaps", "Unresolved", [h("ul", {}, ...lines)], { count: missing.length + lost + gaps, open: false }));
  }
  return el;
}

/** Expanded, unabridged layer values accompany the evidence for a selection. */
export function layerDetails(m: Model, st: State, id: string): HTMLElement | null {
  const part = m.repository.parts.get(id);
  if (!part || !m.repository.software) return null;
  const values = h("dl");
  for (const layer of activeLayers(st)) {
    if (layer.channel !== "detail" && layer.id !== "flow") continue;
    const value = layer.text(m, id, st);
    if (value) {
      const details = value.split(" / ");
      values.append(h("dt", {}, layer.label), h("dd", {}, details.length > 1
        ? h("ul", {}, ...details.map((d) => h("li", {}, d)))
        : value));
    }
  }
  return values.childElementCount ? section("active-layers", "Selected layers", [values], { cls: "layer-details" }) : null;
}

/** Persistent breadcrumbs also work with the details rail closed. */
export function scopeTrail(m: Model, store: Store, fit: (id: string) => void): HTMLElement {
  const st = store.get();
  const trail = h("div", { class: "scope-trail", role: "status" });
  const id = st.sel ? m.resolve(st.sel) : undefined;
  const route = routeFor(m, st);
  const visible = [...m.repository.parts.values()].filter((p) => partShown(m, st, p.node.id));
  if (st.platforms.length) {
    const missing = st.platforms.filter((p) => !m.repository.platforms.includes(p));
    const words = st.platforms.map(platformName).join(" + ");
    trail.append(link(words + " ×", () => store.set({ platforms: [] }), { "aria-label": `Clear platforms · ${words}` }));
    if (missing.length) trail.append(h("span", {}, `Unavailable targets · ${missing.join(", ")}`));
  }
  if (st.capability) {
    const text = st.tour ? st.capability + " (paused)" : st.capability;
    trail.append(link(text + " ×", () => store.set({ capability: null }), { "aria-label": "Clear capability" }));
    if (!st.tour && !route?.nodes.size) trail.append(h("span", {}, "No matching entry point in scope"));
  }
  if (st.env) trail.append(h("span", {}, st.env === "all" ? "All stages" :
    stages(m).includes(st.env) ? st.env : "Unknown environment · " + st.env));
  if (st.tour && !route) trail.append(h("span", {}, "Tour unavailable in this revision"));
  if (st.sel && !id) trail.append(h("span", {}, `${st.sel} · Missing or ambiguous in this revision`));
  if (id) {
    const n = m.node(id)!;
    const why = hiddenReason(m, st, id);
    const name = m.hidden.has(id) ? "Selection" : n.name;
    trail.append(h("strong", {}, name));
    if (why) {
      trail.append(h("span", {}, why));
      const reveal = revealPart(m, st, id);
      if (partShown(m, { ...st, ...reveal }, id)) {
        trail.append(link("Reveal", () => {
          store.set(reveal);
          fit(id);
        }));
      }
    } else if (st.view === "map" || st.view === "outline") trail.append(link("Fit selection", () => fit(id)));
  } else if (!st.sel) {
    trail.append(h("span", {}, `${visible.length} of ${m.nodes.size} parts`));
  }
  if (route?.partial) trail.append(h("span", {}, st.tour ? "Partial tour" : "Partial coverage"));
  if (route && [...route.nodes].some((n) => !partShown(m, st, n))) trail.append(h("span", {}, "Some stops hidden"));
  for (const l of activeLayers(st)) {
    if (!visible.some((p) => l.text(m, p.node.id, st))) {
      trail.append(h("span", {}, `${l.label} · No matching facts in scope`));
    }
  }
  return trail;
}

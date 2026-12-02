// Header controls for layers, environments and tours (E9).
import { clear, h } from "./dom";
import { INFO_LAYERS, activeLayers, graphLayers, layerOn, stages, toggle } from "./layers";
import type { Model } from "./model";
import type { Store } from "./state";

/** A popover listing graph layers and information layers, with legends. */
export function layersMenu(model: () => Model, store: Store): HTMLElement {
  const body = h("div", { class: "menu-body" });
  const render = () => {
    clear(body);
    const m = model();
    const st = store.get();
    const g = graphLayers(m);
    if (g.length) {
      body.append(h("h3", {}, "Show"));
      for (const name of g) {
        const box = h("input", { type: "checkbox", id: `layer-${name}` });
        box.checked = layerOn(m, st, name);
        box.addEventListener("change", () => store.set({ layers: toggle(store.get(), name, box.checked) }));
        body.append(h("label", { class: "check", for: `layer-${name}` }, box, ` ${name} parts`));
      }
    }
    body.append(h("h3", {}, "Paint"), h("p", { class: "muted small" }, "One layer per channel: turning one on turns off another that paints the same way."));
    const active = new Set(activeLayers(st).map((l) => l.id));
    for (const l of INFO_LAYERS) {
      const box = h("input", { type: "checkbox", id: `layer-${l.id}` });
      box.checked = active.has(l.id);
      box.addEventListener("change", () => store.set({ layers: toggle(store.get(), l.id, box.checked) }));
      body.append(h("label", { class: "check", for: `layer-${l.id}` }, box, ` ${l.label}`, h("span", { class: "muted small" }, ` (${l.channel})`)));
      if (active.has(l.id)) {
        const ul = h("ul", { class: "legend-list layer-legend", "aria-label": `${l.label} legend` });
        for (const e of l.legend(m)) {
          ul.append(
            h(
              "li",
              {},
              e.colour ? h("span", { class: "chip", style: `background:${e.colour}`, "aria-hidden": "true" }) : null,
              e.symbol ? h("span", { class: "sym", "aria-hidden": "true" }, e.symbol) : null,
              e.text,
            ),
          );
        }
        body.append(ul);
      }
    }
  };
  store.subscribe((s, p) => {
    if (JSON.stringify(s.layers) !== JSON.stringify(p.layers)) render();
  });
  render();
  const d = h("details", { class: "menu" }, h("summary", { class: "icon-btn" }, "Layers"), body);
  (d as HTMLElement & { refresh?: () => void }).refresh = render;
  return d;
}

/** The environment switcher: production by default, others as differences. */
export function envSelect(model: () => Model, store: Store): HTMLElement | null {
  const ss = stages(model());
  if (!ss.length) return null;
  const sel = h("select", { "aria-label": "Environment" });
  const fill = () => {
    clear(sel);
    const st = stages(model());
    for (const s of st) sel.append(h("option", { value: s }, s));
    sel.append(h("option", { value: "all" }, "all stages"));
    sel.value = store.get().env ?? st[0] ?? "all";
  };
  fill();
  sel.addEventListener("change", () => {
    const first = stages(model())[0];
    store.set({ env: sel.value === first ? null : sel.value });
  });
  store.subscribe((s) => {
    sel.value = s.env ?? stages(model())[0] ?? "all";
  });
  return h("label", { class: "control" }, h("span", {}, "Environment"), sel);
}

/** Published terms: accepted, defined, anchored to parts that exist (E10.3). */
export function publishedTerms(m: Model) {
  return m.bundle.terms
    .filter((t) => t.status === "accepted" && t.definition.trim() && (t.refs ?? []).some((r) => m.resolve(r)))
    .sort((a, b) => a.term.localeCompare(b.term));
}

/** The glossary: each term flies to the parts it names (E10.4). */
export function glossaryMenu(model: () => Model, store: Store): HTMLElement | null {
  const body = h("div", { class: "menu-body glossary-menu" });
  const d = h("details", { class: "menu" }, h("summary", { class: "icon-btn" }, "Glossary"), body);
  const render = () => {
    clear(body);
    const m = model();
    const terms = publishedTerms(m);
    if (!terms.length) {
      body.append(h("p", { class: "muted small" }, "No published terms yet. Terms publish once accepted, defined and anchored to a part."));
      return;
    }
    const dl = h("dl", {});
    for (const t of terms) {
      const refs = (t.refs ?? []).map((r) => m.resolve(r)).filter((r): r is string => !!r);
      dl.append(
        h("dt", {}, t.term),
        h(
          "dd",
          {},
          t.definition,
          h(
            "span",
            { class: "term-refs" },
            ...refs.map((r) =>
              h(
                "button",
                {
                  type: "button",
                  class: "link",
                  "data-ref": r,
                  onclick: () => {
                    (d as HTMLDetailsElement).open = false;
                    store.set({ sel: r });
                  },
                },
                m.node(r)?.name ?? r,
              ),
            ),
          ),
        ),
      );
    }
    body.append(dl);
  };
  render();
  (d as HTMLElement & { refresh?: () => void }).refresh = render;
  return d;
}

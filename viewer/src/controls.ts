// Header controls for layers, environments and tours (E9).
import { BookOpen, Layers } from "lucide";
import { clear, h } from "./dom";
import { INFO_LAYERS, activeLayers, graphLayers, layerOn, stages, toggle } from "./layers";
import type { Model } from "./model";
import type { Store } from "./state";
import { type Choice, checkbox, link, popover, radios } from "./ui";

/** A menu in the bar, with a way to redraw it when the model changes. */
export interface Menu {
  el: HTMLElement;
  refresh(): void;
}

/** A popover listing graph layers and information layers, with legends. */
export function layersMenu(model: () => Model, store: Store): Menu {
  const pop = popover("Layers", Layers);
  const body = pop.body;
  const render = () => {
    clear(body);
    const m = model();
    const st = store.get();
    const g = graphLayers(m);
    if (g.length) {
      body.append(h("h3", {}, "Show"));
      for (const name of g) {
        body.append(checkbox([`${name} parts`], layerOn(m, st, name), (on) => store.set({ layers: toggle(store.get(), name, on) }), `layer-${name}`));
      }
    }
    body.append(h("h3", {}, "Paint"), h("p", { class: "muted small" }, "One layer per channel: turning one on turns off another that paints the same way."));
    const active = new Set(activeLayers(st).map((l) => l.id));
    for (const l of INFO_LAYERS) {
      body.append(checkbox([l.label, h("span", { class: "muted small" }, ` (${l.channel})`)], active.has(l.id), (on) => store.set({ layers: toggle(store.get(), l.id, on) }), `layer-${l.id}`));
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
    const n = active.size;
    pop.label(n ? `Layers (${n})` : "Layers");
  };
  store.subscribe((s, p) => {
    if (JSON.stringify(s.layers) !== JSON.stringify(p.layers)) render();
  });
  render();
  return { el: pop.el, refresh: render };
}

/** The environment switcher: production by default, others as differences. */
export function envChoice(model: () => Model, store: Store): Choice<string> | null {
  const ss = stages(model());
  if (!ss.length) return null;
  const current = () => store.get().env ?? stages(model())[0] ?? "all";
  const c = radios("Environment", [...ss.map((s) => [s, s] as const), ["all", "All stages"] as const], current(), (v) => {
    const first = stages(model())[0];
    store.set({ env: v === first ? null : v });
  });
  store.subscribe(() => c.set(current()));
  return c;
}

/** Published terms: accepted, defined, anchored to parts that exist (E10.3). */
export function publishedTerms(m: Model) {
  return m.bundle.terms
    .filter((t) => t.status === "accepted" && t.definition.trim() && (t.refs ?? []).some((r) => m.resolve(r)))
    .sort((a, b) => a.term.localeCompare(b.term));
}

/** The glossary: each term flies to the parts it names (E10.4). */
export function glossaryMenu(model: () => Model, store: Store): Menu {
  const pop = popover("Glossary", BookOpen, "glossary-menu");
  const body = pop.body;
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
              link(
                m.node(r)?.name ?? r,
                () => {
                  pop.close();
                  store.set({ sel: r });
                },
                { "data-ref": r },
              ),
            ),
          ),
        ),
      );
    }
    body.append(dl);
  };
  render();
  return { el: pop.el, refresh: render };
}

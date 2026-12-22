// Header controls for layers, environments and tours (E9).
import { BookOpen, Layers, MonitorSmartphone } from "lucide";
import { clear, h } from "./dom";
import { INFO_LAYERS, activeLayers, graphLayers, layerOn, defaultStage, stages, toggle } from "./layers";
import { platformName } from "./repository";
import type { Model } from "./model";
import type { Store } from "./state";
import { button, checkbox, link, popover, radios } from "./ui";

/** A menu in the bar, with a way to redraw it when the model changes. */
export interface Menu {
  el: HTMLElement;
  refresh(): void;
}

type Panel = ReturnType<typeof popover>;

/** Scope and layer controls keep their elements mounted on toggle. Removing
 * an active checkbox would lose keyboard focus and close its popover. */
export function layersMenu(model: () => Model, store: Store, explorer = false, host?: Panel): Menu {
  const name = explorer ? "More layers" : "Layers";
  const pop = host ?? popover(name, Layers, "layer-choices");
  const body = pop.body;
  const boxes = new Map<string, HTMLElement>();
  const legends = new Map<string, HTMLElement>();
  const sync = () => {
    const m = model();
    const st = store.get();
    const active = new Set(activeLayers(st).map((l) => l.id));
    for (const [key, box] of boxes) {
      const legend = legends.get(key);
      const on = legend ? active.has(key) : layerOn(m, st, key);
      const control = box.querySelector("ui-checkbox")!;
      if (control.checked !== on) control.checked = on;
      if (legend) legend.hidden = !on;
    }
    pop.label(active.size ? `${name} (${active.size})` : name);
  };
  const render = () => {
    clear(body);
    boxes.clear();
    legends.clear();
    const m = model();
    const add = (name: string, label: string) => {
      const box = checkbox([label], false, (on) => store.set({ layers: toggle(store.get(), name, on) }), `layer-${name}`);
      boxes.set(name, box);
      return box;
    };
    if (explorer) body.append(h("p", { class: "muted small" },
      "Add facts to labels and details. Use the slider above the map to switch connections."));
    body.append(h("div", { class: "layer-row" }, h("h3", {}, "Information"), link("Reset layers", () => store.set({ layers: {} }))));
    for (const l of INFO_LAYERS) {
      if (l.channel === "detail" && !m.repository.software) continue;
      if (l.id === "hosting") body.append(h("h3", {}, "Context"), h("p", { class: "muted small" }, "Hosting and Ownership share one tint. Choosing one replaces the other."));
      const isolate = () => {
        const layers = { ...store.get().layers };
        for (const other of INFO_LAYERS) delete layers[other.id];
        store.set({ layers: { ...layers, [l.id]: true } });
      };
      const list = h("ul", { class: "legend-list layer-legend", "aria-label": `${l.label} legend` });
      for (const e of l.legend(m)) {
        list.append(h("li", {},
          e.colour ? h("span", { class: "chip", style: `background:${e.colour}`, "aria-hidden": "true" }) : null,
          e.symbol ? h("span", { class: "sym", "aria-hidden": "true" }, e.symbol) : null,
          e.text,
        ));
      }
      legends.set(l.id, list);
      body.append(h("div", { class: "layer-row" }, add(l.id, l.label),
        link("Only", isolate, { "aria-label": `Isolate ${l.label}` })), list);
    }
    const g = graphLayers(m);
    if (g.length) body.append(h("h3", {}, "Show parts"));
    for (const name of g) body.append(add(name, `${name} parts`));
    sync();
  };
  store.subscribe((s, p) => {
    if (s.layers !== p.layers || s.lens !== p.lens) sync();
  });
  render();
  return { el: pop.el, refresh: render };
}

export function platformsMenu(model: () => Model, store: Store, host?: Panel): Menu {
  const pop = host ?? popover("Platforms", MonitorSmartphone, "platform-choices");
  const boxes = new Map<string, HTMLElement>();
  const input = h("input", { type: "search", "aria-label": "Find platforms", placeholder: "Filter targets" });
  const empty = h("p", { class: "muted small", role: "status" }, "No matching platform.");
  const filter = () => {
    const q = input.value.trim().toLowerCase();
    let found = false;
    for (const [key, box] of boxes) {
      box.hidden = !platformName(key).toLowerCase().includes(q);
      if (!box.hidden) found = true;
    }
    empty.hidden = found;
  };
  input.addEventListener("input", filter);
  const sync = () => {
    const selected = store.get().platforms;
    for (const [target, box] of boxes) {
      const control = box.querySelector("ui-checkbox")!;
      const on = selected.includes(target);
      if (control.checked !== on) control.checked = on;
    }
    pop.label(selected.length ? `Platforms (${selected.length})` : "Platforms");
  };
  const render = () => {
    const all = model().repository.platforms;
    boxes.clear();
    clear(pop.body);
    pop.body.append(h("p", { class: "muted small" }, all.length
      ? "Show any selected target. Parts without a target stay visible for context."
      : "No platform targets were found in this revision."));
    if (all.length) {
      input.value = "";
      pop.body.append(input, link("All platforms", () => store.set({ platforms: [] })));
      for (const target of all) {
        const box = checkbox([platformName(target)], false, (on) => {
          const next = new Set(store.get().platforms);
          if (on) next.add(target);
          else next.delete(target);
          store.set({ platforms: [...next].sort() });
        });
        boxes.set(target, box);
        pop.body.append(box);
      }
      pop.body.append(empty);
      filter();
    }
    sync();
  };
  store.subscribe((s, p) => {
    if (s.platforms !== p.platforms) sync();
  });
  render();
  return { el: pop.el, refresh: render };
}

/** Selecting a capability compares its entry points without starting playback. */
export function capabilitiesMenu(model: () => Model, store: Store, host?: Panel): Menu {
  const pop = host ?? popover("Capabilities", null, "capability-choices");
  const render = () => {
    const m = model();
    const choices = m.repository.capabilities;
    clear(pop.body);
    pop.el.hidden = !m.repository.software || !choices.size;
    if (pop.el.hidden) return;
    const choose = (capability: string | null) => {
      pop.close();
      store.set({ capability, tour: null, step: 0, group: null, sel: null });
    };
    pop.body.append(h("p", { class: "muted small" }, "Compare entry points and recorded paths."),
      link("All capabilities", () => choose(null)));
    for (const [name, parts] of [...choices].sort(([a], [b]) => a.localeCompare(b))) {
      pop.body.append(button([h("strong", {}, name),
        h("span", { class: "muted small" }, " " + parts.map((p) => p.node.name).join(", "))],
        () => choose(name), { class: "menu-item" }));
    }
  };
  render();
  return { el: pop.el, refresh: render };
}

/** The environment switcher: production by default, others as differences. */
export function envChoice(model: () => Model, store: Store): Menu {
  const initial = () => store.get().lens === "infrastructure" ? "all" : defaultStage(model());
  const current = () => store.get().env ?? initial() ?? "all";
  const c = radios<string>("Environment", [], current(), (v) => {
    store.set({ env: v === initial() ? null : v });
  });
  const refresh = () => {
    const ss = stages(model());
    c.el.hidden = !ss.length && !store.get().env;
    c.fill([...ss.map((s) => [s, s] as const), ["all", "All stages"]]);
    c.set(current());
  };
  store.subscribe((s, prev) => {
    if (s.env !== prev.env || s.lens !== prev.lens) {
      c.el.hidden = !stages(model()).length && !s.env;
      c.set(current());
    }
  });
  refresh();
  return { el: c.el, refresh };
}

/** Published terms: accepted, defined, anchored to parts that exist (E10.3). */
export function publishedTerms(m: Model) {
  return m.bundle.terms
    .filter((t) => t.status === "accepted" && t.definition.trim() && (t.refs ?? []).some((r) => m.resolve(r)))
    .sort((a, b) => a.term.localeCompare(b.term));
}

/** The glossary: each term flies to the parts it names (E10.4). */
export function glossaryMenu(model: () => Model, store: Store, host?: Panel): Menu {
  const pop = host ?? popover("Glossary", BookOpen, "glossary-menu");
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

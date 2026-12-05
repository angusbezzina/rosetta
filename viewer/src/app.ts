// The app shell (E6.1): view switcher (Map, City, Outline), shared state,
// deep links through the URL hash, themes. The 3D City is loaded only when
// it opens, so the Map never needs WebGL.
import { envSelect, glossaryMenu, layersMenu } from "./controls";
import { clear, h, s } from "./dom";
import { hatches } from "./ink";
import { legend } from "./legend";
import { MapView } from "./map";
import { type Bundle, Model } from "./model";
import { OutlineView } from "./outline";
import { THEMES, type ThemeColors } from "./palette";
import { Panel } from "./panel";
import { Queue } from "./queue";
import { Study, studyPlan } from "./study";
import { Tours } from "./tours";
import { Search } from "./search";
import { DEFAULTS, type State, Store, type View, fromHash, toHash } from "./state";

export interface AppOptions {
  /** Load the 3D City; absent in single-file exports, which have no City. */
  city?: () => Promise<{ mount(model: Model, store: Store): ViewHandle; body?(model: Model, store: Store): ViewHandle }>;
  /** Remember the last view in localStorage (D5). */
  remember: boolean;
  /** Served live by `rosetta atlas serve`: edits and the review queue (E8). */
  live?: boolean;
}

/** A mounted app. */
export interface App {
  store: Store;
  /** Swap in a new bundle (a live update): views keep camera and selection. */
  reload(b: Bundle): void;
}

/** A mounted view: the Map, the City or the Outline. */
export interface ViewHandle {
  el: Element;
  /** What the view lays over itself and keeps still, such as a title. */
  overlay?: Element;
  update(s: State, prev: State | null): void;
  /** Take a new model in place; without it the view is rebuilt. */
  reload?(model: Model, s: State): void;
  destroy?(): void;
}

const VIEW_KEY = "rosetta.view";
const LABELS: Record<View, string> = { map: "Map", city: "City", outline: "Outline", model: "3D Model" };

export function mount(root: HTMLElement, bundle: Bundle, opts: AppOptions): App {
  installTheme();
  let model = new Model(bundle);
  const remembered = opts.remember ? safeGet(VIEW_KEY) : null;
  const base: State = {
    ...DEFAULTS,
    view: (["map", "city", "outline", "model"] as const).find((v) => v === remembered) ?? bundle.view.default ?? "map",
    proj: bundle.view.projection ?? "logical",
  };
  // The 3D views load on demand; the Model also needs a body to draw.
  const has = (v: View) => (v === "city" ? !!opts.city : v === "model" ? !!opts.city && model.hasBody : true);
  if (!has(base.view)) base.view = "map";
  const initial = fromHash(location.hash, base);
  if (!has(initial.view)) initial.view = "map";
  const store = new Store(initial);
  const queue = opts.live ? new Queue(store, () => model) : null;

  const views = (["map", "model", "city", "outline"] as const).filter(has);
  const tabs = new Map<View, HTMLButtonElement>();
  const tablist = h("div", { role: "tablist", "aria-label": "View", class: "tabs" });
  for (const v of views) {
    const b = h(
      "button",
      {
        type: "button",
        role: "tab",
        id: `tab-${v}`,
        "aria-controls": "view",
        onclick: () => store.set({ view: v }),
      },
      LABELS[v],
    );
    b.addEventListener("keydown", (ev) => {
      const i = views.indexOf(v);
      const step = ev.key === "ArrowRight" ? 1 : ev.key === "ArrowLeft" ? -1 : 0;
      if (!step) return;
      const next = views[(i + step + views.length) % views.length];
      store.set({ view: next });
      tabs.get(next)?.focus();
      ev.preventDefault();
    });
    tabs.set(v, b);
    tablist.append(b);
  }

  const search = new Search(model, store);
  const layers = layersMenu(() => model, store);
  const glossary = glossaryMenu(() => model, store);
  const tours = new Tours(() => model, store, !!opts.live);
  const select = (label: string, key: "proj" | "edges" | "blast", options: [string, string][]) => {
    const sel = h("select", { "aria-label": label, onchange: (ev: Event) => store.set({ [key]: (ev.target as HTMLSelectElement).value } as Partial<State>) });
    for (const [v, l] of options) sel.append(h("option", { value: v }, l));
    sel.value = store.get()[key];
    store.subscribe((st) => {
      sel.value = st[key];
    });
    return h("label", { class: "control" }, h("span", {}, label), sel);
  };
  const poseSelect = () => {
    const sel = h("select", { "aria-label": "Pose", onchange: (ev: Event) => store.set({ pose: (ev.target as HTMLSelectElement).value || null, ...(store.get().view === "model" ? {} : { proj: "body" as const }) }) });
    sel.append(h("option", { value: "" }, "As the file has it"));
    for (const p of model.poses) sel.append(h("option", { value: p.id }, p.name));
    sel.value = store.get().pose ?? "";
    store.subscribe((st) => {
      sel.value = st.pose ?? "";
    });
    return h("label", { class: "control" }, h("span", {}, "Pose"), sel);
  };
  const themeBtn = h("button", { type: "button", class: "icon-btn", onclick: () => store.set({ theme: nextTheme(store.get().theme) }) });
  const printBtn = h("button", { type: "button", class: "icon-btn", onclick: () => window.print() }, "Print");

  const header = h(
    "header",
    { class: "bar" },
    h("h1", {}, bundle.product.name),
    tablist,
    search.el,
    select("Group by", "proj", [
      ["logical", "Domain"],
      ["deployment", "Where it runs"],
      // Only a product whose source gives positions has a real shape.
      ...(model.hasBody ? [["body", "Real shape"] as [string, string]] : []),
    ]),
    // A body with named poses can be drawn in each.
    model.poses.length > 0 ? poseSelect() : null,
    select("Connections", "edges", [
      ["selection", "Of the selection"],
      ["all", "All"],
      ["none", "None"],
    ]),
    select("Reach", "blast", [
      ["both", "Up and downstream"],
      ["down", "Downstream"],
      ["up", "Upstream"],
    ]),
    layers,
    envSelect(() => model, store),
    tours.menu,
    glossary,
    queue?.button ?? null,
    themeBtn,
    printBtn,
  );
  const main = h("div", { id: "view", role: "tabpanel", class: "view" });
  const panel = new Panel(model, store, !!opts.live);
  const announce = h("div", { class: "sr-only", "aria-live": "polite", id: "announce" });
  clear(root);
  // Hatching patterns, shared by the Map and the legend.
  root.append(s("svg", { class: "ink-defs", width: 0, height: 0, "aria-hidden": "true" }, s("defs", {}, ...hatches())));
  root.append(h("div", { class: "app" }, header, h("div", { class: "body" }, h("main", { class: "main" }, main, tours.bar), panel.el), h("footer", {}, legend((a) => model.archLabel(a), model.hasBody)), announce));

  let current: { view: View; handle: ViewHandle } | null = null;
  let loading = 0;
  const show = async (st: State) => {
    if (current?.view === st.view) return;
    current?.handle.destroy?.();
    current = null;
    clear(main);
    main.setAttribute("aria-labelledby", `tab-${st.view}`);
    const ticket = ++loading;
    let handle: ViewHandle;
    if (st.view === "outline") handle = new OutlineView(model, store);
    else if (st.view === "city" && opts.city) {
      main.append(h("p", { class: "muted loading" }, "Loading the City…"));
      const city = await opts.city();
      if (ticket !== loading) return;
      clear(main);
      handle = city.mount(model, store);
    } else if (st.view === "model" && opts.city) {
      main.append(h("p", { class: "muted loading" }, "Loading the 3D Model…"));
      const city = await opts.city();
      if (ticket !== loading) return;
      clear(main);
      handle = city.body ? city.body(model, store) : new MapView(model, store);
    } else handle = new MapView(model, store);
    current = { view: st.view, handle };
    main.append(handle.el);
    if (handle.overlay) main.append(handle.overlay);
  };

  const render = (st: State, prev: State | null) => {
    for (const [v, b] of tabs) {
      b.setAttribute("aria-selected", String(v === st.view));
      b.tabIndex = v === st.view ? 0 : -1;
    }
    applyTheme(st.theme);
    const lit = st.theme === "light" ? "Day" : st.theme === "dark" ? "Night" : "Day or night, as the system has it";
    themeBtn.textContent = st.theme === "auto" ? "Sheet: auto" : `Sheet: ${lit.toLowerCase()}`;
    themeBtn.setAttribute("aria-label", `Sheet: ${lit}. Change between day and night`);
    if (!prev || prev.view !== st.view) {
      if (opts.remember) safeSet(VIEW_KEY, st.view);
      void show(st).then(() => current?.handle.update(store.get(), null));
    } else current?.handle.update(st, prev);
    if (!prev || prev.sel !== st.sel) {
      panel.update(st);
      const n = st.sel ? model.node(model.resolve(st.sel) ?? "") : undefined;
      announce.textContent = n ? `Selected ${n.name}` : "";
    } else if (prev.proj !== st.proj) panel.update(st);
    const hash = toHash(st, base);
    if (hash !== location.hash && !(hash === "" && location.hash === "")) {
      history.replaceState(null, "", hash || location.pathname + location.search);
    }
  };
  store.subscribe(render);
  render(store.get(), null);

  const reload = (b: Bundle) => {
    model = new Model(b);
    search.setModel(model);
    panel.setModel(model);
    const st = store.get();
    if (current?.handle.reload) current.handle.reload(model, st);
    else if (current) {
      // Rebuild the view in place.
      const v = current.view;
      current.handle.destroy?.();
      current = null;
      void show({ ...st, view: v }).then(() => current?.handle.update(store.get(), null));
    }
    panel.update(st);
    queue?.refresh();
    tours.refresh();
    (layers as HTMLElement & { refresh?: () => void }).refresh?.();
    (glossary as (HTMLElement & { refresh?: () => void }) | null)?.refresh?.();
  };

  window.addEventListener("hashchange", () => store.set(fromHash(location.hash, base)));
  document.addEventListener("keydown", (ev) => {
    const t = ev.target as HTMLElement;
    if (t.closest("input, select, textarea") || ev.metaKey || ev.ctrlKey || ev.altKey) return;
    if (ev.key === "/") {
      ev.preventDefault();
      search.focus();
    } else if (ev.key === "m") store.set({ view: "map" });
    else if (ev.key === "o") store.set({ view: "outline" });
    else if (ev.key === "c" && opts.city) store.set({ view: "city" });
    else if (ev.key === "d" && has("model")) store.set({ view: "model" });
  });
  if (queue) root.append(queue.dialog);
  // A study session (E12.1): the panel sits over the views.
  const plan = studyPlan();
  if (plan) root.append(new Study(plan, store).el);
  return { store, reload };
}

function nextTheme(t: State["theme"]): State["theme"] {
  return t === "auto" ? "light" : t === "light" ? "dark" : "auto";
}

function applyTheme(t: State["theme"]): void {
  const el = document.documentElement;
  if (t === "auto") delete el.dataset.theme;
  else el.dataset.theme = t;
}

function vars(t: ThemeColors): string {
  const out = [
    `--bg:${t.bg}`,
    `--surface:${t.surface}`,
    `--fg:${t.fg}`,
    `--muted:${t.muted}`,
    `--region:${t.region}`,
    `--region-stroke:${t.regionStroke}`,
    `--edge:${t.edge}`,
    `--accent:${t.accent}`,
  ];
  for (const [k, v] of Object.entries(t.arch)) out.push(`--arch-${k}:${v}`);
  return out.join(";");
}

/** CSS custom properties from the palette, the single source of colour. */
export function themeCss(): string {
  return [
    `:root{${vars(THEMES.light)}}`,
    `:root[data-theme=dark]{${vars(THEMES.dark)};color-scheme:dark}`,
    `@media (prefers-color-scheme: dark){:root:not([data-theme=light]){${vars(THEMES.dark)};color-scheme:dark}}`,
    `@media print{:root,:root[data-theme]{${vars(THEMES.light)}}}`,
  ].join("\n");
}

function installTheme(): void {
  if (document.getElementById("rosetta-theme")) return;
  const st = document.createElement("style");
  st.id = "rosetta-theme";
  st.textContent = themeCss();
  document.head.append(st);
}

function safeGet(k: string): string | null {
  try {
    return localStorage.getItem(k);
  } catch {
    return null;
  }
}

function safeSet(k: string, v: string): void {
  try {
    localStorage.setItem(k, v);
  } catch {
    /* storage may be off */
  }
}

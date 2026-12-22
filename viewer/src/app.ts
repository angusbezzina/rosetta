// The app shell (E6.1): view switcher (Outline, Map, World), shared state,
// deep links through the URL hash, themes. The 3D World is loaded only when
// it opens, so the Map never needs WebGL.
import { PanelRight, PanelRightOpen, Printer, SlidersHorizontal } from "lucide";
import { capabilitiesMenu, envChoice, glossaryMenu, layersMenu, platformsMenu } from "./controls";
import { clear, h, s } from "./dom";
import { hatches, iconSvg } from "./ink";
import { scopeTrail } from "./inventory";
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
import { DEFAULTS, type State, Store, type Theme, type View, fromHash, toHash } from "./state";
import { button, checkbox, iconButton, popover, radios, segmented, tabs, toggle } from "./ui";

export interface AppOptions {
  /** Link to the illustrated software explorer when using the detailed Atlas. */
  explorer?: boolean;
  /** Load the 3D World; absent in single-file exports, which have no World. */
  world?: () => Promise<{ mount(model: Model, store: Store): ViewHandle; body?(model: Model, store: Store): ViewHandle }>;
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

/** A mounted view: the Map, the World or the Outline. */
export interface ViewHandle {
  el: Element;
  /** What the view lays over itself and keeps still, such as a title. */
  overlay?: Element;
  update(s: State, prev: State | null): void;
  /** Take a new model in place; without it the view is rebuilt. */
  reload?(model: Model, s: State): void;
  fitOverview?(): void;
  fitSelection?(id: string): void;
  destroy?(): void;
}

const VIEW_KEY = "rosetta.view";
const RAIL_KEY = "rosetta.details";
const KEYS_KEY = "rosetta.keys";
/** Listeners on the page that belong to the mounted app. */
let page: AbortController | null = null;
const LABELS: Record<View, string> = { map: "Map", world: "World", outline: "Outline", model: "3D Model" };

export function mount(root: HTMLElement, bundle: Bundle, opts: AppOptions): App {
  installTheme();
  page?.abort();
  page = new AbortController();
  const signal = page.signal;
  let model = new Model(bundle);
  const stored = opts.remember ? safeGet(VIEW_KEY) : null;
  const remembered = stored === "city" ? "world" : stored;
  const base: State = {
    ...DEFAULTS,
    view: (["map", "world", "outline", "model"] as const).find((v) => v === remembered) ?? bundle.view.default ?? "map",
    proj: bundle.view.projection ?? "logical",
  };
  // The 3D views load on demand; the Model also needs a body to draw.
  const has = (v: View) => (v === "world" ? !!opts.world : v === "model" ? !!opts.world && model.hasBody : true);
  if (!has(base.view)) base.view = "map";
  const initial = fromHash(location.hash, base);
  if (!has(initial.view)) initial.view = "map";
  const store = new Store(initial);
  const queue = opts.live ? new Queue(store, () => model, (preview) => showModel(preview)) : null;

  const views = (["outline", "map", "model", "world"] as const).filter(has);
  const nav = tabs(
    "View",
    views.map((v) => [v, LABELS[v]] as const),
    initial.view,
    (view) => store.set({ view }),
  );
  nav.root.classList.add("app");

  const search = new Search(model, store);
  const layers = layersMenu(() => model, store);
  const capabilities = capabilitiesMenu(() => model, store);
  const platforms = platformsMenu(() => model, store);
  const glossary = glossaryMenu(() => model, store);
  const tours = new Tours(() => model, store, !!opts.live);
  const st0 = store.get();
  const groupBy = segmented(
    "Group by",
    [
      ["logical", "Domain"],
      ["deployment", "Where it runs"],
      // Only a product whose source gives positions has a real shape.
      ...(model.hasBody ? [["body", "Real shape"] as const] : []),
    ],
    st0.proj,
    (proj) => store.set({ proj }),
    "choice choice-inline",
  );
  const edges = segmented(
    "Connections",
    [
      ["selection", "Of the selection"],
      ["all", "All"],
      ["none", "None"],
    ],
    st0.edges,
    (v) => store.set({ edges: v }),
    "choice",
    "Which connections the Map draws.",
  );
  const reach = segmented(
    "Reach",
    [
      ["both", "Both ways"],
      ["down", "Downstream"],
      ["up", "Upstream"],
    ],
    st0.blast,
    (blast) => store.set({ blast }),
    "choice",
    "From the selected part: what it depends on (downstream), what depends on it (upstream), or both.",
  );
  // A body with named poses can be drawn in each.
  const pose =
    model.poses.length > 0
      ? radios("Pose", [["", "As the file has it"], ...model.poses.map((p) => [p.id, p.name] as const)], st0.pose ?? "", (v) =>
          store.set({ pose: v || null, ...(store.get().view === "model" ? {} : { proj: "body" as const }) }),
        )
      : null;
  const env = envChoice(() => model, store);
  const sheet = segmented<Theme>(
    "Sheet",
    [
      ["auto", "As the system"],
      ["light", "Day"],
      ["dark", "Night"],
    ],
    st0.theme,
    (theme) => store.set({ theme }),
  );
  // Single-letter shortcuts can be switched off (WCAG 2.1.4).
  let keys = safeGet(KEYS_KEY) !== "off";
  const shortcuts = checkbox(["Single-key shortcuts ", h("span", { class: "muted small" }, "(/ o m d w i)")], keys, (on) => {
    keys = on;
    safeSet(KEYS_KEY, on ? "on" : "off");
  });
  const options = popover("Display", SlidersHorizontal, "options");
  options.body.append(edges.el, reach.el, ...(pose ? [pose.el] : []), env.el, sheet.el, shortcuts);

  let railOpen = !(opts.remember && safeGet(RAIL_KEY) === "closed");
  const rail = toggle(PanelRight, "Details", railOpen, (open) => setRail(open), "I");
  const header = h(
    "header",
    { class: "bar" },
    h("div", { class: "bar-lead" },
      opts.explorer ? h("a", { class: "back-explorer", href: location.pathname + location.hash }, "← Explorer") : null,
      h("h1", {}, bundle.product.name), nav.list),
    search.el,
    groupBy.el,
    h("div", { class: "bar-tools" }, options.el, glossary.el, queue?.button ?? null, iconButton(Printer, "Print", () => window.print()), rail.el),
  );
  // On phones the same grouping control lives in Display, leaving room
  // for search and the entry-point inventory.
  const narrow = window.matchMedia?.("(max-width: 760px)");
  const positionGrouping = () => {
    if (narrow?.matches) options.body.prepend(groupBy.el);
    else search.el.after(groupBy.el);
  };
  positionGrouping();
  narrow?.addEventListener("change", positionGrouping, { signal });
  const main = h("div", { id: "view", class: "viewport" }, ...views.map((v) => nav.panel(v)),
    h("footer", {}, legend((a) => model.archLabel(a), model.hasBody)));
  const panel = new Panel(model, store, !!opts.live, () => setRail(false, true));
  const peekWords = h("span", {});
  const peek = h("button", { type: "button", class: "peek", hidden: true, onclick: () => setRail(true, true) }, iconSvg(PanelRightOpen, 15), peekWords);
  const overview = button("Overview", () => {
    store.set({ sel: null, q: "", layers: {}, platforms: [], capability: null, env: null, tour: null, step: 0 });
    setRail(true, true);
    panel.el.scrollTop = 0;
    current?.handle.fitOverview?.();
  }, { class: "btn" });
  const trail = h("div", { class: "scope-path" });
  const scope = h("nav", { class: "scope", "aria-label": "Explore repository" },
    overview, platforms.el, capabilities.el, layers.el, tours.menu, trail);
  const body = h("div", { class: "body" }, h("main", { class: "main" }, scope, main, peek, tours.bar), panel.el);
  const announce = h("div", { class: "sr-only", "aria-live": "polite", id: "announce" });
  const setRail = (open: boolean, focus = false) => {
    railOpen = open;
    rail.set(open);
    body.dataset.details = open ? "open" : "closed";
    panel.el.hidden = !open;
    if (opts.remember) safeSet(RAIL_KEY, open ? "open" : "closed");
    showPeek(store.get());
    if (!focus) return;
    if (open) panel.el.focus();
    else rail.el.querySelector("button")?.focus();
  };
  // With the details folded away, the selection still says what it is.
  const showPeek = (st: State) => {
    const n = st.sel ? model.node(model.resolve(st.sel) ?? "") : undefined;
    peek.hidden = railOpen;
    peekWords.textContent = n ? `Details: ${n.name}` : "Details";
    peek.setAttribute("aria-label", n ? `Show details of ${n.name}` : "Show details");
  };
  clear(root);
  // Hatching patterns, shared by the Map and the legend.
  root.append(s("svg", { class: "ink-defs", width: 0, height: 0, "aria-hidden": "true" }, s("defs", {}, ...hatches())));
  nav.root.append(header, body, announce);
  root.append(nav.root);
  setRail(railOpen);

  let current: { view: View; handle: ViewHandle } | null = null;
  let loading = 0;
  const show = async (st: State) => {
    if (current?.view === st.view) return;
    if (current) clear(nav.panel(current.view));
    current?.handle.destroy?.();
    current = null;
    const pane = nav.panel(st.view);
    clear(pane);
    const ticket = ++loading;
    let handle: ViewHandle;
    if (st.view === "outline") handle = new OutlineView(model, store);
    else if (st.view === "world" && opts.world) {
      pane.append(h("p", { class: "muted loading" }, "Loading the World…"));
      const world = await opts.world();
      if (ticket !== loading) return;
      clear(pane);
      handle = world.mount(model, store);
    } else if (st.view === "model" && opts.world) {
      pane.append(h("p", { class: "muted loading" }, "Loading the 3D Model…"));
      const world = await opts.world();
      if (ticket !== loading) return;
      clear(pane);
      handle = world.body ? world.body(model, store) : new MapView(model, store);
    } else handle = new MapView(model, store);
    current = { view: st.view, handle };
    pane.append(handle.el);
    if (handle.overlay) pane.append(handle.overlay);
  };

  const refreshTrail = () => {
    platforms.el.hidden = !model.repository.software;
    trail.replaceChildren(scopeTrail(model, store, (id) => current?.handle.fitSelection?.(id)));
  };
  let restoring = false;
  const render = (st: State, prev: State | null) => {
    nav.set(st.view);
    groupBy.set(st.proj);
    edges.set(st.edges);
    reach.set(st.blast);
    pose?.set(st.pose ?? "");
    sheet.set(st.theme);
    applyTheme(st.theme);
    if (!prev || prev.view !== st.view) {
      if (opts.remember) safeSet(VIEW_KEY, st.view);
      void show(st).then(() => current?.handle.update(store.get(), null));
    } else current?.handle.update(st, prev);
    const scopeChanged = !prev || prev.proj !== st.proj || prev.env !== st.env ||
      st.layers !== prev.layers || st.platforms !== prev.platforms;
    if (scopeChanged || prev?.sel !== st.sel || prev?.tour !== st.tour || prev?.capability !== st.capability || prev?.view !== st.view) refreshTrail();
    if (!prev || prev.sel !== st.sel) {
      panel.update(st);
      panel.el.scrollTop = 0;
      showPeek(st);
      const n = st.sel ? model.node(model.resolve(st.sel) ?? "") : undefined;
      announce.textContent = n ? `Selected ${n.name}` : "";
    } else if (scopeChanged) panel.update(st);
    // Remembered preferences are local. Carry the actual view in a shared
    // link even when it matches this browser's preference.
    const hash = toHash(st, base, opts.remember);
    const back = header.querySelector<HTMLAnchorElement>(".back-explorer");
    if (back) back.href = location.pathname + toHash(st, DEFAULTS, true);
    if (hash !== location.hash && !restoring) {
      const url = hash || location.pathname + location.search;
      const typing = prev && prev.q !== st.q && prev.sel === st.sel;
      if (!prev || typing) history.replaceState(null, "", url);
      else history.pushState(null, "", url);
    }
  };
  store.subscribe(render);
  render(store.get(), null);

  const showModel = (next: Model) => {
    model = next;
    search.setModel(model);
    panel.setModel(model);
    const st = store.get();
    if (current?.handle.reload) current.handle.reload(model, st);
    else if (current) {
      // Rebuild the view in place.
      const v = current.view;
      clear(nav.panel(v));
      current.handle.destroy?.();
      current = null;
      void show({ ...st, view: v }).then(() => current?.handle.update(store.get(), null));
    }
    panel.update(st);
    showPeek(st);
    tours.refresh();
    env.refresh();
    layers.refresh();
    platforms.refresh();
    capabilities.refresh();
    refreshTrail();
    glossary.refresh();
  };

  const reload = (b: Bundle) => {
    showModel(new Model(b));
    void queue?.refresh();
  };

  const restore = () => {
    const next = fromHash(location.hash, base);
    if (!has(next.view)) next.view = "map";
    restoring = true;
    try {
      store.set(next);
    } finally {
      restoring = false;
    }
  };
  window.addEventListener("hashchange", restore, { signal });
  window.addEventListener("popstate", restore, { signal });
  document.addEventListener(
    "keydown",
    (ev) => {
      const t = ev.target as HTMLElement;
      if (!keys || t.closest?.("input, select, textarea") || ev.metaKey || ev.ctrlKey || ev.altKey) return;
      if (ev.key === "/") {
        ev.preventDefault();
        search.focus();
      } else if (ev.key === "m") store.set({ view: "map" });
      else if (ev.key === "o") store.set({ view: "outline" });
      else if (ev.key === "w" && has("world")) store.set({ view: "world" });
      else if (ev.key === "d" && has("model")) store.set({ view: "model" });
      else if (ev.key === "i") setRail(!railOpen, true);
    },
    { signal },
  );
  if (queue) root.append(queue.dialog);
  // A study session (E12.1): the panel sits over the views.
  const plan = studyPlan();
  if (plan) root.append(new Study(plan, store).el);
  return { store, reload };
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

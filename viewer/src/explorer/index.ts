// Default software viewer. The server and the offline file use this same entry.
import { ArrowUpRight, Box, ListTree, Map as MapIcon, Network, PackageOpen, PanelRightClose, PanelRightOpen, RotateCcw, Search as SearchIcon, Server, Workflow } from "lucide";
import { mount as mountAtlas, type App, type AppOptions } from "../app";
import { explorerMenus } from "./menus";
import { assistant } from "./assistant";
import { attachPaths } from "./paths";
import { wordmark } from "./brand";
import { resetDirectory } from "./directory";
import { h } from "../dom";
import { iconSvg } from "../ink";
import { Model, type Bundle } from "../model";
import { OutlineView } from "../outline";
import { Queue } from "../queue";
import { Search } from "../search";
import { DEFAULTS, fromHash, LENSES, Store, toHash, type Lens, type State } from "../state";
import { studyPlan } from "../study";
import { button } from "../ui";
import { drawMap, releaseMap } from "./map";
import { project, type Landmark, type Plan } from "./plan";
import { goTo, sidebar } from "./sidebar";

type Cutaway = typeof import("./cutaway");
type Options = AppOptions & { cutaway?: () => Promise<Pick<Cutaway, "mountCutaway">> };
let page: AbortController | undefined;

/** Match sidebar rows to aggregate arrows. A connection inside one
 * collapsed group highlights its label without inventing a self-loop. */
function traceConnections(main: HTMLElement, stage: HTMLElement, preview: HTMLElement, getPlan: () => Plan, getModel: () => Model) {
  const match = ".sheet-part, .cutaway-label, [data-relation], [data-landmark], .sheet-link, .cutaway-link, .sheet-verb, .cutaway-verbs g";
  let active: Element | null = null;
  const show = (target: Element | null, redraw = false) => {
    const item = target?.closest<HTMLElement | SVGElement>(match) ?? null;
    if (!redraw && active === item) return;
    active = item;
    stage.classList.toggle("tracing", !!item);
    const id = item?.dataset.landmark ?? item?.dataset.id;
    const ids = new Set([item?.dataset.from, item?.dataset.to, id]);
    // An overview arrow can stand for many calls. Name one real example
    // and make the remaining connections discoverable without a tooltip.
    let text = "";
    if (item && !id && !item.dataset.relation) {
      const { from, to, kind } = item.dataset;
      const edges = getPlan().edges.find(e => e.from === from && e.to === to && e.kind === kind)?.relations;
      if (edges?.length) {
        const m = getModel(), edge = edges[0];
        const name = (id: string) => m.node(id)?.name ?? m.envs.get(id)?.name ?? id;
        text = name(edge.from) + " " + edge.kind.replace(/_/g, " ") + " " + name(edge.to);
        if (edges.length > 1) text += " · " + (edges.length - 1) + " more";
      }
    }
    preview.textContent = text;
    for (const g of stage.querySelectorAll<SVGElement>("g[data-from][data-to]")) {
      const { from, to } = g.dataset;
      const traced = id ? id === from || id === to
        : item && item.dataset.from === from && item.dataset.to === to &&
          (!item.dataset.kind || !g.dataset.kind || item.dataset.kind === g.dataset.kind);
      g.classList.toggle("traced", !!traced);
      if (traced) {
        ids.add(from);
        ids.add(to);
      }
    }
    for (const b of stage.querySelectorAll<HTMLElement>("button[data-id]")) {
      b.classList.toggle("traced", ids.has(b.dataset.id));
    }
    for (const row of main.querySelectorAll<HTMLElement>("[data-landmark]")) {
      row.classList.toggle("traced", !!id && row.dataset.landmark === id);
    }
  };
  for (const event of ["pointerover", "focusin"]) {
    main.addEventListener(event, e => show(e.target as Element));
  }
  for (const event of ["pointerout", "focusout"]) {
    main.addEventListener(event, e => {
      const next = (e as PointerEvent | FocusEvent).relatedTarget;
      show(next instanceof Element ? next : null);
    });
  }
  return {
    clear: () => show(null),
    redraw: () => { if (active) show(active.isConnected ? active : null, true); },
  };
}

export function mountViewer(root: HTMLElement, bundle: Bundle, opts: Options): App {
  page?.abort();
  const software = !bundle.profiles?.length || bundle.profiles.some(p => p.id === "software");
  const study = studyPlan();
  const atlas = new URLSearchParams(location.search).has("atlas");
  const classic = !software || !!study || atlas || !!bundle.layouts.body;
  document.documentElement.toggleAttribute("data-explorer", !classic);
  if (classic) {
    if (opts.world && !document.getElementById("atlas-fonts")) {
      document.head.append(h("link", { id: "atlas-fonts", rel: "stylesheet", href: "atlas-fonts.css" }));
    }
    return mountAtlas(root, bundle, { ...opts, explorer: software && atlas && !study && !bundle.layouts.body });
  }
  page = new AbortController();
  const signal = page.signal;
  let model = new Model(bundle);
  const base = { ...DEFAULTS, proj: bundle.view.projection ?? "logical", view: bundle.view.default ?? "map" };
  function read() {
    const st = fromHash(location.hash, base);
    if (st.view === "model") st.view = "map";
    const stop = model.bundle.tours.find(t => t.id === st.tour)?.steps[st.step];
    if (stop && !st.sel && !st.group) st.sel = model.resolve(stop.target) ?? stop.target;
    return st;
  }
  const store = new Store(read());
  const search = new Search(model, store);
  const field = search.el.querySelector("input")!;
  field.placeholder = "Find on map";
  field.setAttribute("aria-label", "Find on map");
  field.setAttribute("aria-keyshortcuts", "/");
  search.el.append(h("kbd", { "aria-hidden": "true" }, "/"), iconSvg(SearchIcon, 16));
  const queue = opts.live ? new Queue(store, () => model, swap) : null;
  const projectName = h("span", { class: "ex-project" }, bundle.product.name);
  const open = h("a", { class: "ex-open", target: "_blank", rel: "noopener" }, "Open Atlas", iconSvg(ArrowUpRight, 15));
  const menus = explorerMenus(() => model, store, open, queue?.button);
  const brand = h("div", { class: "ex-identity" }, wordmark(), projectName,
    h("span", { class: opts.live ? "ex-pin live" : "ex-pin" }, opts.live ? "Live" : bundle.redacted ? "Redacted" : "Snapshot"));
  const viewButtons = ([
    ["map", "2D map", MapIcon], ["world", "3D cutaway", Box], ["outline", "Outline", ListTree],
  ] as const).map(([view, label, icon]) =>
    button([iconSvg(icon, 17), h("span", {}, label)], () => store.set({ view }), { "data-view": view, "aria-label": label }));
  const views = h("div", { role: "group", "aria-label": "View", class: "ex-switch" }, ...viewButtons);
  const drawing = h("div", { class: "ex-plane" });
  const solid = h("div", { class: "ex-plane", hidden: true });
  const table = h("div", { class: "ex-plane", hidden: true });
  const stage = h("div", { class: "ex-stage" }, drawing, solid, table);
  const hint = h("span", { role: "status", class: "ex-hint" });
  const preview = h("span", { class: "ex-preview", "aria-hidden": "true" });
  const legend = h("div", { class: "ex-legend" });
  const options = {
    structure: ["Structure", Network],
    flow: ["Data flow", Workflow],
    infrastructure: ["Infrastructure", Server],
    deployment: ["Deployment", PackageOpen],
  } as const;
  const choose = (lens: Lens) => {
    const { group, lens: current } = store.get();
    if (current === lens) return;
    store.set({ lens, group: group?.startsWith(":group:target:") ? null : group });
  };
  // The track and the named stops share one keyboard focus. Native range
  // input supports touch, dragging, Home/End and arrow keys.
  const slider = h("input", {
    id: "ex-lens", type: "range", min: 0, max: LENSES.length - 1, step: 1,
    "aria-label": "Architecture layer",
  });
  let sliding = false;
  slider.addEventListener("input", () => {
    if (LENSES[slider.valueAsNumber] !== store.get().lens) {
      choose(LENSES[slider.valueAsNumber]);
      sliding = true;
    }
  });
  for (const event of ["change", "blur", "pointercancel"]) slider.addEventListener(event, () => { sliding = false; });
  const stops = LENSES.map(lens => {
    const [label, icon] = options[lens];
    return button([iconSvg(icon, 16), label], () => choose(lens),
      { "data-lens": lens, tabindex: "-1" });
  });
  const lenses = h("div", { class: "ex-lenses" }, ...stops, slider);
  const side = h("aside", { id: "ex-sidebar", class: "ex-side", "aria-label": "Explore repository", tabindex: -1 });
  const toggleSide = button([], () => setSidebar(side.hidden), { class: "btn ex-sidebar-toggle", "aria-controls": side.id });
  const trigger = toggleSide.querySelector("button")!;
  function setSidebar(visible: boolean) {
    side.hidden = !visible;
    trigger.title = visible ? "Hide sidebar" : "Show sidebar";
    trigger.setAttribute("aria-label", trigger.title);
    trigger.setAttribute("aria-expanded", String(visible));
    trigger.replaceChildren(iconSvg(visible ? PanelRightClose : PanelRightOpen, 20), h("span", {}, "Sidebar"));
  }
  setSidebar(true);
  const header = h("header", { class: "ex-bar" }, brand, lenses,
    h("div", { class: "ex-tools" }, search.el, menus.more, toggleSide));
  let cutaway: ReturnType<Cutaway["mountCutaway"]> | undefined;
  let outline: OutlineView | undefined;
  let plan: Plan;
  let loading = false;
  let failure = false;
  const reset = button([iconSvg(RotateCcw, 17)], () => {
    cutaway?.reset();
    outline?.fitOverview();
  }, { class: "ex-reset", "aria-label": "Reset view", title: "Reset view" });
  const overview = button("Overview", () => {
    failure = false;
    resetDirectory(store);
    side.querySelector<HTMLButtonElement>(".ex-home #tab-parts")?.click();
    store.set({ ...DEFAULTS, view: store.get().view, proj: base.proj });
    cutaway?.reset();
    outline?.fitOverview();
  }, { class: "ex-overview" });
  const filters = h("nav", { class: "ex-filters", "aria-label": "Map options" }, overview, menus.filters);
  const toolbar = h("div", { class: "ex-toolbar" }, views, reset, filters);
  const surface = h("section", { class: "ex-map", "aria-label": "Repository map" }, toolbar, stage,
    h("div", { class: "ex-foot" }, preview, hint, legend));
  const ask = assistant(() => model, store, !!opts.live, signal);
  const main = h("main", {}, surface, side, ask.launcher);
  const syncPaths = attachPaths(stage, () => plan, store, () => model);
  const trace = traceConnections(main, stage, preview, () => plan, () => model);
  root.replaceChildren(h("div", { class: "explorer" }, header, main, ask.panel, queue?.dialog));

  function pick(id: string) {
    const st = store.get();
    if (id.startsWith(":group:")) {
      store.set({ group: st.group === id ? null : id, sel: null });
      return;
    }
    const t = model.bundle.tours.find(t => t.id === st.tour);
    if (t) {
      const index = t.steps.findIndex(step => model.resolve(step.target) === id);
      if (index !== -1) {
        goTo(model, store, t, model.resolve(t.steps[st.step]?.target ?? "") === id ? st.step : index);
        return;
      }
    }
    store.set({ sel: id, relation: null });
  }

  function fallback() {
    if (signal.aborted) return;
    failure = true;
    cutaway?.destroy();
    cutaway = undefined;
    solid.replaceChildren();
    store.set({ view: "map" });
  }

  async function startCutaway() {
    if (loading) return;
    loading = true;
    solid.replaceChildren(h("p", { class: "ex-empty", role: "status" }, "Opening 3D cutaway…"));
    try {
      const mod = await (opts.cutaway ? opts.cutaway() : import("./cutaway"));
      if (signal.aborted || store.get().view !== "world") return;
      solid.replaceChildren();
      cutaway = mod.mountCutaway(solid, pick, fallback);
      cutaway.update(plan);
    } catch {
      if (store.get().view === "world") fallback();
    } finally {
      loading = false;
    }
  }

  function display(st: State, prev: State | null) {
    const is3D = st.view === "world";
    drawing.hidden = st.view !== "map";
    table.hidden = st.view !== "outline";
    solid.hidden = !is3D;
    reset.hidden = st.view === "map";
    for (const b of views.querySelectorAll("button")) b.setAttribute("aria-pressed", String(b.dataset.view === st.view));
    if (prev?.view === "world" && !is3D) {
      cutaway?.destroy();
      cutaway = undefined;
      solid.replaceChildren();
    }
    if (prev?.view === "map" && drawing.hidden) {
      releaseMap(drawing);
      drawing.replaceChildren();
    }
    if (st.view === "map") {
      drawMap(drawing, plan, pick, trace.redraw);
      if (!plan.nodes.length) drawing.replaceChildren(h("p", { class: "ex-empty", role: "status" }, plan.empty));
    } else if (is3D) {
      failure = false;
      if (cutaway) cutaway.update(plan);
      else void startCutaway();
    } else {
      if (!outline) {
        outline = new OutlineView(model, store, () => plan, pick);
        table.replaceChildren(outline.el);
      } else if (!prev || prev.view !== "outline") outline.reload(model, st);
      else outline.update(st, prev);
    }
    const route = st.tour ? model.repository.routes.get(st.tour) : undefined;
    const canTrace = st.lens !== "structure" && plan.edges.length;
    hint.textContent = failure ? "3D unavailable. Your selection is on the 2D map." :
      canTrace && st.view !== "outline" ? (is3D ? "Drag to orbit · " : "") + "Select an arrow to see its sources" :
      is3D ? "Drag or use arrows to orbit · Home resets" : st.view === "outline" ? "Use the arrow keys to explore" :
      route && !route.edges.size && (st.lens === "flow" || st.lens === "structure") ? "Only numbered parts are on this path. Handoffs are unverified." :
      st.tour ? "Select a stop to inspect it" : plan.edges.length ? "Select a part to explore or an arrow to see its sources" : "Select a part or group to explore";
    legend.replaceChildren();
    if (st.view !== "outline") {
      const key = { structure: "Connection", flow: "Data flow", infrastructure: "Runs on", deployment: "Release path" };
      if (plan.edges.some(e => !e.conditional && !e.inferred)) legend.append(h("span", {}, key[st.lens]));
      if (plan.edges.some(e => e.inferred)) legend.append(h("span", { class: "dotted" }, "Inferred"));
      if (plan.edges.some(e => e.conditional)) legend.append(h("span", { class: "dashed" }, "Conditional"));
    }
  }

  let restoring = false;
  let parentGroup: Landmark | undefined;
  // Restore the reader's place after a detour to a part or connection.
  const positions = new Map<string, number>();
  const positionKey = (st: State) => toHash({ ...st, view: "map", q: "" });
  const render = (st: State, prev: State | null) => {
    const hash = toHash(st, base, true);
    const searchOnly = prev && prev.q !== st.q && toHash({ ...prev, q: st.q }) === toHash(st);
    const continuous = searchOnly || (prev && sliding && prev.lens !== st.lens);
    if (hash !== location.hash && !restoring) {
      if (!prev || continuous) history.replaceState(null, "", hash);
      else history.pushState(null, "", hash);
    }
    open.href = "?atlas=1" + toHash(st, DEFAULTS, true);
    if (searchOnly) return;
    slider.value = String(LENSES.indexOf(st.lens));
    slider.setAttribute("aria-valuetext", options[st.lens][0]);
    for (const b of lenses.querySelectorAll("button")) b.setAttribute("aria-pressed", String(b.dataset.lens === st.lens));
    trace.clear();
    if (!prev || !st.sel || st.tour || st.lens !== prev.lens || st.platforms !== prev.platforms || st.capability !== prev.capability) {
      parentGroup = undefined;
    } else if (st.sel !== prev.sel) {
      parentGroup = plan.nodes.find(n => n.id === prev.group && n.members.includes(st.sel!));
    }
    plan = project(model, st);
    syncPaths();
    const group = plan.nodes.find(n => n.id === st.group);

    const focused = document.activeElement;
    const wasInside = side.contains(focused);
    const fromFocusSwitch = focused?.closest(".ex-step-head");
    const mapFocus = focused instanceof HTMLElement && drawing.contains(focused) ? focused.dataset.id : null;
    display(st, prev);
    if (mapFocus) drawing.querySelector<HTMLElement>('[data-id="' + CSS.escape(st.sel ?? st.group ?? mapFocus) + '"]')?.focus({ preventScroll: true });
    if (prev && toHash({ ...prev, view: st.view }) === toHash(st)) return;
    if (prev) {
      positions.set(positionKey(prev), side.scrollTop);
      if (positions.size > 100) positions.delete(positions.keys().next().value!);
    }
    const inspect = side.querySelector("details.ex-evidence[open]");
    side.replaceChildren(sidebar(model, store, plan, group, parentGroup));
    if (inspect && prev && ((st.tour && prev.tour === st.tour) || (st.sel && prev.sel === st.sel))) side.querySelector("details.ex-evidence")?.setAttribute("open", "");
    side.scrollTop = positions.get(positionKey(st)) ?? 0;
    if (wasInside) {
      const target = focused?.closest(".ex-actions") && st.tour === prev?.tour ?
        side.querySelector<HTMLElement>(focused.matches(".ex-primary") ? ".ex-actions .ex-primary" : ".ex-actions button:not(:disabled)") : null;
      const mode = fromFocusSwitch && side.querySelector<HTMLElement>('.ex-step-head [aria-pressed="true"]');
      (mode || target || side.querySelector<HTMLElement>("h1"))?.focus({ preventScroll: true });
    }
  };

  function swap(next: Model) {
    model = next;
    projectName.textContent = model.bundle.product.name;
    search.setModel(model);
    menus.refresh();
    ask.reload();
    positions.clear();
    render(store.get(), null);
  }

  const restore = () => {
    restoring = true;
    try { store.set(read()); } finally { restoring = false; }
  };
  window.addEventListener("popstate", restore, { signal });
  window.addEventListener("hashchange", restore, { signal });
  signal.addEventListener("abort", () => {
    releaseMap(drawing);
    cutaway?.destroy();
  });
  document.addEventListener("keydown", ev => {
    if (ev.defaultPrevented || ev.altKey || ev.metaKey || ev.ctrlKey ||
      (ev.target as Element).closest?.("input, textarea, select, [role=treegrid], dialog, canvas, ui-popover-content, .ex-chat")) return;
    const st = store.get();
    const t = model.bundle.tours.find(t => t.id === st.tour);
    if (ev.key === "Escape" && st.relation) store.set({ relation: null });
    else if (ev.key === "Escape" && st.inspect && t) goTo(model, store, t, st.step);
    else if (ev.key === "Escape" && (st.sel || st.tour || st.group)) store.set({ sel: null, group: null, tour: null, step: 0 });
    else if (t && ev.key === "ArrowRight") goTo(model, store, t, st.step + 1);
    else if (t && ev.key === "ArrowLeft") goTo(model, store, t, st.step - 1);
    else if (ev.key === "m") store.set({ view: "map" });
    else if (ev.key === "w") store.set({ view: "world" });
    else if (ev.key === "o") store.set({ view: "outline" });
    else if (ev.key === "/") search.focus();
    else return;
    ev.preventDefault();
  }, { signal });
  store.subscribe(render);
  render(store.get(), null);
  return { store, reload(b) { swap(new Model(b)); void queue?.refresh(); } };
}

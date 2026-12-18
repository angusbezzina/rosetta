// The 2D Map (E6.2): flat SVG on the shared layout. Regions, cards with
// kind glyphs, the docks and gates on the edges, edges on demand, blast
// radius by hop, zoom and pan, keyboard navigation. Coordinates are layout
// lots; the SVG viewBox is the camera.
import { Minus, Plus } from "lucide";
import { clear, h, s } from "./dom";
import { arc, cartouche, footprints, icon, iconSvg, rose, ruled } from "./ink";
import { ENV_TEXT, activeLayers, envStatus, marks, partShown, layerOn, routeFor } from "./layers";
import { type Layout, type Model, type Placed, center } from "./model";
import { describeEdge, facts, isMovement, relationId } from "./repository";
import { iconFor } from "./palette";
import { type State, type Store, stageOf } from "./state";
import { routedEdge } from "./routing";
import { getViewport, setViewport } from "./viewport";

interface Camera {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Labels hide past this many lots across, so a big map stays legible. */
const FAR = 140;
const MARGIN = 2;
/** How wide a letter of the map's hand runs, in lots: narrower than the images' sans. */
const PER = 0.168;

export class MapView {
  readonly el: SVGSVGElement;
  /** What sits over the sheet and does not move with it: the title and the compass. */
  readonly overlay: HTMLElement;
  private readonly title: HTMLElement;
  private model: Model;
  private readonly store: Store;
  private readonly world: SVGGElement;
  private readonly regionsLayer: SVGGElement;
  private readonly edgesLayer: SVGGElement;
  /** Wing names, above the trails so none is walked over. */
  private readonly namesLayer: SVGGElement;
  /** What each walked trail is, above the rooms so it can be read. */
  private readonly trailNames: SVGGElement;
  private readonly partsLayer: SVGGElement;
  private readonly cards = new Map<string, SVGGElement>();
  /** Parts that have parts inside them, and every placed part by ID. */
  private open = new Set<string>();
  private byId = new Map<string, Placed>();
  private layout!: Layout;
  private cam: Camera = { x: 0, y: 0, w: 10, h: 10 };
  private proj: State["proj"] = "logical";
  private drag: { x: number; y: number; cam: Camera; part: string | null; moved: boolean } | null = null;

  constructor(model: Model, store: Store) {
    this.model = model;
    this.store = store;
    this.el = s("svg", {
      class: "map",
      role: "application",
      "aria-roledescription": "map",
      "aria-label": `Map of ${model.bundle.product.name}. Arrow keys move between parts, Enter opens details, plus and minus zoom, 0 fits.`,
      tabindex: 0,
      preserveAspectRatio: "xMidYMid meet",
    });
    const defs = s(
      "defs",
      {},
      s(
        "marker",
        {
          id: "arrow",
          viewBox: "0 0 10 10",
          refX: 9,
          refY: 5,
          markerWidth: 6,
          markerHeight: 6,
          orient: "auto-start-reverse",
        },
        s("path", { d: "M1 1.5L9 5L1 8.5", class: "arrowhead" }),
      ),
    );
    this.world = s("g", { class: "world" });
    this.regionsLayer = s("g", { class: "regions" });
    this.edgesLayer = s("g", { class: "edges", "aria-hidden": "true" });
    this.partsLayer = s("g", { class: "parts" });
    this.namesLayer = s("g", { class: "names", "aria-hidden": "true" });
    // Trails run under the rooms and the wing names, so no name is walked over.
    this.trailNames = s("g", { class: "trail-names", "aria-hidden": "true" });
    this.world.append(this.regionsLayer, this.edgesLayer, this.partsLayer, this.namesLayer, this.trailNames);
    this.el.append(defs, this.world);
    this.title = h("div", { class: "map-title" });
    const btn = (label: string, child: Node, act: () => void, cls: string) => {
      const b = h("button", { type: "button", class: cls, "aria-label": label, title: label, onclick: act });
      b.append(child);
      return b;
    };
    this.overlay = h(
      "div",
      { class: "map-furniture" },
      this.title,
      h(
        "div",
        { class: "compass", role: "group", "aria-label": "Zoom" },
        btn("Zoom out", iconSvg(Minus, 16), () => this.zoom(1.25), "compass-step"),
        btn("Fit the whole map", rose(), () => this.fit(), "compass-fit"),
        btn("Zoom in", iconSvg(Plus, 16), () => this.zoom(0.8), "compass-step"),
      ),
    );
    this.listen();
    const st = store.get();
    this.build(st);
    this.update(st, null);
    const sel = st.sel ? model.resolve(st.sel) : undefined;
    if (sel && partShown(model, st, sel)) this.reveal(sel);
  }

  /**
   * A live update (E8.3): redraw on the new layout without moving the
   * camera; cards that moved slide to their new place, new ones fade in.
   */
  reload(model: Model, st: State): void {
    const before = new Map(this.layout.parts.map((p) => [p.id, p.rect]));
    this.model = model;
    this.build(st, true);
    this.decorate(st);
    const reduce = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
    for (const [id, g] of this.cards) {
      const was = before.get(id);
      const now = this.layout.parts.find((p) => p.id === id)?.rect;
      if (!was) {
        g.classList.add("appear");
      } else if (now && !reduce && (was.x !== now.x || was.y !== now.y)) {
        // FLIP: start where it was, then glide to where it is.
        g.style.transform = `translate(${was.x - now.x}px, ${was.y - now.y}px)`;
        requestAnimationFrame(() => {
          g.classList.add("moving");
          g.style.transform = "";
        });
      }
    }
    this.update(st, null);
  }

  /** Draw regions and cards for the current projection. */
  private build(st: State, keepCamera = false): void {
    this.layout = this.model.layout(st.proj, st.pose);
    clear(this.regionsLayer);
    clear(this.partsLayer);
    clear(this.namesLayer);
    this.cards.clear();
    for (const r of this.layout.regions) {
      const nested = r.kind === "account" || r.kind === "region";
      const pad = r.kind === "docks" || r.kind === "gates" ? 0.2 : 0;
      const g = s("g", { class: `region region-${r.kind}`, "data-id": r.id });
      const [rx, ry, rw, rh] = [r.rect.x - pad, r.rect.y - pad, r.rect.w + 2 * pad, r.rect.h + 2 * pad];
      g.append(s("rect", { x: rx, y: ry, width: rw, height: rh }));
      // A wing's wall is ruled twice: a heavy line outside, a fine one within.
      if (pad === 0) {
        const out = nested ? 0 : 0.12;
        g.append(s("path", { class: "wall", d: ruled(rx - out, ry - out, rw + 2 * out, rh + 2 * out, r.id) }));
        if (!nested) g.append(s("path", { class: "wall inner", d: ruled(rx, ry, rw, rh, `${r.id}/in`) }));
      }
      this.namesLayer.append(
        s(
          "text",
          {
            x: r.rect.x + (nested ? 0.3 : 0.05),
            y: nested ? r.rect.y + 0.6 : r.rect.y - 0.4 - pad,
            class: `region-label region-label-${r.kind}`,
            "data-region": r.id,
          },
          r.kind === "district" ? this.model.domainName(r.label === "Unassigned" ? null : r.label) : r.label,
        ),
      );
      this.regionsLayer.append(g);
    }
    // A part with parts inside it is drawn first, so they sit on top of it.
    this.open = new Set(this.layout.parts.filter((p) => p.slot === "inside").map((p) => p.region));
    const depth = (p: Placed): number => {
      let d = 0;
      for (let at: Placed | undefined = p; at?.slot === "inside" && d < 40; d += 1) at = this.byId.get(at.region);
      return d;
    };
    this.byId = new Map(this.layout.parts.map((p) => [p.id, p]));
    // In a given layout parts overlap as the real things do: the largest go underneath.
    const given = !!this.layout.unit;
    const order = (a: Placed, b: Placed) => depth(a) - depth(b) || (given ? Number(a.kind === "joint") - Number(b.kind === "joint") || b.rect.w * b.rect.h - a.rect.w * a.rect.h : 0);
    for (const p of [...this.layout.parts].sort(order)) {
      if (this.model.hidden.has(p.id) || !this.model.node(p.id)) continue;
      const card = given ? this.outline(p) : this.card(p);
      this.cards.set(p.id, card);
      this.partsLayer.append(card);
    }
    if (given) this.regionsLayer.append(this.scaleBar());
    this.proj = st.proj;
    const by = st.proj === "body" ? "drawn in its real shape" : st.proj === "deployment" ? "drawn by where each part runs" : "drawn by domain";
    clear(this.title);
    if (!this.model.repository.software) this.title.append(cartouche(this.model.bundle.product.name, by));
    if (keepCamera) return;
    // Open where the World (or an earlier Map) was looking (E7.7).
    const v = getViewport(st.proj);
    if (v && v.w > 0) {
      const h = v.w * 0.62;
      this.cam = { x: v.cx - v.w / 2, y: v.cy - h / 2, w: v.w, h };
      this.apply();
    } else this.fit();
  }

  /**
   * A part of a given layout: its outline seen from the side, at its real
   * size. A root is the frame around its parts; a joint is a mark where
   * two links meet.
   */
  private outline(p: Placed): SVGGElement {
    const n = this.model.node(p.id);
    const name = n?.name ?? p.id;
    const { x, y, w, h } = p.rect;
    const root = p.slot !== "inside";
    const mark = p.archetype === "function";
    // A bone is a schematic: a bar between a part's joints, not its outline.
    const bone = (p.bones?.length ?? 0) > 0;
    const g = s("g", {
      class: `part given arch-${p.archetype}${root ? " root" : ""}${mark ? " mark" : ""}${bone ? " bone" : ""}`,
      "data-id": p.id,
      id: `part-${cssId(p.id)}`,
      role: "img",
      "aria-label": `${name}, ${this.model.archLabel(p.archetype).toLowerCase()}${bone ? "; drawn as a bar between its joints" : ""}`,
    });
    g.append(s("title", {}, `${name} (${p.id})`));
    if (mark) {
      g.append(s("circle", { class: "card", cx: x + w / 2, cy: y + h / 2, r: 0.28 }));
    } else if (p.outline && p.outline.length >= 3) {
      // The part's true outline: a tilted link looks tilted.
      g.append(s("polygon", { class: "card", points: p.outline.map(([px, py]) => `${px},${py}`).join(" ") }));
    } else {
      g.append(s("rect", { class: "card", x, y, width: w, height: h, rx: 0 }));
    }
    if (root) {
      g.append(s("text", { class: "label root-label", x, y: y - 0.3 }, name));
    } else if (!mark && w >= 3 && h >= 0.6) {
      g.append(s("text", { class: "label", x: x + w / 2, y: y + h / 2 + 0.12, "text-anchor": "middle" }, labelLines(name, w - 0.3, false)[0]));
    }
    return g;
  }

  /** A given layout is in real units: say how long a stretch of it is. */
  private scaleBar(): SVGGElement {
    const perLot = (this.layout as Layout & { perLot?: number }).perLot ?? 1;
    const len = [1000, 500, 200, 100, 50, 20, 10].find((l) => l / perLot <= 8) ?? 10;
    const b = this.layout.bounds;
    const y = b.y + b.h + 0.9;
    const g = s("g", { class: "scale-bar", "aria-hidden": "true" });
    g.append(s("path", { d: `M${b.x} ${y}h${len / perLot}` }), s("text", { x: b.x + len / perLot + 0.3, y: y + 0.12 }, `${len} ${this.layout.unit}`));
    return g;
  }

  private card(p: Placed): SVGGElement {
    const n = this.model.node(p.id);
    const name = n?.name ?? p.id;
    const { x, y, w, h } = p.rect;
    const inset = 0.08;
    const g = s("g", {
      class: `part arch-${p.archetype} slot-${p.slot}${this.open.has(p.id) ? " open" : ""}`,
      "data-id": p.id,
      id: `part-${cssId(p.id)}`,
      role: "img",
      "aria-label": `${name}, ${this.model.archLabel(p.archetype).toLowerCase()}`,
    });
    g.append(
      s("title", {}, `${name} (${p.id})`),
      s("rect", {
        class: "card",
        x: x + inset,
        y: y + inset,
        width: w - 2 * inset,
        height: h - 2 * inset,
      }),
      // Tone: hatching laid over the room when it is within reach.
      s("rect", { class: "tone", x: x + inset, y: y + inset, width: w - 2 * inset, height: h - 2 * inset, fill: "none" }),
      s("path", { class: "wall", d: ruled(x + inset, y + inset, w - 2 * inset, h - 2 * inset, p.id) }),
    );
    // Glyph: top-left, half a lot; label beside it on wide short cards,
    // below it on tall ones.
    // An open part keeps its glyph and name in its top border, clear of
    // what is inside it.
    const open = this.open.has(p.id);
    const gs = open ? 0.5 : h >= 2 ? 0.62 : 0.56;
    const gx = x + 0.26;
    const gy = y + (open ? 0.25 : h >= 2 ? 0.25 : (h - gs) / 2);
    g.append(icon(iconFor(n?.kind, p.archetype), gx, gy, gs));
    if (w >= 2) {
      const beside = h < 2 || open;
      const tx = beside ? gx + gs + 0.14 : x + 0.3;
      const room = beside ? x + w - tx - 0.1 : w - 0.5;
      const lines = labelLines(name, room, !beside, PER);
      const last = open ? y + 0.63 : beside ? y + h / 2 + 0.13 : y + h - 0.35;
      lines.forEach((line, i) => {
        g.append(s("text", { class: "label", x: tx, y: last - (lines.length - 1 - i) * 0.4 }, line));
      });
    }
    // A room too narrow for its name carries it beside the door, so no
    // room goes unnamed.
    if (w < 2) g.append(s("text", { class: "label beside", x: x + w + 0.18, y: y + h / 2 + 0.13 }, fit(name, 3.2, PER)));
    if (p.pinned) {
      g.append(s("circle", { class: "pin", cx: x + w - 0.3, cy: y + 0.3, r: 0.09 }));
    }
    return g;
  }

  /**
   * Paint layers and the environment on the cards (E9). Nothing here
   * changes a card's geometry: layers own channels, never positions.
   */
  private decorate(st: State): void {
    const stage = stageOf(this.model, st);
    // A region whose parts are all on hidden layers is hidden too (its
    // ground stays reserved, so nothing moves).
    const live = new Set<string>();
    const parent = new Map(this.layout.regions.map((r) => [r.id, r.parent ?? null]));
    for (const p of this.layout.parts) {
      if (!partShown(this.model, st, p.id)) continue;
      for (let r: string | null | undefined = p.region; r; r = parent.get(r)) live.add(r);
    }
    for (const g of this.regionsLayer.querySelectorAll<SVGGElement>(".region")) {
      const id = g.getAttribute("data-id") ?? "";
      const hasParts = this.layout.parts.some((p) => p.region === id) || this.layout.regions.some((r) => r.parent === id);
      g.classList.toggle("layer-off", hasParts && !live.has(id));
      for (const t of this.namesLayer.children) if (t.getAttribute("data-region") === id) t.classList.toggle("layer-off", hasParts && !live.has(id));
    }
    for (const [id, g] of this.cards) {
      const p = this.byId.get(id);
      if (!p) continue;
      g.classList.toggle("layer-off", !partShown(this.model, st, id));
      const m = marks(this.model, st, id);
      g.classList.toggle("tinted", !!m?.tint);
      if (m?.tint) g.style.setProperty("--tint", m.tint);
      g.classList.toggle("flagged", !!m?.outline);
      if (m?.outline) g.style.setProperty("--flag", m.outline);
      g.querySelector(".layer-badge")?.remove();
      g.querySelector(".layer-label")?.remove();
      const { x, y, w, h } = p.rect;
      if (m?.badge) {
        g.append(
          s(
            "g",
            { class: "layer-badge" },
            s("circle", { cx: x + w - 0.28, cy: y + 0.3, r: 0.22 }),
            s("text", { x: x + w - 0.28, y: y + 0.39 }, m.badge),
          ),
        );
      }
      if (m?.label) {
        // Keep software facts inside their card, clear of the next row.
        const inside = this.model.repository.software && !this.open.has(id);
        const room = w - 1.1;
        if (!inside || (h >= 2 && room >= 0.42)) {
          g.append(s("text", { class: "layer-label", x: x + (inside ? 0.97 : 0.12), y: y + (inside ? 0.78 : h + 0.32) },
            inside ? fit(m.label, room, 0.147) : m.label));
        }
      }
      const env = envStatus(this.model, id, stage);
      g.classList.toggle("env-absent", env === "absent");
      g.classList.toggle("env-only", env === "only");
      const n = this.model.node(id);
      const extra = [g.classList.contains("bone") ? "drawn as a bar between its joints" : "", m?.title, env !== "neutral" && stage ? ENV_TEXT[env](stage) : ""].filter(Boolean).join("; ");
      g.setAttribute("aria-label", `${n?.name ?? id}, ${this.model.archLabel(p.archetype).toLowerCase()}${extra ? `; ${extra}` : ""}`);
      g.querySelector("title")!.textContent = `${n?.name ?? id} (${id})${extra ? `\n${extra}` : ""}`;
    }
  }

  /** Apply selection, blast radius and edges. */
  update(st: State, prev: State | null): void {
    if (prev && prev.proj !== st.proj) this.build(st);
    // A new pose moves parts; the camera stays where the reader put it.
    else if (prev && prev.pose !== st.pose && st.proj === "body") this.build(st, true);
    if (!prev || prev.proj !== st.proj || prev.pose !== st.pose || prev.env !== st.env || prev.platforms !== st.platforms || JSON.stringify(prev.layers) !== JSON.stringify(st.layers)) this.decorate(st);
    const sel = st.sel ? this.model.resolve(st.sel) : undefined;
    const route = routeFor(this.model, st);
    const hops = sel && !route?.nodes.has(sel) ? this.model.blast(sel, st.blast) : null;
    this.el.classList.toggle("has-selection", !!sel);
    for (const [id, g] of this.cards) {
      const hop = hops?.get(id);
      g.classList.toggle("selected", id === sel);
      const onRoute = !!route?.nodes.has(id);
      g.classList.toggle("on-route", onRoute);
      g.classList.toggle("faded", !onRoute && id !== sel && (hops ? hop === undefined : !!route));
      for (const k of [1, 2, 3]) g.classList.toggle(`hop-${k}`, hop === k);
      g.querySelector(".tone")?.setAttribute("fill", hop === 1 || hop === 2 || hop === 3 ? `url(#hatch-${hop})` : "none");
    }
    this.drawEdges(st, sel);
    if (sel && prev && (prev.sel !== st.sel || prev.proj !== st.proj) && partShown(this.model, st, sel)) this.reveal(sel);
  }

  private drawEdges(st: State, sel: string | undefined): void {
    clear(this.edgesLayer);
    clear(this.trailNames);
    // A `lines` layer draws its own lines, whatever the edge mode.
    const layerLines = activeLayers(st).flatMap((l) => l.lines?.(this.model) ?? []);
    const shown = (id: string) => partShown(this.model, st, id);
    const route = routeFor(this.model, st);
    const drawn =
      st.edges === "none" || (route && st.edges === "selection" && (!sel || route.nodes.has(sel)))
        ? []
        : st.edges === "all"
          ? this.model.bundle.graph.edges.filter((e) => !this.model.isMembership(e.kind) && e.kind !== "owned_by" && e.kind !== "deploys_to")
          : sel
            ? [...this.model.flows(sel, "down"), ...this.model.flows(sel, "up")]
            : [];
    const seen = new Set<string>();
    const ordered = [...(route?.edges ?? []), ...drawn, ...layerLines];
    const edges = ordered.filter((e) => {
      const k = relationId(e);
      if (seen.has(k) || !shown(e.from) || !shown(e.to)) return false;
      if (e.layer && !layerOn(this.model, st, e.layer)) return false;
      if (this.model.repository.software && this.model.isFlow(e.kind) && !isMovement(this.model, e)) return false;
      seen.add(k);
      return true;
    });
    const byId = new Map(this.layout.parts.map((p) => [p.id, p]));
    const limit = 4000;
    // Labels that would overlap an earlier one are left off (the panel
    // lists every connection).
    const placedLabels: [number, number, number][] = [];
    const fits = (x: number, y: number, w: number) =>
      !placedLabels.some(([px, py, pw]) => Math.abs(px - x) < (pw + w) / 2 + 0.1 && Math.abs(py - y) < 0.38);
    for (const e of edges.slice(0, limit)) {
      const a = byId.get(e.from);
      const b = byId.get(e.to);
      if (!a || !b || a === b) continue;
      const [x1, y1] = anchor(a, b);
      const [x2, y2] = anchor(b, a);
      const inferred = (e.provenance ?? []).length > 0 && (e.provenance ?? []).every((p) => p.source === "inferred" || p.source === "agent");
      // The selection's own connections are always walked, even among all the others.
      const own = !!sel && (e.from === sel || e.to === sel);
      const onRoute = !!route?.edges.has(e);
      const routed = onRoute || (st.layers.flow && own) ? routedEdge(a, b, this.layout) : null;
      const walked = own && st.edges !== "none" && !onRoute && !st.layers.flow;
      const g = s("g", {
        "data-relation": relationId(e),
        class: `edge edge-${e.kind}${inferred ? " inferred" : ""}${onRoute ? " on-route" : walked ? " walked" : sel && !own ? " other" : ""}`,
      });
      const trail = arc(x1, y1, x2, y2);
      // The selection's connections are walked in footprints; with every
      // connection shown, each is a fine trail.
      g.append(s("path", { class: "trail", d: routed ?? trail.d, "marker-end": "url(#arrow)" }));
      if (walked) g.append(footprints(x1, y1, x2, y2));
      const conf = inferred ? Math.max(0, ...(e.provenance ?? []).map((p) => p.confidence ?? 0)) : 0;
      const verb = facts(e, "action")[0] || e.kind;
      const label = inferred && conf ? `${verb} ~${conf}%` : verb;
      g.append(s("title", {}, describeEdge(this.model, e)));
      if (!routed && (walked || onRoute || (st.layers.flow && own))) {
        const [mx, my] = trail.at(0.5);
        const lx = mx;
        const ly = my - 0.2;
        const lw = label.length * 0.15;
        const overlapsPart = this.layout.parts.some(({ rect: r }) =>
          lx + lw / 2 > r.x && lx - lw / 2 < r.x + r.w && ly + 0.1 > r.y && ly - 0.3 < r.y + r.h);
        if (!overlapsPart && Math.hypot(x2 - x1, y2 - y1) >= 2.2 && fits(lx, ly, lw)) {
          placedLabels.push([lx, ly, lw]);
          this.trailNames.append(s("text", { class: "edge-label", x: lx, y: ly }, label));
        }
      }
      this.edgesLayer.append(g);
    }
  }

  // ── camera ───────────────────────────────────────────────────────────────

  private apply(): void {
    const c = this.cam;
    this.el.setAttribute("viewBox", `${c.x} ${c.y} ${c.w} ${c.h}`);
    this.el.classList.toggle("far", c.w > FAR);
    setViewport({ cx: c.x + c.w / 2, cy: c.y + c.h / 2, w: c.w, proj: this.proj });
  }

  /** Fit the whole map. */
  fit(): void {
    const b = this.layout.bounds;
    this.cam = {
      x: b.x - MARGIN,
      y: b.y - MARGIN - 1,
      w: Math.max(b.w + 2 * MARGIN, 8),
      h: Math.max(b.h + 2 * MARGIN + 1, 6),
    };
    this.apply();
  }

  /** Zoom by `f` (< 1 zooms in) around a point in lots. */
  zoom(f: number, cx = this.cam.x + this.cam.w / 2, cy = this.cam.y + this.cam.h / 2): void {
    const b = this.layout.bounds;
    const maxW = Math.max(b.w, b.h) * 3 + 20;
    const w = clamp(this.cam.w * f, 4, maxW);
    const k = w / this.cam.w;
    this.cam = {
      x: cx - (cx - this.cam.x) * k,
      y: cy - (cy - this.cam.y) * k,
      w,
      h: this.cam.h * k,
    };
    this.apply();
  }

  fitOverview(): void {
    this.fit();
  }

  fitSelection(id: string): void {
    const p = this.byId.get(id);
    if (!p) return;
    const [cx, cy] = center(p);
    const w = Math.max(10, p.rect.w + 5);
    const h = Math.max(7, p.rect.h + 4);
    this.cam = { x: cx - w / 2, y: cy - h / 2, w, h };
    this.apply();
  }

  /** Bring a part into view, zooming in if the map is far out. */
  reveal(id: string): void {
    const p = this.layout.parts.find((q) => q.id === id);
    if (!p) return;
    const [cx, cy] = center(p);
    const inside = cx > this.cam.x && cx < this.cam.x + this.cam.w && cy > this.cam.y && cy < this.cam.y + this.cam.h;
    if (this.model.repository.software && window.matchMedia?.("(max-width: 760px)").matches) {
      this.fitSelection(id);
      return;
    }
    if (inside && this.cam.w <= FAR) return;
    const w = Math.min(this.cam.w, 40);
    const h = (this.cam.h / this.cam.w) * w;
    this.cam = { x: cx - w / 2, y: cy - h / 2, w, h };
    this.apply();
  }

  /** Map client coordinates to lots. */
  private toLots(clientX: number, clientY: number): [number, number] {
    const r = this.el.getBoundingClientRect();
    if (!r.width || !r.height) return [this.cam.x, this.cam.y];
    // preserveAspectRatio meet: one scale for both axes, centred.
    const scale = Math.min(r.width / this.cam.w, r.height / this.cam.h);
    const ox = (r.width - this.cam.w * scale) / 2;
    const oy = (r.height - this.cam.h * scale) / 2;
    return [this.cam.x + (clientX - r.left - ox) / scale, this.cam.y + (clientY - r.top - oy) / scale];
  }

  private listen(): void {
    this.el.addEventListener(
      "wheel",
      (ev) => {
        ev.preventDefault();
        const [x, y] = this.toLots(ev.clientX, ev.clientY);
        this.zoom(Math.exp(ev.deltaY * 0.0015), x, y);
      },
      { passive: false },
    );
    this.el.addEventListener("pointerdown", (ev) => {
      // Pointer capture retargets pointerup to the SVG. Keep the original
      // part so clicks and taps select it even with capture enabled.
      const part = (ev.target as Element).closest?.(".part")?.getAttribute("data-id") ?? null;
      this.drag = { part, x: ev.clientX, y: ev.clientY, cam: { ...this.cam }, moved: false };
      this.el.setPointerCapture?.(ev.pointerId);
    });
    this.el.addEventListener("pointermove", (ev) => {
      const d = this.drag;
      if (!d) return;
      const r = this.el.getBoundingClientRect();
      const scale = Math.min(r.width / d.cam.w, r.height / d.cam.h) || 1;
      const dx = (ev.clientX - d.x) / scale;
      const dy = (ev.clientY - d.y) / scale;
      if (Math.abs(ev.clientX - d.x) + Math.abs(ev.clientY - d.y) > 3) d.moved = true;
      this.cam = { ...d.cam, x: d.cam.x - dx, y: d.cam.y - dy };
      this.apply();
    });
    this.el.addEventListener("pointerup", (ev) => {
      const d = this.drag;
      this.drag = null;
      if (d?.moved) return;
      if (d) this.store.set({ sel: d.part });
    });
    this.el.addEventListener("dblclick", (ev) => {
      const [x, y] = this.toLots(ev.clientX, ev.clientY);
      this.zoom(0.5, x, y);
    });
    this.el.addEventListener("keydown", (ev) => this.key(ev));
  }

  private key(ev: KeyboardEvent): void {
    const st = this.store.get();
    const pan = this.cam.w * 0.1;
    const dirs: Record<string, [number, number]> = {
      ArrowLeft: [-1, 0],
      ArrowRight: [1, 0],
      ArrowUp: [0, -1],
      ArrowDown: [0, 1],
    };
    if (ev.key in dirs) {
      ev.preventDefault();
      const [dx, dy] = dirs[ev.key];
      const sel = st.sel ? this.model.resolve(st.sel) : undefined;
      const visible = this.layout.parts.filter((p) => partShown(this.model, st, p.id));
      if (ev.shiftKey || !sel || !partShown(this.model, st, sel)) {
        if (!ev.shiftKey) {
          // Start at the top-left part.
          const first = visible.sort((a, b) => a.rect.y - b.rect.y || a.rect.x - b.rect.x)[0];
          if (first) this.store.set({ sel: first.id });
          return;
        }
        this.cam = { ...this.cam, x: this.cam.x + dx * pan, y: this.cam.y + dy * pan };
        this.apply();
        return;
      }
      const next = nearest(visible, sel, dx, dy);
      if (next) this.store.set({ sel: next });
      return;
    }
    switch (ev.key) {
      case "+":
      case "=":
        this.zoom(0.8);
        break;
      case "-":
      case "_":
        this.zoom(1.25);
        break;
      case "0":
        this.fit();
        break;
      case "Escape":
        this.store.set({ sel: null });
        break;
      case "Enter":
        document.getElementById("panel")?.focus();
        break;
      default:
        return;
    }
    ev.preventDefault();
  }
}

/** Where an edge leaves a card towards another: the card's edge midpoint. */
function anchor(a: Placed, b: Placed): [number, number] {
  const [ax, ay] = center(a);
  const [bx, by] = center(b);
  const dx = bx - ax;
  const dy = by - ay;
  if (Math.abs(dx) * a.rect.h >= Math.abs(dy) * a.rect.w) {
    return [ax + Math.sign(dx) * (a.rect.w / 2 - 0.08), ay];
  }
  return [ax, ay + Math.sign(dy) * (a.rect.h / 2 - 0.08)];
}

/** The nearest part from `from` in a direction, preferring straight lines. */
export function nearest(parts: Placed[], from: string, dx: number, dy: number): string | null {
  const a = parts.find((p) => p.id === from);
  if (!a) return null;
  const [ax, ay] = center(a);
  let best: string | null = null;
  let bestScore = Number.POSITIVE_INFINITY;
  for (const p of parts) {
    if (p.id === from) continue;
    const [px, py] = center(p);
    const along = (px - ax) * dx + (py - ay) * dy;
    if (along <= 0) continue;
    const across = Math.abs((px - ax) * dy) + Math.abs((py - ay) * dx);
    const score = along + across * 2;
    if (score < bestScore) {
      bestScore = score;
      best = p.id;
    }
  }
  return best;
}

/**
 * Label lines for a card: one line, or two on tall cards, broken after a
 * separator where possible. Kept equal to `label_lines` in
 * crates/render/src/svg.rs.
 */
export function labelLines(text: string, room: number, tall: boolean, per = 0.18): string[] {
  const max = Math.max(1, Math.floor(room / per));
  const chars = [...text];
  if (chars.length <= max || !tall) return [fit(text, room, per)];
  // Break after a separator; a single long word is truncated instead.
  // A separator just past the line also works: it is dropped.
  let at = -1;
  for (let i = max; i >= Math.floor(max / 3); i--) {
    if ("-_ ./".includes(chars[i])) {
      at = i;
      break;
    }
  }
  if (at < 0) return [fit(text, room, per)];
  const first = chars.slice(0, Math.min(at + 1, max)).join("").trimEnd();
  const rest = chars.slice(at + 1).join("").trimStart();
  return [first, fit(rest, room, per)];
}

/** Truncate a label to fit `room` lots at the label font size. */
export function fit(text: string, room: number, per = 0.18): string {
  const max = Math.max(1, Math.floor(room / per));
  const chars = [...text];
  return chars.length <= max ? text : `${chars.slice(0, Math.max(1, max - 1)).join("")}…`;
}

function clamp(v: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, v));
}

export function cssId(id: string): string {
  return id.replace(/[^a-zA-Z0-9_-]/g, "_");
}

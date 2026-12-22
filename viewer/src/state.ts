// Shared state for every view (E6.1): one selection, one search, one set of
// layers, one environment, one tour position. The URL hash mirrors it, so
// any view can be linked to and reloads land in the same place.
import type { Projection } from "./model";

export type View = "map" | "world" | "outline" | "model";
export const LENSES = ["structure", "flow", "infrastructure", "deployment"] as const;
export type Lens = (typeof LENSES)[number];
export type EdgeMode = "selection" | "all" | "none";
export type Theme = "auto" | "light" | "dark";
export type Blast = "both" | "up" | "down";

export interface State {
  view: View;
  /** The selected part's ID. */
  sel: string | null;
  q: string;
  proj: Projection;
  edges: EdgeMode;
  blast: Blast;
  theme: Theme;
  /** Layers switched away from their default. */
  layers: Record<string, boolean>;
  /** Any supported target may match. Empty means all platforms. */
  platforms: string[];
  capability: string | null;
  /** Stage shown (`prod`, `staging`…); null for the default (production), `all` for every stage. */
  env: string | null;
  /** The named pose a body is drawn in (a variant ID); null for the file as written. */
  pose: string | null;
  tour: string | null;
  step: number;
  stepOnly: boolean;
  /** Inspect a stop itself without leaving the active journey. */
  inspect: boolean;
  /** Drill into one raw connection while preserving the originating selection. */
  relation: string | null;
  /** An overview group is distinct from a graph part. */
  group: string | null;
  /** The relationships to explore, independent of how the map is drawn. */
  lens: Lens;
}

export const DEFAULTS: State = {
  view: "map",
  sel: null,
  q: "",
  proj: "logical",
  edges: "selection",
  blast: "both",
  theme: "auto",
  layers: {},
  platforms: [],
  capability: null,
  env: null,
  pose: null,
  tour: null,
  step: 0,
  stepOnly: false,
  inspect: false,
  relation: null,
  group: null,
  lens: "structure",
};

const VIEWS: readonly View[] = ["map", "world", "outline", "model"];
const EDGES: readonly EdgeMode[] = ["selection", "all", "none"];
const THEMES: readonly Theme[] = ["auto", "light", "dark"];
const BLASTS: readonly Blast[] = ["both", "up", "down"];

function oneOf<T extends string>(v: string | null, allowed: readonly T[], d: T): T {
  return v !== null && (allowed as readonly string[]).includes(v) ? (v as T) : d;
}

/** Parse a URL hash (`#view=map&sel=svc:api`) over the defaults. */
export function fromHash(hash: string, base: State = DEFAULTS): State {
  const p = new URLSearchParams(hash.replace(/^#/, ""));
  const layers: Record<string, boolean> = {};
  for (const l of (p.get("layers") ?? "").split(",").filter(Boolean)) {
    if (l.startsWith("-")) layers[l.slice(1)] = false;
    else layers[l] = true;
  }
  const step = Number.parseInt(p.get("step") ?? "", 10);
  return {
    // Links made when the World was called the City still open it.
    view: oneOf(p.get("view") === "city" ? "world" : p.get("view"), VIEWS, base.view),
    sel: p.get("sel") ?? null,
    q: p.get("q") ?? "",
    proj: oneOf(p.get("proj"), ["logical", "deployment", "body"] as const, base.proj),
    edges: oneOf(p.get("edges"), EDGES, base.edges),
    blast: oneOf(p.get("blast"), BLASTS, base.blast),
    theme: oneOf(p.get("theme"), THEMES, base.theme),
    layers,
    platforms: [...new Set((p.get("platforms") ?? "").split(",").map((v) => v.trim().toLowerCase()).filter(Boolean))].sort(),
    capability: p.get("capability") || null,
    env: p.get("env") ?? null,
    pose: p.get("pose") ?? null,
    tour: p.get("tour") ?? null,
    step: Number.isFinite(step) && step >= 0 ? step : 0,
    stepOnly: !!p.get("tour") && p.get("focus") === "step",
    inspect: !!p.get("tour") && p.get("inspect") === "1",
    relation: p.get("relation") || null,
    group: p.has("sel") ? null : p.get("group"),
    lens: oneOf(p.get("lens"), LENSES, base.lens),
  };
}

/** The hash for a state; defaults are left out to keep links short. */
export function toHash(s: State, base: State = DEFAULTS, includeView = false): string {
  const p = new URLSearchParams();
  if (includeView || s.view !== base.view) p.set("view", s.view);
  if (s.sel) p.set("sel", s.sel);
  else if (s.group) p.set("group", s.group);
  if (s.lens !== base.lens) p.set("lens", s.lens);
  if (s.q) p.set("q", s.q);
  if (s.proj !== base.proj) p.set("proj", s.proj);
  if (s.edges !== base.edges) p.set("edges", s.edges);
  if (s.blast !== base.blast) p.set("blast", s.blast);
  if (s.theme !== base.theme) p.set("theme", s.theme);
  const layers = Object.entries(s.layers)
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([k, v]) => (v ? k : `-${k}`));
  if (layers.length) p.set("layers", layers.join(","));
  if (s.platforms.length) p.set("platforms", [...s.platforms].sort().join(","));
  if (s.capability) p.set("capability", s.capability);
  if (s.env) p.set("env", s.env);
  if (s.pose) p.set("pose", s.pose);
  if (s.relation) p.set("relation", s.relation);
  if (s.tour) {
    if (s.stepOnly) p.set("focus", "step");
    if (s.inspect) p.set("inspect", "1");
    p.set("tour", s.tour);
    if (s.step) p.set("step", String(s.step));
  }
  const out = p.toString().replace(/%3A/g, ":").replace(/%2C/g, ",");
  return out ? `#${out}` : "";
}

export type Listener = (s: State, prev: State) => void;

/** A tiny observable store. */
export class Store {
  private s: State;
  private readonly listeners = new Set<Listener>();

  constructor(initial: State) {
    this.s = initial;
  }

  get(): State {
    return this.s;
  }

  set(patch: Partial<State>): void {
    const prev = this.s;
    const next = { ...prev, ...patch };
    if (next.sel) next.group = null;
    if (!next.tour) {
      next.inspect = next.stepOnly = false;
      next.step = 0;
    }
    if (!("relation" in patch) && (["sel", "group", "tour", "step", "lens", "platforms", "capability", "env", "layers"] as const)
      .some(k => k in patch && patch[k] !== prev[k])) next.relation = null;
    if (sameState(prev, next)) return;
    this.s = next;
    for (const l of this.listeners) l(next, prev);
  }

  subscribe(l: Listener): () => void {
    this.listeners.add(l);
    return () => this.listeners.delete(l);
  }
}

function sameState(a: State, b: State): boolean {
  return toHash(a) === toHash(b) && a.q === b.q;
}

/** Infrastructure includes unstaged targets and every provider until scoped. */
export function stageOf(m: import("./model").Model, st: State): string | null {
  if (st.env === "all" || (!st.env && st.lens === "infrastructure")) return null;
  if (st.env) return st.env;
  return defaultStageOf(m);
}

function defaultStageOf(m: import("./model").Model): string | null {
  const prod = ["prod", "production", "live"];
  const all = m.environments.map((e) => e.stage).filter((s): s is string => !!s);
  return all.find((s) => prod.includes(s)) ?? null;
}

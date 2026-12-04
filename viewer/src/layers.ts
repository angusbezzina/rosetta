// Layers (E9.1, E9.2): switchable information on the same structure. A
// layer never moves a box; it only paints through one visual channel, and
// each channel has one owner at a time, so two layers never fight over the
// same ink. Every layer has a legend and an Outline column, and the same
// layers paint the Map and the City.
//
// Graph layers are different: parts the extractors put on a layer (such
// as `delivery`) are shown or hidden as a whole. Their places stay
// reserved, so hiding them moves nothing either.
import type { Edge } from "./generated/bundle";
import type { Model } from "./model";
import type { State } from "./state";

/** The visual channels a layer can own. */
export type Channel = "tint" | "badge" | "outline" | "label" | "lines";

/** What a layer paints on one part. */
export interface Mark {
  tint?: string;
  badge?: string;
  outline?: string;
  label?: string;
  /** Plain words for screen readers and tooltips. */
  title: string;
}

export interface LegendEntry {
  colour?: string;
  symbol?: string;
  text: string;
}

export interface InfoLayer {
  id: string;
  label: string;
  channel: Channel;
  legend(m: Model): LegendEntry[];
  /** The part's mark, or null when the layer says nothing about it. */
  mark(m: Model, id: string): Mark | null;
  /** The part's value as text, for the Outline column. */
  text(m: Model, id: string): string;
  /** Extra lines to draw, for the `lines` channel. */
  lines?(m: Model): Edge[];
}

/** Colour-blind-safe categorical colours (Okabe-Ito), for tints. */
export const CATEGORY = ["#e69f00", "#56b4e9", "#009e73", "#cc79a7", "#d55e00", "#0072b2", "#f0e442", "#999999"];

/** A stable colour for a category value. */
export function categoryColour(value: string, values: string[]): string {
  const i = [...new Set(values)].sort().indexOf(value);
  return CATEGORY[(i < 0 ? 0 : i) % CATEGORY.length];
}

function providers(m: Model): string[] {
  return [...new Set(m.bundle.graph.environments?.map((e) => e.provider ?? e.id) ?? [])].sort();
}

function providerOf(m: Model, id: string): string | null {
  return m.hosts(id).map((e) => e.provider ?? e.id)[0] ?? null;
}

function ownersOf(m: Model, id: string): string[] {
  const n = m.node(id);
  const viaEdges = (m.out.get(id) ?? []).filter((e) => e.kind === "owned_by").map((e) => m.node(e.to)?.name ?? e.to);
  if (viaEdges.length) return viaEdges;
  const d = m.bundle.domains.find((x) => x.id === n?.domain);
  return d?.owners ?? [];
}

type Coverage = "accepted" | "proposed" | "stale" | "none";

function coverage(m: Model, id: string): Coverage {
  const whys = m.notesFor(id).filter((n) => n.kind === "why" || n.kind === "decision");
  if (!whys.length) return "none";
  if (whys.some((n) => n.stale?.length)) return "stale";
  if (whys.every((n) => n.status === "proposed")) return "proposed";
  return "accepted";
}

const COVERAGE: Record<Coverage, { symbol: string; text: string }> = {
  accepted: { symbol: "✓", text: "has an accepted reason" },
  proposed: { symbol: "?", text: "reason proposed, awaiting review" },
  stale: { symbol: "!", text: "reason may be stale" },
  none: { symbol: "∅", text: "no reason recorded" },
};

export const INFO_LAYERS: readonly InfoLayer[] = [
  {
    id: "hosting",
    label: "Hosting",
    channel: "tint",
    legend: (m) => [...providers(m).map((p) => ({ colour: categoryColour(p, providers(m)), text: p })), { text: "Untinted: no hosting found" }],
    mark: (m, id) => {
      const p = providerOf(m, id);
      return p ? { tint: categoryColour(p, providers(m)), title: `runs on or released through ${p}` } : null;
    },
    text: (m, id) => m.hosts(id).map((e) => [e.provider, e.stage, e.region].filter(Boolean).join(" ")).join(", "),
  },
  {
    id: "owners",
    label: "Ownership",
    channel: "tint",
    legend: (m) => {
      const all = [...new Set(m.bundle.graph.nodes.flatMap((n) => ownersOf(m, n.id)))].sort();
      return [...all.map((o) => ({ colour: categoryColour(o, all), text: o })), { text: "Untinted: no owner recorded" }];
    },
    mark: (m, id) => {
      const o = ownersOf(m, id)[0];
      if (!o) return null;
      const all = [...new Set(m.bundle.graph.nodes.flatMap((n) => ownersOf(m, n.id)))];
      return { tint: categoryColour(o, all), title: `owned by ${o}` };
    },
    text: (m, id) => ownersOf(m, id).join(", "),
  },
  {
    id: "why",
    label: "Why coverage",
    channel: "badge",
    legend: () => (Object.values(COVERAGE) as { symbol: string; text: string }[]).map((c) => ({ symbol: c.symbol, text: c.text })),
    mark: (m, id) => {
      const c = COVERAGE[coverage(m, id)];
      return { badge: c.symbol, title: c.text };
    },
    text: (m, id) => COVERAGE[coverage(m, id)].text,
  },
  {
    id: "checks",
    label: "Failing checks",
    channel: "outline",
    legend: () => [
      { colour: "#cf222e", text: "an error from rosetta check" },
      { colour: "#9a6700", text: "a warning" },
    ],
    mark: (m, id) => {
      const f = (m.bundle.findings ?? []).filter((x) => x.parts?.includes(id));
      if (!f.length) return null;
      const error = f.some((x) => x.severity === "error");
      return { outline: error ? "#cf222e" : "#9a6700", title: f.map((x) => `${x.rule}: ${x.message}`).join("; ") };
    },
    text: (m, id) =>
      (m.bundle.findings ?? [])
        .filter((x) => x.parts?.includes(id))
        .map((x) => `${x.severity === "error" ? "error" : "warning"} ${x.rule}`)
        .join(", "),
  },
  {
    id: "glossary",
    label: "Glossary terms",
    channel: "label",
    legend: () => [{ symbol: "“”", text: "project terms that name or live in the part" }],
    mark: (m, id) => {
      const terms = m.bundle.terms.filter((t) => t.refs?.includes(id)).map((t) => t.term);
      return terms.length ? { label: terms.join(", "), title: `terms: ${terms.join(", ")}` } : null;
    },
    text: (m, id) =>
      m.bundle.terms
        .filter((t) => t.refs?.includes(id))
        .map((t) => t.term)
        .join(", "),
  },
  {
    id: "flow",
    label: "Data flow",
    channel: "lines",
    legend: () => [{ symbol: "→", text: "reads, writes, publishes and consumes between parts" }],
    mark: () => null,
    lines: (m) => m.bundle.graph.edges.filter((e) => ["reads", "writes", "publishes", "consumes"].includes(e.kind)),
    text: (m, id) => {
      const out = (m.out.get(id) ?? []).filter((e) => ["writes", "publishes"].includes(e.kind)).length;
      const inn = (m.out.get(id) ?? []).filter((e) => ["reads", "consumes"].includes(e.kind)).length;
      return out || inn ? `${inn} in, ${out} out` : "";
    },
  },
];

export function infoLayer(id: string): InfoLayer | undefined {
  return INFO_LAYERS.find((l) => l.id === id);
}

/** Information layers switched on, at most one per channel. */
export function activeLayers(st: State): InfoLayer[] {
  const seen = new Set<Channel>();
  const out: InfoLayer[] = [];
  for (const l of INFO_LAYERS) {
    if (!st.layers[l.id] || seen.has(l.channel)) continue;
    seen.add(l.channel);
    out.push(l);
  }
  return out;
}

/** Turn a layer on or off; turning one on takes its channel from any other. */
export function toggle(st: State, id: string, on: boolean): Record<string, boolean> {
  const next = { ...st.layers };
  const l = infoLayer(id);
  if (on && l) {
    for (const o of INFO_LAYERS) if (o.channel === l.channel && o.id !== id) delete next[o.id];
  }
  if (on) next[id] = true;
  else if (l) delete next[id];
  else next[id] = false;
  return next;
}

/** The graph layers present (such as `delivery`). */
export function graphLayers(m: Model): string[] {
  return [...new Set(m.bundle.graph.nodes.map((n) => n.layer).filter((x): x is string => !!x))].sort();
}

/** Whether a graph layer is shown: the view's choice, else the overlay's default (off). */
export function layerOn(m: Model, st: State, layer: string): boolean {
  return st.layers[layer] ?? m.bundle.view.layers[layer] ?? false;
}

/** Whether a part is shown, given its graph layer. */
export function partShown(m: Model, st: State, id: string): boolean {
  const layer = m.node(id)?.layer;
  return !layer || layerOn(m, st, layer);
}

/** Every mark on a part from the active layers, merged (one per channel). */
export function marks(m: Model, st: State, id: string): Mark | null {
  const all = activeLayers(st)
    .map((l) => l.mark(m, id))
    .filter((x): x is Mark => x !== null);
  if (!all.length) return null;
  return all.reduce((a, b) => ({ ...a, ...b, title: [a.title, b.title].filter(Boolean).join("; ") }));
}

// ── environments (E9.3) ─────────────────────────────────────────────────────

const PROD = ["prod", "production", "live"];

/** Stages present, production first. */
export function stages(m: Model): string[] {
  const all = [...new Set((m.bundle.graph.environments ?? []).map((e) => e.stage).filter((s): s is string => !!s))];
  return all.sort((a, b) => Number(PROD.includes(b)) - Number(PROD.includes(a)) || a.localeCompare(b));
}

/** The stage shown when none is chosen: production, if there is one. */
export function defaultStage(m: Model): string | null {
  return stages(m).find((s) => PROD.includes(s)) ?? null;
}

export type EnvStatus = "in" | "absent" | "only" | "neutral";

/**
 * How a part stands in a stage, compared with production: running there,
 * absent (it runs elsewhere but not here), only here (not in production),
 * or neutral (no stage known for it).
 */
export function envStatus(m: Model, id: string, stage: string | null): EnvStatus {
  if (!stage) return "neutral";
  const st = new Set(m.hosts(id).map((e) => e.stage).filter((s): s is string => !!s));
  if (!st.size) return "neutral";
  if (!st.has(stage)) return "absent";
  const prod = defaultStage(m);
  if (prod && stage !== prod && !st.has(prod)) return "only";
  return "in";
}

export const ENV_TEXT: Record<EnvStatus, (s: string) => string> = {
  in: (s) => `runs in ${s}`,
  absent: (s) => `not in ${s}`,
  only: (s) => `only in ${s}`,
  neutral: () => "",
};

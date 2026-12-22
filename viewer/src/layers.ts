// Layers (E9.1, E9.2): switchable information on the same structure. A
// layer never moves a box; it combines descriptions and keeps
// exclusive channels such as tint with a single owner. Every layer has a legend and an Outline column, and the same
// layers paint the Map and the World.
//
// Graph layers are different: parts the extractors put on a layer (such
// as `delivery`) are shown or hidden as a whole. Their places stay
// reserved, so hiding them moves nothing either.
import type { Edge } from "./generated/bundle";
import type { Model } from "./model";
import { stageOf, type State } from "./state";
import { basis, describeEdge, facts, hasEvidence, isMovement, platformName, type Part } from "./repository";

/** The visual channels a layer can own. */
export type Channel = "tint" | "badge" | "outline" | "label" | "lines" | "detail";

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
  mark(m: Model, id: string, st?: State): Mark | null;
  /** The part's value as text, for the Outline column. */
  text(m: Model, id: string, st?: State): string;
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
  return [...new Set(m.environments.filter((e) => e.axis === "stage").map((e) => e.provider ?? e.id))].sort();
}

function providerOf(m: Model, id: string): string | null {
  return m.hosts(id).filter((e) => e.axis === "stage").map((e) => e.provider ?? e.id)[0] ?? null;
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

// Several facts can be read together. Cards carry short labels, while the
// Outline, accessible name and details panel keep the complete descriptions.
type Fact = (m: Model, p: Part, st?: State) => string;

function detail(id: string, label: string, description: string, fact: Fact): InfoLayer {
  const text = (m: Model, key: string, st?: State) => {
    const p = m.repository.parts.get(key);
    return p && m.repository.software ? fact(m, p, st) : "";
  };
  return {
    id, label, channel: "detail", text,
    legend: () => [{ text: description }],
    mark(m, key, st) {
      const value = text(m, key, st);
      return value ? { label: value.split(" · ")[0], title: `${label}: ${value}` } : null;
    },
  };
}

function linked(m: Model, id: string): Edge[] {
  return [...(m.out.get(id) ?? []), ...(m.in.get(id) ?? [])];
}

function movements(m: Model, id: string): Edge[] {
  return linked(m, id).filter((e) => isMovement(m, e));
}

export function platformText(p: Part): string {
  const n = p.node;
  const targets = p.platforms.map(platformName).join(", ");
  const factsHere = ["surface", "host", "adapter", "shared"].flatMap((k) => facts(n, k).map((v) => `${v} (${k})`));
  return [targets || (p.group === "Products & entry points" ? "Target unknown" : ""), ...factsHere].filter(Boolean).join(" · ");
}

export function capabilityText(m: Model, p: Part): string {
  const n = p.node;
  const explicit = facts(n, "capability");
  const state = facts(n, "availability")[0];
  const status = state === "available" && !hasEvidence(n, m) ? "unknown · evidence missing" : state;
  const claims = explicit.map((name) => [name, status ?? "unknown", ...facts(n, "reason")].join(" · "));
  for (const tour of p.starts) {
    const partial = m.repository.routes.get(tour.id)?.partial;
    claims.push(`${tour.title} · ${partial ? "partial tour" : "guided tour"}`);
  }
  if (!claims.length && p.group === "Products & entry points") {
    claims.push([status ?? "No capability recorded", ...facts(n, "reason")].join(" · "));
  }
  return claims.join(" / ");
}

function providersFor(m: Model, p: Part, st?: State): string {
  const stage = st && stageOf(m, st);
  const lines = (m.out.get(p.node.id) ?? []).flatMap((edge) => {
    const host = m.envs.get(edge.to);
    if (!host || host.axis !== "stage" || edge.kind !== "runs_on") return [];
    if (stage && stage !== host.stage) return [];
    return [[host.provider ?? host.name, host.stage, host.region,
      ...facts(p.node, "scope"), ...facts(edge, "condition", "status"), basis(m, edge)].filter(Boolean).join(" · ")];
  });
  if (!lines.length && p.group === "Compute") return stage ? `Unresolved in ${stage}` : "Hosting unresolved";
  return lines.sort().join(" / ");
}

function distribution(m: Model, p: Part): string {
  const n = p.node;
  const edges = linked(m, n.id).filter((e) => e.kind === "ships_to" || e.kind === "deploys_to" || e.layer === "delivery");
  return [
    ...(n.layer === "delivery" ? ["Delivery tooling"] : []),
    ...facts(n, "build", "packaging", "generated_client"),
    ...edges.map((e) => describeEdge(m, e)),
  ].join(" · ");
}

const QUESTIONS: readonly InfoLayer[] = [
  detail("platforms", "Platforms", "Declared targets and hosts. An unknown target has no platform declaration.", (_, p) => platformText(p)),
  detail("capabilities", "Capabilities", "Entry points with recorded actions or tours. A partial tour has gaps.", capabilityText),
  {
    id: "flow",
    label: "Data flow",
    channel: "lines",
    legend: () => [
      { symbol: "→", text: "Caller to target, including readers to stores. Dots mean inferred." },
      { symbol: "⇢", text: "Dashes show publish and consume. Missing evidence leaves a gap." },
    ],
    mark: () => null,
    lines: (m) => [...m.repository.relations.values()].filter((e) => isMovement(m, e)),
    text: (m, id) => movements(m, id).map((e) => describeEdge(m, e)).sort().join(" / "),
  },
  detail("compute", "Compute", "Service roles, worker processes and their implementation.", (_, p) => {
    if (p.group !== "Compute" && !p.roles.length) return "";
    return [p.roles.join(", ") || p.node.kind, ...facts(p.node, "runtime", "executable", "technologies", "scope")].join(" · ");
  }),
  detail("records", "Records & storage", "Storage roles, backing and evidenced access. A write alone does not establish a commit.", (m, p) => {
    if (p.group !== "Records & storage") return "";
    const n = p.node;
    const access = movements(m, n.id).map((e) => describeEdge(m, e)).sort();
    return [facts(n, "storage")[0] ?? n.kind.replace(/_/g, " "), ...facts(n, "backing", "purpose", "persistence"), ...access].join(" · ");
  }),
  detail("integrations", "Integrated services", "Provider purpose and direction. A dependency or configuration alone cannot prove use.", (m, p) => {
    if (p.group !== "Integrated services") return "";
    const n = p.node;
    const use = movements(m, n.id).map((e) => describeEdge(m, e)).sort();
    return [facts(n, "purpose", "category")[0] ?? "Purpose unknown", basis(m, n), ...(use.length ? use : ["No supported calls"])].join(" · ");
  }),
  detail("infrastructure", "Infrastructure", "Hosting declarations for the selected environment. Activity needs observation.", providersFor),
  detail("deployment", "Deployment", "Build and release channels. Delivery parts follow this layer unless separately overridden.", distribution),
];

export const INFO_LAYERS: readonly InfoLayer[] = [
  ...QUESTIONS,
  {
    id: "hosting",
    label: "Hosting",
    channel: "tint",
    legend: (m) => [...providers(m).map((p) => ({ colour: categoryColour(p, providers(m)), text: p })), { text: "Untinted: no hosting found" }],
    mark: (m, id) => {
      const p = providerOf(m, id);
      return p ? { tint: categoryColour(p, providers(m)), title: `hosting on ${p}` } : null;
    },
    text: (m, id) => m.hosts(id).filter((e) => e.axis === "stage").map((e) => [e.provider, e.stage, e.region].filter(Boolean).join(" ")).join(", "),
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
];

export function infoLayer(id: string): InfoLayer | undefined {
  return INFO_LAYERS.find((l) => l.id === id);
}

/** Information layers switched on, at most one per channel. */
export function activeLayers(st: State): InfoLayer[] {
  const seen = new Set<Channel>();
  const out: InfoLayer[] = [];
  for (const l of INFO_LAYERS) {
    if (!st.layers[l.id] || (l.channel !== "detail" && seen.has(l.channel))) continue;
    seen.add(l.channel);
    out.push(l);
  }
  return out;
}

/** Turn a layer on or off; turning one on takes its channel from any other. */
export function toggle(st: State, id: string, on: boolean): Record<string, boolean> {
  const next = { ...st.layers };
  const l = infoLayer(id);
  if (on && l && l.channel !== "detail") {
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
  const delivery = layer === "delivery" && (st.layers.deployment || st.lens === "deployment");
  return st.layers[layer] ?? (delivery ? true : m.bundle.view.layers[layer] ?? false);
}

/** Nested parts inherit visibility. Shared services without a target
 * remain in context when comparing product platforms. */
export function hiddenReason(m: Model, st: State, id: string): string | null {
  for (let depth = 0; depth < 40; depth++) {
    const part = m.repository.parts.get(id);
    if (!part) return "Missing from this revision";
    if (m.hidden.has(id)) return "Hidden by the repository settings";
    const n = part.node;
    if (n.layer && !layerOn(m, st, n.layer)) return `Hidden on the ${n.layer} layer`;
    if (st.platforms.length && part.platforms.length && !part.platforms.some((p) => st.platforms.includes(p))) {
      return "Outside the selected platforms";
    }
    if (!n.parent) return null;
    id = n.parent;
  }
  return "Unresolved parent";
}

export function partShown(m: Model, st: State, id: string): boolean {
  return !hiddenReason(m, st, id);
}

export function revealPart(m: Model, st: State, id: string): Partial<State> {
  const layers = { ...st.layers };
  let platforms = st.platforms;
  for (let depth = 0; depth < 40; depth++) {
    const part = m.repository.parts.get(id);
    if (!part) break;
    const n = part.node;
    if (n.layer) layers[n.layer] = true;
    if (part.platforms.length && !part.platforms.some((p) => platforms.includes(p))) platforms = [];
    if (!n.parent) break;
    id = n.parent;
  }
  return { platforms, layers };
}

/** Compare all matching starts without synthesizing a hop between them.
 * A guided tour temporarily takes precedence over a comparison. */
export function routeFor(m: Model, st: State) {
  if (st.tour) return m.repository.routes.get(st.tour);
  if (!st.capability || !m.repository.software) return;
  const nodes = new Set<string>();
  const edges = new Set<Edge>();
  let partial = false;
  for (const p of m.repository.capabilities.get(st.capability) ?? []) {
    if (!partShown(m, st, p.node.id)) continue;
    nodes.add(p.node.id);
    // A part with several tours does not tell us which action starts each.
    const tours = p.starts.filter((t) => t.title === st.capability || p.starts.length === 1);
    if (!tours.length) partial = true;
    for (const t of tours) {
      const route = m.repository.routes.get(t.id)!;
      partial ||= route.partial;
      for (const id of route.nodes) nodes.add(id);
      for (const e of route.edges) edges.add(e);
    }
  }
  return { nodes, edges, partial };
}

/** Every mark on a part from the active layers, merged (one per channel). */
export function marks(m: Model, st: State, id: string): Mark | null {
  const all = activeLayers(st)
    .map((l) => l.mark(m, id, st))
    .filter((x): x is Mark => x !== null);
  if (!all.length) return null;
  return all.reduce((a, b) => ({ ...a, ...b, label: [a.label, b.label].filter(Boolean).join(" · "), title: [a.title, b.title].filter(Boolean).join("; ") }));
}

// ── environments (E9.3) ─────────────────────────────────────────────────────

const PROD = ["prod", "production", "live"];

/** Stages present, production first. */
export function stages(m: Model): string[] {
  const all = [...new Set(m.environments.filter((e) => e.axis === "stage").map((e) => e.stage).filter((s): s is string => !!s))];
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
  const st = new Set(m.hosts(id).filter((e) => e.axis === "stage").map((e) => e.stage).filter((s): s is string => !!s));
  if (!st.size) return "neutral";
  if (!st.has(stage)) return "absent";
  const prod = defaultStage(m);
  if (prod && stage !== prod && !st.has(prod)) return "only";
  return "in";
}

export const ENV_TEXT: Record<EnvStatus, (s: string) => string> = {
  in: (s) => `configured in ${s}`,
  absent: (s) => `not in ${s}`,
  only: (s) => `only in ${s}`,
  neutral: () => "",
};

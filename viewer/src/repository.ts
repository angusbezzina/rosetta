// A reversible index of the existing graph. Keep references to the original
// parts, connections and tours so evidence never relies on array position.
import type { Edge, Model, Node, Note } from "./model";
import type { TourInfo } from "./generated/bundle";
import { supported } from "./movement";
export { hasEvidence, isMovement } from "./movement";
import { tourRoute } from "./route";

export const GROUPS = ["Products & entry points", "Compute", "Records & storage", "Integrated services", "People", "Supporting code", "Build & distribution"] as const;
export type Group = (typeof GROUPS)[number];

export interface Part {
  node: Node;
  group: Group;
  platforms: string[];
  roles: string[];
  terms: string[];
  starts: TourInfo[];
  notes: Note[];
}

export function relationId(e: Edge): string {
  return [e.from, e.kind, e.to].join(" ");
}

export function facts(item: Edge | Node, ...keys: string[]): string[] {
  return keys.flatMap((key) => {
    const value = item.attrs?.[key];
    return typeof value === "string" && value.trim() ? [value.trim()] : [];
  });
}

function unique(values: string[]): string[] {
  return [...new Set(values)].sort();
}

function tokens(node: Node, ...keys: string[]): string[] {
  return unique(facts(node, ...keys).flatMap((v) => v.split(",").map((s) => s.trim()).filter(Boolean)));
}

const PLATFORM_NAMES: Record<string, string> = {
  ios: "iOS (iPhone)", macos: "macOS", web: "Web", cli: "CLI", mcp: "MCP",
  android: "Android", desktop: "Desktop", mobile: "Mobile", extension: "Browser extension",
  chrome: "Chrome", firefox: "Firefox", safari: "Safari", windows: "Windows", linux: "Linux",
};

export function platformName(name: string): string {
  return Object.hasOwn(PLATFORM_NAMES, name) ? PLATFORM_NAMES[name] : name;
}

function targets(n: Node): string[] {
  const targets = tokens(n, "platforms", "platform").map((p) => p.toLowerCase());
  // Old software bundles often know the shape but no specific OS.
  for (const s of tokens(n, "ships_as")) {
    if (["desktop", "mobile", "extension", "cli", "mcp"].includes(s)) targets.push(s);
    if (s === "app" && !targets.length) targets.push("web");
  }
  return unique(targets);
}

function groupOf(n: Node): Group {
  if (n.layer === "delivery" || n.attrs?.scope === "build-only") return "Build & distribution";
  if (["lab", "test", "fixture", "benchmark"].includes(String(n.attrs?.scope))) return "Supporting code";
  switch (n.kind) {
    case "frontend":
    case "entry":
      return "Products & entry points";
    case "service":
    case "worker":
    case "function":
      return "Compute";
    case "datastore":
    case "queue":
    case "cache":
    case "object_storage":
      return "Records & storage";
    case "external":
      return "Integrated services";
    case "actor":
      return "People";
    default:
      return "Supporting code";
  }
}

export function basis(m: Model, item: Edge | Node): string {
  if (m.bundle.redacted) return "redacted";
  const sources = (item.provenance ?? []).filter((p) => supported(p, m));
  if (!sources.length) return "evidence unavailable";
  return unique(sources.map((p) =>
    p.confidence == null ? p.source : `${p.source} ${p.confidence}%`
  )).join(", ");
}

export function describeEdge(m: Model, e: Edge): string {
  const from = m.node(e.from)?.name ?? e.from;
  const to = m.node(e.to)?.name ?? m.envs.get(e.to)?.name ?? e.to;
  const detail = [e.label, ...facts(e, "action", "protocol", "payload", "purpose", "condition"), basis(m, e)].filter(Boolean);
  return `${from} → ${to} · ${e.kind.replace(/_/g, " ")} · ${detail.join(" · ")}`;
}

export class Repository {
  readonly parts = new Map<string, Part>();
  readonly relations = new Map<string, Edge>();
  readonly platforms: string[];
  readonly capabilities = new Map<string, Part[]>();
  readonly routes = new Map<string, ReturnType<typeof tourRoute>>();
  readonly software: boolean;
  readonly missing: string[] = [];

  constructor(m: Model) {
    const profiles = m.bundle.profiles ?? [];
    this.software = !profiles.length || profiles.some((p) => p.id === "software");
    const byId = (a: { id: string }, b: { id: string }) => a.id.localeCompare(b.id);
    for (const n of [...m.nodes.values()].sort(byId)) {
      this.parts.set(n.id, {
        node: n, group: groupOf(n), platforms: targets(n), roles: tokens(n, "runtime_role", "roles", "role"),
        terms: [], starts: [], notes: m.notesFor(n.id),
      });
    }
    this.platforms = unique([...this.parts.values()].filter((p) => !m.hidden.has(p.node.id)).flatMap((p) => p.platforms));
    for (const e of [...m.bundle.graph.edges].sort((a, b) => relationId(a).localeCompare(relationId(b)))) {
      this.relations.set(relationId(e), e);
      if (!m.node(e.from) || (!m.node(e.to) && !m.envs.has(e.to))) this.missing.push(relationId(e));
    }
    for (const t of m.bundle.terms ?? []) {
      if (t.status !== "accepted" || !t.definition.trim()) continue;
      for (const ref of t.refs ?? []) {
        const part = this.parts.get(m.resolve(ref) ?? "");
        if (part) part.terms = unique([...part.terms, t.term, ...(t.aliases ?? [])]);
      }
    }
    for (const tour of [...(m.bundle.tours ?? [])].sort(byId)) {
      const first = tour.steps[0];
      if (first) this.parts.get(m.resolve(first.target) ?? "")?.starts.push(tour);
      this.routes.set(tour.id, tourRoute(m, tour));
    }
    for (const p of this.parts.values()) {
      if (m.hidden.has(p.node.id) || p.node.kind === "package") continue;
      const declared = facts(p.node, "capability");
      const choices = declared.length ? declared : p.starts.map((t) => t.title);
      for (const key of unique(choices)) {
        const entries = this.capabilities.get(key) ?? [];
        entries.push(p);
        this.capabilities.set(key, entries);
      }
    }
  }

  keywords(id: string): string[] {
    const p = this.parts.get(id);
    if (!p) return [];
    return [
      ...p.platforms.map(platformName), ...p.roles, ...p.terms, ...p.starts.map((t) => t.title),
      ...facts(p.node, "ships_as", "capability", "surface", "host", "adapter", "shared", "purpose", "category", "storage", "backing"),
    ];
  }
}

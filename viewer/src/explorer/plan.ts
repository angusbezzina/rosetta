import type { Edge, Model } from "../model";
import type { State } from "../state";
import { activeLayers, partShown, routeFor } from "../layers";
import { describeEdge, facts, GROUPS, isMovement, type Group, type Part } from "../repository";
import { tourEdge } from "../route";

export type Shape = "desktop" | "phone" | "browser" | "extension" | "terminal" | "processor" | "gateway" | "database" | "radio" | "cloud" | "worker" | "files" | "person";

export interface Landmark {
  id: string;
  label: string;
  sourceName?: string;
  shape: Shape;
  tier: number;
  members: string[];
  number?: number;
  detail?: string;
}

/** Keep the visible number and caption together for voice control. */
export function landmarkLabel(n: Landmark) {
  const count = n.members.length;
  const prefix = n.number ? "Step " + String(n.number).padStart(2, "0") : count > 1 ? count : "";
  const caption = [prefix, n.label, n.detail].filter(Boolean).join(" ");
  return [caption, count > 1 && count + " parts", n.sourceName].filter(Boolean).join(", ");
}

export interface PathLink {
  from: string;
  to: string;
  conditional: boolean;
  label: string;
}

export interface Plan {
  nodes: Landmark[];
  edges: PathLink[];
  selected: string | null;
}

const areas: Record<Group, [number, Shape]> = {
  "Products & entry points": [0, "terminal"],
  "People": [0, "person"],
  "Compute": [1, "processor"],
  "Supporting code": [1, "files"],
  "Build & distribution": [1, "worker"],
  "Records & storage": [2, "database"],
  "Integrated services": [3, "cloud"],
};

function shape(p: Part): Shape {
  const { node, group, platforms, roles } = p;
  if (group === "Products & entry points") {
    if (platforms.includes("extension")) return "extension";
    if (platforms.some((t) => ["mobile", "ios", "android"].includes(t))) return "phone";
    if (platforms.some((t) => ["desktop", "macos", "windows", "linux"].includes(t))) return "desktop";
    if (platforms.includes("web") || node.kind === "frontend") return "browser";
    return "terminal";
  }
  if (node.kind === "object_storage") return "files";
  if (node.kind === "queue") return "worker";
  if (group === "Compute") {
    const role = [node.name, ...roles].join(" ");
    if (/\b(realtime|relay|broadcast|push|live)\b/i.test(role)) return "radio";
    if (/\b(gateway|api|door|authority|proxy)\b/i.test(role)) return "gateway";
    if (node.kind === "worker") return "worker";
  }
  return areas[group][1];
}

function priority(p: Part): number {
  return (p.starts.length ? 16 : 0)
    + (p.platforms.includes("mcp") ? 8 : 0)
    + (["shipped", "release"].includes(String(p.node.attrs?.scope)) ? 4 : 0)
    + (/\bweb\b/i.test(p.node.name) ? 2 : 0)
    + (p.node.attrs?.capability ? 1 : 0);
}

/** Only translate a package-style suffix when the declared target agrees. */
function launcherName(p: Part, icon: Shape): string {
  const name = p.node.name || p.node.id;
  if (!/^[a-z\d_-]+[-_][a-z]+$/.test(name)) return name;
  const suffix = name.split(/[-_]/).pop();
  if (icon === "desktop" && (suffix === "app" || suffix === "desktop")) return "Desktop app";
  if (icon === "phone" && suffix === "ios" && p.platforms.includes("ios")) return "iOS app";
  if (icon === "phone" && suffix === "android" && p.platforms.includes("android")) return "Android app";
  if (icon === "browser" && suffix === "web") return "Web app";
  if (icon === "extension" && suffix === "clipper") return "Clipper";
  if (icon === "terminal" && suffix === "cli") return p.platforms.includes("mcp") ? "CLI and MCP" : "CLI";
  return name;
}

// Start with one real launcher per product surface. A large tools directory
// shouldn't push the phone, browser or desktop application off the map.
function featured(parts: Part[]): Set<Part> {
  if (parts.length <= 9) return new Set(parts);
  const products = parts.filter((p) => p.group === "Products & entry points")
    .sort((a, b) => priority(b) - priority(a));
  const result = new Set<Part>();
  for (const kind of ["desktop", "phone", "extension", "browser", "terminal"]) {
    const first = products.find((p) => shape(p) === kind);
    if (first) result.add(first);
  }
  for (const p of products) {
    if (result.size >= 5) break;
    if (shape(p) !== "terminal") result.add(p);
  }
  return result;
}

/** Each part belongs to exactly one visible landmark. The sidebar can
 * expand a group via its real member IDs, including parts without evidence. */
function overview(parts: Part[], selected: string | null, single: (p: Part) => Landmark): Landmark[] {
  const shown = featured(parts);
  const nodes = Array.from(shown, single);
  for (const group of GROUPS) {
    const rest: Part[] = [];
    for (const p of parts) {
      if (p.group !== group || shown.has(p)) continue;
      if (p.node.id === selected) nodes.push(single(p));
      else rest.push(p);
    }
    if (!rest.length) continue;
    if (rest.length === 1) {
      nodes.push(single(rest[0]));
      continue;
    }
    const [tier, icon] = areas[group];
    const label = group === "Products & entry points" ? "More entry points" : group;
    nodes.push({ id: ":group:" + group, label, shape: icon, tier, members: rest.map((p) => p.node.id) });
  }
  return nodes.sort((a, b) => a.tier - b.tier);
}

// Repeated steps share a position. Keep the active step and its real
// number in view, even after filtering a route or skipping a missing target.
function windowAround(parts: Part[], selected: string | null): Part[] {
  const limit = 12;
  const index = parts.findIndex((p) => p.node.id === selected);
  const offset = Math.max(0, Math.min(index - limit / 2, parts.length - limit));
  return parts.slice(offset, offset + limit);
}

export function project(m: Model, st: State): Plan {
  const tour = m.bundle.tours?.find((t) => t.id === st.tour);
  const route = routeFor(m, st);
  const selected = st.group ? null : m.resolve(st.sel ?? tour?.steps[st.step]?.target ?? "") ?? null;
  const numbers = new Map<string, number>();
  const conditions = new Map<Edge, Set<string>>();
  tour?.steps.forEach((step, i) => {
    const id = m.resolve(step.target);
    if (id && (i === st.step || !numbers.has(id))) numbers.set(id, i + 1);
    const edge = tourEdge(m, step);
    if (edge) {
      if (!conditions.has(edge)) conditions.set(edge, new Set());
      conditions.get(edge)!.add(step.condition?.trim() ?? "");
    }
  });

  const layers = activeLayers(st);
  const single = (p: Part): Landmark => {
    const { id, name } = p.node;
    const icon = shape(p);
    const label = launcherName(p, icon);
    const sourceName = label !== name ? name : undefined;
    let detail: string | undefined;
    for (const layer of layers) {
      const mark = layer.mark(m, id, st);
      if (!mark) continue;
      detail = mark.label ?? layer.text(m, id, st).split(" · ")[0];
      break;
    }
    return { id, label, sourceName, shape: icon, tier: areas[p.group][0], members: [id], number: numbers.get(id), detail };
  };
  const parts = m.repository.parts;
  // Two source locations in one product are still one landmark. Keep its
  // surroundings visible without drawing a handoff to any of its neighbours.
  // The overview also keeps a detour picked through search in view.
  const focusedRoute = route && !(tour?.suggested && route.nodes.size === 1)
    && !(selected && !route.nodes.has(selected)) && !st.group;
  const visible = [...(focusedRoute ? route.nodes : parts.keys())].flatMap((id) => {
    const p = parts.get(id);
    return p && partShown(m, st, id) ? [p] : [];
  });
  const nodes = focusedRoute ? windowAround(visible, selected).map(single) : overview(visible, selected, single);
  for (const n of nodes) {
    if (n.sourceName && nodes.some((other) => n !== other && n.label === other.label)) {
      n.label = n.sourceName;
      n.sourceName = undefined;
    }
  }
  const groups = new Map(nodes.flatMap((n) => n.members.map((id) => [id, n.id] as const)));
  const links = new Map<string, PathLink>();
  const focus = nodes.find((n) => n.id === (selected ?? st.group))?.id ?? null;
  const overviewOnly = !route && st.edges === "selection" && !st.layers.flow;
  if (st.edges !== "none") for (const edge of route?.edges ?? m.repository.relations.values()) {
    const from = groups.get(edge.from), to = groups.get(edge.to);
    if (!from || !to || from === to || !isMovement(m, edge)) continue;
    if (overviewOnly) {
      const actor = [edge.from, edge.to].some((id) => m.node(id)?.kind === "actor");
      if (focus ? focus !== from && focus !== to : actor) continue;
    }
    const rules = conditions.get(edge);
    const conditional = !!facts(edge, "condition").length || !!rules && !rules.has("");
    const label = [describeEdge(m, edge), ...(rules ?? [])].filter(Boolean).join(" · ");
    const key = JSON.stringify([from, to]);
    // Multiple witnessed relationships may share one arrow, but never
    // infer a hop from adjacent steps, a common parent or an import.
    const link = links.get(key);
    if (link) {
      link.label += "\n" + label;
      link.conditional &&= conditional;
    } else links.set(key, { from, to, conditional, label });
  }
  let edges = [...links.values()];
  if (overviewOnly && !focus && edges.length > 6) {
    // On dense maps prefer connections from launchers into compute and
    // from there into data and providers. Selecting a part reveals all
    // of its connections, including replies and incoming webhooks.
    const tier = new Map(nodes.map((n) => [n.id, n.tier]));
    const throughCompute = edges.filter((e) => tier.get(e.from)! < tier.get(e.to)! &&
      (tier.get(e.from) === 1 || tier.get(e.to) === 1));
    edges = throughCompute.length ? throughCompute : edges.slice(0, 6);
  }
  return { nodes, edges, selected: focus };
}

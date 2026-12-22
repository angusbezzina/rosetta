import type { Edge, Model } from "../model";
import { stageOf, type Lens, type State } from "../state";
import { activeLayers, layerOn, partShown, routeFor } from "../layers";
import { describeEdge, facts, GROUPS, hasEvidence, isMovement, relationId, type Group, type Part } from "../repository";
import { supported } from "../movement";
import { tourEdge } from "../route";

export type Shape = "desktop" | "phone" | "browser" | "extension" | "terminal" | "processor" | "gateway" | "database" | "radio" | "cloud" | "worker" | "files" | "person";

export interface Landmark {
  id: string;
  label: string;
  sourceName?: string;
  shape: Shape;
  tier: number;
  members: string[];
  /** Environment or channel IDs. These destinations are not graph parts. */
  targets?: string[];
  number?: number;
  detail?: string;
  muted?: boolean;
  unverified?: boolean;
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
  /** At least one constituent link relies entirely on inference. */
  inferred?: boolean;
  kind?: Edge["kind"];
  label: string;
  verb?: string;
  relations?: Edge[];
}

export interface Plan {
  empty?: string;
  lens?: Lens;
  tiers?: string[];
  /** Includes connections inside a collapsed group. */
  relations?: Edge[];
  /** A single visible relation that the reader chose to trace. */
  relation?: Edge;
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
function overview(parts: Part[], selected: string | null, single: (p: Part) => Landmark, shown = featured(parts)): Landmark[] {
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

const tierNames: Record<Lens, string[]> = {
  structure: ["Entry points", "Compute", "Storage", "Integrations"],
  flow: ["People", "Entry points", "Compute", "Storage", "Integrations"],
  infrastructure: ["Applications", "Compute", "Storage", "Hosting"],
  deployment: ["Delivery tools", "Components", "Release channels"],
};

export function tierTone(plan: Plan, tier: number) {
  if (plan.lens === "deployment" && tier === 2) return "external";
  return ["people", "entry", "compute", "storage", "external"][plan.lens === "flow" ? tier : tier + 1];
}

// A hosting environment or release channel is a destination in its own
// right. It must never be resolved as a part with a similar name.
function destinations(m: Model, lens: Lens, edges: Edge[], room: number): Landmark[] {
  const ids = [...new Set(edges.map(e => e.to).filter(id => m.envs.has(id)))].sort();
  const limit = Math.max(2, Math.min(room, 6));
  const hosting = lens === "infrastructure";
  // On large inventories show each provider before splitting by stage.
  // Keep every variant ID so a provider can expand to its exact destinations.
  const batches = new Map<string, string[]>();
  for (const id of ids) {
    const env = m.envs.get(id)!;
    const key = hosting && ids.length > limit && env.provider ? "provider:" + env.provider : id;
    if (!batches.has(key)) batches.set(key, []);
    batches.get(key)!.push(id);
  }
  const groups = [...batches];
  if (groups.length > limit) {
    const rest = groups.splice(limit - 1);
    groups.push(["more", rest.flatMap(([, targets]) => targets)]);
  }
  return groups.map(([key, targets]) => {
    const env = m.envs.get(targets[0])!;
    const provider = env.provider;
    let label = env.name;
    let detail: string | undefined;
    if (key === "more") label = targets.length + (hosting ? " more hosts" : " more channels");
    else if (targets.length > 1 && provider) {
      label = provider.charAt(0).toUpperCase() + provider.slice(1);
      detail = targets.length + " environments";
    } else if (provider && !label.toLowerCase().includes(provider.toLowerCase())) detail = provider;
    return {
      id: ":group:target:" + key, label, detail, members: [], targets,
      tier: hosting ? 3 : 2, shape: hosting ? "cloud" : "files",
    };
  });
}

function declarations(m: Model, st: State, visible: Set<string>, route: boolean): Edge[] {
  const stage = stageOf(m, st);
  return [...m.repository.relations.values()].filter(e => {
    if (m.hidden.has(e.to) || !hasEvidence(e, m) || (e.layer && !layerOn(m, st, e.layer))) return false;
    // A delivery tool can deploy a stop without itself being a stop.
    if (st.lens === "deployment" && e.kind === "deploys_to") {
      return visible.has(e.to) && (visible.has(e.from) || (route && partShown(m, st, e.from)));
    }
    if (!visible.has(e.from)) return false;
    const target = m.envs.get(e.to);
    if (st.lens === "infrastructure") {
      return e.kind === "runs_on" && target?.axis === "stage" && (!stage || target.stage === stage);
    }
    return e.kind === "ships_to" && target?.axis === "channel";
  });
}

export function project(m: Model, st: State): Plan {
  const tour = m.bundle.tours?.find((t) => t.id === st.tour);
  const route = routeFor(m, st);
  const selected = st.group ? null : m.resolve(st.sel ?? tour?.steps[st.step]?.target ?? "") ?? null;
  const numbers = new Map<string, number>();
  const conditions = new Map<Edge, Set<string>>();
  const stepEdges = new Set<Edge>();
  const stop = tour?.steps[st.step];
  const at = stop && m.resolve(stop.target);
  let revisited = false;
  tour?.steps.forEach((step, i) => {
    const id = m.resolve(step.target);
    if (id && (i === st.step || !numbers.has(id))) numbers.set(id, i + 1);
    const edge = tourEdge(m, step);
    if (edge) {
      // A visit can have several documented branches. Never borrow an
      // incoming handoff from a different visit to this same component.
      if (i === st.step || (i > st.step && edge.from === at && !revisited)) stepEdges.add(edge);
      if (!conditions.has(edge)) conditions.set(edge, new Set());
      conditions.get(edge)!.add(step.condition?.trim() ?? "");
    }
    if (i > st.step && id === at) revisited = true;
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
  const context = st.lens === "structure" && tour?.suggested && route?.nodes.size === 1 && !st.stepOnly;
  const focusedRoute = route && !context
    && !(selected && !route.nodes.has(selected)) && !st.group;
  const { lens } = st;
  const runtime = lens === "structure" || lens === "flow";
  const visible = [...(focusedRoute ? route.nodes : parts.keys())].flatMap((id) => {
    const p = parts.get(id);
    return p && partShown(m, st, id) ? [p] : [];
  });
  const stepOnly = focusedRoute && st.stepOnly && at && selected === at;
  const stops = new Set([at]);
  if (stepOnly && runtime) for (const edge of stepEdges) {
    if (route?.edges.has(edge)) {
      stops.add(edge.from);
      stops.add(edge.to);
    }
  }
  const scope = stepOnly ? visible.filter(p => stops.has(p.node.id))
    : focusedRoute && lens !== "flow" ? windowAround(visible, selected) : visible;
  const ids = new Set(scope.map(p => p.node.id));
  const available = runtime
    ? [...(route?.edges ?? m.repository.relations.values())].filter(e =>
      ids.has(e.from) && ids.has(e.to) && (!e.layer || layerOn(m, st, e.layer))
      && (!stepOnly || stepEdges.has(e)) && isMovement(m, e))
    : declarations(m, st, ids, !!focusedRoute);
  // A link can be deep-linked or stale after a live update. Resolve it
  // only within the current visibility, layer and journey constraints.
  const relation = st.relation ? available.find(e => relationId(e) === st.relation) : undefined;
  const candidates = relation ? [relation] : available;
  const tools = new Set(candidates.filter(e => e.kind === "deploys_to").map(e => e.from));
  let nodes: Landmark[];
  if (relation) {
    nodes = [...new Set([relation.from, relation.to])].flatMap(id => {
      const part = parts.get(id);
      return part ? [single(part)] : [];
    });
  } else if (focusedRoute) {
    nodes = scope.map(single);
    const extra = [...tools].filter(id => !ids.has(id)).map(id => parts.get(id)!);
    nodes.push(...overview(extra, null, single));
  } else if (lens === "structure") {
    nodes = overview(scope, selected, single);
  } else {
    // Show only participants. Keep an unconnected selection on screen
    // rather than replacing it with the first unrelated result.
    const connected = new Set(candidates.flatMap(e => [e.from, e.to]));
    const participants = scope.filter(p => connected.has(p.node.id) || p.node.id === selected || numbers.has(p.node.id));
    const shown = featured(participants);
    if (lens === "deployment" && tools.size <= 4) {
      for (const p of participants) if (tools.has(p.node.id)) shown.add(p);
    }
    // Surface applications with service traffic even if another launcher
    // for the same platform already has the featured slot.
    if (lens === "flow" && shown.size < 6) {
      const traffic = new Set(candidates.filter(e => m.node(e.from)?.kind !== "actor").flatMap(e => [e.from, e.to]));
      for (const p of participants) {
        if (shown.size >= 6) break;
        if (p.group === "Products & entry points" && traffic.has(p.node.id)) shown.add(p);
      }
    }
    nodes = overview(participants, selected, single, shown);
    if (st.group && !st.group.startsWith(":group:target:") && !nodes.some(n => n.id === st.group)) {
      // Switching layers can leave just one participating member. Keep the
      // group available until the reader chooses a specific member.
      const keep = overview(scope, null, single).find(n => n.id === st.group);
      if (keep) {
        const members = new Set(keep.members);
        nodes = nodes.filter(n => !members.has(n.id));
        nodes.push(keep);
      }
    }
  }
  for (const n of nodes) {
    const group = parts.get(n.members[0])!.group;
    if (lens === "flow") n.tier = group === "People" ? 0 : n.tier + 1;
    if (lens === "infrastructure" && n.tier === 3) n.tier = 1;
    if (lens === "deployment") n.tier = n.members.some(id => tools.has(id)) ? 0 : 1;
  }
  if (!runtime) nodes.push(...destinations(m, lens, candidates, 13 - nodes.length));
  for (const n of nodes) {
    if (n.sourceName && nodes.some((other) => n !== other && n.label === other.label)) {
      n.label = n.sourceName;
      n.sourceName = undefined;
    }
  }
  const groups = new Map(nodes.flatMap((n) => (n.targets ?? n.members).map((id) => [id, n.id] as const)));
  const links = new Map<string, PathLink>();
  const focus = relation?.from ?? nodes.find((n) => n.id === (selected ?? st.group))?.id ?? null;
  const overviewOnly = !relation && !route && lens === "structure" && st.edges === "selection" && !st.layers.flow;
  const isolate = focus && !focusedRoute && st.edges === "selection" && (overviewOnly || lens !== "structure");
  const relations: Edge[] = [];
  for (const edge of candidates) {
    const from = groups.get(edge.from), to = groups.get(edge.to);
    if (!from || !to || (isolate && focus !== from && focus !== to)) continue;
    relations.push(edge);
    if ((!relation && st.edges === "none") || from === to) continue;
    if (overviewOnly && !focus && [edge.from, edge.to].some(id => m.node(id)?.kind === "actor")) continue;
    const rules = conditions.get(edge);
    const conditional = !!facts(edge, "condition").length || !!rules && !rules.has("");
    const label = [describeEdge(m, edge), ...(rules ?? [])].filter(Boolean).join(" · ");
    // Keep read/write and request/event pairs distinct in Data flow.
    // Other layers may summarize several verbs on one overview arrow.
    const kind = lens === "flow" ? edge.kind : undefined;
    const key = JSON.stringify([from, to, kind]);
    // Multiple witnessed relationships may share one arrow, but never
    // infer a hop from adjacent steps, a common parent or an import.
    const link = links.get(key);
    if (link) {
      link.label += "\n" + label;
      link.conditional &&= conditional;
      link.relations!.push(edge);
    } else links.set(key, { from, to, kind, conditional, label, relations: [edge] });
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
  for (const link of edges) {
    const verbs = new Map<string, number>();
    for (const e of link.relations!) {
      const verb = e.kind.replace(/_/g, " ");
      verbs.set(verb, (verbs.get(verb) ?? 0) + 1);
      if (e.provenance?.filter(p => supported(p, m)).every(p => p.source === "inferred")) link.inferred = true;
    }
    link.verb = [...verbs].map(([verb, count]) => link.kind && count > 1 ? verb + " ×" + count : verb).join(" + ");
  }
  if (focus && !relation) {
    const neighbors = new Set([focus]);
    for (const e of edges) if (e.from === focus || e.to === focus) {
      neighbors.add(e.from);
      neighbors.add(e.to);
    }
    for (const n of nodes) {
      if (tour ? !n.number && runtime : !neighbors.has(n.id) && neighbors.size > 1) n.muted = true;
    }
  }
  if (stop && runtime && at === focus && !relation) {
    const via = tourEdge(m, stop);
    const previous = tour?.steps[st.step - 1];
    if ((stop.via && (!via || !relations.includes(via))) ||
        (!stop.via && previous && at !== m.resolve(previous.target))) {
      const active = nodes.find(n => n.id === at)!;
      active.unverified = true;
      active.detail = ["Handoff unverified", active.detail].filter(Boolean).join(" · ");
    } else if (stop.title && tour && route && route.nodes.size > 1 &&
               tour.steps.filter(s => m.resolve(s.target) === at).length > 1) {
      const active = nodes.find(n => n.id === at)!;
      active.detail = [stop.title, active.detail].filter(Boolean).join(" · ");
    }
  }
  const missing = {
    structure: "No visible parts in this scope.",
    flow: "No supported data flow in this scope.",
    infrastructure: "No hosting declarations in this scope.",
    deployment: "No deployment or release declarations in this scope.",
  };
  const empty = m.bundle.redacted && lens !== "structure" ? "This export omits connection evidence. Choose Structure to browse parts."
    : missing[lens] + " Select Overview to return.";
  return { lens, tiers: tierNames[lens], nodes, edges, relations, relation, selected: focus, empty };
}

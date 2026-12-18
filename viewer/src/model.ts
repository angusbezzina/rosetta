// The bundle, indexed for the views: lookups, connections, blast radius,
// search and evidence. Pure functions only, so they run under test without
// a DOM.
import type {
  Bundle,
  Edge,
  EdgeKind,
  Variant,
  Evidence,
  Layout,
  Node,
  Note,
  Placed,
  Projection,
} from "./generated/bundle";

import type { Archetype } from "./generated/bundle";
import { Repository } from "./repository";
import { ARCH_LABEL } from "./palette";

export type { Bundle, Edge, Layout, Node, Note, Placed, Projection };

/**
 * The software profile's flow kinds: the fallback for a bundle that
 * carries no vocabulary.
 */
export const FLOW_KINDS: ReadonlySet<EdgeKind> = new Set<EdgeKind>([
  "calls",
  "publishes",
  "consumes",
  "reads",
  "writes",
]);

export type Direction = "up" | "down";

/**
 * A variant with the facts the views ask for most. On the `stage` axis it
 * is a hosting environment; on `channel`, a place parts are released.
 */
export interface Environment {
  id: string;
  name: string;
  axis: string;
  provider?: string;
  account?: string;
  region?: string;
  stage?: string;
  variant: Variant;
}

export class Model {
  readonly bundle: Bundle;
  readonly repository: Repository;
  readonly nodes = new Map<string, Node>();
  readonly envs = new Map<string, Environment>();
  readonly out = new Map<string, Edge[]>();
  readonly in = new Map<string, Edge[]>();
  readonly hidden: ReadonlySet<string>;
  private readonly notes = new Map<string, Note[]>();
  private readonly aliases = new Map<string, string | undefined>();
  /** Connection kinds that carry requests or data, from the profiles. */
  private readonly flowKinds: ReadonlySet<string>;
  private readonly heights = new Map<string, number>();
  /** Connection kinds that point at a variant (`runs_on`, `ships_to`). */
  private readonly memberKinds: ReadonlySet<string>;
  /** Every variant, in bundle order. */
  readonly environments: Environment[] = [];

  constructor(bundle: Bundle) {
    this.bundle = bundle;
    this.hidden = new Set(bundle.view.hidden);
    const profiles = bundle.profiles ?? [];
    const flows = profiles.flatMap((p) => p.connection.filter((c) => c.flow).map((c) => c.id));
    this.flowKinds = profiles.length > 0 ? new Set(flows) : FLOW_KINDS;
    for (const p of profiles) for (const k of p.kind) this.heights.set(k.id, k.height);
    for (const n of bundle.graph.nodes) {
      this.nodes.set(n.id, n);
      for (const a of n.aliases ?? []) {
        // A disputed alias must never select whichever host sorted last.
        this.aliases.set(a, this.aliases.has(a) && this.aliases.get(a) !== n.id ? undefined : n.id);
      }
    }
    for (const v of bundle.graph.variants ?? []) {
      // A pose is not somewhere parts run or are released.
      if (v.axis === "pose") continue;
      const a = v.attrs ?? {};
      const env = { id: v.id, name: v.name, axis: v.axis, provider: a.provider, account: a.account, region: a.region, stage: a.stage, variant: v };
      this.envs.set(v.id, env);
      this.environments.push(env);
    }
    const member = profiles.flatMap((p) => p.connection.filter((c) => c.to_axis).map((c) => c.id));
    this.memberKinds = member.length > 0 ? new Set(member) : new Set(["runs_on", "ships_to"]);
    for (const e of bundle.graph.edges) {
      push(this.out, e.from, e);
      push(this.in, e.to, e);
    }
    for (const n of bundle.notes ?? []) {
      for (const t of n.targets) push(this.notes, this.resolve(t) ?? t, n);
    }
    this.repository = new Repository(this);
  }

  /** A part ID, following aliases. */
  resolve(id: string): string | undefined {
    if (this.nodes.has(id)) return id;
    return this.aliases.get(id);
  }

  node(id: string): Node | undefined {
    return this.nodes.get(id);
  }

  /** The layout the Map draws. A given layout is scaled from its real unit to lots. */
  layout(p: Projection, pose: string | null = null): Layout {
    const body = this.bundle.layouts.body;
    if (p === "body" && body) {
      const key = pose && this.bundle.layouts.poses?.[pose] ? pose : "";
      let l = this.bodies.get(key);
      if (!l) {
        // Every pose is drawn at the scale of the file as written, so
        // switching pose moves parts and never resizes them.
        l = scaleGiven(key ? this.bundle.layouts.poses![key] : body, scaleGiven(body).perLot);
        this.bodies.set(key, l);
      }
      return l;
    }
    return this.grouped(p);
  }
  private readonly bodies = new Map<string, Layout>();

  /** Named poses the body can be drawn in. */
  get poses(): { id: string; name: string }[] {
    const have = this.bundle.layouts.poses ?? {};
    return (this.bundle.graph.variants ?? []).filter((v) => v.axis === "pose" && have[v.id]).map((v) => ({ id: v.id, name: v.name }));
  }

  /**
   * A layout that groups parts into regions, for the views that need
   * groups (the Outline, the World). The body has none: it falls back to
   * the logical one.
   */
  grouped(p: Projection): Layout {
    return p === "deployment" ? this.bundle.layouts.deployment : this.bundle.layouts.logical;
  }

  /** Whether the product can be drawn in its real shape. */
  get hasBody(): boolean {
    return !!this.bundle.layouts.body;
  }

  /**
   * How a part is drawn in the body when its source gives no shape Rosetta
   * can draw: as a bar between its joints. Null when it has a real shape,
   * or nothing to reach to.
   */
  bone(id: string): { mesh: string | null } | null {
    const p = this.bundle.layouts.body?.parts.find((q) => q.id === id);
    if (!p?.bones?.length) return null;
    const shape = this.node(id)?.shape;
    return { mesh: shape && "mesh" in shape ? (shape.mesh.file.split("/").pop() ?? null) : null };
  }

  notesFor(id: string): Note[] {
    return this.notes.get(id) ?? [];
  }

  domainName(id: string | null | undefined): string {
    if (!id) return "Unassigned";
    return this.bundle.domains.find((d) => d.id === id)?.name ?? id;
  }

  /** Environments a part runs on, then the channels it is released on. */
  hosts(id: string): Environment[] {
    const on = (this.out.get(id) ?? [])
      .filter((e) => this.memberKinds.has(e.kind))
      .map((e) => this.envs.get(e.to))
      .filter((e): e is Environment => e !== undefined);
    return [...on.filter((e) => e.axis !== "channel"), ...on.filter((e) => e.axis === "channel")];
  }

  isFlow(kind: string): boolean {
    return this.flowKinds.has(kind);
  }

  /** Flow edges into or out of a part. */
  flows(id: string, dir: Direction): Edge[] {
    const list = dir === "down" ? this.out.get(id) : this.in.get(id);
    return (list ?? []).filter((e) => this.flowKinds.has(e.kind));
  }

  /**
   * What an archetype is called: the profiles' legend words, or the
   * built-in ones for a bundle with no vocabulary.
   */
  archLabel(a: Archetype): string {
    const words = (this.bundle.profiles ?? []).map((p) => p.legend?.[a]).filter((w): w is string => !!w);
    return words.length > 0 ? [...new Set(words)].join(" / ") : ARCH_LABEL[a];
  }

  /** Whether a connection kind says "is in this variant", not "talks to". */
  isMembership(kind: string): boolean {
    return this.memberKinds.has(kind);
  }

  /** Building height of a kind in the 3D view, in storeys. */
  kindHeight(kind: string): number {
    return this.heights.get(kind) ?? 1;
  }

  /**
   * Blast radius: parts reachable over flow edges, with their distance in
   * hops. Downstream follows what a part depends on; upstream, what
   * depends on it. The part itself is at hop 0.
   */
  blast(id: string, dir: Direction | "both", maxHops = 3): Map<string, number> {
    const seen = new Map<string, number>([[id, 0]]);
    const dirs: Direction[] = dir === "both" ? ["up", "down"] : [dir];
    for (const d of dirs) {
      let frontier = [id];
      for (let hop = 1; hop <= maxHops && frontier.length > 0; hop++) {
        const next: string[] = [];
        for (const p of frontier) {
          for (const e of this.flows(p, d)) {
            const q = d === "down" ? e.to : e.from;
            const had = seen.get(q);
            if (had === undefined || had > hop) {
              seen.set(q, hop);
              next.push(q);
            }
          }
        }
        frontier = next;
      }
    }
    return seen;
  }

  /**
   * Parts matching a query, best first: exact ID or name, then prefix, then
   * substring, then alias or description. Hidden parts are left out.
   */
  search(query: string, limit = 20): Node[] {
    const q = query.trim().toLowerCase();
    if (!q) return [];
    const scored: [number, Node][] = [];
    for (const n of this.bundle.graph.nodes) {
      if (this.hidden.has(n.id)) continue;
      const name = n.name.toLowerCase();
      const id = n.id.toLowerCase();
      const slug = id.slice(id.indexOf(":") + 1);
      let s = -1;
      if (name === q || id === q || slug === q) s = 0;
      else if (name.startsWith(q) || slug.startsWith(q)) s = 1;
      else if (name.includes(q) || id.includes(q)) s = 2;
      else if ((n.aliases ?? []).some((a) => a.toLowerCase().includes(q))) s = 3;
      else if (this.repository.keywords(n.id).some((v) => v.toLowerCase().includes(q))) s = 4;
      else if (n.description?.toLowerCase().includes(q)) s = 5;
      if (s >= 0) scored.push([s, n]);
    }
    scored.sort((a, b) => a[0] - b[0] || a[1].name.localeCompare(b[1].name) || a[1].id.localeCompare(b[1].id));
    return scored.slice(0, limit).map(([, n]) => n);
  }

  /**
   * Evidence for a part, infrastructure-as-code first (it says where the
   * part really is), then config, then code; duplicates removed.
   */
  evidence(id: string): (Evidence & { by?: string | null; source: string })[] {
    const n = this.nodes.get(id);
    if (!n) return [];
    const out: (Evidence & { by?: string | null; source: string })[] = [];
    const seen = new Set<string>();
    for (const p of n.provenance ?? []) {
      for (const e of p.evidence ?? []) {
        const key = JSON.stringify([e, p.source, p.by, p.confidence]);
        if (seen.has(key)) continue;
        seen.add(key);
        out.push({ ...e, by: p.by, source: p.source });
      }
    }
    out.sort((a, b) => fileRank(a.file) - fileRank(b.file) || a.file.localeCompare(b.file) || (a.line ?? 0) - (b.line ?? 0));
    return out;
  }
}

/** Lower sorts first: IaC, then deploy config, then manifests, then code. */
export function fileRank(file: string): number {
  const f = file.toLowerCase();
  if (/\.(tf|tf\.json|bicep)$/.test(f) || f.includes("pulumi") || f.includes("cdk")) return 0;
  if (/(^|\/)(k8s|kubernetes|helm|charts?|deploy|infra)\//.test(f) || /(compose|fly|render|vercel|netlify|app|wrangler|serverless)\.(ya?ml|toml|json)$/.test(f)) return 1;
  if (/(package\.json|cargo\.toml|go\.mod|pyproject\.toml|requirements\.txt|dockerfile)$/.test(f)) return 2;
  return 3;
}

/** An open-in-editor link, when the bundle came from a local server. */
export function editorLink(b: Bundle, file: string, line?: number | null): string | null {
  if (!b.source) return null;
  const root = b.source.root.replace(/\/$/, "");
  return b.source.editor.replace("{path}", `${root}/${file}`).replace("{line}", String(line ?? 1));
}

function push<K, V>(m: Map<K, V[]>, k: K, v: V): void {
  const list = m.get(k);
  if (list) list.push(v);
  else m.set(k, [v]);
}

/** Center of a placed part, in lots. */
export function center(p: Placed): [number, number] {
  return [p.rect.x + p.rect.w / 2, p.rect.y + p.rect.h / 2];
}

/** Lots the longer side of a given layout spans on the Map. */
const GIVEN_SPAN = 36;

/**
 * A given layout in lots: its real coordinates scaled so the longer side
 * spans GIVEN_SPAN. `unit` is kept, and `perLot` says how many units one
 * lot stands for, so a scale bar can be drawn.
 */
export function scaleGiven(l: Layout, per?: number): Layout & { perLot: number } {
  const perLot = per ?? Math.max(l.bounds.w, l.bounds.h, 1) / GIVEN_SPAN;
  const r = (x: Layout["bounds"]) => ({ x: x.x / perLot, y: x.y / perLot, w: x.w / perLot, h: x.h / perLot });
  return {
    ...l,
    perLot,
    width: l.width / perLot,
    bounds: r(l.bounds),
    regions: l.regions.map((g) => ({ ...g, rect: r(g.rect) })),
    parts: l.parts.map((p) => ({ ...p, rect: r(p.rect), outline: p.outline?.map(([x, y]) => [x / perLot, y / perLot] as [number, number]) })),
  };
}

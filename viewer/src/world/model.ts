// The World's scene model, without three.js: layout rectangles extruded into
// boxes, districts as ground plates, plinths showing where parts run. Pure,
// so it is tested without WebGL.
import type { Archetype, Kind, Layout, RegionKind } from "../generated/bundle";
import type { Model } from "../model";

/** One part as a box in world units (x and z are lots; y is up). */
export interface Box {
  id: string;
  kind: Kind;
  archetype: Archetype;
  region: string;
  x: number;
  z: number;
  w: number;
  d: number;
  /** Building height, above the plinth. */
  h: number;
  /** Plinth colour key: the provider the part runs on, if any. */
  provider: string | null;
  /** Runtime, from the part's attributes, for the plinth label. */
  runtime: string | null;
}

export interface Ground {
  id: string;
  label: string;
  kind: RegionKind;
  x: number;
  z: number;
  w: number;
  d: number;
  /** Nesting depth: 0 for top-level regions. */
  depth: number;
}

export const PLINTH = 0.16;
const INSET = 0.12;

/** Boxes for every visible part of a layout. */
export function boxes(model: Model, layout: Layout): Box[] {
  const out: Box[] = [];
  for (const p of layout.parts) {
    // The World shows the top level: a part's building stands for what is
    // inside it. The Map and the Outline open it.
    if (model.hidden.has(p.id) || p.slot === "inside") continue;
    const n = model.node(p.id);
    const hosts = model.hosts(p.id);
    const grow = Math.sqrt((p.rect.w * p.rect.h) / baseArea(p.archetype));
    out.push({
      id: p.id,
      kind: p.kind,
      archetype: p.archetype,
      region: p.region,
      x: p.rect.x + INSET,
      z: p.rect.y + INSET,
      w: p.rect.w - 2 * INSET,
      d: p.rect.h - 2 * INSET,
      h: model.kindHeight(p.kind) * Math.max(1, grow),
      provider: hosts.map((e) => e.provider ?? null).find((x) => x) ?? null,
      runtime: text(n?.attrs?.runtime) ?? text(n?.attrs?.framework),
    });
  }
  return out;
}

function baseArea(a: Archetype): number {
  switch (a) {
    case "interface":
    case "compute":
    case "store":
      return 4;
    case "external":
    case "gate":
      return 3;
    case "stream":
    case "blob":
      return 2;
    default:
      return 1;
  }
}

/** Ground plates for regions, outermost first. */
export function grounds(layout: Layout): Ground[] {
  const depth = new Map<string, number>();
  const byId = new Map(layout.regions.map((r) => [r.id, r]));
  const depthOf = (id: string): number => {
    const known = depth.get(id);
    if (known !== undefined) return known;
    const p = byId.get(id)?.parent;
    const d = p ? depthOf(p) + 1 : 0;
    depth.set(id, d);
    return d;
  };
  return layout.regions
    .map((r) => ({ id: r.id, label: r.label, kind: r.kind, x: r.rect.x, z: r.rect.y, w: r.rect.w, d: r.rect.h, depth: depthOf(r.id) }))
    .sort((a, b) => a.depth - b.depth || a.id.localeCompare(b.id));
}

/** A stable colour index for a provider, so a provider keeps its plinth colour. */
export function providerIndex(provider: string, n: number): number {
  let h = 2166136261;
  for (const c of provider) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  return Math.abs(h) % n;
}

/** An attribute as text, or null when it is absent. */
function text(v: string | number | boolean | null | undefined): string | null {
  return v === null || v === undefined ? null : String(v);
}

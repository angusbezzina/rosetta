// Boundaries in the World (E7.6): each `[[boundary]]` stands as a translucent
// wall around what it protects; edges that cross it light up as gates,
// allowed (an `except`) or not.
import type { BoundaryInfo, EdgeKind, Layout } from "../generated/bundle";
import type { Model } from "../model";
import { exitPoint } from "./channels";
import type { Ground } from "./model";

export interface Crossing {
  edge: string;
  allowed: boolean;
  at: [number, number];
}

export interface Wall {
  id: string;
  text: string;
  x: number;
  z: number;
  w: number;
  d: number;
  crossings: Crossing[];
}

const DEFAULT_KINDS: readonly EdgeKind[] = ["calls", "publishes", "consumes", "reads", "writes"];

/** The parts a boundary end names: a domain's members, one part, or anything. */
function members(model: Model, spec: string): ((id: string) => boolean) | null {
  if (spec === "*") return () => true;
  if (spec.includes(":")) {
    const id = model.resolve(spec);
    return id ? (x) => x === id : null;
  }
  return (x) => model.node(x)?.domain === spec;
}

export function walls(model: Model, layout: Layout, boundaries: BoundaryInfo[]): Wall[] {
  const out: Wall[] = [];
  const placed = new Map(layout.parts.map((p) => [p.id, p]));
  for (const b of boundaries) {
    let area: { x: number; z: number; w: number; d: number } | null = null;
    if (b.to.includes(":")) {
      const p = placed.get(model.resolve(b.to) ?? b.to);
      if (p) area = { x: p.rect.x - 0.25, z: p.rect.y - 0.25, w: p.rect.w + 0.5, d: p.rect.h + 0.5 };
    } else {
      const r = layout.regions.find((x) => x.id === `domain:${b.to}`);
      if (r) area = { x: r.rect.x - 0.3, z: r.rect.y - 0.3, w: r.rect.w + 0.6, d: r.rect.h + 0.6 };
    }
    const inside = members(model, b.to);
    const from = members(model, b.from);
    if (!area || !inside || !from) continue;
    const kinds = new Set(b.kinds?.length ? b.kinds : DEFAULT_KINDS);
    const except = new Set((b.except ?? []).map((e) => model.resolve(e) ?? e));
    const crossings: Crossing[] = [];
    const g: Ground = { id: b.id, label: b.id, kind: "district", depth: 0, ...area };
    for (const e of model.bundle.graph.edges) {
      if (!kinds.has(e.kind) || !inside(e.to) || inside(e.from) || !from(e.from)) continue;
      const src = placed.get(e.from);
      if (!src) continue;
      crossings.push({
        edge: `${e.from} ${e.kind} ${e.to}`,
        allowed: except.has(e.from),
        at: exitPoint(g, [src.rect.x + src.rect.w / 2, src.rect.y + src.rect.h / 2]),
      });
    }
    out.push({ id: b.id, text: b.text, ...area, crossings });
  }
  return out;
}

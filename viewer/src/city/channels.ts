// Edges on demand (E7.5): synchronous calls run along roads, asynchronous
// messages through raised pipes, reads and writes as data lines into
// stores. Edges between districts are bundled: they leave and enter
// through one point on each district's edge, so many edges between two
// districts share one channel. Nothing is drawn until asked for.
import type { Edge, EdgeKind } from "../generated/bundle";
import type { Box, Ground } from "./model";

export type ChannelKind = "road" | "pipe" | "data";

export interface Channel {
  key: string;
  kind: ChannelKind;
  inferred: boolean;
  /** Polyline in world units. */
  points: [number, number, number][];
}

export function channelKind(k: EdgeKind): ChannelKind | null {
  switch (k) {
    case "calls":
      return "road";
    case "publishes":
    case "consumes":
      return "pipe";
    case "reads":
    case "writes":
      return "data";
    default:
      return null;
  }
}

const ROAD_Y = 0.04;
const PIPE_Y = 3.2;

function centre(b: Box): [number, number] {
  return [b.x + b.w / 2, b.z + b.d / 2];
}

/** Where a straight line from inside a region towards `to` leaves it. */
export function exitPoint(g: Ground, to: [number, number]): [number, number] {
  const cx = g.x + g.w / 2;
  const cz = g.z + g.d / 2;
  const dx = to[0] - cx;
  const dz = to[1] - cz;
  if (dx === 0 && dz === 0) return [cx, cz];
  const sx = dx === 0 ? Infinity : g.w / 2 / Math.abs(dx);
  const sz = dz === 0 ? Infinity : g.d / 2 / Math.abs(dz);
  const s = Math.min(sx, sz);
  return [cx + dx * s, cz + dz * s];
}

export function channels(edges: Edge[], boxes: Map<string, Box>, regions: Map<string, Ground>): Channel[] {
  const out: Channel[] = [];
  for (const e of edges) {
    const kind = channelKind(e.kind);
    const a = boxes.get(e.from);
    const b = boxes.get(e.to);
    if (!kind || !a || !b || a === b) continue;
    const inferred = (e.provenance ?? []).length > 0 && (e.provenance ?? []).every((p) => p.source === "inferred" || p.source === "agent");
    const [ax, az] = centre(a);
    const [bx, bz] = centre(b);
    const ra = regions.get(a.region);
    const rb = regions.get(b.region);
    // Bundle between regions: out through the shared exit, in through the
    // shared entry.
    const via: [number, number][] = [];
    if (ra && rb && ra !== rb) {
      via.push(exitPoint(ra, [rb.x + rb.w / 2, rb.z + rb.d / 2]), exitPoint(rb, [ra.x + ra.w / 2, ra.z + ra.d / 2]));
    }
    const flat = [[ax, az] as [number, number], ...via, [bx, bz] as [number, number]];
    let points: [number, number, number][];
    if (kind === "road") {
      points = flat.map(([x, z]) => [x, ROAD_Y, z]);
    } else if (kind === "pipe") {
      // Up from the top of one building, across at pipe height, down into the other.
      points = [[ax, a.h, az], ...flat.map(([x, z]) => [x, PIPE_Y + Math.max(a.h, b.h) * 0.25, z] as [number, number, number]), [bx, b.h, bz]];
    } else {
      // Data arcs over and drops into the store's roof.
      const top = Math.max(a.h, b.h) + 0.8;
      points = [[ax, a.h, az], ...flat.slice(1, -1).map(([x, z]) => [x, top, z] as [number, number, number]), [bx, top, bz], [bx, b.h, bz]];
      if (flat.length === 2) points.splice(1, 0, [(ax + bx) / 2, top, (az + bz) / 2]);
    }
    out.push({ key: `${e.from} ${e.kind} ${e.to}`, kind, inferred, points });
  }
  return out;
}

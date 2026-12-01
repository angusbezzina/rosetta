// The viewer consumes the IR through the generated types only.
import type { Graph, Kind, EdgeKind, Node } from "./generated/ir";

export type { Graph, Kind, EdgeKind, Node };

/** Parts of one kind, in ID order. */
export function partsOfKind(graph: Graph, kind: Kind): Node[] {
  return graph.nodes
    .filter((n) => n.kind === kind)
    .sort((a, b) => a.id.localeCompare(b.id));
}

/** Count edges by kind. */
export function edgeCounts(graph: Graph): Partial<Record<EdgeKind, number>> {
  const out: Partial<Record<EdgeKind, number>> = {};
  for (const e of graph.edges) out[e.kind] = (out[e.kind] ?? 0) + 1;
  return out;
}

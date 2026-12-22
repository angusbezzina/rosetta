// Narrative order can jump between actors. Only an explicit IR key with a
// source supports a transition, including when a branch rejoins the route.
import type { Edge, StepInfo, TourInfo } from "./generated/bundle";
import type { Model } from "./model";
import { hasEvidence, isMovement } from "./movement";

export function tourEdge(m: Model, s: StepInfo): Edge | undefined {
  if (!s.via) return;
  const { kind, from: src } = s.via;
  const from = m.resolve(src);
  const to = m.resolve(s.target);
  if (!from || !to) return;
  const candidates = m.flows(from, "down").filter((e) => e.kind === kind && e.to === to);
  if (candidates.length !== 1) return;
  const edge = candidates[0];
  return isMovement(m, edge) ? edge : undefined;
}

export function tourRoute(m: Model, t: TourInfo) {
  const nodes = new Set<string>();
  const edges = new Set<Edge>();
  let partial = !t.steps.length;
  for (const s of t.steps) {
    const id = m.resolve(s.target);
    if (!id || s.gap || !hasEvidence(m.node(id)!, m)) partial = true;
    if (s.via) {
      const edge = tourEdge(m, s);
      if (edge && nodes.has(edge.from)) edges.add(edge);
      else partial = true;
    }
    if (id) nodes.add(id);
  }
  return { nodes, edges, partial };
}

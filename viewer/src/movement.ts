import { locationFor } from "./evidence";
import type { Provenance } from "./generated/bundle";
import type { Edge, Model, Node } from "./model";

/** A declaration or observation needs at least one usable reference.
 * Older bundles have no local resolution index and keep their citations. */
export function supported(p: Provenance, m: Model): boolean {
  if (p.source === "agent" || m.bundle.redacted) return false;
  return !!p.evidence?.some((ev) => {
    const loc = locationFor(m.bundle, ev);
    return !!ev.file.trim() && (!loc || ["located", "moved", "range_only"].includes(loc.status));
  });
}

export function hasEvidence(item: Edge | Node, m: Model): boolean {
  return !!item.provenance?.some((p) => supported(p, m));
}

/** Software flows need endpoints and referenceable evidence. An import,
 * package dependency, deployment or membership cannot establish a call. */
export function isMovement(m: Model, e: Edge): boolean {
  if (!m.node(e.from) || !m.node(e.to) || !m.isFlow(e.kind)) return false;
  if (m.node(e.from)?.kind === "package" || m.node(e.to)?.kind === "package") return false;
  if (["dependency", "import", "configuration"].includes(String(e.attrs?.basis))) return false;
  if (e.layer === "delivery" || e.label === "served by" || e.label?.includes("declared dependency")) return false;
  return !!e.provenance?.some((p) => p.by !== "manifests" && p.by !== "env" && supported(p, m));
}

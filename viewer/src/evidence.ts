// The local server resolves every reference against one bundle revision.
// Use a weak index so replacing a snapshot discards every previous result.
import { h } from "./dom";
import { editorLink } from "./model";
import type { Anchor, Bundle, Evidence, Location, Provenance, Resolution } from "./generated/bundle";

const index = new WeakMap<Bundle, Map<string, Location>>();
function key(e: Pick<Evidence, "file" | "line" | "end_line">, symbol?: string | null): string {
  return JSON.stringify([e.file, e.line ?? null, e.end_line ?? null, symbol ?? null]);
}

export function locationFor(b: Bundle, e: Evidence): Location | undefined {
  if (e.repo || b.redacted || !b.source?.locations) return;
  let locations = index.get(b);
  if (!locations) {
    locations = new Map(b.source.locations.map((l) => [key(l, l.symbol), l]));
    index.set(b, locations);
  }
  return locations.get(key(e, e.anchor?.id));
}

export function sourceLink(b: Bundle, e: Evidence): HTMLElement {
  const loc = locationFor(b, e);
  const line = loc?.actual ?? e.line;
  const end = e.end_line && line === e.line && e.end_line !== line ? `–${e.end_line}` : "";
  const where = `${e.repo ? `${e.repo}/` : ""}${e.file}${line ? `:${line}${end}` : ""}`;
  const valid = loc ? ["located", "moved", "range_only"].includes(loc.status) : !b.source?.locations;
  const unsafePath = /(^[\\/]|(^|[\\/])\.\.([\\/]|$)|:)/.test(e.file);
  const href = unsafePath || !valid || e.repo || b.redacted ? null : editorLink(b, e.file, line);
  return href ? h("a", { href }, where) : h("code", {}, where);
}

export function reference(b: Bundle, e: Evidence, p: Pick<Provenance, "by"> & { source: string }): HTMLElement {
  const loc = locationFor(b, e);
  const status = b.redacted ? "Source details redacted" : loc ? RESOLUTION[loc.status] : "Recorded reference";
  const preview = b.redacted ? null : loc ? loc.declaration : b.source?.locations ? null : e.excerpt;
  return h("li", {},
    sourceLink(b, e),
    e.anchor && !b.redacted ? h("span", { class: "muted small" }, ` ${anchorText(e.anchor)}`) : null,
    h("div", { class: "muted small" }, basis(p), " · ", status,
      loc?.status === "moved" ? ` from line ${e.line}` : "",
      loc?.revision ? ` · file ${loc.revision}` : ""),
    preview ? h("code", {}, preview) : null,
  );
}

const RESOLUTION: Record<Resolution, string> = {
  located: "Declaration located", moved: "Declaration moved", range_only: "Location only · symbol unverified",
  multiple: "Multiple declarations · review required", missing: "File missing", stale: "Stale reference", withheld: "Source withheld",
};

export function basis(p: { source: string; by?: string | null }): string {
  const source = p.source === "agent" ? "Agent proposal" : p.source === "observed" ? "Observed at runtime" : p.source;
  return p.by ? `${source} (${p.by})` : source;
}

/** An evidence anchor as a person reads it. */
function anchorText(a: Anchor): string {
  return [a.path, a.heading ? `§ ${a.heading}` : null, a.id ? `#${a.id}` : null, a.page ? `page ${a.page}` : null].filter(Boolean).join(", ");
}

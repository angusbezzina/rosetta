// The local server resolves every reference against one bundle revision.
// Use a weak index so replacing a snapshot discards every previous result.
import type { Bundle, Evidence, Location } from "./generated/bundle";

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

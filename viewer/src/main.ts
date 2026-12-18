// Entry point for the served app: load the bundle, mount, and follow live
// updates when `rosetta atlas serve` is behind us.
import { mountViewer } from "./explorer";
import { connect, rememberRevision } from "./live";
import type { Bundle } from "./model";

async function load(): Promise<{ bundle: Bundle; rev: number | null }> {
  const embedded = document.getElementById("rosetta-bundle");
  if (embedded?.textContent) return { bundle: JSON.parse(embedded.textContent) as Bundle, rev: null };
  const r = await fetch("api/bundle");
  if (!r.ok) throw new Error(`could not load the atlas (${r.status})`);
  const rev = Number(r.headers.get("x-rosetta-rev") ?? NaN);
  return { bundle: (await r.json()) as Bundle, rev: Number.isFinite(rev) ? rev : null };
}

const root = document.getElementById("app") ?? document.body;
load()
  .then(({ bundle, rev }) => {
    const live = rev !== null;
    if (live) rememberRevision(bundle, rev);
    const app = mountViewer(root, bundle, { world: () => import("./world"), remember: true, live });
    if (live) {
      connect({
        rev,
        bundle,
        onChange: (b) => app.reload(b),
        onStatus: (s) => document.documentElement.classList.toggle("offline", s === "offline"),
      });
    }
  })
  .catch((e: unknown) => {
    root.textContent = String(e instanceof Error ? e.message : e);
  });

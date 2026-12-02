// Entry point for the served app: load the bundle and mount.
import { mount } from "./app";
import type { Bundle } from "./model";

async function load(): Promise<Bundle> {
  const embedded = document.getElementById("rosetta-bundle");
  if (embedded?.textContent) return JSON.parse(embedded.textContent) as Bundle;
  const r = await fetch("api/bundle");
  if (!r.ok) throw new Error(`could not load the atlas (${r.status})`);
  return (await r.json()) as Bundle;
}

const root = document.getElementById("app") ?? document.body;
load()
  .then((b) => mount(root, b, { city: () => import("./city"), remember: true }))
  .catch((e: unknown) => {
    root.textContent = String(e instanceof Error ? e.message : e);
  });

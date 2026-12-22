import type { Bundle } from "./model";

type Progress = { message: string; elapsed_ms: number };

/** A 202 response describes the ongoing scan. Only a complete bundle can
 * start the viewer or supply a revision for live updates. */
export async function fetchBundle(
  show: (progress: Progress) => void,
  wait = () => new Promise<void>(resolve => setTimeout(resolve, 500)),
) {
  for (;;) {
    const r = await fetch("api/bundle", { cache: "no-store" });
    if (r.status === 202) {
      show(await r.json() as Progress);
      await wait();
      continue;
    }
    if (!r.ok) throw new Error(`The local server returned HTTP ${r.status}.`);
    const rev = Number(r.headers.get("x-rosetta-rev") ?? NaN);
    return { bundle: (await r.json()) as Bundle, rev: Number.isFinite(rev) ? rev : null };
  }
}

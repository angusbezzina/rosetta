// Entry point for the served app: load the bundle, mount, and follow live
// updates when `rosetta atlas serve` is behind us.
import { wordmark } from "./explorer/brand";
import { mountViewer } from "./explorer";
import "@ui-sdk/web/progress";
import { h } from "./dom";
import { button } from "./ui";
import { fetchBundle } from "./loading";
import { connect, rememberRevision } from "./live";
import type { Bundle } from "./model";

async function load(): Promise<{ bundle: Bundle; rev: number | null }> {
  const embedded = document.getElementById("rosetta-bundle");
  if (embedded?.textContent) return { bundle: JSON.parse(embedded.textContent) as Bundle, rev: null };
  const message = document.getElementById("startup-message");
  const clock = document.getElementById("startup-time");
  let start = performance.now();
  const tick = () => {
    if (clock) clock.textContent = `${Math.floor((performance.now() - start) / 1000)}s elapsed`;
  };
  const timer = setInterval(tick, 1000);
  try {
    return await fetchBundle(progress => {
      if (message && message.textContent !== progress.message) message.textContent = progress.message;
      start = performance.now() - progress.elapsed_ms;
      tick();
    });
  } finally {
    clearInterval(timer);
  }
}

const root = document.getElementById("app") ?? document.body;
root.querySelector(".startup strong")?.replaceWith(wordmark());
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
    root.replaceChildren(h("main", { class: "startup" },
      h("section", { role: "alert" },
        wordmark(), h("h1", {}, "Couldn’t open the map"),
        h("p", {}, String(e instanceof Error ? e.message : e)),
        h("p", {}, "Check the terminal running atlas serve for errors. Restart the server if it stopped."),
        button("Retry", () => location.reload()))));
  });

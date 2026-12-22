// The 3D World (E7). Loaded on demand: nothing here is in the Map's bundle,
// and without WebGL the World says so and the Map carries on.
import type { ViewHandle } from "./app";
import { BodyView } from "./body/view";
import { WorldView, webglAvailable } from "./world/view";
import { h } from "./dom";
import type { Model } from "./model";
import type { Store } from "./state";

export function mount(model: Model, store: Store): ViewHandle {
  if (!webglAvailable()) {
    const el = h(
      "div",
      { class: "world-placeholder" },
      h("p", {}, "The World needs WebGL, which this browser does not offer. The Map and the Outline show the same atlas."),
      h("button", { type: "button", class: "icon-btn", onclick: () => store.set({ view: "map" }) }, "Open the Map"),
    );
    return { el, update: () => {} };
  }
  return new WorldView(model, store);
}

/** The 3D Model: a body's parts as their real shapes. */
export function body(model: Model, store: Store): ViewHandle {
  if (!webglAvailable()) {
    const el = h(
      "div",
      { class: "world-placeholder" },
      h("p", {}, "The 3D Model needs WebGL, which this browser does not offer. The Map shows the same body from the side."),
      h("button", { type: "button", class: "icon-btn", onclick: () => store.set({ view: "map", proj: "body" }) }, "Open the Map"),
    );
    return { el, update: () => {} };
  }
  return new BodyView(model, store);
}
